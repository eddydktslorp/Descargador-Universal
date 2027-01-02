use crate::analyze;
use crate::direct;
use crate::model::{
    AnalyzeResult, DownloadOptions, Job, JobError, JobStatus, Preferences,
};
use crate::store;
use crate::ytdlp::{self, ProgressUpdate};
use std::collections::HashMap;
use std::env;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub struct Core {
    pub paths: store::Paths,
    pub prefs: Preferences,
    pub jobs: Vec<Job>,
    pub max_concurrent: usize,
    pub max_jobs: usize,
    pub ctx: Option<egui::Context>,
    analyze_cache: HashMap<(String, u8), (Instant, AnalyzeResult)>,
    id_counter: u64,
}

fn now_millis() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0)
}

impl Core {
    pub fn load(paths: store::Paths) -> Self {
        let prefs = store::load_preferences(&paths.preferences_file);
        let jobs = store::load_jobs(&paths.jobs_file);
        let max_concurrent = env::var("MAX_CONCURRENT")
            .ok()
            .and_then(|v| v.parse::<usize>().ok())
            .unwrap_or(3)
            .clamp(1, 16);
        let max_jobs = env::var("MAX_JOBS")
            .ok()
            .and_then(|v| v.parse::<usize>().ok())
            .unwrap_or(500)
            .clamp(10, 5000);
        Self {
            paths,
            prefs,
            jobs,
            max_concurrent,
            max_jobs,
            ctx: None,
            analyze_cache: HashMap::new(),
            id_counter: 0,
        }
    }

    pub fn notify(&self) {
        if let Some(ctx) = &self.ctx {
            ctx.request_repaint();
        }
    }

    pub fn persist_jobs(&self) {
        if let Err(error) = store::save_jobs(&self.paths.jobs_file, &self.jobs) {
            eprintln!("No se pudo guardar el historial: {error}");
        }
    }

    pub fn set_preferences(&mut self, prefs: Preferences) -> Result<(), String> {
        let prefs = prefs.sanitized();
        store::save_preferences(&self.paths.preferences_file, &prefs)
            .map_err(|e| format!("No se pudieron guardar las preferencias: {e}"))?;
        self.prefs = prefs;
        Ok(())
    }

    pub fn cache_analyze(&mut self, url: &str, items: u8, result: &AnalyzeResult) {
        self.analyze_cache
            .insert((url.to_string(), items), (Instant::now(), result.clone()));
    }

    pub fn cached_analyze(&self, url: &str, items: u8) -> Option<AnalyzeResult> {
        self.analyze_cache
            .get(&(url.to_string(), items))
            .filter(|(time, _)| time.elapsed() < Duration::from_secs(120))
            .map(|(_, result)| result.clone())
    }

    fn next_id(&mut self) -> String {
        self.id_counter = self.id_counter.wrapping_add(1);
        format!("{:x}-{}", now_millis(), self.id_counter)
    }

    fn make_room(&mut self) {
        if self.jobs.len() < self.max_jobs {
            return;
        }
        let mut removal: Vec<String> = Vec::new();
        for job in self.jobs.iter().rev() {
            if job.status.is_terminal() && self.jobs.len() - removal.len() < self.max_jobs {
                removal.push(job.id.clone());
            }
        }
        if !removal.is_empty() {
            self.jobs.retain(|job| !removal.contains(&job.id));
        }
    }
}

pub fn enqueue(core: &Arc<Mutex<Core>>, mut options: DownloadOptions) -> String {
    let id = {
        let mut guard = core.lock().unwrap();
        options.title = options.title.trim().to_string();
        options.subtitle_langs = options
            .subtitle_langs
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(",");
        let id = guard.next_id();
        let job = Job::new(id.clone(), options);
        guard.make_room();
        guard.jobs.insert(0, job);
        guard.persist_jobs();
        guard.notify();
        id
    };
    schedule_jobs(core);
    id
}

pub fn schedule_jobs(core: &Arc<Mutex<Core>>) {
    let launches: Vec<(String, DownloadOptions, Arc<AtomicBool>)> = {
        let mut guard = core.lock().unwrap();
        let active = guard
            .jobs
            .iter()
            .filter(|job| job.status == JobStatus::Running)
            .count();
        let mut slots = guard.max_concurrent.saturating_sub(active);
        let mut launches = Vec::new();
        if slots > 0 {
            for job in guard.jobs.iter_mut().rev() {
                if slots == 0 {
                    break;
                }
                if job.status == JobStatus::Queued && !job.cancel.load(Ordering::Relaxed) {
                    job.status = JobStatus::Running;
                    job.stage = "iniciando".into();
                    job.progress = 0.0;
                    job.error = None;
                    job.canceling = false;
                    launches.push((job.id.clone(), job.options.clone(), job.cancel.clone()));
                    slots -= 1;
                }
            }
        }
        if !launches.is_empty() {
            guard.persist_jobs();
            guard.notify();
        }
        launches
    };
    for (job_id, options, cancel) in launches {
        let worker_core = Arc::clone(core);
        thread::spawn(move || {
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                run_job(worker_core.clone(), job_id.clone(), options, cancel.clone())
            }));
            if result.is_err() {
                if let Ok(mut guard) = worker_core.lock() {
                    if let Some(job) = guard.jobs.iter_mut().find(|j| j.id == job_id) {
                        job.status = JobStatus::Error;
                        job.error = Some(JobError {
                            message: "La descarga falló de forma inesperada.".into(),
                            hint: "Vuelve a intentarlo. Si se repite, comprueba yt-dlp y ffmpeg.".into(),
                        });
                        job.finished_at = Some(crate::model::now_secs());
                    }
                    guard.persist_jobs();
                    guard.notify();
                }
            }
            schedule_jobs(&worker_core);
        });
    }
}

fn publish_progress(core: &Arc<Mutex<Core>>, job_id: &str, update: ProgressUpdate) {
    if let Ok(mut guard) = core.lock() {
        if let Some(job) = guard.jobs.iter_mut().find(|j| j.id == job_id) {
            job.downloaded = update.downloaded;
            if update.total.is_some() {
                job.total = update.total;
            }
            job.speed = update.speed;
            job.eta = update.eta;
            if let Some(percent) = update.percent {
                job.progress = percent.clamp(0.0, 100.0);
            }
            if let Some(file) = update.file {
                if let Some(name) = file.file_name().and_then(|n| n.to_str()) {
                    job.file_name = Some(name.to_string());
                }
            }
            job.status = JobStatus::Running;
            job.stage = "descargando".into();
        }
        guard.notify();
    }
}

fn run_job(
    core: Arc<Mutex<Core>>,
    job_id: String,
    options: DownloadOptions,
    cancel: Arc<AtomicBool>,
) {
    let paths = {
        let guard = core.lock().unwrap();
        guard.paths.clone()
    };
    if let Err(error) = paths.ensure_dirs() {
        finish_error(&core, &job_id, JobError {
            message: "No se pudieron crear las carpetas de la aplicación.".into(),
            hint: error.to_string(),
        });
        return;
    }
    let outcome = if options.kind == "image" || options.kind == "file" {
        direct::download_direct(&options, &paths, cancel.clone(), &mut |update| {
            publish_progress(&core, &job_id, update);
        })
    } else {
        ytdlp::download_ytdlp(&options, &paths, cancel.clone(), &mut |update| {
            publish_progress(&core, &job_id, update);
        })
    };
    match outcome {
        Ok(done) => {
            if let Ok(mut guard) = core.lock() {
                if let Some(job) = guard.jobs.iter_mut().find(|j| j.id == job_id) {
                    job.status = JobStatus::Done;
                    job.progress = 100.0;
                    job.downloaded = done.size;
                    job.total = Some(done.size);
                    job.speed = None;
                    job.eta = None;
                    job.stage = "completada".into();
                    job.file_name = done.path.file_name().and_then(|n| n.to_str()).map(str::to_string);
                    job.file_size = Some(done.size);
                    job.error = None;
                    job.finished_at = Some(crate::model::now_secs());
                    job.canceling = false;
                }
                guard.persist_jobs();
                guard.notify();
            }
        }
        Err(error) => {
            if cancel.load(Ordering::Relaxed) {
                if let Ok(mut guard) = core.lock() {
                    if let Some(job) = guard.jobs.iter_mut().find(|j| j.id == job_id) {
                        job.status = JobStatus::Canceled;
                        job.stage = "cancelada".into();
                        job.error = None;
                        job.canceling = false;
                        job.finished_at = Some(crate::model::now_secs());
                    }
                    guard.persist_jobs();
                    guard.notify();
                }
            } else {
                finish_error(&core, &job_id, error);
            }
        }
    }
}

fn finish_error(core: &Arc<Mutex<Core>>, job_id: &str, error: JobError) {
    if let Ok(mut guard) = core.lock() {
        if let Some(job) = guard.jobs.iter_mut().find(|j| j.id == job_id) {
            job.status = JobStatus::Error;
            job.stage = "error".into();
            job.error = Some(error);
            job.canceling = false;
            job.finished_at = Some(crate::model::now_secs());
        }
        guard.persist_jobs();
        guard.notify();
    }
}

pub fn cancel_job(core: &Arc<Mutex<Core>>, job_id: &str) {
    let notify = if let Ok(mut guard) = core.lock() {
        if let Some(job) = guard.jobs.iter_mut().find(|j| j.id == job_id) {
            if !job.status.is_active() {
                false
            } else {
                job.cancel.store(true, Ordering::Relaxed);
                job.canceling = true;
                if job.status == JobStatus::Queued {
                    job.status = JobStatus::Canceled;
                    job.stage = "cancelada".into();
                    job.finished_at = Some(crate::model::now_secs());
                    job.canceling = false;
                    guard.persist_jobs();
                }
                true
            }
        } else {
            false
        }
    } else {
        false
    };
    if notify {
        if let Ok(guard) = core.lock() {
            guard.notify();
        }
    }
}

pub fn retry_job(core: &Arc<Mutex<Core>>, job_id: &str) -> Option<String> {
    let options = {
        let guard = core.lock().ok()?;
        guard
            .jobs
            .iter()
            .find(|j| j.id == job_id)
            .map(|job| DownloadOptions { ..job.options.clone() })
    }?;
    Some(enqueue(core, options))
}

pub fn remove_job(core: &Arc<Mutex<Core>>, job_id: &str) -> bool {
    if let Ok(mut guard) = core.lock() {
        let removable = guard
            .jobs
            .iter()
            .find(|j| j.id == job_id)
            .map(|j| j.status.is_terminal())
            .unwrap_or(false);
        if removable {
            guard.jobs.retain(|j| j.id != job_id);
            guard.persist_jobs();
            guard.notify();
            return true;
        }
    }
    false
}

pub fn clear_finished(core: &Arc<Mutex<Core>>) -> usize {
    if let Ok(mut guard) = core.lock() {
        let before = guard.jobs.len();
        guard.jobs.retain(|job| job.status.is_active());
        let removed = before - guard.jobs.len();
        if removed > 0 {
            guard.persist_jobs();
            guard.notify();
        }
        return removed;
    }
    0
}

pub fn open_in_explorer(path: &Path, reveal: bool) {
    let _ = if reveal {
        #[cfg(windows)]
        {
            std::process::Command::new("explorer.exe")
                .arg(format!("/select,\"{}\"", path.display()))
                .status()
        }
        #[cfg(not(windows))]
        {
            std::process::Command::new("xdg-open")
                .arg(path.parent().unwrap_or(path))
                .status()
        }
    } else {
        #[cfg(windows)]
        {
            std::process::Command::new("explorer.exe").arg(path).status()
        }
        #[cfg(not(windows))]
        {
            std::process::Command::new("xdg-open").arg(path).status()
        }
    };
}

/// Abre una URL HTTPS con el navegador predeterminado del sistema.
pub fn open_url(url: &str) -> bool {
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return false;
    }
    #[cfg(windows)]
    {
        std::process::Command::new("rundll32.exe")
            .args(["url.dll,FileProtocolHandler", url])
            .spawn()
            .is_ok()
    }
    #[cfg(not(windows))]
    {
        std::process::Command::new("xdg-open").arg(url).spawn().is_ok()
    }
}

pub fn analyze_sync(
    url: &str,
    items: u8,
    referer: Option<&str>,
    cookies: Option<&str>,
    paths: &store::Paths,
) -> Result<AnalyzeResult, JobError> {
    analyze::analyze_url(url, items, referer, cookies, paths)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Preferences;
    use std::fs;
    use std::path::PathBuf;

    fn temp_core() -> Arc<Mutex<Core>> {
        let dir: PathBuf = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join(".tmp")
            .join(format!("core-test-{}", std::process::id()));
        fs::create_dir_all(dir.join("downloads")).unwrap();
        let paths = store::Paths {
            root: dir.clone(),
            data_dir: dir.join("data"),
            downloads_dir: dir.join("downloads"),
            preferences_file: dir.join("preferences.json"),
            jobs_file: dir.join("native-jobs.json"),
            yt_dlp: None,
            ffmpeg: None,
        };
        let mut core = Core::load(paths);
        core.prefs = Preferences::default();
        core.max_concurrent = 0;
        Arc::new(Mutex::new(core))
    }

    #[test]
    fn cancelar_en_cola_no_lanza_proceso() {
        let core = temp_core();
        let options = DownloadOptions {
            url: "https://a.example/v.mp4".into(),
            kind: "video".into(),
            title: "demo".into(),
            ..Default::default()
        };
        let id = enqueue(&core, options);
        cancel_job(&core, &id);
        let guard = core.lock().unwrap();
        let job = guard.jobs.iter().find(|j| j.id == id).unwrap();
        assert_eq!(job.status, JobStatus::Canceled);
    }
}
