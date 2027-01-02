#![cfg_attr(all(not(debug_assertions), not(feature = "console")), windows_subsystem = "windows")]

mod analyze;
mod app;
mod autostart;
mod direct;
mod engine;
mod images;
mod model;
mod net;
mod scanner;
mod settings_support;
mod sha256;
mod store;
mod studio;
mod theme;
mod tray;
mod updater;
mod ytdlp;

#[cfg(test)]
mod integration_tests;

use std::sync::Arc;

fn main() -> eframe::Result {
    let error_log = std::env::var_os("ORBIS_ERROR_LOG").map(std::path::PathBuf::from);
    let log_message = |message: &str| {
        if let Some(path) = &error_log {
            let _ = std::fs::write(path, message);
        }
    };
    if error_log.is_some() {
        let path = error_log.clone().unwrap();
        std::panic::set_hook(Box::new(move |info| {
            let _ = std::fs::write(&path, format!("PANIC: {info}\n"));
        }));
    }
    // PyInstaller (yt-dlp) y ffmpeg necesitan un TEMP propio y escribible.
    let paths = store::Paths::discover();
    let native_temp = paths.root.join(".tmp");
    if std::fs::create_dir_all(&native_temp).is_ok() {
        std::env::set_var("TEMP", &native_temp);
        std::env::set_var("TMP", &native_temp);
        std::env::set_var("TMPDIR", &native_temp);
        std::env::set_var("PYTHONIOENCODING", "utf-8");
        std::env::set_var("PYTHONUTF8", "1");
    }
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some("--analyze") {
        let Some(url) = args.get(2) else {
            eprintln!("Uso: orbis --analyze <url>");
            return Ok(());
        };
        match analyze::analyze_url(url, 50, None, None, &paths) {
            Ok(result) => println!(
                "{}",
                serde_json::to_string_pretty(&result).unwrap_or_else(|_| "resultado".into())
            ),
            Err(error) => eprintln!("ERROR: {}\nPISTA: {}", error.message, error.hint),
        }
        return Ok(());
    }
    if args.get(1).map(String::as_str) == Some("--check-update") {
        match updater::check_for_updates() {
            Ok(updater::CheckOutcome::UpToDate { current, latest }) => {
                println!("ORBIS {current}: estás al día (última versión publicada: {latest}).");
            }
            Ok(updater::CheckOutcome::Available(manifest)) => {
                println!(
                    "Nueva versión de ORBIS disponible: {} (actual: {}).",
                    manifest.version,
                    env!("CARGO_PKG_VERSION")
                );
                println!("Notas: {}", manifest.notes);
                println!("Paquete: {}", manifest.url);
                println!("SHA-256: {}", manifest.sha256);
            }
            Err(error) => {
                eprintln!("No se pudo comprobar la actualización: {error}");
                std::process::exit(1);
            }
        }
        return Ok(());
    }
    let start_in_tray = args.iter().skip(1).any(|arg| arg == "--tray");
    let mut viewport = eframe::egui::ViewportBuilder::default()
        .with_title("ORBIS")
        .with_inner_size([1360.0, 900.0])
        .with_min_inner_size([1040.0, 700.0])
        .with_visible(!start_in_tray);
    if let Ok(icon) = eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png")) {
        viewport = viewport.with_icon(Arc::new(icon));
    }
    let options = eframe::NativeOptions {
        viewport,
        centered: true,
        ..Default::default()
    };
    let result = eframe::run_native(
        "ORBIS",
        options,
        Box::new(move |cc| Ok(Box::new(app::DesktopApp::new(cc, start_in_tray)))),
    );
    if let Err(error) = &result {
        log_message(&format!("run_native ERROR: {error:?}\n"));
    }
    result
}
