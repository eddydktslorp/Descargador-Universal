use crate::model::{DownloadOptions, JobError};
use crate::net;
use crate::store::Paths;
use crate::ytdlp::{DownloadOutcome, ProgressUpdate};
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

fn ext_from_url(url: &str) -> Option<String> {
    let parsed = url::Url::parse(url).ok()?;
    let name = parsed.path_segments()?.next_back()?;
    let (_, ext) = name.rsplit_once('.')?;
    if ext.is_empty() || ext.len() > 10 || !ext.chars().all(|c| c.is_ascii_alphanumeric()) {
        return None;
    }
    Some(ext.to_ascii_lowercase())
}

fn mime_extension(content_type: &str) -> Option<&'static str> {
    match content_type {
        "image/jpeg" | "image/jpg" | "image/pjpeg" => Some("jpg"),
        "image/png" => Some("png"),
        "image/webp" => Some("webp"),
        "image/gif" => Some("gif"),
        "image/avif" => Some("avif"),
        "image/bmp" => Some("bmp"),
        "image/tiff" => Some("tiff"),
        "image/heic" => Some("heic"),
        "image/heif" => Some("heif"),
        "image/jxl" => Some("jxl"),
        "image/apng" => Some("apng"),
        "image/svg+xml" => Some("svg"),
        "audio/mpeg" => Some("mp3"),
        "audio/mp4" | "audio/x-m4a" => Some("m4a"),
        "audio/aac" => Some("aac"),
        "audio/ogg" => Some("ogg"),
        "audio/opus" => Some("opus"),
        "audio/wav" | "audio/x-wav" => Some("wav"),
        "audio/flac" => Some("flac"),
        "audio/webm" => Some("weba"),
        "video/mp4" => Some("mp4"),
        "video/webm" => Some("webm"),
        "video/quicktime" => Some("mov"),
        "video/x-matroska" => Some("mkv"),
        "application/pdf" => Some("pdf"),
        "application/zip" | "application/x-zip-compressed" => Some("zip"),
        "application/x-rar-compressed" | "application/vnd.rar" => Some("rar"),
        "application/x-7z-compressed" => Some("7z"),
        "application/epub+zip" => Some("epub"),
        "application/json" => Some("json"),
        "application/xml" | "text/xml" => Some("xml"),
        "text/plain" => Some("txt"),
        "text/csv" => Some("csv"),
        _ => None,
    }
}

pub fn sanitize_filename(raw: &str, fallback: &str) -> String {
    let mut result = String::new();
    for ch in raw.chars() {
        let banned = ch.is_control()
            || matches!(
                ch,
                '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*'
            );
        result.push(if banned { ' ' } else { ch });
    }
    let mut result = result.split_whitespace().collect::<Vec<_>>().join(" ");
    result = result.trim().trim_end_matches('.').trim().to_string();
    if result.chars().count() > 150 {
        result = result.chars().take(150).collect::<String>().trim().to_string();
    }
    if result.is_empty() {
        result = fallback.to_string();
    }
    let base = result
        .split('.')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_uppercase();
    if matches!(
        base.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "COM1" | "COM2" | "COM3" | "COM4" | "COM5" | "COM6"
            | "COM7" | "COM8" | "COM9" | "LPT1" | "LPT2" | "LPT3" | "LPT4" | "LPT5" | "LPT6"
            | "LPT7" | "LPT8" | "LPT9"
    ) {
        result = format!("_{result}");
    }
    result
}

fn filename_from_url(url: &str) -> String {
    url::Url::parse(url)
        .ok()
        .and_then(|u| {
            u.path_segments()
                .and_then(|mut s| s.next_back().map(str::to_string))
        })
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| "archivo".into())
}

fn unique_path(dir: &Path, file_name: &str) -> PathBuf {
    let initial = dir.join(file_name);
    if !initial.exists() {
        return initial;
    }
    let path = Path::new(file_name);
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("archivo");
    let ext = path.extension().and_then(|s| s.to_str()).unwrap_or("");
    for index in 1..10_000u32 {
        let name = if ext.is_empty() {
            format!("{stem} ({index})")
        } else {
            format!("{stem} ({index}).{ext}")
        };
        let candidate = dir.join(name);
        if !candidate.exists() {
            return candidate;
        }
    }
    dir.join(format!("{stem}-{}.{}", crate::model::now_secs(), ext))
}

pub fn build_direct_path(
    options: &DownloadOptions,
    paths: &Paths,
    content_type: Option<&str>,
) -> PathBuf {
    let url_name = filename_from_url(&options.url);
    let mut stem_source = if options.title.trim().is_empty() {
        url_name.clone()
    } else {
        options.title.clone()
    };
    let ext = ext_from_url(&options.url)
        .or_else(|| content_type.and_then(mime_extension).map(str::to_string))
        .unwrap_or_else(|| "bin".into());
    let lower_stem = stem_source.to_ascii_lowercase();
    let suffix = format!(".{ext}");
    if lower_stem.ends_with(&suffix) {
        let cut = stem_source.len() - suffix.len();
        stem_source.truncate(cut);
    }
    let fallback = Path::new(&url_name)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("archivo");
    let stem = sanitize_filename(&stem_source, fallback);
    let file_name = format!("{stem}.{ext}");
    unique_path(&paths.downloads_dir, &file_name)
}

fn describe_direct_error(error: &ureq::Error) -> JobError {
    match error {
        ureq::Error::Status(code, _) => JobError {
            message: format!("El servidor respondió con error HTTP {code}."),
            hint: "Comprueba que el enlace siga disponible o prueba otra vez.".into(),
        },
        ureq::Error::Transport(transport) => JobError {
            message: "No se pudo conectar con el servidor.".into(),
            hint: transport.to_string(),
        },
    }
}

pub fn download_direct(
    options: &DownloadOptions,
    paths: &Paths,
    cancel: Arc<AtomicBool>,
    progress: &mut dyn FnMut(ProgressUpdate),
) -> Result<DownloadOutcome, JobError> {
    let url = net::validate_http_url(&options.url).map_err(|message| JobError {
        message,
        hint: String::new(),
    })?;
    fs::create_dir_all(&paths.downloads_dir).map_err(|e| JobError {
        message: "No se pudo crear la carpeta de descargas.".into(),
        hint: e.to_string(),
    })?;
    let agent = net::http_agent();
    let mut request = agent
        .get(url.as_str())
        .set("Accept", "*/*")
        .set("Accept-Encoding", "identity");
    if let Some(referer) = options.referer.as_deref().map(str::trim).filter(|v| !v.is_empty()) {
        request = request.set("Referer", referer);
    }
    let response = request.call().map_err(|e| describe_direct_error(&e))?;
    let content_type = response
        .header("content-type")
        .unwrap_or("")
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    if content_type == "text/html" || content_type == "application/xhtml+xml" {
        return Err(JobError {
            message: "Ese enlace devuelve una página web, no un archivo descargable.".into(),
            hint: "Pulsa Analizar para detectar los videos, fotos o archivos de la página.".into(),
        });
    }
    if options.kind == "image"
        && !content_type.is_empty()
        && !content_type.starts_with("image/")
        && content_type != "application/octet-stream"
        && content_type != "binary/octet-stream"
    {
        return Err(JobError {
            message: "El servidor no devolvió una imagen válida.".into(),
            hint: "Comprueba que el enlace apunte directamente al archivo de imagen.".into(),
        });
    }
    let total = response
        .header("Content-Length")
        .and_then(|v| v.trim().parse::<u64>().ok());
    let final_path = build_direct_path(options, paths, Some(&content_type));
    let temp_path = final_path.with_file_name(format!(
        ".{}.{}.part",
        final_path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("descarga"),
        std::process::id()
    ));
    let mut file = File::create(&temp_path).map_err(|e| JobError {
        message: "No se pudo crear el archivo temporal.".into(),
        hint: e.to_string(),
    })?;
    let mut reader = response.into_reader();
    let mut buffer = [0u8; 64 * 1024];
    let mut downloaded = 0u64;
    let started = Instant::now();
    let mut last_report = Instant::now() - Duration::from_secs(1);
    loop {
        if cancel.load(Ordering::Relaxed) {
            drop(file);
            let _ = fs::remove_file(&temp_path);
            return Err(JobError {
                message: "Descarga cancelada.".into(),
                hint: String::new(),
            });
        }
        let read = reader.read(&mut buffer).map_err(|e| {
            let _ = fs::remove_file(&temp_path);
            JobError {
                message: "La descarga dejó de responder.".into(),
                hint: e.to_string(),
            }
        })?;
        if read == 0 {
            break;
        }
        if let Err(e) = file.write_all(&buffer[..read]) {
            drop(file);
            let _ = fs::remove_file(&temp_path);
            return Err(JobError {
                message: "No se pudo escribir el archivo descargado.".into(),
                hint: e.to_string(),
            });
        }
        downloaded += read as u64;
        if total.is_some_and(|total| total > 0 && downloaded > total.saturating_mul(2)) {
            // No se confía en Content-Length si el servidor miente.
        }
        if last_report.elapsed() >= Duration::from_millis(120) {
            let elapsed = started.elapsed().as_secs_f64().max(0.001);
            let speed = (downloaded as f64 / elapsed) as u64;
            let eta = total.and_then(|total| {
                if speed > 0 && total > downloaded {
                    Some((total - downloaded) / speed)
                } else {
                    None
                }
            });
            progress(ProgressUpdate {
                downloaded,
                total,
                speed: Some(speed),
                eta,
                percent: total
                    .filter(|t| *t > 0)
                    .map(|t| ((downloaded as f64 / t as f64) * 100.0).clamp(0.0, 100.0) as f32),
                file: None,
            });
            last_report = Instant::now();
        }
        if cancel.load(Ordering::Relaxed) {
            drop(file);
            let _ = fs::remove_file(&temp_path);
            return Err(JobError {
                message: "Descarga cancelada.".into(),
                hint: String::new(),
            });
        }
    }
    file.flush().map_err(|e| JobError {
        message: "No se pudo finalizar el archivo.".into(),
        hint: e.to_string(),
    })?;
    drop(file);
    let downloaded_size = fs::metadata(&temp_path).map(|m| m.len()).unwrap_or(downloaded);
    if let Err(e) = fs::rename(&temp_path, &final_path) {
        let _ = fs::remove_file(&temp_path);
        return Err(JobError {
            message: "No se pudo guardar el archivo descargado.".into(),
            hint: e.to_string(),
        });
    }
    progress(ProgressUpdate {
        downloaded: downloaded_size,
        total: Some(total.unwrap_or(downloaded_size)),
        percent: Some(100.0),
        file: Some(final_path.clone()),
        ..Default::default()
    });
    Ok(DownloadOutcome {
        path: final_path,
        size: downloaded_size,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_paths() -> Paths {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join(".tmp")
            .join(format!("direct-test-{}", std::process::id()));
        fs::create_dir_all(dir.join("downloads")).unwrap();
        Paths {
            root: dir.clone(),
            data_dir: dir.join("data"),
            downloads_dir: dir.join("downloads"),
            preferences_file: dir.join("preferences.json"),
            jobs_file: dir.join("jobs.json"),
            yt_dlp: None,
            ffmpeg: None,
        }
    }

    #[test]
    fn nombre_sanea_reservados_y_no_sobrescribe() {
        assert_eq!(sanitize_filename("a:b*c?.png", "foto"), "a b c .png");
        assert!(sanitize_filename("CON", "x").starts_with('_'));
        let paths = test_paths();
        let options = DownloadOptions {
            url: "https://a.example/foto.jpg".into(),
            kind: "image".into(),
            title: "Mi foto".into(),
            ..Default::default()
        };
        fs::create_dir_all(&paths.downloads_dir).unwrap();
        let first = build_direct_path(&options, &paths, Some("image/jpeg"));
        fs::write(&first, b"x").unwrap();
        let second = build_direct_path(&options, &paths, Some("image/jpeg"));
        assert_ne!(first, second);
        assert!(second.to_string_lossy().contains("(1)"));
    }
}
