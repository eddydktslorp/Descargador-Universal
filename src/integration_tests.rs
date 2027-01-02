//! Pruebas de integración con un servidor HTTP local: no usan Internet,
//! credenciales ni carpetas del usuario.

use crate::model::{AnalyzeResult, DownloadOptions, JobStatus};
use crate::store::Paths;
use crate::{analyze, engine, sha256, store, updater};
use std::fs;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

struct Route {
    path: &'static str,
    content_type: &'static str,
    body: Vec<u8>,
}

fn start_server(routes: Vec<Route>, requests: usize) -> (String, thread::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let handle = thread::spawn(move || {
        for _ in 0..requests {
            let (mut stream, _) = listener.accept().unwrap();
            let mut buffer = [0u8; 16 * 1024];
            let read = stream.read(&mut buffer).unwrap_or(0);
            let request = String::from_utf8_lossy(&buffer[..read]);
            let target = request
                .lines()
                .next()
                .and_then(|line| line.split_whitespace().nth(1))
                .unwrap_or("/");
            let path = if target.starts_with("http") {
                url::Url::parse(target)
                    .map(|url| url.path().to_string())
                    .unwrap_or_default()
            } else {
                target.to_string()
            };
            if let Some(route) = routes.iter().find(|route| route.path == path) {
                let head = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    route.content_type,
                    route.body.len()
                );
                let _ = stream.write_all(head.as_bytes());
                let _ = stream.write_all(&route.body);
            } else {
                let _ = stream.write_all(
                    b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                );
            }
        }
    });
    (format!("http://{address}"), handle)
}

fn test_paths(name: &str) -> Paths {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join(".tmp")
        .join(format!("integration-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let data_dir = root.join("data");
    let downloads_dir = root.join("downloads");
    fs::create_dir_all(&data_dir).unwrap();
    fs::create_dir_all(&downloads_dir).unwrap();
    Paths {
        preferences_file: data_dir.join("preferences.json"),
        jobs_file: data_dir.join("native-jobs.json"),
        root,
        data_dir,
        downloads_dir,
        yt_dlp: None,
        ffmpeg: None,
    }
}

#[test]
fn analiza_una_galeria_local_la_descarga_y_persiste_el_historial() {
    let png = include_bytes!("../assets/icon.png").to_vec();
    let png_length = png.len();
    let html = r#"<!doctype html><html><head><title>Galería de prueba</title></head>
        <body><main><img src="/img/icon.png" alt="Icono de prueba"></main></body></html>"#;
    let (base, server) = start_server(
        vec![
            Route {
                path: "/galeria.html",
                content_type: "text/html; charset=utf-8",
                body: html.as_bytes().to_vec(),
            },
            Route {
                path: "/img/icon.png",
                content_type: "image/png",
                body: png,
            },
        ],
        2,
    );
    let paths = test_paths("flujo");

    // 1. Análisis del HTML servido por HTTP real.
    let result = analyze::analyze_url(
        &format!("{base}/galeria.html"),
        20,
        None,
        None,
        &paths,
    )
    .expect("la galería local debe analizarse");
    let candidates = match result {
        AnalyzeResult::Candidates(candidates) => candidates,
        _ => panic!("se esperaban candidatos de galería"),
    };
    assert_eq!(candidates.title, "Galería de prueba");
    assert_eq!(candidates.items.len(), 1);
    assert_eq!(candidates.items[0].kind, "image");
    assert!(candidates.items[0].url.ends_with("/img/icon.png"));

    // 2. Encolar el candidato ejecuta la descarga directa en segundo plano.
    let core = Arc::new(Mutex::new(engine::Core::load(paths.clone())));
    let mut options = DownloadOptions::default();
    options.url = candidates.items[0].url.clone();
    options.kind = "image".into();
    options.title = "Icono de prueba".into();
    let job_id = engine::enqueue(&core, options);
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let status = core
            .lock()
            .unwrap()
            .jobs
            .iter()
            .find(|job| job.id == job_id)
            .map(|job| job.status.clone());
        if matches!(status, Some(JobStatus::Done | JobStatus::Error | JobStatus::Canceled)) {
            break;
        }
        assert!(Instant::now() < deadline, "la descarga directa no terminó a tiempo");
        thread::sleep(Duration::from_millis(25));
    }
    let guard = core.lock().unwrap();
    let job = guard.jobs.iter().find(|job| job.id == job_id).unwrap();
    assert_eq!(job.status, JobStatus::Done, "error: {:?}", job.error);
    let file_name = job.file_name.clone().expect("el trabajo debe registrar el archivo");
    let output = guard.paths.downloads_dir.join(&file_name);
    drop(guard);
    assert_eq!(fs::read(&output).unwrap().len(), png_length);

    // 3. El historial y sus estados se leen de nuevo desde disco.
    let loaded = store::load_jobs(&paths.jobs_file);
    assert_eq!(loaded.len(), 1);
    assert_eq!(loaded[0].status, JobStatus::Done);
    let reopened = engine::Core::load(paths);
    assert_eq!(reopened.jobs.len(), 1);
    assert_eq!(reopened.jobs[0].status, JobStatus::Done);
    server.join().unwrap();
}

#[test]
fn actualizador_lee_la_release_local_y_download_verifica_sha256() {
    let payload = b"paquete local para probar la descarga verificada".to_vec();
    let digest = sha256::hex(&sha256::Sha256::digest(&payload));
    let release = br#"{"tag_name":"v1.5.0","assets":[]}"#.to_vec();
    let (base, server) = start_server(
        vec![
            Route {
                path: "/latest",
                content_type: "application/json",
                body: release,
            },
            Route {
                path: "/asset.zip",
                content_type: "application/octet-stream",
                body: payload.clone(),
            },
        ],
        4,
    );
    let up_to_date = updater::check_from_url(&format!("{base}/latest"), "2.0.0").unwrap();
    assert_eq!(
        up_to_date,
        updater::CheckOutcome::UpToDate {
            current: "2.0.0".into(),
            latest: "1.5.0".into()
        }
    );
    let newer = updater::check_from_url(&format!("{base}/latest"), "1.0.0").unwrap_err();
    assert!(newer.contains("ORBIS-update.json"), "{newer}");

    let manifest = updater::UpdateManifest {
        version: "2.0.1".into(),
        asset: "ORBIS-2.0.1.zip".into(),
        url: format!("{base}/asset.zip"),
        sha256: digest,
        size: payload.len() as u64,
        notes: "prueba local".into(),
    };
    let paths = test_paths("updater");
    let saved = updater::download_update(&manifest, &paths.data_dir, |_, _| {}).unwrap();
    assert!(saved.starts_with(paths.data_dir.join("updates")));
    assert_eq!(fs::read(&saved).unwrap(), payload);

    let mut bad = manifest;
    bad.sha256 = "0".repeat(64);
    let error = updater::download_update(&bad, &paths.data_dir, |_, _| {}).unwrap_err();
    assert!(error.contains("SHA-256"), "{error}");
    server.join().unwrap();
}
