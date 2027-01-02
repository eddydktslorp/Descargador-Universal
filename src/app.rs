use crate::engine::{self, Core};
use crate::images::{ImageStore, ThumbState};
use crate::model::{
    kind_label, human_size, AnalyzeResult, Candidate, DownloadOptions, Job, JobError, JobStatus,
    Preferences, VideoInfo, AUDIO_FORMATS, CONTAINERS, COOKIE_BROWSERS, FILENAME_STYLES,
    QUALITIES, THEMES, VIDEO_CODECS,
};
use crate::theme::{self, Palette};
use crate::theme::body_font;
use crate::studio::StudioProvider;
use crate::settings_support;
use crate::tray::{TrayAction, TrayHandle};
use crate::updater::{self, CheckOutcome, UpdateManifest};
use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, FontId, Frame, Layout, Margin, Pos2, Rect,
    RichText, ScrollArea, Sense, Stroke, TextureHandle, Ui, Vec2,
};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{mpsc, Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

// Accesibilidad nativa (egui + AccessKit) y atajos:
// - Los controles personalizados publican semantics con WidgetInfo (role=checkbox),
//   el nombre visible como aria-label y un estado seleccionado comprensible.
// - Los botones propios usan texto visible; el foco se muestra con focus-visible
//   del tema para que se pueda recorrer con Tab.
// - Atajos globales cuando no se escribe: Ctrl+1 Descargar, Ctrl+2 Cola,
//   Ctrl+3 Ajustes y Ctrl+, Ajustes. Se documentan en el README.

#[derive(Clone, Copy, PartialEq, Eq)]
enum View {
    Download,
    Queue,
    Settings,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum NoticeKind {
    Success,
    Error,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum NoticeAction {
    ViewQueue,
    OpenSettings,
}

#[derive(Clone)]
struct Notice {
    kind: NoticeKind,
    message: String,
    detail: Option<String>,
    action: Option<NoticeAction>,
    expires: Option<Instant>,
}

#[derive(Clone)]
struct Advanced {
    container: String,
    video_codec: String,
    filename_style: String,
    speed_limit_kb: u32,
    fragment_concurrency: u8,
    subtitles: bool,
    subtitle_langs: String,
    embed_metadata: bool,
    embed_thumbnail: bool,
    embed_chapters: bool,
    audio_quality: u8,
}

impl Advanced {
    fn from_prefs(prefs: &Preferences) -> Self {
        Self {
            container: prefs.container.clone(),
            video_codec: prefs.video_codec.clone(),
            filename_style: prefs.filename_style.clone(),
            speed_limit_kb: prefs.speed_limit_kb,
            fragment_concurrency: prefs.fragment_concurrency,
            subtitles: prefs.subtitles,
            subtitle_langs: prefs.subtitle_langs.clone(),
            embed_metadata: prefs.embed_metadata,
            embed_thumbnail: prefs.embed_thumbnail,
            embed_chapters: prefs.embed_chapters,
            audio_quality: prefs.audio_quality,
        }
    }
}

struct Art {
    orb: TextureHandle,
    brand: TextureHandle,
    wordmark_dark: TextureHandle,
    wordmark_light: TextureHandle,
    glow: TextureHandle,
    support_qr: TextureHandle,
}

impl Art {
    fn load(ctx: &egui::Context) -> Self {
        let glow = make_glow_texture(ctx);
        Self {
            orb: load_texture(ctx, "orb", include_bytes!("../assets/chrome-orb.png")),
            brand: load_texture(ctx, "brand", include_bytes!("../assets/brand-chrome.png")),
            wordmark_dark: load_texture(ctx, "wordmark-dark", include_bytes!("../assets/wordmark-dark.png")),
            wordmark_light: load_texture(ctx, "wordmark-light", include_bytes!("../assets/wordmark-light.png")),
            glow,
            support_qr: load_texture(ctx, "support-qr", settings_support::QR_BYTES),
        }
    }

    fn wordmark(&self, dark: bool) -> &TextureHandle {
        if dark {
            &self.wordmark_dark
        } else {
            &self.wordmark_light
        }
    }
}

#[derive(Clone)]
enum UpdateUiState {
    Idle,
    Checking,
    UpToDate { current: String, latest: String },
    Available(UpdateManifest),
    Downloading {
        manifest: UpdateManifest,
        received: u64,
        total: u64,
    },
    Downloaded {
        manifest: UpdateManifest,
        path: PathBuf,
    },
    Error(String),
}

enum UpdateEvent {
    Check(Result<CheckOutcome, String>),
    DownloadProgress { received: u64, total: u64 },
    DownloadFinished(Result<(UpdateManifest, PathBuf), String>),
}

fn load_texture(ctx: &egui::Context, name: &str, bytes: &[u8]) -> TextureHandle {
    let image = image::load_from_memory(bytes).expect("asset PNG de la aplicación");
    let image = image.thumbnail(1400, 1400).to_rgba8();
    let (width, height) = image.dimensions();
    let color = egui::ColorImage::from_rgba_unmultiplied(
        [width as usize, height as usize],
        image.as_raw(),
    );
    ctx.load_texture(name, color, egui::TextureOptions::LINEAR)
}

fn make_glow_texture(ctx: &egui::Context) -> TextureHandle {
    let size = 256usize;
    let mut data = vec![0u8; size * size * 4];
    for y in 0..size {
        for x in 0..size {
            let dx = (x as f32 - size as f32 / 2.0) / (size as f32 / 2.0);
            let dy = (y as f32 - size as f32 / 2.0) / (size as f32 / 2.0);
            let distance = (dx * dx + dy * dy).sqrt().clamp(0.0, 1.0);
            let alpha = ((1.0 - distance).powf(2.2) * 255.0) as u8;
            let index = (y * size + x) * 4;
            data[index] = 255;
            data[index + 1] = 255;
            data[index + 2] = 255;
            data[index + 3] = alpha;
        }
    }
    let image = egui::ColorImage::from_rgba_unmultiplied([size, size], &data);
    ctx.load_texture("radial-glow", image, egui::TextureOptions::LINEAR)
}

pub struct DesktopApp {
    core: Arc<Mutex<Core>>,
    view: View,
    art: Art,
    images: ImageStore,
    // Descargar / analizar
    url: String,
    referer: String,
    cookies_from: String,
    access_open: bool,
    analyzing: bool,
    analyze_rx: Option<mpsc::Receiver<Result<AnalyzeResult, JobError>>>,
    result: Option<AnalyzeResult>,
    analysis_error: Option<JobError>,
    analysis_referer: String,
    selected_gallery: HashSet<usize>,
    download_kind: String,
    quality_choice: String,
    audio_choice: String,
    advanced_open: bool,
    advanced: Advanced,
    // Cola
    queue_filter: String,
    queue_search: String,
    // Ajustes
    settings_draft: Preferences,
    // Actualizador
    update_state: UpdateUiState,
    update_rx: Option<mpsc::Receiver<UpdateEvent>>,
    update_auto_started: bool,
    update_check_silent: bool,
    // Bandeja del sistema y cierre ordenado
    tray: Option<TrayHandle>,
    tray_rx: Option<mpsc::Receiver<TrayAction>>,
    start_hidden: bool,
    initial_visibility_done: bool,
    closing: bool,
    close_since: Option<Instant>,
    close_sent: bool,
    // Avisos
    notice: Option<Notice>,
    job_states: HashMap<String, JobStatus>,
    // Modo de pruebas visuales automáticas (variables de entorno opcionales).
    pending_auto_url: Option<String>,
    auto_download: bool,
    auto_downloaded: bool,
    auto_analyze_started: bool,
    started_at: Instant,
    screenshot_to: Option<PathBuf>,
    screenshot_ready_since: Option<Instant>,
    screenshot_requested: bool,
    fixed_scroll_y: Option<f32>,
}

impl DesktopApp {
    pub fn new(cc: &eframe::CreationContext<'_>, start_hidden: bool) -> Self {
        StudioProvider::install_fonts(&cc.egui_ctx);
        StudioProvider::install_styles(&cc.egui_ctx);
        let paths = crate::store::Paths::discover();
        let core = Arc::new(Mutex::new(Core::load(paths)));
        core.lock().unwrap().ctx = Some(cc.egui_ctx.clone());
        let prefs = core.lock().unwrap().prefs.clone();
        let mut settings_draft = prefs.clone();
        // El registro de Windows es la fuente de verdad para el inicio automático.
        settings_draft.autostart = crate::autostart::is_autostart_enabled();
        let dark = cc.egui_ctx.theme() == egui::Theme::Dark;
        let _ = dark;
        let initial_view = match std::env::var("ORBIS_INITIAL_VIEW").as_deref() {
            Ok("queue") => View::Queue,
            Ok("settings") => View::Settings,
            _ => View::Download,
        };
        let pending_auto_url = std::env::var("ORBIS_AUTO_URL")
            .ok()
            .map(|url| url.trim().to_string())
            .filter(|url| !url.is_empty());
        let auto_download = std::env::var("ORBIS_AUTO_DOWNLOAD").as_deref() == Ok("1");
        let screenshot_to = std::env::var_os("ORBIS_SCREENSHOT_TO").map(PathBuf::from);
        let fixed_scroll_y = std::env::var("ORBIS_SCROLL_Y")
            .ok()
            .and_then(|value| value.parse::<f32>().ok());
        let tray_install = TrayHandle::install(&cc.egui_ctx);
        let (tray, tray_rx, tray_error) = match tray_install {
            Ok((handle, rx)) => (Some(handle), Some(rx), None),
            Err(error) => (None, None, Some(error)),
        };
        let mut app = Self {
            core,
            view: initial_view,
            art: Art::load(&cc.egui_ctx),
            images: ImageStore::new(),
            url: String::new(),
            referer: String::new(),
            cookies_from: String::new(),
            access_open: false,
            analyzing: false,
            analyze_rx: None,
            result: None,
            analysis_error: None,
            analysis_referer: String::new(),
            selected_gallery: HashSet::new(),
            download_kind: prefs.kind.clone(),
            quality_choice: if prefs.quality == "best" {
                "best".into()
            } else {
                prefs.quality.clone()
            },
            audio_choice: prefs.audio_format.clone(),
            advanced_open: std::env::var("ORBIS_ADVANCED").as_deref() == Ok("1"),
            advanced: Advanced::from_prefs(&prefs),
            queue_filter: "all".into(),
            queue_search: String::new(),
            settings_draft,
            update_state: UpdateUiState::Idle,
            update_rx: None,
            update_auto_started: false,
            update_check_silent: true,
            tray,
            tray_rx,
            start_hidden,
            initial_visibility_done: false,
            closing: false,
            close_since: None,
            close_sent: false,
            notice: None,
            job_states: HashMap::new(),
            pending_auto_url,
            auto_download,
            auto_downloaded: false,
            auto_analyze_started: false,
            started_at: Instant::now(),
            screenshot_to,
            screenshot_ready_since: None,
            screenshot_requested: false,
            fixed_scroll_y,
        };
        if let Some(error) = tray_error {
            app.notify(
                NoticeKind::Error,
                "No se pudo activar la bandeja del sistema.",
                Some(error),
                None,
            );
        }
        app
    }

    fn time(ctx: &egui::Context) -> f32 {
        ctx.input(|i| i.time) as f32
    }

    fn notify(
        &mut self,
        kind: NoticeKind,
        message: impl Into<String>,
        detail: Option<String>,
        action: Option<NoticeAction>,
    ) {
        self.notice = Some(Notice {
            kind,
            message: message.into(),
            detail,
            action,
            expires: Some(Instant::now() + Duration::from_secs(10)),
        });
    }

    fn show_window(ctx: &egui::Context) {
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
        ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        ctx.request_repaint();
    }

    fn poll_tray(&mut self, ctx: &egui::Context) {
        let mut actions = Vec::new();
        if let Some(rx) = &self.tray_rx {
            while let Ok(action) = rx.try_recv() {
                actions.push(action);
            }
        }
        for action in actions {
            match action {
                TrayAction::Show => Self::show_window(ctx),
                TrayAction::Hide => {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
                }
                TrayAction::CheckUpdates => {
                    Self::show_window(ctx);
                    self.view = View::Settings;
                    self.start_update_check(ctx, false);
                }
                TrayAction::Quit => self.begin_close(),
            }
        }
    }

    fn begin_close(&mut self) {
        if self.closing {
            return;
        }
        self.closing = true;
        self.close_since = Some(Instant::now());
        let active_ids: Vec<String> = {
            let guard = self.core.lock().unwrap();
            guard
                .jobs
                .iter()
                .filter(|job| job.status.is_active())
                .map(|job| job.id.clone())
                .collect()
        };
        for id in active_ids {
            engine::cancel_job(&self.core, &id);
        }
    }

    fn release_tray(&mut self) {
        self.tray = None;
        self.tray_rx = None;
    }

    fn save_preferences(&mut self, ctx: &egui::Context, prefs: Preferences) {
        let sanitized = prefs.sanitized();
        let (previous_autostart, previous_hidden) = {
            let guard = self.core.lock().unwrap();
            (guard.prefs.autostart, guard.prefs.start_hidden)
        };
        if sanitized.autostart != previous_autostart
            || sanitized.start_hidden != previous_hidden
        {
            if let Err(error) = crate::autostart::set_autostart(
                sanitized.autostart,
                sanitized.start_hidden,
            ) {
                self.settings_draft.autostart = previous_autostart;
                self.settings_draft.start_hidden = previous_hidden;
                self.notify(
                    NoticeKind::Error,
                    "No se pudo cambiar el inicio automático.",
                    Some(error),
                    None,
                );
                return;
            }
        }
        let result = {
            let mut guard = self.core.lock().unwrap();
            guard.set_preferences(sanitized.clone())
        };
        match result {
            Ok(()) => {
                self.settings_draft = sanitized.clone();
                StudioProvider::apply_theme(ctx, &sanitized.theme);
                self.notify(
                    NoticeKind::Success,
                    "Preferencias guardadas.",
                    Some("Se aplicarán a los próximos análisis y descargas.".into()),
                    None,
                );
                ctx.request_repaint();
            }
            Err(error) => {
                self.notify(
                    NoticeKind::Error,
                    "No se pudieron guardar las preferencias.",
                    Some(error),
                    None,
                );
            }
        }
    }

    fn cycle_theme(&mut self, ctx: &egui::Context) {
        let mut prefs = self.core.lock().unwrap().prefs.clone();
        let next = match prefs.theme.as_str() {
            "system" => "light",
            "light" => "dark",
            _ => "system",
        };
        prefs.theme = next.to_string();
        let result = { self.core.lock().unwrap().set_preferences(prefs) };
        match result {
            Ok(()) => {
                self.settings_draft.theme = next.to_string();
                StudioProvider::apply_theme(ctx, next);
                ctx.request_repaint();
            }
            Err(error) => {
                self.notify(
                    NoticeKind::Error,
                    "No se pudo cambiar el tema.",
                    Some(error),
                    None,
                );
            }
        }
    }

    fn start_update_check(&mut self, ctx: &egui::Context, silent: bool) {
        if self.update_rx.is_some() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.update_rx = Some(rx);
        self.update_state = UpdateUiState::Checking;
        self.update_check_silent = silent;
        thread::spawn(move || {
            let _ = tx.send(UpdateEvent::Check(updater::check_for_updates()));
        });
        ctx.request_repaint();
    }

    fn start_update_download(&mut self, ctx: &egui::Context, manifest: UpdateManifest) {
        if self.update_rx.is_some() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.update_rx = Some(rx);
        self.update_state = UpdateUiState::Downloading {
            manifest: manifest.clone(),
            received: 0,
            total: manifest.size,
        };
        let data_dir = self.core.lock().unwrap().paths.data_dir.clone();
        thread::spawn(move || {
            let progress_tx = tx.clone();
            let result = updater::download_update(&manifest, &data_dir, |received, total| {
                let _ = progress_tx.send(UpdateEvent::DownloadProgress { received, total });
            });
            let event = result.map(|path| (manifest, path));
            let _ = tx.send(UpdateEvent::DownloadFinished(event));
        });
        ctx.request_repaint();
    }

    fn poll_update(&mut self, ctx: &egui::Context) {
        loop {
            let message = match self.update_rx.as_ref() {
                Some(rx) => rx.try_recv(),
                None => break,
            };
            match message {
                Ok(UpdateEvent::Check(Ok(CheckOutcome::UpToDate { current, latest }))) => {
                    self.update_state = UpdateUiState::UpToDate { current, latest };
                    self.update_rx = None;
                    if !self.update_check_silent {
                        self.notify(
                            NoticeKind::Success,
                            "ORBIS está actualizado.",
                            Some("Tienes la última versión publicada.".into()),
                            None,
                        );
                    }
                }
                Ok(UpdateEvent::Check(Ok(CheckOutcome::Available(manifest)))) => {
                    let version = manifest.version.clone();
                    self.update_state = UpdateUiState::Available(manifest);
                    self.update_rx = None;
                    self.notify(
                        NoticeKind::Success,
                        format!("Nueva versión de ORBIS disponible: {version}."),
                        Some("Puedes descargarla desde Ajustes › Actualizaciones.".into()),
                        Some(NoticeAction::OpenSettings),
                    );
                }
                Ok(UpdateEvent::Check(Err(error))) => {
                    self.update_state = UpdateUiState::Error(error.clone());
                    self.update_rx = None;
                    if !self.update_check_silent {
                        self.notify(
                            NoticeKind::Error,
                            "No se pudo comprobar la actualización.",
                            Some(error),
                            None,
                        );
                    }
                }
                Ok(UpdateEvent::DownloadProgress { received, total }) => {
                    if let UpdateUiState::Downloading {
                        received: current,
                        total: current_total,
                        ..
                    } = &mut self.update_state
                    {
                        *current = received;
                        if total > 0 {
                            *current_total = total;
                        }
                    }
                    ctx.request_repaint_after(Duration::from_millis(100));
                }
                Ok(UpdateEvent::DownloadFinished(Ok((manifest, path)))) => {
                    self.update_state = UpdateUiState::Downloaded { manifest, path };
                    self.update_rx = None;
                    self.notify(
                        NoticeKind::Success,
                        "Actualización descargada y verificada.",
                        Some("Puedes instalarla desde Ajustes › Actualizaciones.".into()),
                        Some(NoticeAction::OpenSettings),
                    );
                }
                Ok(UpdateEvent::DownloadFinished(Err(error))) => {
                    self.update_state = UpdateUiState::Error(error.clone());
                    self.update_rx = None;
                    self.notify(
                        NoticeKind::Error,
                        "No se pudo descargar la actualización.",
                        Some(error),
                        None,
                    );
                }
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => {
                    if matches!(
                        self.update_state,
                        UpdateUiState::Checking | UpdateUiState::Downloading { .. }
                    ) {
                        self.update_state = UpdateUiState::Error(
                            "La comprobación se interrumpió antes de terminar.".into(),
                        );
                    }
                    self.update_rx = None;
                    break;
                }
            }
        }
    }

    fn clear_notice_if_expired(&mut self, ctx: &egui::Context) {
        let expires = self.notice.as_ref().and_then(|notice| notice.expires);
        if expires.is_some_and(|until| Instant::now() >= until) {
            self.notice = None;
        } else if let Some(until) = expires {
            ctx.request_repaint_after(until.saturating_duration_since(Instant::now()));
        }
    }

    fn poll_analysis(&mut self, ctx: &egui::Context) {
        let message = self
            .analyze_rx
            .as_ref()
            .and_then(|rx| rx.try_recv().ok());
        let Some(message) = message else {
            if self.analyzing {
                ctx.request_repaint_after(Duration::from_millis(70));
            }
            return;
        };
        self.analyze_rx = None;
        self.analyzing = false;
        match message {
            Ok(result) => {
                let prefs = self.core.lock().unwrap().prefs.clone();
                self.analysis_error = None;
                self.selected_gallery.clear();
                self.advanced = Advanced::from_prefs(&prefs);
                self.audio_choice = prefs.audio_format.clone();
                match &result {
                    AnalyzeResult::Video(video) => {
                        self.download_kind = if prefs.kind == "audio" { "audio".into() } else { "video".into() };
                        self.quality_choice = if video.qualities.iter().any(|h| h.to_string() == prefs.quality) {
                            prefs.quality.clone()
                        } else {
                            "best".into()
                        };
                        if let Some(thumb) = &video.thumbnail {
                            self.images.request(thumb);
                        }
                    }
                    AnalyzeResult::Candidates(candidates) => {
                        for candidate in candidates.items.iter().filter(|c| c.kind == "image") {
                            self.images.request(&candidate.url);
                        }
                    }
                }
                self.result = Some(result);
                ctx.request_repaint();
            }
            Err(error) => {
                self.result = None;
                self.analysis_error = Some(error);
                ctx.request_repaint();
            }
        }
    }

    fn start_analyze(&mut self, ctx: &egui::Context, referer_override: Option<String>) {
        if self.analyzing {
            return;
        }
        let raw = self.url.trim().to_string();
        if raw.is_empty() {
            self.analysis_error = Some(JobError {
                message: "Pega un enlace para analizar.".into(),
                hint: "Puede ser una página, un video, una canción o un archivo directo.".into(),
            });
            return;
        }
        if let Err(message) = crate::net::validate_http_url(&raw) {
            self.analysis_error = Some(JobError {
                message,
                hint: "Ejemplo: https://www.ejemplo.com/video".into(),
            });
            return;
        }
        let prefs = self.core.lock().unwrap().prefs.clone();
        let referer = referer_override.unwrap_or_else(|| self.referer.trim().to_string());
        self.analysis_referer = referer.clone();
        let cookies = self.cookies_from.clone();
        let playlist_items = prefs.playlist_items;
        let (tx, rx) = mpsc::channel();
        self.analyze_rx = Some(rx);
        self.analyzing = true;
        self.analysis_error = None;
        self.result = None;
        self.selected_gallery.clear();
        let core = Arc::clone(&self.core);
        let ctx2 = ctx.clone();
        thread::spawn(move || {
            let cached = {
                let guard = core.lock().unwrap();
                guard.cached_analyze(&raw, playlist_items)
            };
            let result = if let Some(cached) = cached {
                Ok(cached)
            } else {
                let paths = { core.lock().unwrap().paths.clone() };
                let result = engine::analyze_sync(
                    &raw,
                    playlist_items,
                    if referer.is_empty() { None } else { Some(referer.as_str()) },
                    if cookies.is_empty() { None } else { Some(cookies.as_str()) },
                    &paths,
                );
                if let Ok(ref value) = result {
                    if let Ok(mut guard) = core.lock() {
                        guard.cache_analyze(&raw, playlist_items, value);
                    }
                }
                result
            };
            let _ = tx.send(result);
            ctx2.request_repaint();
        });
        ctx.request_repaint();
    }

    fn check_job_transitions(&mut self, ctx: &egui::Context) {
        let (jobs, notifications) = {
            let guard = self.core.lock().unwrap();
            (guard.jobs.clone(), guard.prefs.notifications)
        };
        if notifications {
            for job in &jobs {
                if let Some(previous) = self.job_states.get(&job.id) {
                    if *previous != job.status && job.status.is_terminal() {
                        match job.status {
                            JobStatus::Done => self.notice = Some(Notice {
                                kind: NoticeKind::Success,
                                message: format!("Descarga completada: {}", job.title),
                                detail: job.file_name.clone(),
                                action: Some(NoticeAction::ViewQueue),
                                expires: Some(Instant::now() + Duration::from_secs(12)),
                            }),
                            JobStatus::Error => self.notice = Some(Notice {
                                kind: NoticeKind::Error,
                                message: format!("Descarga con error: {}", job.title),
                                detail: job.error.as_ref().map(|e| e.message.clone()),
                                action: Some(NoticeAction::ViewQueue),
                                expires: Some(Instant::now() + Duration::from_secs(12)),
                            }),
                            _ => {}
                        }
                    }
                }
            }
        }
        let ids: HashSet<String> = jobs.iter().map(|j| j.id.clone()).collect();
        for job in &jobs {
            self.job_states.insert(job.id.clone(), job.status.clone());
        }
        self.job_states.retain(|id, _| ids.contains(id));
        let _ = ctx;
    }
}

fn truncate_text(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        text.to_string()
    } else {
        let mut value: String = text.chars().take(max.saturating_sub(1)).collect();
        value.push('…');
        value
    }
}

fn option_label<'a>(options: &'a [(&'a str, &'a str)], value: &'a str) -> &'a str {
    options
        .iter()
        .find(|(v, _)| *v == value)
        .map(|(_, label)| *label)
        .unwrap_or(value)
}

fn duration_text(seconds: f64) -> String {
    if !seconds.is_finite() || seconds <= 0.0 {
        return String::new();
    }
    let total = seconds.round() as u64;
    let h = total / 3600;
    let m = (total % 3600) / 60;
    let s = total % 60;
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

fn eta_text(seconds: u64) -> String {
    if seconds < 60 {
        format!("{seconds} s")
    } else if seconds < 3600 {
        format!("{} min {} s", seconds / 60, seconds % 60)
    } else {
        format!("{} h {} min", seconds / 3600, (seconds % 3600) / 60)
    }
}

fn file_stem_label(url: &str) -> String {
    url::Url::parse(url)
        .ok()
        .and_then(|u| u.path_segments().and_then(|mut s| s.next_back().map(str::to_string)))
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "archivo".into())
}

fn short_url(url: &str) -> String {
    let parsed = url::Url::parse(url).ok();
    let host = parsed
        .as_ref()
        .and_then(|u| u.host_str())
        .unwrap_or("");
    let file = file_stem_label(url);
    let combined = if host.is_empty() || file == "archivo" {
        url.to_string()
    } else {
        format!("{host} / {file}")
    };
    truncate_text(&combined, 78)
}

impl eframe::App for DesktopApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_tray(ctx);
        if !self.initial_visibility_done {
            self.initial_visibility_done = true;
            if self.start_hidden {
                let visible = self.tray.is_none();
                ctx.send_viewport_cmd(egui::ViewportCommand::Visible(visible));
            }
        }
        let close_requested = ctx.input(|input| input.viewport().close_requested());
        if close_requested && !self.close_sent {
            self.begin_close();
        }
        if self.closing && !self.close_sent {
            let active = self
                .core
                .lock()
                .unwrap()
                .jobs
                .iter()
                .any(|job| job.status.is_active());
            let expired = self
                .close_since
                .map(|since| since.elapsed() >= Duration::from_secs(8))
                .unwrap_or(true);
            if !active || expired {
                self.close_sent = true;
                self.release_tray();
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                return;
            }
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            ctx.request_repaint_after(Duration::from_millis(80));
        }
        let screenshot_event = ctx.input(|input| {
            input.events.iter().find_map(|event| match event {
                egui::Event::Screenshot { image, .. } => Some(image.clone()),
                _ => None,
            })
        });
        if let Some(image) = screenshot_event {
            if let Some(path) = &self.screenshot_to {
                if let Some(parent) = path.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                let _ = image::save_buffer(
                    path,
                    image.as_raw(),
                    image.size[0] as u32,
                    image.size[1] as u32,
                    image::ColorType::Rgba8,
                );
            }
            self.release_tray();
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        if !ctx.wants_keyboard_input() {
            let (download, queue, settings, shortcut_settings) = ctx.input(|input| {
                (
                    input.modifiers.ctrl && input.key_pressed(egui::Key::Num1),
                    input.modifiers.ctrl && input.key_pressed(egui::Key::Num2),
                    input.modifiers.ctrl && input.key_pressed(egui::Key::Num3),
                    input.modifiers.ctrl && input.key_pressed(egui::Key::Comma),
                )
            });
            if download {
                self.view = View::Download;
            } else if queue {
                self.view = View::Queue;
            } else if settings || shortcut_settings {
                self.view = View::Settings;
            }
        }
        if !self.auto_analyze_started {
            if let Some(url) = self.pending_auto_url.take() {
                self.auto_analyze_started = true;
                self.url = url;
                self.start_analyze(ctx, None);
            }
        }
        if self.auto_download && !self.auto_downloaded {
            match self.result.clone() {
                Some(AnalyzeResult::Video(video)) => {
                    self.enqueue_video(&video);
                    self.auto_downloaded = true;
                }
                Some(AnalyzeResult::Candidates(candidates)) => {
                    let page_url = candidates.page_url.clone();
                    let selected: Vec<(usize, Candidate)> = candidates
                        .items
                        .iter()
                        .enumerate()
                        .filter(|(_, candidate)| candidate.kind == "image")
                        .take(2)
                        .map(|(index, candidate)| (index, candidate.clone()))
                        .collect();
                    if !selected.is_empty() {
                        for (index, _) in &selected {
                            self.selected_gallery.insert(*index);
                        }
                        self.enqueue_images(&selected, &page_url);
                        self.auto_downloaded = true;
                    }
                }
                _ => {}
            }
        }
        self.poll_analysis(ctx);
        self.images.poll(ctx);
        if !self.update_auto_started {
            self.update_auto_started = true;
            // Las capturas visuales y los tests no deben depender de la red.
            if self.screenshot_to.is_none() {
                self.start_update_check(ctx, true);
            }
        }
        self.poll_update(ctx);
        let prefs = self.core.lock().unwrap().prefs.clone();
        StudioProvider::apply_theme(ctx, &prefs.theme);
        let palette = StudioProvider::tokens(ctx.theme() == egui::Theme::Dark);
        self.check_job_transitions(ctx);
        self.clear_notice_if_expired(ctx);

        let margin = ((ctx.screen_rect().width() - 1180.0) * 0.5).clamp(18.0, 80.0) as i8;
        egui::CentralPanel::default()
            .frame(
                Frame::NONE
                    .fill(palette.bg)
                    .inner_margin(Margin {
                        left: margin,
                        right: margin,
                        top: 0,
                        bottom: 0,
                    }),
            )
            .show(ctx, |ui| {
                paint_background(ui, ctx, &palette, &self.art.glow, Self::time(ctx), prefs.animations);
                self.top_bar(ui, ctx, &palette);
                hline(ui, palette.line);
                let mut scroll = ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .id_salt("main-scroll");
                if let Some(y) = self.fixed_scroll_y {
                    scroll = scroll.vertical_scroll_offset(y);
                }
                scroll.show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        match self.view {
                            View::Download => self.download_view(ui, ctx, &palette),
                            View::Queue => self.queue_view(ui, ctx, &palette),
                            View::Settings => self.settings_view(ui, ctx, &palette),
                        }
                        ui.add_space(26.0);
                        self.footer(ui, &palette);
                    });
            });
        self.show_toast(ctx, &palette);

        let minimized = ctx.input(|input| input.viewport().minimized.unwrap_or(false));
        if self.screenshot_to.is_some() && !self.screenshot_requested && !minimized {
            let ready = if self.auto_analyze_started {
                if self.auto_download {
                    if self.analysis_error.is_some() && !self.analyzing {
                        true
                    } else {
                        let jobs = self.core.lock().unwrap().jobs.clone();
                        !jobs.is_empty()
                            && jobs.iter().all(|job| job.status.is_terminal())
                            && self.auto_downloaded
                    }
                } else {
                    !self.analyzing
                        && (self.result.is_some() || self.analysis_error.is_some())
                        && self.auto_analyze_started
                }
            } else {
                self.started_at.elapsed() >= Duration::from_millis(
                    std::env::var("ORBIS_SCREENSHOT_DELAY_MS")
                        .ok()
                        .and_then(|v| v.parse::<u64>().ok())
                        .unwrap_or(1600),
                )
            };
            if ready {
                let since = *self.screenshot_ready_since.get_or_insert_with(Instant::now);
                if since.elapsed() >= Duration::from_millis(650) {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(
                        egui::UserData::default(),
                    ));
                    self.screenshot_requested = true;
                    ctx.request_repaint_after(Duration::from_millis(100));
                }
            }
        }

        let active = self
            .core
            .lock()
            .unwrap()
            .jobs
            .iter()
            .any(|job| job.status.is_active());
        if prefs.animations && self.view == View::Download {
            ctx.request_repaint_after(Duration::from_millis(50));
        }
        if active {
            ctx.request_repaint_after(Duration::from_millis(150));
        }
        if self.images.has_pending() {
            ctx.request_repaint_after(Duration::from_millis(100));
        }
        if self.update_rx.is_some() {
            ctx.request_repaint_after(Duration::from_millis(100));
        }
        if self.tray.is_some() {
            ctx.request_repaint_after(Duration::from_millis(500));
        }
        if self.screenshot_to.is_some() && !self.screenshot_requested {
            ctx.request_repaint_after(Duration::from_millis(100));
        }
    }
}

impl DesktopApp {
    fn top_bar(&mut self, ui: &mut Ui, ctx: &egui::Context, palette: &Palette) {
        ui.add_space(14.0);
        let mut requested_view: Option<View> = None;
        let mut theme_clicked = false;
        ui.horizontal(|ui| {
            let brand_size = 38.0;
            if paint_image(ui, &self.art.brand, Vec2::splat(brand_size)).clicked() {
                requested_view = Some(View::Download);
            }
            ui.add_space(8.0);
            let word = self.art.wordmark(palette.dark);
            let aspect = word.size_vec2().x / word.size_vec2().y;
            if paint_image(ui, word, Vec2::new(22.0 * aspect, 22.0)).clicked() {
                requested_view = Some(View::Download);
            }
            if ui
                .add(egui::Label::new(
                    RichText::new(format!("v{}", env!("CARGO_PKG_VERSION")))
                        .font(body_font(10.5))
                        .color(palette.muted),
                ))
                .hovered()
            {
                // La etiqueta de versión es decorativa.
            }
            ui.add_space(28.0);
            if tab_button(ui, "Descargar", self.view == View::Download, palette).clicked() {
                requested_view = Some(View::Download);
            }
            if tab_button(ui, "Cola", self.view == View::Queue, palette).clicked() {
                requested_view = Some(View::Queue);
            }
            if tab_button(ui, "Ajustes", self.view == View::Settings, palette).clicked() {
                requested_view = Some(View::Settings);
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let theme = self.core.lock().unwrap().prefs.theme.clone();
                let label = format!("Tema: {}", option_label(THEMES, &theme));
                if ghost_button(ui, &label, palette).clicked() {
                    theme_clicked = true;
                }
            });
        });
        if let Some(view) = requested_view {
            self.view = view;
            ctx.request_repaint();
        }
        if theme_clicked {
            self.cycle_theme(ctx);
        }
        ui.add_space(12.0);
    }

    fn footer(&self, ui: &mut Ui, palette: &Palette) {
        hline(ui, palette.line);
        ui.add_space(14.0);
        ui.vertical_centered(|ui| {
            ui.label(
                RichText::new("ORBIS guarda los archivos en tu carpeta de descargas. Respeta los derechos de autor y las condiciones de cada sitio; no se admite contenido con DRM.")
                    .font(body_font(12.5))
                    .color(palette.muted),
            );
        });
        ui.add_space(12.0);
    }

    fn show_toast(&mut self, ctx: &egui::Context, palette: &Palette) {
        let Some(notice) = self.notice.clone() else {
            return;
        };
        let border = match notice.kind {
            NoticeKind::Success => palette.success,
            NoticeKind::Error => palette.danger,
        };
        let icon = match notice.kind {
            NoticeKind::Success => "OK",
            NoticeKind::Error => "!",
        };
        let mut action = false;
        let mut close = false;
        egui::Area::new(egui::Id::new("app-toast"))
            .anchor(Align2::RIGHT_BOTTOM, egui::vec2(-20.0, -20.0))
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                Frame::new()
                    .fill(palette.card)
                    .stroke(Stroke::new(1.0_f32, border))
                    .corner_radius(CornerRadius::same(16))
                    .inner_margin(Margin::same(14))
                    .shadow(egui::epaint::Shadow {
                        offset: [0, 14],
                        blur: 32,
                        spread: 0,
                        color: palette.shadow,
                    })
                    .show(ui, |ui| {
                        ui.set_max_width(420.0);
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(icon)
                                    .font(FontId::new(18.0, egui::FontFamily::Name("display600".into())))
                                    .color(border),
                            );
                            ui.vertical(|ui| {
                                ui.label(
                                    RichText::new(&notice.message)
                                        .font(theme::semibold_font(14.5))
                                        .color(palette.text),
                                );
                                if let Some(detail) = &notice.detail {
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(detail)
                                                .font(theme::body_font(12.5))
                                                .color(palette.muted),
                                        )
                                        .wrap(),
                                    );
                                }
                            });
                            match notice.action {
                                Some(NoticeAction::ViewQueue) => {
                                    if primary_button(ui, "Ver cola", palette).clicked() {
                                        action = true;
                                    }
                                }
                                Some(NoticeAction::OpenSettings) => {
                                    if primary_button(ui, "Ver ajustes", palette).clicked() {
                                        action = true;
                                    }
                                }
                                None => {}
                            }
            if ghost_button(ui, "X", palette).clicked() {
                                close = true;
                            }
                        });
                    });
            });
        if action {
            self.view = match notice.action {
                Some(NoticeAction::OpenSettings) => View::Settings,
                _ => View::Queue,
            };
            self.notice = None;
        } else if close {
            self.notice = None;
        }
    }
}

fn paint_background(
    ui: &Ui,
    _ctx: &egui::Context,
    palette: &Palette,
    glow: &TextureHandle,
    time: f32,
    animate: bool,
) {
    let rect = ui.max_rect();
    let painter = ui.painter();
    let drift = if animate { (time * 0.16).sin() } else { 0.0 };
    let uv = Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(1.0, 1.0));
    let big = rect.width().max(rect.height()) * 0.95;
    painter.image(
        glow.id(),
        Rect::from_center_size(
            Pos2::new(rect.right() - rect.width() * 0.16, rect.top() + rect.height() * 0.12 + drift * 20.0),
            Vec2::splat(big),
        ),
        uv,
        palette.glow_a,
    );
    painter.image(
        glow.id(),
        Rect::from_center_size(
            Pos2::new(rect.left() + rect.width() * 0.08, rect.top() + rect.height() * 0.68 - drift * 16.0),
            Vec2::splat(big * 0.85),
        ),
        uv,
        palette.glow_b,
    );
    let grid = Color32::from_rgba_unmultiplied(
        palette.line.r(),
        palette.line.g(),
        palette.line.b(),
        (palette.line.a() as f32 * 0.55) as u8,
    );
    let step = 56.0;
    let mut x = rect.left() - rect.width().rem_euclid(step);
    while x < rect.right() {
        painter.line_segment(
            [Pos2::new(x, rect.top()), Pos2::new(x, rect.bottom())],
            Stroke::new(1.0_f32, grid),
        );
        x += step;
    }
    let mut y = rect.top();
    while y < rect.bottom() {
        painter.line_segment(
            [Pos2::new(rect.left(), y), Pos2::new(rect.right(), y)],
            Stroke::new(1.0_f32, grid),
        );
        y += step;
    }
}

fn paint_image(ui: &mut Ui, texture: &TextureHandle, size: Vec2) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    ui.painter().image(
        texture.id(),
        rect,
        Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(1.0, 1.0)),
        Color32::WHITE,
    );
    response
}

fn hline(ui: &mut Ui, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
    ui.painter()
        .hline(rect.x_range(), rect.center().y, Stroke::new(1.0_f32, color));
}

fn tab_button(ui: &mut Ui, label: &str, selected: bool, palette: &Palette) -> egui::Response {
    let text_color = if selected { palette.chrome_dark } else { palette.text2 };
    let fill = if selected { palette.chrome_hi } else { Color32::TRANSPARENT };
    let stroke = if selected {
        Stroke::new(1.0_f32, palette.chrome_mid)
    } else {
        Stroke::new(1.0_f32, Color32::TRANSPARENT)
    };
    ui.add(
        egui::Button::new(
            RichText::new(label)
                .font(theme::semibold_font(14.5))
                .color(text_color),
        )
        .fill(fill)
        .stroke(stroke)
        .corner_radius(CornerRadius::same(12))
        .min_size(Vec2::new(96.0, 34.0)),
    )
}

fn primary_button(ui: &mut Ui, label: &str, palette: &Palette) -> egui::Response {
    ui.add(
        egui::Button::new(
            RichText::new(label)
                .font(theme::semibold_font(14.5))
                .color(palette.accent_text),
        )
        .fill(palette.accent)
        .stroke(Stroke::new(1.0_f32, palette.accent_hover))
        .corner_radius(CornerRadius::same(12))
        .min_size(Vec2::new(112.0, 40.0)),
    )
}

fn secondary_button(ui: &mut Ui, label: &str, palette: &Palette) -> egui::Response {
    ui.add(
        egui::Button::new(
            RichText::new(label)
                .font(theme::semibold_font(13.5))
                .color(palette.text2),
        )
        .fill(palette.field)
        .stroke(Stroke::new(1.0_f32, palette.line_strong))
        .corner_radius(CornerRadius::same(11))
        .min_size(Vec2::new(90.0, 36.0)),
    )
}

fn ghost_button(ui: &mut Ui, label: &str, palette: &Palette) -> egui::Response {
    ui.add(
        egui::Button::new(
            RichText::new(label)
                .font(theme::semibold_font(13.0))
                .color(palette.text2),
        )
        .fill(Color32::TRANSPARENT)
        .stroke(Stroke::new(1.0_f32, palette.line))
        .corner_radius(CornerRadius::same(11))
        .min_size(Vec2::new(0.0, 32.0)),
    )
}

fn chip_ui(ui: &mut Ui, label: &str, palette: &Palette) -> egui::Response {
    Frame::new()
        .fill(Color32::TRANSPARENT)
        .stroke(Stroke::new(1.0_f32, palette.line))
        .corner_radius(CornerRadius::same(18))
        .inner_margin(Margin::symmetric(10, 5))
        .show(ui, |ui| {
            ui.label(
                RichText::new(label)
                    .font(theme::body_font(12.5))
                    .color(palette.muted),
            )
        })
        .response
}

fn field_label(ui: &mut Ui, label: &str, palette: &Palette) {
    ui.label(
        RichText::new(label)
            .font(theme::body_font(12.5))
            .color(palette.muted),
    );
}

fn combo_box(
    ui: &mut Ui,
    id: &str,
    current: &mut String,
    options: &[(&str, &str)],
    width: f32,
    _palette: &Palette,
) -> bool {
    let mut changed = false;
    let selected = option_label(options, current).to_string();
    egui::ComboBox::from_id_salt(id)
        .width(width)
        .selected_text(RichText::new(selected).font(theme::body_font(14.0)))
        .show_ui(ui, |ui| {
            ui.set_min_width(width);
            for (value, label) in options {
                if ui
                    .selectable_value(current, (*value).to_string(), *label)
                    .changed()
                {
                    changed = true;
                }
            }
        });
    changed
}

fn checkbox(ui: &mut Ui, value: &mut bool, label: &str, palette: &Palette) -> egui::Response {
    chrome_checkbox(ui, value, Some(label), palette)
}

fn checkbox_plain(ui: &mut Ui, value: &mut bool, palette: &Palette) -> egui::Response {
    chrome_checkbox(ui, value, None, palette)
}

fn chrome_checkbox(
    ui: &mut Ui,
    value: &mut bool,
    label: Option<&str>,
    palette: &Palette,
) -> egui::Response {
    let font = theme::body_font(13.5);
    let label_width = label
        .map(|text| ui.painter().layout_no_wrap(text.to_string(), font.clone(), palette.text2).size().x)
        .unwrap_or(0.0);
    let width = 18.0 + if label.is_some() { 8.0 + label_width } else { 0.0 };
    let (rect, mut response) = ui.allocate_exact_size(Vec2::new(width, 24.0), Sense::click());
    let box_rect = Rect::from_min_size(
        Pos2::new(rect.left(), rect.center().y - 9.0),
        Vec2::splat(18.0),
    );
    let hovered = response.hovered();
    ui.painter().rect_filled(
        box_rect,
        CornerRadius::same(5),
        if *value { palette.accent } else { palette.field },
    );
    ui.painter().rect_stroke(
        box_rect,
        CornerRadius::same(5),
        Stroke::new(
            1.0_f32,
            if hovered { palette.accent } else { palette.line_strong },
        ),
        egui::StrokeKind::Inside,
    );
    if *value {
        let stroke = Stroke::new(2.0_f32, palette.accent_text);
        ui.painter().line_segment(
            [
                Pos2::new(box_rect.left() + 4.0, box_rect.center().y),
                Pos2::new(box_rect.left() + 8.0, box_rect.bottom() - 4.5),
            ],
            stroke,
        );
        ui.painter().line_segment(
            [
                Pos2::new(box_rect.left() + 8.0, box_rect.bottom() - 4.5),
                Pos2::new(box_rect.right() - 3.5, box_rect.top() + 4.5),
            ],
            stroke,
        );
    }
    if let Some(text) = label {
        ui.painter().text(
            Pos2::new(box_rect.right() + 8.0, rect.center().y),
            Align2::LEFT_CENTER,
            text,
            font,
            palette.text2,
        );
    }
    if response.clicked() {
        *value = !*value;
        response.mark_changed();
    }
    response.widget_info(|| {
        egui::WidgetInfo::selected(
            egui::WidgetType::Checkbox,
            true,
            *value,
            label.unwrap_or("Seleccionar"),
        )
    });
    response
}

impl DesktopApp {
    fn hero(&mut self, ui: &mut Ui, palette: &Palette) {
        let full = ui.available_width();
        let art_size = if full >= 1080.0 { 272.0 } else { 232.0 };
        let left_width = (full - art_size - 18.0).max(380.0);
        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(
                Vec2::new(left_width, 292.0),
                Layout::top_down(Align::Min),
                |ui| {
                    ui.label(
                        RichText::new("ORBIS · LOCAL")
                            .font(theme::display_medium_font(11.0))
                            .color(palette.accent),
                    );
                    ui.add_space(6.0);
                    let word = self.art.wordmark(palette.dark);
                    let aspect = word.size_vec2().x / word.size_vec2().y;
                    let title_height = if full >= 1080.0 { 82.0 } else { 68.0 };
                    paint_image(ui, word, Vec2::new(title_height * aspect, title_height));
                    ui.add_space(8.0);
                    ui.add(
                        egui::Label::new(
                            RichText::new("Tu estudio de descargas. Pega un enlace y guarda video, música, fotos y archivos en segundos.")
                                .font(theme::body_font(17.0))
                                .color(palette.text2),
                        )
                        .wrap(),
                    );
                    ui.add_space(12.0);
                    ui.horizontal_wrapped(|ui| {
                        chip_ui(ui, "1000+ sitios", palette);
                        chip_ui(ui, "100% local", palette);
                        chip_ui(ui, "4K · AV1", palette);
                        chip_ui(ui, "Sin WebView", palette);
                    });
                },
            );
            ui.add_space(18.0);
            self.hero_art(ui, palette, art_size);
        });
    }

    fn hero_art(&self, ui: &mut Ui, palette: &Palette, size: f32) {
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
        let animate = self.core.lock().unwrap().prefs.animations;
        let time = Self::time(ui.ctx());
        let float_y = if animate { (time * 0.9).sin() * 5.0 } else { 0.0 };
        let uv = Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(1.0, 1.0));
        let painter = ui.painter_at(rect.expand(2.0));
        painter.image(
            self.art.glow.id(),
            rect.expand(18.0),
            uv,
            palette.glow_a,
        );
        painter.image(
            self.art.orb.id(),
            Rect::from_center_size(rect.center() + Vec2::new(0.0, float_y), Vec2::splat(size)),
            uv,
            Color32::WHITE,
        );
        let twinkle = if animate {
            0.55 + 0.45 * (time * 1.7).sin().abs()
        } else {
            0.85
        };
        paint_sparkle(
            &painter,
            rect.left_top() + Vec2::new(size * 0.16, size * 0.20),
            size * 0.026,
            twinkle,
        );
        paint_sparkle(
            &painter,
            rect.right_top() + Vec2::new(-size * 0.09, size * 0.32),
            size * 0.015,
            (1.2 - twinkle).clamp(0.2, 1.0),
        );
        paint_sparkle(
            &painter,
            rect.left_bottom() + Vec2::new(size * 0.24, -size * 0.18),
            size * 0.018,
            0.6 + 0.4 * (time * 1.2 + 1.0).sin().abs(),
        );
    }

    fn download_view(&mut self, ui: &mut Ui, ctx: &egui::Context, palette: &Palette) {
        ui.add_space(20.0);
        self.hero(ui, palette);
        ui.add_space(18.0);
        let mut submit = false;
        let mut access_clicked = false;
        let mut paste_in_url = false;
        let auto_paste_enabled = self.core.lock().unwrap().prefs.auto_analyze_on_paste;

        theme::chrome_frame(palette, 26, 22).show(ui, |ui| {
            Frame::new()
                .fill(palette.field)
                .stroke(Stroke::new(1.0_f32, palette.line_strong))
                .corner_radius(CornerRadius::same(17))
                .inner_margin(Margin::symmetric(6, 5))
                .show(ui, |ui| {
                    let full = ui.available_width();
                    let button_width = 124.0;
                    let field_width = (full - button_width - 10.0).max(160.0);
                    ui.horizontal(|ui| {
                        let response = ui.add_sized(
                            [field_width, 44.0],
                            egui::TextEdit::singleline(&mut self.url)
                                .frame(false)
                                .hint_text("Pega un enlace aquí…")
                                .font(theme::body_font(16.0))
                                .margin(Margin::symmetric(8, 10)),
                        );
                        if response.lost_focus()
                            && ui.input(|i| i.key_pressed(egui::Key::Enter))
                        {
                            submit = true;
                        }
                        if response.has_focus()
                            && ui.ctx().input(|i| {
                                i.events
                                    .iter()
                                    .any(|event| matches!(event, egui::Event::Paste(_)))
                            })
                        {
                            paste_in_url = true;
                            // Mantiene la ventana visible y enfocada tras pegar, incluso si un
                            // gestor de portapapeles o el cambio de foco intentan ocultarla.
                            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Minimized(false));
                            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Focus);
                        }
                        let enabled = !self.analyzing && !self.url.trim().is_empty();
                        let button = ui.add_enabled(
                            enabled,
                            egui::Button::new(
                                RichText::new("Analizar")
                                    .font(theme::semibold_font(14.5))
                                    .color(palette.accent_text),
                            )
                            .fill(palette.accent)
                            .stroke(Stroke::new(1.0_f32, palette.accent_hover))
                            .corner_radius(CornerRadius::same(12))
                            .min_size(Vec2::new(button_width, 44.0)),
                        );
                        if button.clicked() {
                            submit = true;
                        }
                    });
                });

            ui.add_space(6.0);
            let access_label = if self.access_open {
                "-  Opciones de acceso"
            } else {
                "+  Opciones de acceso"
            };
            if ui
                .add(
                    egui::Button::new(
                        RichText::new(access_label)
                            .font(theme::semibold_font(13.0))
                            .color(palette.text2),
                    )
                    .frame(false)
                    .min_size(Vec2::new(0.0, 28.0)),
                )
                .clicked()
            {
                access_clicked = true;
            }
            if self.access_open {
                ui.add_space(4.0);
                ui.columns(2, |cols| {
                    field_label(&mut cols[0], "Referer (opcional)", palette);
                    cols[0].add(
                        egui::TextEdit::singleline(&mut self.referer)
                            .hint_text("https://pagina-original.com")
                            .font(theme::body_font(13.5))
                            .desired_width(f32::INFINITY),
                    );
                    field_label(&mut cols[1], "Cookies del navegador", palette);
                    let cookies_width = cols[1].available_width();
                    combo_box(
                        &mut cols[1],
                        "access-cookies",
                        &mut self.cookies_from,
                        COOKIE_BROWSERS,
                        cookies_width,
                        palette,
                    );
                });
            }
            ui.add_space(8.0);
            hline(ui, palette.line);
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                chip_ui(ui, "•  Video y listas", palette);
                chip_ui(ui, "•  Audio", palette);
                chip_ui(ui, "•  Fotos y galerías", palette);
                chip_ui(ui, "•  Archivos directos", palette);
            });
        });
        if access_clicked {
            self.access_open = !self.access_open;
        }
        if (submit || (paste_in_url && auto_paste_enabled)) && !self.analyzing {
            self.start_analyze(ctx, None);
        }

        let tools = {
            let guard = self.core.lock().unwrap();
            (guard.paths.yt_dlp.is_some(), guard.paths.ffmpeg.is_some())
        };
        if !tools.0 {
            ui.add_space(10.0);
            inline_warning(
                ui,
                palette,
                "No se encontró yt-dlp.",
                "Coloca yt-dlp.exe en la carpeta bin, instálalo en el PATH o define YTDLP_PATH.",
            );
        }

        if let Some(error) = self.analysis_error.clone() {
            ui.add_space(12.0);
            inline_error(ui, palette, &error);
        }
        if self.analyzing {
            ui.add_space(12.0);
            Frame::new()
                .fill(palette.card)
                .stroke(Stroke::new(1.0_f32, palette.card_stroke))
                .corner_radius(CornerRadius::same(22))
                .inner_margin(Margin::same(20))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.vertical(|ui| {
                            ui.label(
                                RichText::new("Analizando enlace…")
                                    .font(theme::semibold_font(16.0))
                                    .color(palette.text),
                            );
                            ui.label(
                                RichText::new("Consultando yt-dlp y la página. Puede tardar unos segundos.")
                                    .font(theme::body_font(13.5))
                                    .color(palette.muted),
                            );
                        });
                    });
                });
        } else if let Some(result) = self.result.clone() {
            ui.add_space(14.0);
            match result {
                AnalyzeResult::Video(video) => self.video_card(ui, ctx, palette, &video),
                AnalyzeResult::Candidates(candidates) => {
                    self.candidates_card(ui, ctx, palette, &candidates)
                }
            }
        }
    }

    fn video_card(
        &mut self,
        ui: &mut Ui,
        ctx: &egui::Context,
        palette: &Palette,
        video: &VideoInfo,
    ) {
        let mut enqueue_now = false;
        let mut advanced_clicked = false;
        let mut kind_changed = false;
        theme::chrome_frame(palette, 26, 20).show(ui, |ui| {
            ui.horizontal_top(|ui| {
                self.paint_video_thumbnail(ui, video, Vec2::new(206.0, 116.0), palette);
                ui.add_space(16.0);
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new("VIDEO DETECTADO")
                            .font(theme::display_medium_font(10.0))
                            .color(palette.accent),
                    );
                    ui.add_space(2.0);
                    ui.add(
                        egui::Label::new(
                            RichText::new(&video.title)
                                .font(theme::semibold_font(23.0))
                                .color(palette.text),
                        )
                        .wrap(),
                    );
                    ui.add_space(4.0);
                    ui.horizontal_wrapped(|ui| {
                        if let Some(uploader) = &video.uploader {
                            chip_ui(ui, uploader, palette);
                        }
                        if let Some(duration) = video.duration {
                            let text = duration_text(duration);
                            if !text.is_empty() {
                                chip_ui(ui, &text, palette);
                            }
                        }
                        if video.qualities.is_empty() {
                            chip_ui(ui, "Formato único", palette);
                        } else {
                            chip_ui(ui, &format!("{} calidades", video.qualities.len() + 1), palette);
                        }
                    });
                });
            });
            ui.add_space(12.0);
            hline(ui, palette.line);
            ui.add_space(12.0);

            ui.horizontal_wrapped(|ui| {
                ui.vertical(|ui| {
                    field_label(ui, "Tipo", palette);
                    ui.horizontal(|ui| {
                        if tab_button(ui, "Video", self.download_kind == "video", palette).clicked()
                            && self.download_kind != "video"
                        {
                            self.download_kind = "video".into();
                            kind_changed = true;
                        }
                        if tab_button(ui, "Solo audio", self.download_kind == "audio", palette)
                            .clicked()
                            && self.download_kind != "audio"
                        {
                            self.download_kind = "audio".into();
                            kind_changed = true;
                        }
                    });
                });
                if self.download_kind == "video" {
                    ui.vertical(|ui| {
                        field_label(ui, "Calidad", palette);
                        let mut options: Vec<(String, String)> = vec![(
                            "best".into(),
                            "Mejor disponible".into(),
                        )];
                        for height in &video.qualities {
                            options.push((height.to_string(), format!("{height}p")));
                        }
                        combo_owned(
                            ui,
                            "video-quality",
                            &mut self.quality_choice,
                            &options,
                            170.0,
                        );
                    });
                }
                ui.vertical(|ui| {
                    field_label(ui, "Formato de audio", palette);
                    combo_box(
                        ui,
                        "video-audio-format",
                        &mut self.audio_choice,
                        AUDIO_FORMATS,
                        220.0,
                        palette,
                    );
                });
                ui.vertical(|ui| {
                    ui.add_space(20.0);
                    if primary_button(ui, "Descargar", palette).clicked() {
                        enqueue_now = true;
                    }
                });
            });
            if kind_changed && self.download_kind == "audio" {
                self.advanced.subtitles = false;
            }
            ui.add_space(8.0);
            let label = if self.advanced_open {
                "-  Más opciones de descarga"
            } else {
                "+  Más opciones de descarga"
            };
            if ui
                .add(
                    egui::Button::new(
                        RichText::new(label)
                            .font(theme::semibold_font(13.0))
                            .color(palette.text2),
                    )
                    .frame(false)
                    .min_size(Vec2::new(0.0, 28.0)),
                )
                .clicked()
            {
                advanced_clicked = true;
            }
            if self.advanced_open {
                ui.add_space(5.0);
                self.advanced_controls(ui, palette);
                ui.add_space(6.0);
                hline(ui, palette.line);
                ui.add_space(6.0);
                ui.label(
                    RichText::new("Velocidad 0 = sin límite. Estos valores parten de tus preferencias; puedes cambiarlos por defecto en Ajustes.")
                        .font(theme::body_font(12.0))
                        .color(palette.muted),
                );
            }
        });
        if advanced_clicked {
            self.advanced_open = !self.advanced_open;
        }
        if enqueue_now {
            let _ = ctx;
            self.enqueue_video(video);
        }
    }

    fn advanced_controls(&mut self, ui: &mut Ui, palette: &Palette) {
        let is_audio = self.download_kind == "audio";
        if is_audio {
            ui.columns(4, |cols| {
                field_label(&mut cols[0], "Calidad de audio", palette);
                let qualities = [
                    ("0", "Máxima (0)"),
                    ("2", "Alta (2)"),
                    ("5", "Media (5)"),
                    ("8", "Baja (8)"),
                    ("10", "Mínima (10)"),
                ];
                let mut current = self.advanced.audio_quality.to_string();
                let audio_quality_width = cols[0].available_width();
                if combo_box(
                    &mut cols[0],
                    "adv-audio-quality",
                    &mut current,
                    &qualities,
                    audio_quality_width,
                    palette,
                ) {
                    if let Ok(value) = current.parse::<u8>() {
                        self.advanced.audio_quality = value.min(10);
                    }
                }
                field_label(&mut cols[1], "Nombre de archivo", palette);
                let filename_a_width = cols[1].available_width();
                combo_box(
                    &mut cols[1],
                    "adv-filename-audio",
                    &mut self.advanced.filename_style,
                    FILENAME_STYLES,
                    filename_a_width,
                    palette,
                );
                field_label(&mut cols[2], "Velocidad máxima (KB/s)", palette);
                cols[2].add(
                    egui::DragValue::new(&mut self.advanced.speed_limit_kb)
                        .range(0..=1_000_000)
                        .speed(100.0),
                );
                field_label(&mut cols[3], "Fragmentos simultáneos", palette);
                cols[3].add(
                    egui::DragValue::new(&mut self.advanced.fragment_concurrency)
                        .range(1..=16)
                        .speed(0.1),
                );
            });
        } else {
            ui.columns(5, |cols| {
                field_label(&mut cols[0], "Contenedor", palette);
                let container_width = cols[0].available_width();
                if combo_box(
                    &mut cols[0],
                    "adv-container",
                    &mut self.advanced.container,
                    CONTAINERS,
                    container_width,
                    palette,
                ) && self.advanced.container == "webm"
                    && self.advanced.video_codec == "h264"
                {
                    self.advanced.video_codec = "auto".into();
                }
                field_label(&mut cols[1], "Códec de video", palette);
                let codec_options: Vec<(&str, &str)> = VIDEO_CODECS
                    .iter()
                    .copied()
                    .filter(|(value, _)| !(self.advanced.container == "webm" && *value == "h264"))
                    .collect();
                if self.advanced.container == "webm" && self.advanced.video_codec == "h264" {
                    self.advanced.video_codec = "auto".into();
                }
                let codec_width = cols[1].available_width();
                combo_box(
                    &mut cols[1],
                    "adv-codec",
                    &mut self.advanced.video_codec,
                    &codec_options,
                    codec_width,
                    palette,
                );
                field_label(&mut cols[2], "Nombre de archivo", palette);
                let filename_width = cols[2].available_width();
                combo_box(
                    &mut cols[2],
                    "adv-filename",
                    &mut self.advanced.filename_style,
                    FILENAME_STYLES,
                    filename_width,
                    palette,
                );
                field_label(&mut cols[3], "Velocidad máxima (KB/s)", palette);
                cols[3].add(
                    egui::DragValue::new(&mut self.advanced.speed_limit_kb)
                        .range(0..=1_000_000)
                        .speed(100.0),
                );
                field_label(&mut cols[4], "Fragmentos simultáneos", palette);
                cols[4].add(
                    egui::DragValue::new(&mut self.advanced.fragment_concurrency)
                        .range(1..=16)
                        .speed(0.1),
                );
            });
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                checkbox(ui, &mut self.advanced.subtitles, "Incrustar subtítulos", palette);
                checkbox(ui, &mut self.advanced.embed_metadata, "Incrustar metadatos", palette);
                checkbox(ui, &mut self.advanced.embed_thumbnail, "Incrustar miniatura", palette);
                checkbox(ui, &mut self.advanced.embed_chapters, "Incrustar capítulos", palette);
            });
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                field_label(ui, "Idiomas de subtítulos", palette);
                ui.add_enabled(
                    self.advanced.subtitles,
                    egui::TextEdit::singleline(&mut self.advanced.subtitle_langs)
                        .hint_text("es,en")
                        .font(theme::body_font(13.5))
                        .desired_width(210.0),
                );
            });
        }
    }

    fn paint_video_thumbnail(
        &self,
        ui: &mut Ui,
        video: &VideoInfo,
        size: Vec2,
        palette: &Palette,
    ) {
        let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
        ui.painter()
            .rect_filled(rect, CornerRadius::same(16), palette.field);
        let uv = Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(1.0, 1.0));
        if let Some(thumb) = video.thumbnail.as_deref() {
            if let Some(ThumbState::Ready(texture)) = self.images.state(thumb) {
                ui.painter().image(texture.id(), rect, uv, Color32::WHITE);
                return;
            }
        }
        let art_rect = Rect::from_center_size(rect.center(), Vec2::splat(size.y * 1.12));
        ui.painter()
            .image(self.art.orb.id(), art_rect, uv, Color32::from_white_alpha(225));
        ui.painter().rect_filled(
            Rect::from_center_size(rect.center(), Vec2::new(44.0, 32.0)),
            CornerRadius::same(10),
            Color32::from_black_alpha(120),
        );
        let center = rect.center();
        ui.painter().add(egui::Shape::convex_polygon(
            vec![
                Pos2::new(center.x - 6.0, center.y - 10.0),
                Pos2::new(center.x + 11.0, center.y),
                Pos2::new(center.x - 6.0, center.y + 10.0),
            ],
            Color32::WHITE,
            Stroke::NONE,
        ));
    }

    fn enqueue_video(&mut self, video: &VideoInfo) {
        let prefs = self.core.lock().unwrap().prefs.clone();
        let kind = self.download_kind.clone();
        let max_height = if kind == "video" && self.quality_choice != "best" {
            self.quality_choice.parse::<u32>().ok()
        } else {
            None
        };
        let mut options = DownloadOptions::from_preferences(
            &prefs,
            &video.url,
            &video.title,
            &kind,
            max_height,
        );
        options.audio_format = self.audio_choice.clone();
        options.container = self.advanced.container.clone();
        options.video_codec = self.advanced.video_codec.clone();
        options.audio_quality = self.advanced.audio_quality;
        options.filename_style = self.advanced.filename_style.clone();
        options.speed_limit_kb = self.advanced.speed_limit_kb;
        options.fragment_concurrency = self.advanced.fragment_concurrency;
        options.subtitles = self.advanced.subtitles && kind == "video";
        options.subtitle_langs = self.advanced.subtitle_langs.clone();
        options.embed_metadata = self.advanced.embed_metadata;
        options.embed_thumbnail = self.advanced.embed_thumbnail;
        options.embed_chapters = self.advanced.embed_chapters;
        options.referer = if self.analysis_referer.trim().is_empty() {
            None
        } else {
            Some(self.analysis_referer.trim().to_string())
        };
        options.cookies_from = if self.cookies_from.is_empty() {
            None
        } else {
            Some(self.cookies_from.clone())
        };
        if options.container == "webm" && options.video_codec == "h264" {
            options.video_codec = "auto".into();
        }
        engine::enqueue(&self.core, options);
        self.notify(
            NoticeKind::Success,
            "Descarga añadida a la cola.",
            Some(video.title.clone()),
            Some(NoticeAction::ViewQueue),
        );
    }

    fn candidates_card(
        &mut self,
        ui: &mut Ui,
        ctx: &egui::Context,
        palette: &Palette,
        candidates: &crate::model::CandidatesResult,
    ) {
        let images: Vec<(usize, Candidate)> = candidates
            .items
            .iter()
            .enumerate()
            .filter(|(_, c)| c.kind == "image")
            .map(|(index, c)| (index, c.clone()))
            .collect();
        let others: Vec<Candidate> = candidates
            .items
            .iter()
            .filter(|c| c.kind != "image")
            .cloned()
            .collect();
        let mut enqueue_selected = false;
        let mut candidate_action: Option<(Candidate, bool)> = None;
        let page_url = candidates.page_url.clone();
        let page_host = url::Url::parse(&page_url)
            .ok()
            .and_then(|u| u.host_str().map(str::to_string))
            .unwrap_or_default();
        let heading = if !images.is_empty() {
            plural(images.len(), "foto encontrada", "fotos encontradas")
        } else if !others.is_empty() {
            plural(others.len(), "resultado encontrado", "resultados encontrados")
        } else {
            "Sin resultados".into()
        };
        theme::chrome_frame(palette, 26, 22).show(ui, |ui| {
            ui.label(
                RichText::new("GALERÍA Y MEDIOS DETECTADOS")
                    .font(theme::display_medium_font(10.5))
                    .color(palette.accent),
            );
            ui.add_space(2.0);
            ui.label(
                RichText::new(heading)
                    .font(theme::semibold_font(26.0))
                    .color(palette.text),
            );
            if !page_host.is_empty() {
                ui.label(
                    RichText::new(format!("Detectado en {page_host}"))
                        .font(theme::body_font(13.0))
                        .color(palette.muted),
                );
            }
            ui.add_space(12.0);

            if !images.is_empty() {
                let mut all_selected = images
                    .iter()
                    .all(|(idx, _)| self.selected_gallery.contains(idx));
                let mut select_all_changed = false;
                Frame::new()
                    .fill(palette.field)
                    .stroke(Stroke::new(1.0_f32, palette.line))
                    .corner_radius(CornerRadius::same(15))
                    .inner_margin(Margin::symmetric(12, 8))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            if checkbox(ui, &mut all_selected, "Seleccionar todo", palette).changed() {
                                select_all_changed = true;
                            }
                            if select_all_changed {
                                if all_selected {
                                    for (idx, _) in &images {
                                        self.selected_gallery.insert(*idx);
                                    }
                                } else {
                                    for (idx, _) in &images {
                                        self.selected_gallery.remove(idx);
                                    }
                                }
                            }
                            let selected = images
                                .iter()
                                .filter(|(idx, _)| self.selected_gallery.contains(idx))
                                .count();
                            ui.label(
                                RichText::new(format!(
                                    "{selected} {} de {}",
                                    if selected == 1 { "seleccionado" } else { "seleccionados" },
                                    images.len()
                                ))
                                .font(theme::body_font(12.5))
                                .color(palette.muted),
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if ui
                                    .add_enabled(
                                        selected > 0,
                                        egui::Button::new(
                                            RichText::new(format!("Descargar ({selected})"))
                                                .font(theme::semibold_font(13.5))
                                                .color(palette.accent_text),
                                        )
                                        .fill(palette.accent)
                                        .stroke(Stroke::new(1.0_f32, palette.accent_hover))
                                        .corner_radius(CornerRadius::same(11))
                                        .min_size(Vec2::new(130.0, 36.0)),
                                    )
                                    .clicked()
                                {
                                    enqueue_selected = true;
                                }
                            });
                        });
                    });
                ui.add_space(14.0);
                let columns = if ui.available_width() >= 900.0 {
                    5
                } else if ui.available_width() >= 720.0 {
                    4
                } else if ui.available_width() >= 540.0 {
                    3
                } else if ui.available_width() >= 360.0 {
                    2
                } else {
                    1
                };
                for chunk in images.chunks(columns) {
                    ui.with_layout(Layout::left_to_right(Align::Min), |ui| {
                        for (index, candidate) in chunk {
                        let selected = self.selected_gallery.contains(index);
                        let mut checked = selected;
                        let title = candidate
                            .title
                            .clone()
                            .unwrap_or_else(|| file_stem_label(&candidate.url));
                        Frame::new()
                            .fill(palette.card2)
                            .stroke(Stroke::new(
                                1.0_f32,
                                if selected { palette.accent } else { palette.line },
                            ))
                            .corner_radius(CornerRadius::same(18))
                            .inner_margin(Margin::same(8))
                            .show(ui, |ui| {
                                ui.vertical(|ui| {
                                    ui.set_width(158.0);
                                    ui.horizontal(|ui| {
                                        checkbox_plain(ui, &mut checked, palette);
                                        ui.label(
                                            RichText::new("FOTO")
                                                .font(theme::display_medium_font(8.5))
                                                .color(palette.accent),
                                        );
                                    });
                                    let texture_id = match self.images.state(&candidate.url) {
                                        Some(ThumbState::Ready(texture)) => Some(texture.id()),
                                        _ => None,
                                    };
                                    let response = paint_thumb(
                                        ui,
                                        texture_id,
                                        Vec2::new(152.0, 126.0),
                                        palette,
                                    );
                                    if response.clicked() {
                                        checked = !checked;
                                    }
                                    ui.add_space(4.0);
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(truncate_text(&title, 30))
                                                .font(theme::body_font(12.5))
                                                .color(palette.text2),
                                        )
                                        .truncate(),
                                    );
                                });
                            });
                        if checked != self.selected_gallery.contains(index) {
                            if checked {
                                self.selected_gallery.insert(*index);
                            } else {
                                self.selected_gallery.remove(index);
                            }
                        }
                        }
                    });
                    ui.add_space(8.0);
                }
                ui.add_space(2.0);
            }

            if !others.is_empty() {
                hline(ui, palette.line);
                ui.add_space(10.0);
                ui.label(
                    RichText::new("OTROS MEDIOS")
                        .font(theme::display_medium_font(10.5))
                        .color(palette.accent),
                );
                ui.add_space(6.0);
                for candidate in &others {
                    let title = candidate
                        .title
                        .clone()
                        .unwrap_or_else(|| file_stem_label(&candidate.url));
                    let direct = matches!(candidate.kind.as_str(), "audio" | "file");
                    Frame::new()
                        .fill(palette.card2)
                        .stroke(Stroke::new(1.0_f32, palette.line))
                        .corner_radius(CornerRadius::same(14))
                        .inner_margin(Margin::symmetric(12, 8))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(kind_label(&candidate.kind))
                                        .font(theme::display_medium_font(9.0))
                                        .color(palette.accent),
                                );
                                ui.vertical(|ui| {
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(truncate_text(&title, 55))
                                                .font(theme::semibold_font(13.5))
                                                .color(palette.text),
                                        )
                                        .truncate(),
                                    );
                                    ui.label(
                                        RichText::new(short_url(&candidate.url))
                                            .font(theme::body_font(11.5))
                                            .color(palette.muted),
                                    );
                                });
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    let label = if direct { "Descargar" } else { "Analizar" };
                                    if secondary_button(ui, label, palette).clicked() {
                                        candidate_action =
                                            Some((candidate.clone(), !direct));
                                    }
                                });
                            });
                        });
                    ui.add_space(5.0);
                }
            }
        });

        if enqueue_selected {
            let selected: Vec<(usize, Candidate)> = images
                .iter()
                .filter(|(idx, _)| self.selected_gallery.contains(idx))
                .cloned()
                .collect();
            self.enqueue_images(&selected, &page_url);
        }
        if let Some((candidate, analyze)) = candidate_action {
            if analyze {
                self.url = candidate.url.clone();
                self.start_analyze(ctx, Some(page_url.clone()));
            } else {
                self.enqueue_direct_candidate(&candidate, &page_url);
            }
        }
    }

    fn enqueue_images(&mut self, images: &[(usize, Candidate)], page_url: &str) {
        let prefs = self.core.lock().unwrap().prefs.clone();
        let count = images.len();
        for (_, candidate) in images {
            let title = candidate
                .title
                .clone()
                .unwrap_or_else(|| file_stem_label(&candidate.url));
            let mut options = DownloadOptions::from_preferences(
                &prefs,
                &candidate.url,
                &title,
                "image",
                None,
            );
            options.referer = Some(page_url.to_string());
            options.cookies_from = if self.cookies_from.is_empty() {
                None
            } else {
                Some(self.cookies_from.clone())
            };
            engine::enqueue(&self.core, options);
        }
        self.notify(
            NoticeKind::Success,
            format!("{} descarga{} añadida{} a la cola.", count, if count == 1 { "" } else { "s" }, if count == 1 { "" } else { "s" }),
            Some("El progreso aparece en Cola.".into()),
            Some(NoticeAction::ViewQueue),
        );
    }

    fn enqueue_direct_candidate(&mut self, candidate: &Candidate, page_url: &str) {
        let prefs = self.core.lock().unwrap().prefs.clone();
        let title = candidate
            .title
            .clone()
            .unwrap_or_else(|| file_stem_label(&candidate.url));
        let mut options = DownloadOptions::from_preferences(
            &prefs,
            &candidate.url,
            &title,
            "file",
            None,
        );
        options.referer = Some(page_url.to_string());
        options.cookies_from = if self.cookies_from.is_empty() {
            None
        } else {
            Some(self.cookies_from.clone())
        };
        engine::enqueue(&self.core, options);
        self.notify(
            NoticeKind::Success,
            "Descarga añadida a la cola.",
            Some(title),
            Some(NoticeAction::ViewQueue),
        );
    }

    fn queue_view(&mut self, ui: &mut Ui, ctx: &egui::Context, palette: &Palette) {
        let (jobs, downloads_dir, max_concurrent, max_jobs) = {
            let guard = self.core.lock().unwrap();
            (
                guard.jobs.clone(),
                guard.paths.downloads_dir.clone(),
                guard.max_concurrent,
                guard.max_jobs,
            )
        };
        view_heading(
            ui,
            "ACTIVIDAD",
            "Cola de descargas",
            "Tu historial se conserva al reiniciar la aplicación.",
            palette,
        );
        ui.add_space(10.0);
        let active = jobs.iter().filter(|j| j.status.is_active()).count();
        let done = jobs.iter().filter(|j| j.status == JobStatus::Done).count();
        let failed = jobs.iter().filter(|j| j.status == JobStatus::Error).count();
        let canceled = jobs.iter().filter(|j| j.status == JobStatus::Canceled).count();
        let mut clear_finished = false;
        ui.horizontal(|ui| {
            let mut bits = Vec::new();
            if active > 0 {
                bits.push(plural(active, "activa", "activas"));
            }
            if done > 0 {
                bits.push(plural(done, "lista", "listas"));
            }
            if failed > 0 {
                bits.push(format!("{failed} con error"));
            }
            if canceled > 0 {
                bits.push(plural(canceled, "cancelada", "canceladas"));
            }
            ui.label(
                RichText::new(if bits.is_empty() {
                    "Sin descargas".to_string()
                } else {
                    bits.join(" · ")
                })
                .font(theme::body_font(13.5))
                .color(palette.muted),
            );
            if active > 0 {
                badge(ui, "● En vivo", palette.success, palette);
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let terminal = done + failed + canceled;
                if ui
                    .add_enabled(
                        terminal > 0,
                        egui::Button::new(
                            RichText::new("Limpiar finalizadas")
                                .font(theme::semibold_font(12.5))
                                .color(palette.text2),
                        )
                        .fill(palette.field)
                        .stroke(Stroke::new(1.0_f32, palette.line_strong))
                        .corner_radius(CornerRadius::same(10))
                        .min_size(Vec2::new(0.0, 32.0)),
                    )
                    .clicked()
                {
                    clear_finished = true;
                }
            });
        });
        ui.add_space(8.0);
        let filters = [
            ("all", "Todas", jobs.len()),
            ("active", "Activas", active),
            ("done", "Listas", done),
            ("error", "Con error", failed),
            ("canceled", "Canceladas", canceled),
        ];
        ui.horizontal_wrapped(|ui| {
            for (value, label, count) in filters {
                if filter_button(
                    ui,
                    &format!("{label} {count}"),
                    self.queue_filter == value,
                    palette,
                )
                .clicked()
                {
                    self.queue_filter = value.into();
                }
            }
        });
        ui.add_space(6.0);
        Frame::new()
            .fill(palette.field)
            .stroke(Stroke::new(1.0_f32, palette.line_strong))
            .corner_radius(CornerRadius::same(15))
            .inner_margin(Margin::symmetric(12, 6))
            .show(ui, |ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.queue_search)
                        .hint_text("Buscar por título o archivo…")
                        .font(theme::body_font(14.0))
                        .frame(false)
                        .desired_width(f32::INFINITY),
                );
            });
        ui.add_space(12.0);

        let query = self.queue_search.trim().to_lowercase();
        let filtered: Vec<&Job> = jobs
            .iter()
            .filter(|job| {
                let matches_filter = match self.queue_filter.as_str() {
                    "active" => job.status.is_active(),
                    "done" => job.status == JobStatus::Done,
                    "error" => job.status == JobStatus::Error,
                    "canceled" => job.status == JobStatus::Canceled,
                    _ => true,
                };
                if !matches_filter {
                    return false;
                }
                if query.is_empty() {
                    return true;
                }
                let haystack = format!(
                    "{} {} {} {}",
                    job.title,
                    job.file_name.clone().unwrap_or_default(),
                    job.url,
                    job.kind
                )
                .to_lowercase();
                haystack.contains(&query)
            })
            .collect();

        if filtered.is_empty() {
            let empty_all = jobs.is_empty();
            Frame::new()
                .fill(palette.card)
                .stroke(Stroke::new(1.0_f32, palette.line_strong))
                .corner_radius(CornerRadius::same(24))
                .inner_margin(Margin::same(30))
                .show(ui, |ui| {
                    ui.vertical_centered(|ui| {
                        paint_image(ui, &self.art.brand, Vec2::splat(46.0));
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new(if empty_all {
                                "Aún no hay descargas"
                            } else {
                                "Sin resultados"
                            })
                            .font(theme::semibold_font(18.0))
                            .color(palette.text),
                        );
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new(if empty_all {
                                "Analiza un enlace y pulsa Descargar para empezar."
                            } else {
                                "Prueba con otro filtro u otra búsqueda."
                            })
                            .font(theme::body_font(13.5))
                            .color(palette.muted),
                        );
                        if empty_all {
                            ui.add_space(10.0);
                            if primary_button(ui, "Analizar un enlace", palette).clicked() {
                                self.view = View::Download;
                            }
                        }
                    });
                });
        } else {
            let mut action: Option<QueueAction> = None;
            let time = Self::time(ctx);
            let animate = self.core.lock().unwrap().prefs.animations;
            for job in filtered {
                if let Some(next) = job_card(ui, job, palette, &downloads_dir, time, animate) {
                    action = Some(next);
                }
                ui.add_space(8.0);
            }
            if let Some(action) = action {
                match action {
                    QueueAction::Cancel(id) => engine::cancel_job(&self.core, &id),
                    QueueAction::Retry(id) => {
                        if engine::retry_job(&self.core, &id).is_some() {
                            self.notify(
                                NoticeKind::Success,
                                "Descarga reañadida a la cola.",
                                None,
                                Some(NoticeAction::ViewQueue),
                            );
                        }
                    }
                    QueueAction::Remove(id) => {
                        engine::remove_job(&self.core, &id);
                    }
                    QueueAction::Copy(url) => {
                        ctx.copy_text(url);
                        self.notify(
                            NoticeKind::Success,
                            "Enlace copiado al portapapeles.",
                            None,
                            None,
                        );
                    }
                    QueueAction::Open(path) => engine::open_in_explorer(&path, false),
                    QueueAction::Reveal(path) => engine::open_in_explorer(&path, true),
                }
            }
        }
        if clear_finished {
            engine::clear_finished(&self.core);
        }
        let _ = (max_concurrent, max_jobs);
    }

    fn settings_view(&mut self, ui: &mut Ui, ctx: &egui::Context, palette: &Palette) {
        view_heading(
            ui,
            "PERSONALIZACIÓN",
            "Ajustes y preferencias",
            "Se guardan en este equipo y se aplican a los próximos análisis y descargas.",
            palette,
        );
        ui.add_space(12.0);
        let (downloads_dir, max_concurrent, max_jobs, yt_found, ff_found) = {
            let guard = self.core.lock().unwrap();
            (
                guard.paths.downloads_dir.clone(),
                guard.max_concurrent,
                guard.max_jobs,
                guard.paths.yt_dlp.is_some(),
                guard.paths.ffmpeg.is_some(),
            )
        };
        let mut draft = self.settings_draft.clone();
        ui.columns(2, |cols| {
            frame_card(&mut cols[0], "FLUJO Y VALORES POR DEFECTO", palette, |ui| {
                settings_flow(ui, &mut draft, palette);
            });
            frame_card(&mut cols[1], "VIDEO Y AUDIO", palette, |ui| {
                settings_av(ui, &mut draft, palette);
            });
        });
        if draft.container == "webm" && draft.video_codec == "h264" {
            draft.video_codec = "auto".into();
        }
        ui.add_space(14.0);
        ui.columns(2, |cols| {
            frame_card(&mut cols[0], "RENDIMIENTO Y RED", palette, |ui| {
                settings_performance(ui, &mut draft, palette);
            });
            frame_card(&mut cols[1], "INFORMACIÓN DE LA APLICACIÓN", palette, |ui| {
                settings_info(
                    ui,
                    palette,
                    &downloads_dir,
                    max_concurrent,
                    max_jobs,
                    yt_found,
                    ff_found,
                );
            });
        });
        self.settings_draft = draft;
        ui.add_space(14.0);
        let mut save = false;
        let mut reset = false;
        ui.horizontal(|ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if primary_button(ui, "Guardar preferencias", palette).clicked() {
                    save = true;
                }
                if ghost_button(ui, "Restablecer valores", palette).clicked() {
                    reset = true;
                }
            });
        });
        if reset {
            self.settings_draft = Preferences::default();
            self.save_preferences(ctx, Preferences::default());
        } else if save {
            let prefs = self.settings_draft.clone().sanitized();
            self.save_preferences(ctx, prefs);
        }

        ui.add_space(18.0);
        let qr_texture = self.art.support_qr.clone();
        let mut support_action = SupportAction::None;
        ui.columns(2, |cols| {
            frame_card(&mut cols[0], "DISEÑO · STUDIO", palette, |ui| {
                studio_section(ui, palette);
            });
            frame_card(&mut cols[1], "APOYO Y AUTORÍA", palette, |ui| {
                support_action = support_section(ui, &qr_texture, palette);
            });
        });
        match support_action {
            SupportAction::None => {}
            SupportAction::OpenKofi => {
                if !engine::open_url(settings_support::KOFI_URL) {
                    self.notify(
                        NoticeKind::Error,
                        "No se pudo abrir Ko-fi en el navegador.",
                        None,
                        None,
                    );
                }
            }
            SupportAction::SaveQr => {
                match settings_support::save_support_qr(&downloads_dir) {
                    Ok(path) => self.notify(
                        NoticeKind::Success,
                        "QR de Yape guardado.",
                        Some(path.display().to_string()),
                        None,
                    ),
                    Err(error) => self.notify(
                        NoticeKind::Error,
                        "No se pudo guardar el QR de Yape.",
                        Some(error.to_string()),
                        None,
                    ),
                }
            }
            SupportAction::OpenAuthor => {
                if !engine::open_url(settings_support::AUTHOR_GITHUB_URL) {
                    self.notify(
                        NoticeKind::Error,
                        "No se pudo abrir el perfil de GitHub.",
                        None,
                        None,
                    );
                }
            }
        }

        ui.add_space(14.0);
        frame_card(ui, "RESPALDO LOCAL", palette, |ui| {
            self.backup_section(ui, ctx, palette);
        });

        ui.add_space(14.0);
        frame_card(ui, "ACTUALIZACIONES", palette, |ui| {
            self.update_section(ui, ctx, palette);
        });
    }

    fn backup_section(&mut self, ui: &mut Ui, ctx: &egui::Context, palette: &Palette) {
        let (downloads_dir, active, total) = {
            let guard = self.core.lock().unwrap();
            (
                guard.paths.downloads_dir.clone(),
                guard.jobs.iter().filter(|job| job.status.is_active()).count(),
                guard.jobs.len(),
            )
        };
        ui.label(
            RichText::new("Respalda tus ajustes y el historial en un único archivo dentro de la carpeta de descargas. Restaurar el respaldo no borra los archivos descargados.")
                .font(theme::body_font(12.5))
                .color(palette.text2),
        );
        ui.add_space(4.0);
        ui.label(
            RichText::new(format!(
                "Carpeta de respaldos: {} · {total} trabajos en el historial actual.",
                downloads_dir.display()
            ))
            .font(theme::body_font(11.5))
            .color(palette.muted),
        );
        if active > 0 {
            ui.label(
                RichText::new("Hay descargas activas. Puedes exportar, pero espera a que terminen antes de importar un respaldo.")
                    .font(theme::body_font(12.0))
                    .color(palette.warn),
            );
        }
        ui.add_space(8.0);
        let mut export = false;
        let mut import = false;
        ui.horizontal_wrapped(|ui| {
            if primary_button(ui, "Exportar respaldo", palette).clicked() {
                export = true;
            }
            if ghost_button(ui, "Importar último respaldo", palette).clicked() {
                import = true;
            }
        });
        if export {
            self.export_backup();
        } else if import {
            self.import_backup(ctx);
        }
    }

    fn export_backup(&mut self) {
        let result = {
            let guard = self.core.lock().unwrap();
            crate::store::export_backup(&guard.paths, &guard.prefs, &guard.jobs)
        };
        match result {
            Ok(path) => self.notify(
                NoticeKind::Success,
                "Respaldo local exportado.",
                Some(path.display().to_string()),
                None,
            ),
            Err(error) => self.notify(
                NoticeKind::Error,
                "No se pudo exportar el respaldo.",
                Some(error),
                None,
            ),
        }
    }

    fn import_backup(&mut self, ctx: &egui::Context) {
        let (downloads, active, previous_autostart, previous_hidden) = {
            let guard = self.core.lock().unwrap();
            (
                guard.paths.downloads_dir.clone(),
                guard.jobs.iter().filter(|job| job.status.is_active()).count(),
                guard.prefs.autostart,
                guard.prefs.start_hidden,
            )
        };
        if active > 0 {
            self.notify(
                NoticeKind::Error,
                "No se puede importar mientras hay descargas activas.",
                Some("Espera a que terminen o cancélalas; después vuelve a intentarlo.".into()),
                None,
            );
            return;
        }
        let backup = match crate::store::import_latest_backup(&downloads) {
            Ok(backup) => backup,
            Err(error) => {
                self.notify(
                    NoticeKind::Error,
                    "No se pudo importar el respaldo.",
                    Some(error),
                    None,
                );
                return;
            }
        };
        let autostart_changed = backup.preferences.autostart != previous_autostart
            || backup.preferences.start_hidden != previous_hidden;
        if autostart_changed {
            if let Err(error) = crate::autostart::set_autostart(
                backup.preferences.autostart,
                backup.preferences.start_hidden,
            ) {
                self.notify(
                    NoticeKind::Error,
                    "No se pudo aplicar el inicio automático del respaldo.",
                    Some(error),
                    None,
                );
                return;
            }
        }
        let preference_result = {
            let mut guard = self.core.lock().unwrap();
            guard.set_preferences(backup.preferences.clone())
        };
        if let Err(error) = preference_result {
            if autostart_changed {
                let _ = crate::autostart::set_autostart(previous_autostart, previous_hidden);
            }
            self.notify(
                NoticeKind::Error,
                "No se pudo guardar el respaldo importado.",
                Some(error),
                None,
            );
            return;
        }
        let restored_jobs = backup.jobs.len();
        {
            let mut guard = self.core.lock().unwrap();
            guard.jobs = backup.jobs;
            guard.persist_jobs();
            guard.notify();
        }
        self.settings_draft = backup.preferences.clone();
        StudioProvider::apply_theme(ctx, &backup.preferences.theme);
        self.queue_filter = "all".into();
        self.queue_search.clear();
        self.notify(
            NoticeKind::Success,
            format!("Respaldo importado: {restored_jobs} trabajos en el historial."),
            Some("Los ajustes ya están aplicados. Los archivos descargados no se han modificado.".into()),
            None,
        );
        ctx.request_repaint();
    }

    fn update_section(&mut self, ui: &mut Ui, ctx: &egui::Context, palette: &Palette) {
        let state = self.update_state.clone();
        let time = Self::time(ctx);
        let animate = self.core.lock().unwrap().prefs.animations;
        let mut check_now = false;
        let mut download: Option<UpdateManifest> = None;
        let mut install: Option<PathBuf> = None;
        let mut open_release = false;

        ui.horizontal_wrapped(|ui| {
            chip_ui(ui, &format!("ORBIS v{}", env!("CARGO_PKG_VERSION")), palette);
            ui.label(
                RichText::new("Actualizador integrado · descarga verificada por SHA-256")
                    .font(theme::body_font(12.0))
                    .color(palette.muted),
            );
        });
        ui.add_space(8.0);
        match state {
            UpdateUiState::Idle => {
                ui.label(
                    RichText::new("Comprueba si hay una versión nueva de ORBIS. La descarga solo se inicia si tú lo pides.")
                        .font(theme::body_font(13.0))
                        .color(palette.text2),
                );
                ui.add_space(6.0);
                if primary_button(ui, "Buscar actualización", palette).clicked() {
                    check_now = true;
                }
            }
            UpdateUiState::Checking => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(
                        RichText::new("Buscando una versión nueva de ORBIS…")
                            .font(theme::body_font(13.0))
                            .color(palette.text2),
                    );
                });
            }
            UpdateUiState::UpToDate { current, latest } => {
                ui.label(
                    RichText::new(format!("Estás en la última versión publicada: v{latest}."))
                        .font(theme::semibold_font(13.5))
                        .color(palette.success),
                );
                ui.label(
                    RichText::new(format!("Versión instalada: v{current}."))
                        .font(theme::body_font(12.0))
                        .color(palette.muted),
                );
                ui.add_space(4.0);
                if secondary_button(ui, "Comprobar de nuevo", palette).clicked() {
                    check_now = true;
                }
            }
            UpdateUiState::Available(manifest) => {
                ui.label(
                    RichText::new(format!("Nueva versión disponible: v{}.", manifest.version))
                        .font(theme::semibold_font(14.0))
                        .color(palette.accent),
                );
                if !manifest.notes.trim().is_empty() {
                    ui.add(
                        egui::Label::new(
                            RichText::new(manifest.notes.clone())
                                .font(theme::body_font(12.5))
                                .color(palette.text2),
                        )
                        .wrap(),
                    );
                }
                ui.add_space(5.0);
                if primary_button(ui, "Descargar actualización", palette).clicked() {
                    download = Some(manifest.clone());
                }
                if ghost_button(ui, "Ver release en GitHub", palette).clicked() {
                    open_release = true;
                }
            }
            UpdateUiState::Downloading {
                manifest,
                received,
                total,
            } => {
                ui.label(
                    RichText::new(format!(
                        "Descargando ORBIS v{}… {} / {}",
                        manifest.version,
                        human_size(received),
                        human_size(total)
                    ))
                    .font(theme::body_font(13.0))
                    .color(palette.text2),
                );
                ui.add_space(5.0);
                let percent = if total > 0 {
                    received as f32 / total as f32 * 100.0
                } else {
                    0.0
                };
                paint_progress_bar(ui, percent, true, false, palette, time, animate);
                ui.add_space(3.0);
                ui.label(
                    RichText::new("Al terminar se comprobará el SHA-256 antes de ofrecerte instalarla.")
                        .font(theme::body_font(11.5))
                        .color(palette.muted),
                );
            }
            UpdateUiState::Downloaded { manifest, path } => {
                ui.label(
                    RichText::new(format!(
                        "ORBIS v{} está descargada y verificada por SHA-256.",
                        manifest.version
                    ))
                    .font(theme::semibold_font(13.5))
                    .color(palette.success),
                );
                ui.add(
                    egui::Label::new(
                        RichText::new(path.display().to_string())
                            .font(theme::body_font(11.5))
                            .color(palette.muted),
                    )
                    .wrap(),
                );
                ui.add_space(5.0);
                if primary_button(ui, "Instalar y reiniciar", palette).clicked() {
                    install = Some(path.clone());
                }
                if secondary_button(ui, "Abrir carpeta", palette).clicked() {
                    if let Some(parent) = path.parent() {
                        engine::open_in_explorer(parent, false);
                    }
                }
                ui.add(
                    egui::Label::new(
                        RichText::new("ORBIS se cerrará, sustituirá sus archivos portables por los de la nueva versión y volverá a abrirse. Tus ajustes y descargas no se tocan.")
                            .font(theme::body_font(11.5))
                            .color(palette.muted),
                    )
                    .wrap(),
                );
            }
            UpdateUiState::Error(error) => {
                ui.label(
                    RichText::new(format!("No se pudo completar la actualización: {error}"))
                        .font(theme::body_font(13.0))
                        .color(palette.danger),
                );
                ui.add_space(5.0);
                if secondary_button(ui, "Reintentar", palette).clicked() {
                    check_now = true;
                }
            }
        }

        if check_now {
            self.start_update_check(ctx, false);
        }
        if let Some(manifest) = download {
            self.start_update_download(ctx, manifest);
        }
        if open_release && !engine::open_url("https://github.com/eddydktslorp/ORBIS/releases/latest") {
            self.notify(
                NoticeKind::Error,
                "No se pudo abrir la release en el navegador.",
                None,
                None,
            );
        }
        if let Some(path) = install {
            let data_dir = self.core.lock().unwrap().paths.data_dir.clone();
            match updater::install_update(&path, &data_dir) {
                Ok(()) => {
                    self.release_tray();
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
                Err(error) => {
                    self.update_state = UpdateUiState::Error(error.clone());
                    self.notify(
                        NoticeKind::Error,
                        "No se pudo iniciar la instalación.",
                        Some(error),
                        None,
                    );
                }
            }
        }
    }
}

#[derive(Clone)]
enum QueueAction {
    Cancel(String),
    Retry(String),
    Remove(String),
    Copy(String),
    Open(PathBuf),
    Reveal(PathBuf),
}

fn view_heading(ui: &mut Ui, eyebrow: &str, title: &str, subtitle: &str, palette: &Palette) {
    ui.add_space(20.0);
    ui.label(
        RichText::new(eyebrow)
            .font(theme::display_medium_font(10.5))
            .color(palette.accent),
    );
    ui.add_space(2.0);
    ui.label(
        RichText::new(title)
            .font(theme::display_medium_font(27.0))
            .color(palette.text),
    );
    ui.add_space(2.0);
    ui.label(
        RichText::new(subtitle)
            .font(theme::body_font(13.5))
            .color(palette.muted),
    );
}

fn plural(n: usize, singular: &str, plural: &str) -> String {
    format!("{n} {}", if n == 1 { singular } else { plural })
}

fn badge(ui: &mut Ui, label: &str, color: Color32, palette: &Palette) -> egui::Response {
    Frame::new()
        .fill(Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 26))
        .stroke(Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 80)))
        .corner_radius(CornerRadius::same(9))
        .inner_margin(Margin::symmetric(8, 3))
        .show(ui, |ui| {
            ui.label(
                RichText::new(label)
                    .font(theme::semibold_font(11.0))
                    .color(color)
                    .strong(),
            );
            let _ = palette;
        })
        .response
}

fn paint_progress_bar(
    ui: &mut Ui,
    percent: f32,
    active: bool,
    done: bool,
    palette: &Palette,
    time: f32,
    animate: bool,
) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 8.0), Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(4), palette.track);
    let progress = if done { 100.0 } else { percent.clamp(0.0, 100.0) };
    let color = if done { palette.success } else { palette.accent };
    if progress > 0.4 {
        let fill = Rect::from_min_size(
            rect.min,
            Vec2::new(rect.width() * progress / 100.0, rect.height()),
        );
        painter.rect_filled(fill, CornerRadius::same(4), color);
    } else if active && animate {
        let phase = (time * 0.32).fract();
        let width = rect.width() * 0.26;
        let left = rect.left() - width + phase * (rect.width() + width);
        let segment = Rect::from_min_size(
            Pos2::new(left, rect.top()),
            Vec2::new(width, rect.height()),
        )
        .intersect(rect);
        if segment.is_positive() {
            painter.rect_filled(segment, CornerRadius::same(4), color);
        }
    } else if active {
        painter.rect_filled(
            Rect::from_min_size(rect.min, Vec2::new(rect.width() * 0.18, rect.height())),
            CornerRadius::same(4),
            color,
        );
    }
}

fn filter_button(ui: &mut Ui, label: &str, selected: bool, palette: &Palette) -> egui::Response {
    ui.add(
        egui::Button::new(
            RichText::new(label)
                .font(theme::semibold_font(12.5))
                .color(if selected { palette.accent } else { palette.text2 }),
        )
        .fill(if selected {
            palette.accent_soft
        } else {
            Color32::TRANSPARENT
        })
        .stroke(Stroke::new(
            1.0_f32,
            if selected { palette.accent } else { palette.line },
        ))
        .corner_radius(CornerRadius::same(16))
        .min_size(Vec2::new(0.0, 32.0)),
    )
}

fn inline_warning(ui: &mut Ui, palette: &Palette, title: &str, detail: &str) {
    Frame::new()
        .fill(Color32::from_rgba_unmultiplied(
            palette.warn.r(),
            palette.warn.g(),
            palette.warn.b(),
            20,
        ))
        .stroke(Stroke::new(1.0_f32, palette.warn))
        .corner_radius(CornerRadius::same(16))
        .inner_margin(Margin::same(14))
        .show(ui, |ui| {
            ui.label(
                RichText::new(title)
                    .font(theme::semibold_font(13.5))
                    .color(palette.warn),
            );
            ui.add(
                egui::Label::new(
                    RichText::new(detail)
                        .font(theme::body_font(12.5))
                        .color(palette.muted),
                )
                .wrap(),
            );
        });
}

fn inline_error(ui: &mut Ui, palette: &Palette, error: &JobError) {
    Frame::new()
        .fill(Color32::from_rgba_unmultiplied(
            palette.danger.r(),
            palette.danger.g(),
            palette.danger.b(),
            22,
        ))
        .stroke(Stroke::new(1.0_f32, palette.danger))
        .corner_radius(CornerRadius::same(16))
        .inner_margin(Margin::same(15))
        .show(ui, |ui| {
            ui.label(
                RichText::new("No se pudo analizar el enlace.")
                    .font(theme::semibold_font(14.0))
                    .color(palette.danger),
            );
            ui.add(
                egui::Label::new(
                    RichText::new(&error.message)
                        .font(theme::body_font(13.5))
                        .color(palette.text),
                )
                .wrap(),
            );
            if !error.hint.is_empty() {
                ui.add(
                    egui::Label::new(
                        RichText::new(&error.hint)
                            .font(theme::body_font(12.5))
                            .color(palette.muted),
                    )
                    .wrap(),
                );
            }
        });
}

fn combo_owned(
    ui: &mut Ui,
    id: &str,
    current: &mut String,
    options: &[(String, String)],
    width: f32,
) {
    let selected = options
        .iter()
        .find(|(value, _)| value == current)
        .map(|(_, label)| label.clone())
        .unwrap_or_else(|| current.clone());
    egui::ComboBox::from_id_salt(id)
        .width(width)
        .selected_text(RichText::new(selected).font(theme::body_font(14.0)))
        .show_ui(ui, |ui| {
            ui.set_min_width(width);
            for (value, label) in options {
                ui.selectable_value(current, value.clone(), label);
            }
        });
}

fn paint_thumb(
    ui: &mut Ui,
    texture_id: Option<egui::TextureId>,
    size: Vec2,
    palette: &Palette,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    ui.painter()
        .rect_filled(rect, CornerRadius::same(12), palette.field);
    if let Some(id) = texture_id {
        ui.painter().image(
            id,
            rect,
            Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(1.0, 1.0)),
            Color32::WHITE,
        );
    } else {
        ui.painter().text(
            rect.center(),
            Align2::CENTER_CENTER,
            "FOTO",
            FontId::new(12.0, egui::FontFamily::Name("display600".into())),
            palette.muted,
        );
    }
    response
}

fn paint_sparkle(painter: &egui::Painter, center: Pos2, radius: f32, alpha: f32) {
    let inner = radius * 0.2;
    let points = vec![
        Pos2::new(center.x, center.y - radius),
        Pos2::new(center.x + inner, center.y - inner),
        Pos2::new(center.x + radius, center.y),
        Pos2::new(center.x + inner, center.y + inner),
        Pos2::new(center.x, center.y + radius),
        Pos2::new(center.x - inner, center.y + inner),
        Pos2::new(center.x - radius, center.y),
        Pos2::new(center.x - inner, center.y - inner),
    ];
    let glow = vec![
        Pos2::new(center.x, center.y - radius * 2.3),
        Pos2::new(center.x + inner * 2.0, center.y - inner * 2.0),
        Pos2::new(center.x + radius * 2.3, center.y),
        Pos2::new(center.x + inner * 2.0, center.y + inner * 2.0),
        Pos2::new(center.x, center.y + radius * 2.3),
        Pos2::new(center.x - inner * 2.0, center.y + inner * 2.0),
        Pos2::new(center.x - radius * 2.3, center.y),
        Pos2::new(center.x - inner * 2.0, center.y - inner * 2.0),
    ];
    painter.add(egui::Shape::convex_polygon(
        glow,
        Color32::from_white_alpha((alpha * 18.0) as u8),
        Stroke::NONE,
    ));
    painter.add(egui::Shape::convex_polygon(
        points,
        Color32::from_white_alpha((alpha * 235.0).min(255.0) as u8),
        Stroke::NONE,
    ));
}

fn frame_card(ui: &mut Ui, title: &str, palette: &Palette, add_contents: impl FnOnce(&mut Ui)) {
    theme::chrome_frame(palette, 22, 18).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(
            RichText::new(title)
                .font(theme::display_medium_font(10.0))
                .color(palette.accent),
        );
        ui.add_space(8.0);
        add_contents(ui);
    });
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SupportAction {
    None,
    OpenKofi,
    SaveQr,
    OpenAuthor,
}

fn studio_swatch(ui: &mut Ui, label: &str, color: Color32, palette: &Palette) {
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
        ui.painter().rect_filled(rect, CornerRadius::same(4), color);
        ui.painter().rect_stroke(
            rect,
            CornerRadius::same(4),
            Stroke::new(1.0_f32, palette.line_strong),
            egui::StrokeKind::Inside,
        );
        ui.label(
            RichText::new(label)
                .font(theme::body_font(12.0))
                .color(palette.text2),
        );
    });
}

fn studio_section(ui: &mut Ui, palette: &Palette) {
    let tokens = StudioProvider::tokens(palette.dark);
    ui.horizontal_wrapped(|ui| {
        ui.label(
            RichText::new(format!("{} {}", StudioProvider::NAME, StudioProvider::VERSION))
                .font(theme::display_medium_font(12.0))
                .color(palette.accent),
        );
        chip_ui(ui, "Sistema de diseño nativo", palette);
    });
    ui.add_space(5.0);
    ui.add(
        egui::Label::new(
            RichText::new(
                "Diseño propio de ORBIS: cromo líquido, cobalto y tinta. La interfaz nativa consume los tokens de Studio mediante StudioProvider.",
            )
            .font(theme::body_font(12.5))
            .color(palette.text2),
        )
        .wrap(),
    );
    ui.add_space(10.0);
    ui.horizontal_wrapped(|ui| {
        studio_swatch(ui, "Cobalto", tokens.accent, palette);
        studio_swatch(ui, "Cromo", tokens.chrome_hi, palette);
        studio_swatch(ui, "Tinta", tokens.bg, palette);
        studio_swatch(ui, "Cielo", tokens.text2, palette);
    });
    ui.add_space(7.0);
    ui.label(
        RichText::new("Tokens: --studio-accent · --studio-radius-card · --studio-space")
            .font(theme::body_font(11.5))
            .color(palette.muted),
    )
    .on_hover_text(StudioProvider::TOKENS);
}

fn support_section(ui: &mut Ui, qr: &TextureHandle, palette: &Palette) -> SupportAction {
    let mut action = SupportAction::None;
    ui.horizontal_top(|ui| {
        Frame::new()
            .fill(Color32::WHITE)
            .corner_radius(CornerRadius::same(12))
            .inner_margin(Margin::same(7))
            .show(ui, |ui| {
                ui.add(egui::Image::new(qr).fit_to_exact_size(Vec2::splat(116.0)))
                    .on_hover_text(format!(
                        "QR de apoyo · fuente: {}",
                        settings_support::QR_SOURCE_URL
                    ));
            });
        ui.add_space(14.0);
        ui.vertical(|ui| {
            ui.label(
                RichText::new("Apoya el proyecto")
                    .font(theme::semibold_font(16.0))
                    .color(palette.text),
            );
            ui.add(
                egui::Label::new(
                    RichText::new("Si ORBIS te ahorra tiempo, puedes invitarme un café en Ko-fi o escanear el QR de Yape desde tu teléfono.")
                        .font(theme::body_font(12.5))
                        .color(palette.text2),
                )
                .wrap(),
            );
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                if primary_button(ui, "Apoyar en Ko-fi", palette).clicked() {
                    action = SupportAction::OpenKofi;
                }
                if secondary_button(ui, "Descargar QR de Yape", palette).clicked() {
                    action = SupportAction::SaveQr;
                }
            });
            ui.add_space(2.0);
            ui.horizontal_wrapped(|ui| {
                if ghost_button(ui, "Por eddydktslorp", palette).clicked() {
                    action = SupportAction::OpenAuthor;
                }
                ui.label(
                    RichText::new("Perfil y código en GitHub")
                        .font(theme::body_font(11.5))
                        .color(palette.muted),
                );
            });
        });
    });
    action
}

fn settings_flow(ui: &mut Ui, prefs: &mut Preferences, palette: &Palette) {
    field_label(ui, "Tema de la interfaz", palette);
    combo_box(ui, "pref-theme", &mut prefs.theme, THEMES, ui.available_width(), palette);
    field_label(ui, "Tipo de descarga preferido", palette);
    let kinds = [("video", "Video"), ("audio", "Solo audio")];
    combo_box(ui, "pref-kind", &mut prefs.kind, &kinds, ui.available_width(), palette);
    field_label(ui, "Calidad de video preferida", palette);
    let quality_owned: Vec<(String, String)> = QUALITIES
        .iter()
        .map(|value| {
            let label = if *value == "best" {
                "Mejor disponible".to_string()
            } else {
                format!("{value}p")
            };
            ((*value).to_string(), label)
        })
        .collect();
    combo_owned(
        ui,
        "pref-quality",
        &mut prefs.quality,
        &quality_owned,
        ui.available_width(),
    );
    field_label(ui, "Formato de audio preferido", palette);
    combo_box(
        ui,
        "pref-audio-format",
        &mut prefs.audio_format,
        AUDIO_FORMATS,
        ui.available_width(),
        palette,
    );
    field_label(ui, "Elementos de lista a analizar", palette);
    ui.add(egui::DragValue::new(&mut prefs.playlist_items).range(1..=100));
    ui.add_space(4.0);
    checkbox(ui, &mut prefs.auto_analyze_on_paste, "Analizar automáticamente al pegar", palette);
    checkbox(ui, &mut prefs.notifications, "Avisos al terminar una descarga", palette);
    checkbox(ui, &mut prefs.autostart, "Iniciar con Windows", palette);
    if checkbox(
        ui,
        &mut prefs.start_hidden,
        "Al iniciar con Windows, abrir en la bandeja",
        palette,
    )
    .changed()
        && prefs.start_hidden
    {
        prefs.autostart = true;
    }
    ui.add(
        egui::Label::new(
            RichText::new("ORBIS puede iniciar con Windows en tu sesión. Es opcional y se desactiva aquí mismo. El icono de la bandeja permite ocultar o recuperar la ventana; al salir se cancelan las descargas activas y no queda ningún proceso oculto.")
                .font(theme::body_font(11.5))
                .color(palette.muted),
        )
        .wrap(),
    );
}

fn settings_av(ui: &mut Ui, prefs: &mut Preferences, palette: &Palette) {
    field_label(ui, "Contenedor de video", palette);
    combo_box(
        ui,
        "pref-container",
        &mut prefs.container,
        CONTAINERS,
        ui.available_width(),
        palette,
    );
    field_label(ui, "Códec de video preferido", palette);
    let codecs: Vec<(&str, &str)> = VIDEO_CODECS
        .iter()
        .copied()
        .filter(|(value, _)| !(prefs.container == "webm" && *value == "h264"))
        .collect();
    combo_box(
        ui,
        "pref-video-codec",
        &mut prefs.video_codec,
        &codecs,
        ui.available_width(),
        palette,
    );
    field_label(ui, "Calidad de conversión de audio (0–10)", palette);
    ui.add(egui::DragValue::new(&mut prefs.audio_quality).range(0..=10));
    field_label(ui, "Estilo de nombre de archivo", palette);
    combo_box(
        ui,
        "pref-filename-style",
        &mut prefs.filename_style,
        FILENAME_STYLES,
        ui.available_width(),
        palette,
    );
    ui.add_space(5.0);
    checkbox(ui, &mut prefs.subtitles, "Incrustar subtítulos", palette);
    ui.horizontal(|ui| {
        field_label(ui, "Idiomas de subtítulos", palette);
        ui.add_enabled(
            prefs.subtitles,
            egui::TextEdit::singleline(&mut prefs.subtitle_langs)
                .hint_text("es,en")
                .font(theme::body_font(13.5))
                .desired_width(150.0),
        );
    });
    checkbox(ui, &mut prefs.embed_metadata, "Incrustar metadatos", palette);
    checkbox(ui, &mut prefs.embed_thumbnail, "Incrustar miniatura", palette);
    checkbox(ui, &mut prefs.embed_chapters, "Incrustar capítulos", palette);
}

fn settings_performance(ui: &mut Ui, prefs: &mut Preferences, palette: &Palette) {
    field_label(ui, "Velocidad máxima (KB/s; 0 = sin límite)", palette);
    ui.add(
        egui::DragValue::new(&mut prefs.speed_limit_kb)
            .range(0..=1_000_000)
            .speed(100.0),
    );
    field_label(ui, "Fragmentos simultáneos en HLS/DASH", palette);
    ui.add(egui::DragValue::new(&mut prefs.fragment_concurrency).range(1..=16));
    ui.add_space(5.0);
    checkbox(ui, &mut prefs.animations, "Animar la interfaz", palette);
    ui.add_space(6.0);
    ui.add(
        egui::Label::new(
            RichText::new("La interfaz nativa usa GPU solo para animaciones suaves basadas en tiempo; esta opción las desactiva si prefieres una ventana completamente estática.")
                .font(theme::body_font(12.5))
                .color(palette.muted),
        )
        .wrap(),
    );
}

fn info_row(ui: &mut Ui, label: &str, value: &str, palette: &Palette) {
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(label)
                .font(theme::body_font(12.5))
                .color(palette.muted),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.add(
                egui::Label::new(
                    RichText::new(value)
                        .font(theme::semibold_font(12.5))
                        .color(palette.text2),
                )
                .wrap(),
            );
        });
    });
}

fn settings_info(
    ui: &mut Ui,
    palette: &Palette,
    downloads_dir: &std::path::Path,
    max_concurrent: usize,
    max_jobs: usize,
    yt_found: bool,
    ff_found: bool,
) {
    info_row(ui, "Versión", env!("CARGO_PKG_VERSION"), palette);
    info_row(ui, "Carpeta de descargas", &downloads_dir.display().to_string(), palette);
    info_row(ui, "Descargas simultáneas", &max_concurrent.to_string(), palette);
    info_row(ui, "Trabajos máximos en historial", &max_jobs.to_string(), palette);
    info_row(ui, "Historial conservado", "7 días", palette);
    info_row(ui, "yt-dlp", if yt_found { "Disponible" } else { "No encontrado" }, palette);
    info_row(ui, "ffmpeg", if ff_found { "Disponible" } else { "No encontrado" }, palette);
    ui.add_space(4.0);
    ui.label(
        RichText::new("Aplicación nativa Windows: no usa navegador, WebView ni Electron. yt-dlp y ffmpeg son herramientas externas para el trabajo de red y conversión.")
            .font(theme::body_font(12.0))
            .color(palette.muted),
    );
}

fn job_card(
    ui: &mut Ui,
    job: &Job,
    palette: &Palette,
    downloads_dir: &std::path::Path,
    time: f32,
    animate: bool,
) -> Option<QueueAction> {
    let file_path = job
        .file_name
        .as_ref()
        .map(|name| downloads_dir.join(name))
        .filter(|path| path.is_file());
    let mut action: Option<QueueAction> = None;
    Frame::new()
        .fill(palette.card)
        .stroke(Stroke::new(1.0_f32, palette.card_stroke))
        .corner_radius(CornerRadius::same(21))
        .inner_margin(Margin::same(16))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                badge(ui, kind_label(&job.kind), palette.accent, palette);
                ui.add_space(2.0);
                ui.add(
                    egui::Label::new(
                        RichText::new(&job.title)
                            .font(theme::semibold_font(16.5))
                            .color(palette.text),
                    )
                    .truncate(),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let color = match job.status {
                        JobStatus::Done => palette.success,
                        JobStatus::Error => palette.danger,
                        JobStatus::Canceled => palette.warn,
                        JobStatus::Running => palette.accent,
                        JobStatus::Queued => palette.muted,
                    };
                    badge(ui, job.status.label(), color, palette);
                });
            });

            if !matches!(job.status, JobStatus::Error | JobStatus::Canceled) {
                ui.add_space(9.0);
                paint_progress_bar(
                    ui,
                    job.progress,
                    matches!(job.status, JobStatus::Running | JobStatus::Queued),
                    job.status == JobStatus::Done,
                    palette,
                    time,
                    animate,
                );
            }
            ui.add_space(7.0);
            let state_color = match job.status {
                JobStatus::Done => palette.success,
                JobStatus::Error => palette.danger,
                JobStatus::Canceled => palette.warn,
                _ => palette.accent,
            };
            let mut extra_parts: Vec<String> = Vec::new();
            if job.status == JobStatus::Running {
                if matches!(job.total, Some(total) if total > 0) {
                    extra_parts.push(format!(
                        "{} / {}",
                        human_size(job.downloaded),
                        human_size(job.total.unwrap_or(0))
                    ));
                } else if job.downloaded > 0 {
                    extra_parts.push(human_size(job.downloaded));
                }
                if let Some(speed) = job.speed.filter(|s| *s > 0) {
                    extra_parts.push(format!("{}/s", human_size(speed)));
                }
                if let Some(eta) = job.eta {
                    extra_parts.push(format!("ETA {}", eta_text(eta)));
                }
            } else if job.status == JobStatus::Done {
                if let Some(name) = &job.file_name {
                    extra_parts.push(name.clone());
                }
                if let Some(size) = job.file_size {
                    extra_parts.push(human_size(size));
                }
            } else if let Some(error) = &job.error {
                extra_parts.push(truncate_text(&error.message, 90));
            }
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(job.status.label())
                        .font(theme::semibold_font(13.0))
                        .color(state_color),
                );
                if !extra_parts.is_empty() {
                    ui.label(
                        RichText::new(extra_parts.join(" · "))
                            .font(theme::body_font(12.5))
                            .color(palette.muted),
                    );
                }
            });
            if job.status == JobStatus::Error {
                if let Some(error) = &job.error {
                    if !error.hint.is_empty() {
                        ui.add(
                            egui::Label::new(
                                RichText::new(&error.hint)
                                    .font(theme::body_font(12.5))
                                    .color(palette.muted),
                            )
                            .wrap(),
                        );
                    }
                }
            }
            if job.status == JobStatus::Done && file_path.is_none() {
                ui.label(
                    RichText::new("El archivo ya no está en la carpeta de descargas.")
                        .font(theme::body_font(12.5))
                        .color(palette.warn),
                );
            }
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                if job.status.is_active() {
                    let label = if job.canceling { "Cancelando…" } else { "Cancelar" };
                    if ui
                        .add_enabled(
                            !job.canceling,
                            egui::Button::new(
                                RichText::new(label)
                                    .font(theme::semibold_font(13.0))
                                    .color(palette.text2),
                            )
                            .fill(palette.field)
                            .stroke(Stroke::new(1.0_f32, palette.line_strong))
                            .corner_radius(CornerRadius::same(10))
                            .min_size(Vec2::new(90.0, 34.0)),
                        )
                        .clicked()
                    {
                        action = Some(QueueAction::Cancel(job.id.clone()));
                    }
                } else if job.status == JobStatus::Done {
                    if let Some(path) = &file_path {
                        if primary_button(ui, "Abrir archivo", palette).clicked() {
                            action = Some(QueueAction::Open(path.clone()));
                        }
                        if secondary_button(ui, "Mostrar en Explorer", palette).clicked() {
                            action = Some(QueueAction::Reveal(path.clone()));
                        }
                    }
                } else if secondary_button(ui, "Reintentar", palette).clicked() {
                    action = Some(QueueAction::Retry(job.id.clone()));
                }
                if ghost_button(ui, "Copiar enlace", palette).clicked() {
                    action = Some(QueueAction::Copy(job.url.clone()));
                }
                if job.status.is_terminal() && ghost_button(ui, "Quitar del historial", palette).clicked()
                {
                    action = Some(QueueAction::Remove(job.id.clone()));
                }
            });
        });
    action
}
