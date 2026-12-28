use crate::model::{Job, JobError, JobStatus, Preferences};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

#[derive(Clone, Debug)]
pub struct Paths {
    pub root: PathBuf,
    pub data_dir: PathBuf,
    pub downloads_dir: PathBuf,
    pub preferences_file: PathBuf,
    pub jobs_file: PathBuf,
    pub yt_dlp: Option<PathBuf>,
    pub ffmpeg: Option<PathBuf>,
}

fn env_path(name: &str) -> Option<PathBuf> {
    env::var_os(name).map(PathBuf::from).filter(|p| !p.as_os_str().is_empty())
}

fn exists_file(path: &Path) -> bool {
    path.is_file()
}

fn find_in_path(name: &str) -> Option<PathBuf> {
    let path = env::var_os("PATH")?;
    env::split_paths(&path)
        .map(|dir| dir.join(name))
        .find(|candidate| candidate.is_file())
}

fn root_has_marker(dir: &Path) -> bool {
    dir.join("assets").join("chrome-orb.svg").is_file()
        || dir.join("bin").join("yt-dlp.exe").is_file()
        || (dir.join("Cargo.toml").is_file() && dir.join("src").join("main.rs").is_file())
}

fn discover_root() -> PathBuf {
    if let Some(home) = env_path("DESCARGADOR_HOME") {
        return home;
    }
    let mut starts: Vec<PathBuf> = Vec::new();
    if let Ok(cwd) = env::current_dir() {
        starts.push(cwd);
    }
    if let Ok(exe) = env::current_exe() {
        if let Some(parent) = exe.parent() {
            starts.push(parent.to_path_buf());
        }
    }
    for start in &starts {
        for ancestor in start.ancestors() {
            if root_has_marker(ancestor) {
                return ancestor.to_path_buf();
            }
        }
    }
    starts
        .into_iter()
        .next()
        .or_else(|| env::current_dir().ok())
        .unwrap_or_else(|| PathBuf::from("."))
}

impl Paths {
    pub fn discover() -> Self {
        let root = discover_root();
        let exe_dir = env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(PathBuf::from))
            .unwrap_or_else(|| root.clone());
        let data_dir = env_path("DESCARGADOR_DATA_DIR").unwrap_or_else(|| root.join("data"));
        let downloads_dir = env_path("DOWNLOAD_DIR").unwrap_or_else(|| root.join("downloads"));
        let yt_candidates = [
            env_path("YTDLP_PATH"),
            Some(root.join("bin").join("yt-dlp.exe")),
            Some(exe_dir.join("bin").join("yt-dlp.exe")),
            find_in_path("yt-dlp.exe"),
            find_in_path("yt-dlp"),
        ];
        let yt_dlp = yt_candidates
            .into_iter()
            .flatten()
            .find(|p| exists_file(p));
        let ff_candidates = [
            env_path("FFMPEG_PATH"),
            Some(root.join("bin").join("ffmpeg.exe")),
            Some(exe_dir.join("bin").join("ffmpeg.exe")),
            Some(root.join("node_modules").join("ffmpeg-static").join("ffmpeg.exe")),
            find_in_path("ffmpeg.exe"),
            find_in_path("ffmpeg"),
        ];
        let ffmpeg = ff_candidates
            .into_iter()
            .flatten()
            .find(|p| exists_file(p));
        Self {
            preferences_file: data_dir.join("preferences.json"),
            jobs_file: data_dir.join("native-jobs.json"),
            root,
            data_dir,
            downloads_dir,
            yt_dlp,
            ffmpeg,
        }
    }

    pub fn ensure_dirs(&self) -> std::io::Result<()> {
        fs::create_dir_all(&self.data_dir)?;
        fs::create_dir_all(&self.downloads_dir)?;
        Ok(())
    }
}

fn write_json_atomic<T: serde::Serialize>(path: &Path, value: &T) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let bytes = serde_json::to_vec_pretty(value)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    let tmp = path.with_extension(format!(
        "{}.tmp-{}",
        path.extension().and_then(|e| e.to_str()).unwrap_or("json"),
        std::process::id()
    ));
    fs::write(&tmp, bytes)?;
    if let Err(error) = fs::rename(&tmp, path) {
        // Windows puede rechazar el reemplazo si el archivo está abierto.
        let _ = fs::remove_file(path);
        if let Err(second) = fs::rename(&tmp, path) {
            let _ = fs::remove_file(&tmp);
            return Err(second).or(Err(error));
        }
    }
    Ok(())
}

pub fn load_preferences(path: &Path) -> Preferences {
    match fs::read_to_string(path) {
        Ok(text) => serde_json::from_str::<Preferences>(text.trim_start_matches('\u{feff}'))
            .map(Preferences::sanitized)
            .unwrap_or_default(),
        Err(_) => Preferences::default(),
    }
}

pub fn save_preferences(path: &Path, preferences: &Preferences) -> std::io::Result<()> {
    write_json_atomic(path, &preferences.clone().sanitized())
}

pub fn load_jobs(path: &Path) -> Vec<Job> {
    let mut jobs: Vec<Job> = fs::read_to_string(path)
        .ok()
        .and_then(|text| serde_json::from_str::<Vec<Job>>(&text).ok())
        .unwrap_or_default();
    let now = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    for job in &mut jobs {
        job.cancel = Default::default();
        job.canceling = false;
        if job.status.is_active() {
            job.status = JobStatus::Error;
            job.error = Some(JobError {
                message: "La descarga se interrumpió al cerrar la aplicación.".into(),
                hint: "Pulsa Reintentar para volver a encolarla.".into(),
            });
            job.finished_at = Some(now);
            job.stage = "interrumpida".into();
        }
    }
    let ttl = 7 * 24 * 60 * 60;
    jobs.retain(|job| {
        job.finished_at
            .map(|finished| now.saturating_sub(finished) <= ttl)
            .unwrap_or(true)
    });
    jobs
}

pub fn save_jobs(path: &Path, jobs: &[Job]) -> std::io::Result<()> {
    write_json_atomic(path, &jobs)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::DownloadOptions;

    fn test_dir(name: &str) -> PathBuf {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join(".tmp")
            .join(format!("store-test-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn preferencias_con_bom_se_leen_y_los_trabajos_activos_se_interrumpen() {
        let dir = test_dir("prefs");
        let file = dir.join("preferences.json");
        fs::write(&file, "\u{feff}{\"theme\":\"light\"}").unwrap();
        let prefs = load_preferences(&file);
        assert_eq!(prefs.theme, "light");
        assert!(prefs.animations);

        let jobs_file = dir.join("native-jobs.json");
        let mut active = Job::new("a".into(), DownloadOptions::default());
        active.status = JobStatus::Running;
        let done = Job::new("b".into(), DownloadOptions::default());
        let mut done = done;
        done.status = JobStatus::Done;
        save_jobs(&jobs_file, &[active, done]).unwrap();
        let loaded = load_jobs(&jobs_file);
        let interrupted = loaded.iter().find(|j| j.id == "a").unwrap();
        assert_eq!(interrupted.status, JobStatus::Error);
        assert!(interrupted.error.as_ref().unwrap().message.contains("interrumpió"));
        assert_eq!(loaded.iter().find(|j| j.id == "b").unwrap().status, JobStatus::Done);
    }
}
