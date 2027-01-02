use serde::{Deserialize, Serialize};
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

pub const QUALITIES: &[&str] = &["best", "4320", "2160", "1440", "1080", "720", "480", "360", "240"];
pub const AUDIO_FORMATS: &[(&str, &str)] = &[
    ("mp3", "MP3 (compatible con todo)"),
    ("m4a", "M4A (AAC)"),
    ("opus", "Opus (más ligero)"),
    ("flac", "FLAC (sin pérdida)"),
    ("wav", "WAV (sin comprimir)"),
    ("vorbis", "Vorbis (OGG)"),
    ("alac", "ALAC (M4A sin pérdida)"),
    ("original", "Original (sin convertir)"),
];
pub const CONTAINERS: &[(&str, &str)] = &[
    ("auto", "Automático (MP4)"),
    ("mp4", "MP4"),
    ("webm", "WebM"),
    ("mkv", "MKV"),
    ("mov", "MOV (QuickTime)"),
    ("avi", "AVI (clásico)"),
];
pub const VIDEO_CODECS: &[(&str, &str)] = &[
    ("auto", "Automático"),
    ("h264", "H.264"),
    ("vp9", "VP9"),
    ("av1", "AV1"),
];
pub const FILENAME_STYLES: &[(&str, &str)] = &[
    ("title_id", "Título [id][formato]"),
    ("id_title", "id - Título [formato]"),
    ("channel_title", "Canal - Título [id][formato]"),
];
pub const COOKIE_BROWSERS: &[(&str, &str)] = &[
    ("", "No usar cookies"),
    ("chrome", "Chrome"),
    ("edge", "Edge"),
    ("firefox", "Firefox"),
    ("brave", "Brave"),
    ("chromium", "Chromium"),
];
pub const THEMES: &[(&str, &str)] = &[
    ("system", "Seguir al sistema"),
    ("light", "Claro"),
    ("dark", "Oscuro"),
];

pub fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn choose(value: String, allowed: &[&str], fallback: &str) -> String {
    if allowed.iter().any(|item| *item == value) {
        value
    } else {
        fallback.to_string()
    }
}

fn normalize_langs(raw: &str) -> String {
    let mut result: Vec<String> = Vec::new();
    for part in raw.split(',') {
        let code = part.trim().to_ascii_lowercase();
        if code.is_empty() || code.len() > 12 {
            continue;
        }
        if !code
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        {
            continue;
        }
        if !result.contains(&code) {
            result.push(code);
        }
    }
    if result.is_empty() {
        "es,en".to_string()
    } else {
        result.join(",")
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct Preferences {
    pub theme: String,
    pub kind: String,
    pub quality: String,
    pub audio_format: String,
    pub container: String,
    pub video_codec: String,
    pub audio_quality: u8,
    pub filename_style: String,
    pub subtitles: bool,
    pub subtitle_langs: String,
    pub embed_metadata: bool,
    pub embed_thumbnail: bool,
    pub embed_chapters: bool,
    pub speed_limit_kb: u32,
    pub fragment_concurrency: u8,
    pub playlist_items: u8,
    pub auto_analyze_on_paste: bool,
    pub notifications: bool,
    pub animations: bool,
    pub autostart: bool,
    pub start_hidden: bool,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            theme: "system".into(),
            kind: "video".into(),
            quality: "best".into(),
            audio_format: "mp3".into(),
            container: "auto".into(),
            video_codec: "auto".into(),
            audio_quality: 0,
            filename_style: "title_id".into(),
            subtitles: false,
            subtitle_langs: "es,en".into(),
            embed_metadata: false,
            embed_thumbnail: false,
            embed_chapters: false,
            speed_limit_kb: 0,
            fragment_concurrency: 4,
            playlist_items: 50,
            auto_analyze_on_paste: false,
            notifications: true,
            animations: true,
            autostart: false,
            start_hidden: false,
        }
    }
}

impl Preferences {
    pub fn sanitized(mut self) -> Self {
        self.theme = choose(self.theme, &["system", "light", "dark"], "system");
        self.kind = choose(self.kind, &["video", "audio"], "video");
        self.quality = choose(
            self.quality,
            &["best", "4320", "2160", "1440", "1080", "720", "480", "360", "240"],
            "best",
        );
        self.audio_format = choose(
            self.audio_format,
            &["mp3", "m4a", "opus", "flac", "wav", "vorbis", "alac", "original"],
            "mp3",
        );
        self.container = choose(
            self.container,
            &["auto", "mp4", "webm", "mkv", "mov", "avi"],
            "auto",
        );
        self.video_codec = choose(self.video_codec, &["auto", "h264", "vp9", "av1"], "auto");
        self.filename_style = choose(
            self.filename_style,
            &["title_id", "id_title", "channel_title"],
            "title_id",
        );
        if self.container == "webm" && self.video_codec == "h264" {
            self.video_codec = "auto".into();
        }
        self.audio_quality = self.audio_quality.min(10);
        self.speed_limit_kb = self.speed_limit_kb.min(1_000_000);
        self.fragment_concurrency = self.fragment_concurrency.clamp(1, 16);
        self.playlist_items = self.playlist_items.clamp(1, 100);
        self.audio_quality = self.audio_quality.min(10);
        self.subtitle_langs = normalize_langs(&self.subtitle_langs);
        self
    }

}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct DownloadOptions {
    pub url: String,
    pub kind: String,
    pub title: String,
    pub max_height: Option<u32>,
    pub audio_format: String,
    pub container: String,
    pub video_codec: String,
    pub audio_quality: u8,
    pub filename_style: String,
    pub subtitles: bool,
    pub subtitle_langs: String,
    pub embed_metadata: bool,
    pub embed_thumbnail: bool,
    pub embed_chapters: bool,
    pub speed_limit_kb: u32,
    pub fragment_concurrency: u8,
    pub referer: Option<String>,
    pub cookies_from: Option<String>,
}

impl Default for DownloadOptions {
    fn default() -> Self {
        Self {
            url: String::new(),
            kind: "video".into(),
            title: String::new(),
            max_height: None,
            audio_format: "mp3".into(),
            container: "auto".into(),
            video_codec: "auto".into(),
            audio_quality: 0,
            filename_style: "title_id".into(),
            subtitles: false,
            subtitle_langs: "es,en".into(),
            embed_metadata: false,
            embed_thumbnail: false,
            embed_chapters: false,
            speed_limit_kb: 0,
            fragment_concurrency: 4,
            referer: None,
            cookies_from: None,
        }
    }
}

impl DownloadOptions {
    pub fn from_preferences(
        prefs: &Preferences,
        url: &str,
        title: &str,
        kind: &str,
        max_height: Option<u32>,
    ) -> Self {
        Self {
            url: url.to_string(),
            kind: kind.to_string(),
            title: title.to_string(),
            max_height,
            audio_format: prefs.audio_format.clone(),
            container: prefs.container.clone(),
            video_codec: prefs.video_codec.clone(),
            audio_quality: prefs.audio_quality,
            filename_style: prefs.filename_style.clone(),
            subtitles: prefs.subtitles,
            subtitle_langs: prefs.subtitle_langs.clone(),
            embed_metadata: prefs.embed_metadata,
            embed_thumbnail: prefs.embed_thumbnail,
            embed_chapters: prefs.embed_chapters,
            speed_limit_kb: prefs.speed_limit_kb,
            fragment_concurrency: prefs.fragment_concurrency,
            referer: None,
            cookies_from: None,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum JobStatus {
    Queued,
    Running,
    Done,
    Error,
    Canceled,
}

impl JobStatus {
    pub fn is_active(&self) -> bool {
        matches!(self, JobStatus::Queued | JobStatus::Running)
    }

    pub fn is_terminal(&self) -> bool {
        !self.is_active()
    }

    pub fn label(&self) -> &'static str {
        match self {
            JobStatus::Queued => "En cola",
            JobStatus::Running => "Descargando",
            JobStatus::Done => "Listo",
            JobStatus::Error => "Error",
            JobStatus::Canceled => "Cancelada",
        }
    }
}

impl Default for JobStatus {
    fn default() -> Self {
        JobStatus::Queued
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct JobError {
    pub message: String,
    pub hint: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Job {
    pub id: String,
    pub url: String,
    pub title: String,
    pub kind: String,
    pub status: JobStatus,
    pub options: DownloadOptions,
    pub progress: f32,
    pub downloaded: u64,
    pub total: Option<u64>,
    pub speed: Option<u64>,
    pub eta: Option<u64>,
    pub stage: String,
    pub file_name: Option<String>,
    pub file_size: Option<u64>,
    pub error: Option<JobError>,
    pub created_at: u64,
    pub finished_at: Option<u64>,
    pub canceling: bool,
    #[serde(skip)]
    pub cancel: Arc<AtomicBool>,
}

impl Default for Job {
    fn default() -> Self {
        Self {
            id: String::new(),
            url: String::new(),
            title: String::new(),
            kind: "video".into(),
            status: JobStatus::Queued,
            options: DownloadOptions::default(),
            progress: 0.0,
            downloaded: 0,
            total: None,
            speed: None,
            eta: None,
            stage: String::new(),
            file_name: None,
            file_size: None,
            error: None,
            created_at: now_secs(),
            finished_at: None,
            canceling: false,
            cancel: Arc::new(AtomicBool::new(false)),
        }
    }
}

impl Job {
    pub fn new(id: String, options: DownloadOptions) -> Self {
        Self {
            id,
            url: options.url.clone(),
            title: if options.title.is_empty() {
                "Descarga".to_string()
            } else {
                options.title.clone()
            },
            kind: options.kind.clone(),
            options,
            created_at: now_secs(),
            ..Self::default()
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Candidate {
    pub url: String,
    pub kind: String,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub source: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct VideoInfo {
    pub url: String,
    pub title: String,
    pub uploader: Option<String>,
    pub duration: Option<f64>,
    pub thumbnail: Option<String>,
    pub qualities: Vec<u32>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CandidatesResult {
    pub page_url: String,
    pub title: String,
    pub items: Vec<Candidate>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum AnalyzeResult {
    Video(VideoInfo),
    Candidates(CandidatesResult),
}

pub fn kind_label(kind: &str) -> &'static str {
    match kind {
        "video" => "VIDEO",
        "audio" => "AUDIO",
        "image" => "FOTO",
        "file" => "ARCHIVO",
        "hls" => "HLS",
        "dash" => "DASH",
        "embed" => "REPRODUCTOR",
        _ => "MEDIO",
    }
}

pub fn human_size(bytes: u64) -> String {
    if bytes < 1024 {
        return format!("{} B", bytes);
    }
    let kb = bytes as f64 / 1024.0;
    if kb < 1024.0 {
        return format!("{:.1} KB", kb);
    }
    let mb = kb / 1024.0;
    if mb < 1024.0 {
        return format!("{:.1} MB", mb);
    }
    format!("{:.2} GB", mb / 1024.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preferencias_antiguas_se_completan_y_sanean() {
        let parsed: Preferences = serde_json::from_str(
            r#"{"theme":"dark","container":"webm","videoCodec":"h264","subtitleLangs":"ES, en, es"}"#,
        )
        .unwrap();
        assert_eq!(parsed.theme, "dark");
        assert!(parsed.animations, "los campos nuevos tienen valor por defecto");
        assert_eq!(parsed.quality, "best");
        let clean = parsed.sanitized();
        assert_eq!(clean.video_codec, "auto", "WebM no puede usar H.264");
        assert_eq!(clean.subtitle_langs, "es,en");
    }
}
