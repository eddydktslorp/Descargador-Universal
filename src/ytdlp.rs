use crate::model::{Candidate, CandidatesResult, DownloadOptions, JobError, VideoInfo};
use crate::store::Paths;
use serde_json::Value;
use std::ffi::OsString;
use std::fs;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x08000000;

#[derive(Clone, Debug, Default)]
pub struct ProgressUpdate {
    pub downloaded: u64,
    pub total: Option<u64>,
    pub speed: Option<u64>,
    pub eta: Option<u64>,
    pub percent: Option<f32>,
    pub file: Option<PathBuf>,
}

#[derive(Debug)]
pub struct DownloadOutcome {
    pub path: PathBuf,
    pub size: u64,
}

struct Captured {
    success: bool,
    stdout: Vec<u8>,
    stderr: Vec<u8>,
    timed_out: bool,
}

fn command(program: &Path, args: &[OsString]) -> Command {
    let mut cmd = Command::new(program);
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd
}

fn kill_tree(pid: u32) {
    #[cfg(windows)]
    {
        let mut cmd = Command::new("taskkill.exe");
        cmd.args(["/PID", &pid.to_string(), "/T", "/F"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        cmd.creation_flags(CREATE_NO_WINDOW);
        let _ = cmd.status();
    }
    #[cfg(not(windows))]
    {
        let _ = Command::new("kill")
            .args(["-9", &pid.to_string()])
            .status();
    }
}

fn read_all(mut reader: impl Read + Send + 'static) -> thread::JoinHandle<Vec<u8>> {
    thread::spawn(move || {
        let mut bytes = Vec::new();
        let _ = reader.read_to_end(&mut bytes);
        bytes
    })
}

fn run_capture(
    program: &Path,
    args: &[OsString],
    timeout: Duration,
    cancel: Option<Arc<AtomicBool>>,
) -> Result<Captured, String> {
    let mut child = command(program, args)
        .spawn()
        .map_err(|e| format!("No se pudo ejecutar {}: {e}", program.display()))?;
    let pid = child.id();
    let out_thread = read_all(child.stdout.take().expect("stdout"));
    let err_thread = read_all(child.stderr.take().expect("stderr"));
    let start = Instant::now();
    let mut timed_out = false;
    let mut killed = false;
    let status = loop {
        match child.try_wait() {
            Ok(Some(done)) => {
                break done;
            }
            Ok(None) => {}
            Err(error) => return Err(format!("No se pudo esperar al proceso: {error}")),
        }
        if !killed && cancel.as_ref().is_some_and(|c| c.load(Ordering::Relaxed)) {
            killed = true;
            kill_tree(pid);
        }
        if !killed && start.elapsed() > timeout {
            timed_out = true;
            killed = true;
            kill_tree(pid);
        }
        thread::sleep(Duration::from_millis(80));
    };
    let stdout = out_thread.join().unwrap_or_default();
    let stderr = err_thread.join().unwrap_or_default();
    Ok(Captured {
        success: status.success(),
        stdout,
        stderr,
        timed_out,
    })
}

fn find_js_runtime() -> Option<(String, PathBuf)> {
    let path_var = std::env::var_os("PATH")?;
    for (name, exe) in [("node", "node.exe"), ("deno", "deno.exe"), ("bun", "bun.exe")] {
        for dir in std::env::split_paths(&path_var) {
            let candidate = dir.join(exe);
            if candidate.is_file() {
                return Some((name.to_string(), candidate));
            }
        }
    }
    None
}

fn common_args(opts: &DownloadOptions, paths: &Paths) -> Vec<OsString> {
    let mut args: Vec<OsString> = [
        "--ignore-config",
        "--encoding",
        "utf-8",
        "--no-warnings",
        "--socket-timeout",
        "20",
        "--retries",
        "5",
        "--extractor-retries",
        "2",
    ]
    .iter()
    .map(|s| OsString::from(*s))
    .collect();
    if let Some((name, runtime)) = find_js_runtime() {
        args.push("--js-runtimes".into());
        args.push(OsString::from(format!("{name}:{}", runtime.display())));
    }
    if let Some(ffmpeg) = &paths.ffmpeg {
        args.push("--ffmpeg-location".into());
        args.push(ffmpeg.as_os_str().to_os_string());
    }
    if let Some(referer) = opts.referer.as_deref().map(str::trim).filter(|v| !v.is_empty()) {
        args.push("--referer".into());
        args.push(referer.into());
    }
    if let Some(cookies) = opts.cookies_from.as_deref().filter(|v| !v.is_empty()) {
        args.push("--cookies-from-browser".into());
        args.push(cookies.into());
    }
    args
}

pub fn build_analyze_args(
    url: &str,
    playlist_items: u8,
    referer: Option<&str>,
    cookies_from: Option<&str>,
    paths: &Paths,
) -> Vec<OsString> {
    let opts = DownloadOptions {
        url: url.into(),
        referer: referer.map(str::to_string),
        cookies_from: cookies_from.map(str::to_string),
        ..Default::default()
    };
    let mut args: Vec<OsString> = ["-J", "--flat-playlist", "--no-playlist", "--playlist-items"]
        .into_iter()
        .map(OsString::from)
        .collect();
    args.push(format!("1:{}", playlist_items.clamp(1, 100)).into());
    args.push("--no-progress".into());
    args.extend(common_args(&opts, paths));
    args.push("--".into());
    args.push(url.into());
    args
}

fn size_in_mib(bytes: u64) -> String {
    format!("{}M", (bytes / (1024 * 1024)).max(1))
}

fn filename_template(opts: &DownloadOptions) -> String {
    let base = match opts.filename_style.as_str() {
        "id_title" => "%(id).36B - %(title).90B [%(format_id).18B]",
        "channel_title" => "%(uploader).24B - %(title).70B [%(id).20B][%(format_id).16B]",
        _ => "%(title).90B [%(id).32B][%(format_id).18B]",
    };
    if opts.kind == "audio" {
        format!("{base}[audio-{}].%(ext)s", opts.audio_format)
    } else if opts.container != "auto" {
        format!("{base}[{}].%(ext)s", opts.container)
    } else {
        format!("{base}.%(ext)s")
    }
}

fn format_args(opts: &DownloadOptions, paths: &Paths) -> Vec<OsString> {
    let has_ffmpeg = paths.ffmpeg.is_some();
    if opts.kind == "audio" {
        let mut args: Vec<OsString> = vec!["-f".into(), "ba/b".into()];
        if opts.audio_format == "original" {
            return args;
        }
        args.extend(
            [
                "-x",
                "--audio-format",
                opts.audio_format.as_str(),
                "--audio-quality",
                &opts.audio_quality.min(10).to_string(),
            ]
            .into_iter()
            .map(OsString::from),
        );
        return args;
    }

    let cap = match opts.max_height {
        Some(height) => format!("[height<=?{height}]"),
        None => String::new(),
    };
    let merge = if opts.container == "auto" {
        "mp4"
    } else {
        opts.container.as_str()
    };
    let sort_video = if opts.video_codec != "auto" {
        opts.video_codec.as_str()
    } else if merge == "webm" {
        "vp9"
    } else {
        "h264"
    };
    let sort_audio = if merge == "webm" { "opus" } else { "m4a" };
    if has_ffmpeg {
        let mut selector = format!("bv*{cap}+ba/b{cap}/b");
        if opts.container == "webm" {
            let video_filter = match opts.video_codec.as_str() {
                "av1" => "[vcodec~='^(av01|av1)']",
                "vp9" => "[vcodec~='^(vp0?9)']",
                _ => "[vcodec~='^(vp0?9|av01)']",
            };
            selector = format!(
                "bv*{cap}{video_filter}+ba[acodec~='^(opus|vorbis)']/b{cap}{video_filter}[acodec~='^(opus|vorbis)']/b{cap}[ext=webm]"
            );
        }
        let mut args: Vec<OsString> = vec!["-f".into(), selector.into()];
        args.extend(
            [
                "-S",
                &format!("res,vcodec:{sort_video},acodec:{sort_audio}"),
                "--merge-output-format",
                merge,
            ]
            .into_iter()
            .map(OsString::from),
        );
        if opts.container != "auto" {
            args.push("--remux-video".into());
            args.push(merge.into());
        }
        args
    } else {
        vec![
            "-f".into(),
            format!("b{cap}/b").into(),
            "-S".into(),
            format!("res,vcodec:{sort_video}").into(),
        ]
    }
}

pub fn build_download_args(opts: &DownloadOptions, paths: &Paths) -> Vec<OsString> {
    let mut args: Vec<OsString> = common_args(opts, paths);
    args.extend(
        ["--no-playlist", "--playlist-items", "1", "--newline", "--progress", "--no-quiet"]
            .into_iter()
            .map(OsString::from),
    );
    args.extend(format_args(opts, paths));
    args.extend(
        [
            "--progress-template",
            "download:[[prog]] %(progress.downloaded_bytes)s %(progress.total_bytes)s %(progress.total_bytes_estimate)s %(progress.speed)s %(progress.eta)s",
            "--print",
            "after_move:[[file]] %(filepath)s",
            "--no-simulate",
            "--no-mtime",
            "--no-overwrites",
            "--windows-filenames",
            "--trim-filenames",
            "180",
            "--concurrent-fragments",
            &opts.fragment_concurrency.clamp(1, 16).to_string(),
            "--fragment-retries",
            "5",
            "--file-access-retries",
            "3",
        ]
        .into_iter()
        .map(OsString::from),
    );
    let max_mb: u64 = std::env::var("MAX_FILE_SIZE_MB")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(8192);
    if max_mb > 0 {
        args.push("--max-filesize".into());
        args.push(size_in_mib(max_mb * 1024 * 1024).into());
    }
    if opts.speed_limit_kb > 0 {
        args.push("--limit-rate".into());
        args.push(format!("{}K", opts.speed_limit_kb).into());
    }
    if opts.kind == "video" && opts.subtitles {
        args.extend(
            ["--write-subs", "--sub-langs", if opts.subtitle_langs.is_empty() { "es,en" } else { &opts.subtitle_langs }, "--embed-subs"]
                .into_iter()
                .map(OsString::from),
        );
    }
    if opts.embed_metadata {
        args.push("--embed-metadata".into());
    }
    if opts.embed_thumbnail {
        args.push("--embed-thumbnail".into());
    }
    if opts.embed_chapters {
        args.push("--embed-chapters".into());
    }
    let out_dir = paths.downloads_dir.join(filename_template(opts));
    args.push("-o".into());
    args.push(out_dir.as_os_str().to_os_string());
    args.push("--".into());
    args.push(opts.url.clone().into());
    args
}

fn value_num(value: Option<&Value>) -> Option<f64> {
    match value {
        Some(Value::Number(n)) => n.as_f64(),
        Some(Value::String(s)) => s.parse::<f64>().ok(),
        _ => None,
    }
}

fn num_token(token: Option<&str>) -> Option<f64> {
    match token? {
        "NA" | "None" | "none" | "" => None,
        value => value.parse::<f64>().ok(),
    }
}

pub fn parse_progress_line(line: &str) -> Option<ProgressUpdate> {
    let rest = line.trim().strip_prefix("[[prog]]")?;
    let tokens: Vec<&str> = rest.split_whitespace().collect();
    if tokens.is_empty() {
        return None;
    }
    let downloaded = num_token(tokens.first().copied())?.max(0.0) as u64;
    let total = num_token(tokens.get(1).copied()).or_else(|| num_token(tokens.get(2).copied()));
    let speed = num_token(tokens.get(3).copied()).map(|v| v.max(0.0) as u64);
    let eta = num_token(tokens.get(4).copied()).map(|v| v.max(0.0) as u64);
    let percent = total.filter(|v| *v > 0.0).map(|v| {
        ((downloaded as f64 / v) * 100.0).clamp(0.0, 100.0) as f32
    });
    Some(ProgressUpdate {
        downloaded,
        total: total.map(|v| v as u64),
        speed,
        eta,
        percent,
        file: None,
    })
}

pub fn classify_error(stderr: &str) -> JobError {
    let lower = stderr.to_ascii_lowercase();
    let last = stderr
        .lines()
        .rev()
        .find(|l| !l.trim().is_empty())
        .unwrap_or("")
        .trim()
        .trim_start_matches("ERROR:")
        .trim()
        .to_string();
    let detail = if last.chars().count() > 240 {
        last.chars().take(240).collect::<String>()
    } else {
        last
    };
    if lower.contains("requested format is not available") {
        JobError {
            message: "No hay un formato que coincida con esa configuración.".into(),
            hint: "Prueba con otro contenedor o códec, o elige Mejor disponible.".into(),
        }
    } else if lower.contains("unsupported url") {
        JobError {
            message: "No se pudo reconocer ese enlace.".into(),
            hint: "Actualiza yt-dlp o prueba a analizar la página que contiene el medio.".into(),
        }
    } else if lower.contains("sign in to confirm")
        || lower.contains("login required")
        || lower.contains("cookies are needed")
        || lower.contains("this video is private")
    {
        JobError {
            message: "El sitio pide iniciar sesión o cookies.".into(),
            hint: "Elige un navegador en Opciones de acceso y vuelve a intentarlo.".into(),
        }
    } else if lower.contains("timed out") || lower.contains("timeout") {
        JobError {
            message: "El sitio tardó demasiado en responder.".into(),
            hint: "Comprueba tu conexión o vuelve a intentarlo.".into(),
        }
    } else if lower.contains("javascript runtime") {
        JobError {
            message: "yt-dlp necesita un tiempo de ejecución de JavaScript.".into(),
            hint: "Instala Node.js o Deno y vuelve a intentarlo.".into(),
        }
    } else if lower.contains("no video formats found") || lower.contains("there is no video") {
        JobError {
            message: "No se encontró ningún video descargable en ese enlace.".into(),
            hint: "Prueba a analizar la página completa o actualiza yt-dlp.".into(),
        }
    } else {
        JobError {
            message: "yt-dlp no pudo completar la operación.".into(),
            hint: if detail.is_empty() {
                "Actualiza yt-dlp con el script de actualización o vuelve a intentarlo.".into()
            } else {
                detail
            },
        }
    }
}

pub fn analyze_ytdlp(
    url: &str,
    playlist_items: u8,
    referer: Option<&str>,
    cookies_from: Option<&str>,
    paths: &Paths,
) -> Result<crate::model::AnalyzeResult, JobError> {
    let yt_dlp = paths.yt_dlp.as_ref().ok_or_else(|| JobError {
        message: "No se encontró yt-dlp.".into(),
        hint: "Coloca yt-dlp.exe en la carpeta bin o define YTDLP_PATH.".into(),
    })?;
    let args = build_analyze_args(url, playlist_items, referer, cookies_from, paths);
    let output = run_capture(yt_dlp, &args, Duration::from_secs(90), None).map_err(|message| JobError {
        message,
        hint: "Comprueba la instalación de yt-dlp.".into(),
    })?;
    if output.timed_out {
        return Err(JobError {
            message: "El análisis tardó demasiado y se canceló.".into(),
            hint: "Comprueba tu conexión o inténtalo de nuevo.".into(),
        });
    }
    if !output.success {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(classify_error(&stderr));
    }
    let value: Value = serde_json::from_slice(&output.stdout).map_err(|_| JobError {
        message: "yt-dlp devolvió una respuesta que no se pudo interpretar.".into(),
        hint: "Actualiza yt-dlp e inténtalo de nuevo.".into(),
    })?;
    parse_ytdlp_json(&value, url)
}

pub fn parse_ytdlp_json(value: &Value, original_url: &str) -> Result<crate::model::AnalyzeResult, JobError> {
    let entries = value.get("entries").and_then(|v| v.as_array());
    let is_playlist = entries.is_some()
        || value
            .get("_type")
            .and_then(|v| v.as_str())
            .map(|v| v.contains("playlist"))
            .unwrap_or(false);
    let has_formats = value
        .get("formats")
        .and_then(|v| v.as_array())
        .map(|v| !v.is_empty())
        .unwrap_or(false);

    if is_playlist && !has_formats {
        let list = entries.cloned().unwrap_or_default();
        let mut items = Vec::new();
        for entry in &list {
            let link = entry
                .get("webpage_url")
                .and_then(|v| v.as_str())
                .or_else(|| entry.get("url").and_then(|v| v.as_str()))
                .unwrap_or("");
            if !link.starts_with("http://") && !link.starts_with("https://") {
                continue;
            }
            let title = entry
                .get("title")
                .and_then(|v| v.as_str())
                .map(str::to_string);
            items.push(Candidate {
                url: link.to_string(),
                kind: "video".into(),
                title,
                source: "lista".into(),
            });
        }
        if !items.is_empty() {
            return Ok(crate::model::AnalyzeResult::Candidates(CandidatesResult {
                page_url: original_url.to_string(),
                title: value
                    .get("title")
                    .and_then(|v| v.as_str())
                    .unwrap_or("Lista")
                    .to_string(),
                items,
            }));
        }
    }

    let mut qualities = Vec::new();
    if let Some(formats) = value.get("formats").and_then(|v| v.as_array()) {
        for format in formats {
            let vcodec = format.get("vcodec").and_then(|v| v.as_str()).unwrap_or("none");
            if vcodec == "none" {
                continue;
            }
            if let Some(height) = format
                .get("height")
                .and_then(|v| v.as_i64())
                .filter(|h| *h > 0)
            {
                if !qualities.contains(&(height as u32)) {
                    qualities.push(height as u32);
                }
            }
        }
    }
    if qualities.is_empty() {
        if let Some(height) = value.get("height").and_then(|v| v.as_i64()).filter(|h| *h > 0) {
            qualities.push(height as u32);
        }
    }
    qualities.sort_unstable_by(|a, b| b.cmp(a));

    let title = value
        .get("title")
        .and_then(|v| v.as_str())
        .unwrap_or("Video")
        .to_string();
    let uploader = value
        .get("uploader")
        .or_else(|| value.get("channel"))
        .and_then(|v| v.as_str())
        .map(str::to_string);
    let duration = value_num(value.get("duration"));
    let thumbnail = value
        .get("thumbnail")
        .and_then(|v| v.as_str())
        .map(str::to_string);
    let url = value
        .get("webpage_url")
        .and_then(|v| v.as_str())
        .unwrap_or(original_url)
        .to_string();
    if !has_formats {
        return Err(JobError {
            message: "No se encontró ningún medio descargable.".into(),
            hint: "Prueba a actualizar yt-dlp o a pegar el enlace directo.".into(),
        });
    }
    Ok(crate::model::AnalyzeResult::Video(VideoInfo {
        url,
        title,
        uploader,
        duration,
        thumbnail,
        qualities,
    }))
}

fn parse_file_line(line: &str) -> Option<PathBuf> {
    let rest = line.trim().strip_prefix("[[file]]")?.trim();
    if rest.is_empty() {
        None
    } else {
        Some(PathBuf::from(rest))
    }
}

pub fn download_ytdlp(
    opts: &DownloadOptions,
    paths: &Paths,
    cancel: Arc<AtomicBool>,
    progress: &mut dyn FnMut(ProgressUpdate),
) -> Result<DownloadOutcome, JobError> {
    let yt_dlp = paths.yt_dlp.as_ref().ok_or_else(|| JobError {
        message: "No se encontró yt-dlp.".into(),
        hint: "Coloca yt-dlp.exe en la carpeta bin o define YTDLP_PATH.".into(),
    })?;
    fs::create_dir_all(&paths.downloads_dir).map_err(|e| JobError {
        message: "No se pudo crear la carpeta de descargas.".into(),
        hint: e.to_string(),
    })?;
    let args = build_download_args(opts, paths);
    let mut child = command(yt_dlp, &args).spawn().map_err(|e| JobError {
        message: "No se pudo iniciar yt-dlp.".into(),
        hint: e.to_string(),
    })?;
    let pid = child.id();
    let mut stderr_pipe = child.stderr.take().expect("stderr");
    let stderr_thread = thread::spawn(move || {
        let mut bytes = Vec::new();
        let _ = stderr_pipe.read_to_end(&mut bytes);
        bytes
    });
    let stdout = child.stdout.take().expect("stdout");
    let watcher_cancel = cancel.clone();
    let watcher_done = Arc::new(AtomicBool::new(false));
    let watcher_done_child = watcher_done.clone();
    let watcher = thread::spawn(move || {
        while !watcher_done_child.load(Ordering::Relaxed) {
            if watcher_cancel.load(Ordering::Relaxed) {
                kill_tree(pid);
                break;
            }
            thread::sleep(Duration::from_millis(120));
        }
    });

    let mut file_path: Option<PathBuf> = None;
    let reader = BufReader::new(stdout);
    for line in reader.lines().map_while(Result::ok) {
        if let Some(update) = parse_progress_line(&line) {
            progress(update);
        } else if let Some(path) = parse_file_line(&line) {
            file_path = Some(path);
        }
    }
    let status = child.wait().map_err(|e| JobError {
        message: "No se pudo esperar a yt-dlp.".into(),
        hint: e.to_string(),
    })?;
    watcher_done.store(true, Ordering::Relaxed);
    let _ = watcher.join();
    let stderr = String::from_utf8_lossy(&stderr_thread.join().unwrap_or_default()).to_string();
    if cancel.load(Ordering::Relaxed) {
        return Err(JobError {
            message: "Descarga cancelada.".into(),
            hint: String::new(),
        });
    }
    if !status.success() {
        return Err(classify_error(&stderr));
    }
    let path = file_path.ok_or_else(|| JobError {
        message: "yt-dlp terminó pero no informó del archivo final.".into(),
        hint: "Revisa la carpeta de descargas o vuelve a intentarlo.".into(),
    })?;
    if !path.is_file() {
        return Err(JobError {
            message: "El archivo descargado no se encontró en el disco.".into(),
            hint: format!("Ruta esperada: {}", path.display()),
        });
    }
    let canonical_dir = fs::canonicalize(&paths.downloads_dir).unwrap_or_else(|_| paths.downloads_dir.clone());
    let canonical_file = fs::canonicalize(&path).unwrap_or_else(|_| path.clone());
    if !canonical_file.starts_with(&canonical_dir) {
        return Err(JobError {
            message: "El archivo quedó fuera de la carpeta de descargas.".into(),
            hint: "Revisa la configuración de yt-dlp.".into(),
        });
    }
    let size = fs::metadata(&canonical_file).map(|m| m.len()).unwrap_or(0);
    progress(ProgressUpdate {
        downloaded: size,
        total: Some(size),
        percent: Some(100.0),
        file: Some(canonical_file.clone()),
        ..Default::default()
    });
    Ok(DownloadOutcome {
        path: canonical_file,
        size,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn progreso_parsea_porcentaje_y_metadatos() {
        let update = parse_progress_line("[[prog]] 1048576 4194304 NA 1048576 3").unwrap();
        assert_eq!(update.downloaded, 1048576);
        assert_eq!(update.total, Some(4194304));
        assert_eq!(update.speed, Some(1048576));
        assert_eq!(update.eta, Some(3));
        assert!((update.percent.unwrap() - 25.0).abs() < 0.01);
        assert!(parse_progress_line("[download] 12.5%").is_none());
    }

    #[test]
    fn construir_args_de_audio_y_video_webm() {
        let paths = Paths {
            root: PathBuf::from("."),
            data_dir: PathBuf::from("data"),
            downloads_dir: PathBuf::from("downloads"),
            preferences_file: PathBuf::from("preferences.json"),
            jobs_file: PathBuf::from("jobs.json"),
            yt_dlp: None,
            ffmpeg: Some(PathBuf::from("ffmpeg.exe")),
        };
        let audio = DownloadOptions {
            kind: "audio".into(),
            audio_format: "vorbis".into(),
            ..Default::default()
        };
        let args = build_download_args(&audio, &paths);
        assert!(args.iter().any(|a| a == "--audio-format"));
        assert!(args.iter().any(|a| a == "vorbis"));
        let webm = DownloadOptions {
            kind: "video".into(),
            container: "webm".into(),
            video_codec: "auto".into(),
            ..Default::default()
        };
        let args = build_download_args(&webm, &paths);
        let selector = args
            .iter()
            .position(|a| a == "-f")
            .and_then(|i| args.get(i + 1))
            .unwrap()
            .to_string_lossy()
            .to_string();
        assert!(selector.contains("vp0?9|av01"));
        assert!(selector.contains("[ext=webm]"));
    }

    #[test]
    fn una_pagina_sin_formatos_no_se_confunde_con_video() {
        let page = serde_json::json!({
            "id": "abc",
            "title": "Página con fotos",
            "thumbnail": "https://a.example/portada.jpg"
        });
        let error = parse_ytdlp_json(&page, "https://a.example/pagina").unwrap_err();
        assert!(error.message.contains("No se encontró"));
        let video = serde_json::json!({
            "id": "v",
            "title": "Video",
            "webpage_url": "https://a.example/v",
            "formats": [{"format_id":"18","vcodec":"h264","acodec":"aac","height":720}]
        });
        match parse_ytdlp_json(&video, "https://a.example/v").unwrap() {
            crate::model::AnalyzeResult::Video(info) => assert_eq!(info.qualities, vec![720]),
            _ => panic!("debería ser video"),
        }
    }
}
