use crate::model::{AnalyzeResult, Candidate, CandidatesResult, JobError};
use crate::net;
use crate::scanner::{self, extract_candidates};
use crate::store::Paths;
use crate::ytdlp;

fn filename_from_url(url: &url::Url) -> String {
    url.path_segments()
        .and_then(|mut parts| parts.next_back().map(str::to_string))
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| "Archivo".into())
        .replace("%20", " ")
}

fn direct_result(url: &url::Url, kind: &str) -> AnalyzeResult {
    let title = filename_from_url(url);
    AnalyzeResult::Candidates(CandidatesResult {
        page_url: url.to_string(),
        title: title.clone(),
        items: vec![Candidate {
            url: url.to_string(),
            kind: kind.to_string(),
            title: Some(title),
            source: "directo".into(),
        }],
    })
}

fn content_kind(content_type: &str) -> Option<&'static str> {
    let mime = content_type.split(';').next().unwrap_or("").trim().to_ascii_lowercase();
    if mime.starts_with("image/") {
        Some("image")
    } else if mime.starts_with("audio/") {
        Some("audio")
    } else if mime.starts_with("video/") {
        Some("video")
    } else if mime == "text/html" || mime == "application/xhtml+xml" || mime.is_empty() {
        None
    } else if mime.starts_with("text/") || mime.contains("json") || mime.contains("xml") {
        None
    } else {
        Some("file")
    }
}

pub fn analyze_url(
    raw_url: &str,
    playlist_items: u8,
    referer: Option<&str>,
    cookies_from: Option<&str>,
    paths: &Paths,
) -> Result<AnalyzeResult, JobError> {
    let url = net::validate_http_url(raw_url).map_err(|message| JobError {
        message,
        hint: "Pega un enlace HTTP o HTTPS completo.".into(),
    })?;
    if let Some(kind) = scanner::direct_media_kind(url.as_str()) {
        return Ok(direct_result(&url, kind));
    }

    let ytdlp_result = ytdlp::analyze_ytdlp(
        url.as_str(),
        playlist_items,
        referer,
        cookies_from,
        paths,
    );
    if let Ok(result) = ytdlp_result {
        return Ok(result);
    }
    let ytdlp_error = ytdlp_result.err();

    let page = match net::fetch_text(url.as_str(), referer) {
        Ok(page) => page,
        Err(fetch_error) => {
            return Err(ytdlp_error.unwrap_or(JobError {
                message: "No se pudo analizar el enlace.".into(),
                hint: fetch_error,
            }));
        }
    };

    if let Some(kind) = content_kind(&page.content_type) {
        if kind == "image" || kind == "file" {
            return Ok(direct_result(&url, kind));
        }
    }

    let is_html = page.content_type.contains("html")
        || page.content_type.is_empty()
        || page.body.to_ascii_lowercase().contains("<html")
        || page.body.to_ascii_lowercase().contains("<img")
        || page.body.to_ascii_lowercase().contains("<meta");
    if is_html {
        let mut result = extract_candidates(&page.body, page.final_url.as_str());
        if result.title.trim().is_empty() {
            result.title = filename_from_url(&url);
        }
        if !result.items.is_empty() {
            return Ok(AnalyzeResult::Candidates(result));
        }
    } else if let Some(kind) = content_kind(&page.content_type) {
        return Ok(direct_result(&url, kind));
    } else {
        // Algunos servidores devuelven JSON con URLs de medios dentro.
        let mut scanned = extract_candidates(&page.body, page.final_url.as_str());
        scanned.title = if scanned.title.trim().is_empty() {
            filename_from_url(&url)
        } else {
            scanned.title
        };
        if !scanned.items.is_empty() {
            return Ok(AnalyzeResult::Candidates(scanned));
        }
    }

    if let Some(error) = ytdlp_error {
        if !error.message.is_empty() {
            return Err(JobError {
                message: "No se encontró un medio descargable en ese enlace.".into(),
                hint: if error.hint.is_empty() {
                    "Prueba a actualizar yt-dlp o pega la URL directa del archivo.".into()
                } else {
                    error.hint
                },
            });
        }
    }
    Err(JobError {
        message: "No se encontró un medio descargable en ese enlace.".into(),
        hint: "Prueba con otro enlace, actualiza yt-dlp o pega la URL directa del archivo.".into(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::path::PathBuf;
    use std::thread;

    #[test]
    fn pagina_local_sin_video_cae_al_escaner_html() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        thread::spawn(move || {
            if let Ok((mut stream, _)) = listener.accept() {
                let mut buf = [0u8; 4096];
                let _ = stream.read(&mut buf);
                let body = "<!doctype html><html><head><title>Galería local</title></head><body><img src=\"/a.png\" alt=\"A\"><img src=\"/b.png\" alt=\"B\"></body></html>";
                let response = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = stream.write_all(response.as_bytes());
            }
        });
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join(".tmp")
            .join(format!("analyze-test-{}", std::process::id()));
        let _ = std::fs::create_dir_all(dir.join("downloads"));
        let paths = Paths {
            root: dir.clone(),
            data_dir: dir.join("data"),
            downloads_dir: dir.join("downloads"),
            preferences_file: dir.join("preferences.json"),
            jobs_file: dir.join("native-jobs.json"),
            yt_dlp: None,
            ffmpeg: None,
        };
        let result = analyze_url(&format!("http://127.0.0.1:{port}/gallery.html"), 50, None, None, &paths)
            .expect("la galería local se analiza");
        match result {
            AnalyzeResult::Candidates(candidates) => {
                assert_eq!(candidates.title, "Galería local");
                assert_eq!(candidates.items.len(), 2);
                assert!(candidates.items.iter().all(|c| c.kind == "image"));
            }
            _ => panic!("debería devolver candidatos"),
        }
    }
}
