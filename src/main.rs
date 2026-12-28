#![cfg_attr(all(not(debug_assertions), not(feature = "console")), windows_subsystem = "windows")]

mod analyze;
mod app;
mod direct;
mod engine;
mod images;
mod model;
mod net;
mod scanner;
mod store;
mod theme;
mod ytdlp;

use std::sync::Arc;

fn main() -> eframe::Result {
    let error_log = std::env::var_os("DESCARGADOR_ERROR_LOG").map(std::path::PathBuf::from);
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
            eprintln!("Uso: descargador-universal --analyze <url>");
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
    let mut viewport = eframe::egui::ViewportBuilder::default()
        .with_title("Descargador Universal")
        .with_inner_size([1360.0, 900.0])
        .with_min_inner_size([1040.0, 700.0]);
    if let Ok(icon) = eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png")) {
        viewport = viewport.with_icon(Arc::new(icon));
    }
    let options = eframe::NativeOptions {
        viewport,
        centered: true,
        ..Default::default()
    };
    let result = eframe::run_native(
        "Descargador Universal",
        options,
        Box::new(|cc| Ok(Box::new(app::DesktopApp::new(cc)))),
    );
    if let Err(error) = &result {
        log_message(&format!("run_native ERROR: {error:?}\n"));
    }
    result
}
