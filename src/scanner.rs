use crate::model::{Candidate, CandidatesResult};
use regex::Regex;
use scraper::{ElementRef, Html, Selector};
use std::collections::HashSet;
use std::sync::OnceLock;
use url::Url;

pub const MAX_CANDIDATES: usize = 50;

const VIDEO_EXTS: &[&str] = &[
    "mp4", "webm", "mov", "m4v", "mkv", "avi", "flv", "ts", "mts", "m2ts", "3gp", "ogv",
    "vob", "wmv", "divx", "f4v", "rmvb", "asf",
];
const AUDIO_EXTS: &[&str] = &[
    "mp3", "m4a", "m4b", "aac", "ogg", "oga", "opus", "wav", "flac", "weba", "aiff", "aif",
    "wma", "alac", "amr", "mid", "midi",
];
const IMAGE_EXTS: &[&str] = &[
    "jpg", "jpeg", "jfif", "pjpeg", "pjp", "png", "apng", "webp", "gif", "avif", "bmp",
    "svg", "tif", "tiff", "heic", "heif", "jxl",
];
const FILE_EXTS: &[&str] = &[
    "pdf", "zip", "rar", "7z", "epub", "gz", "tar", "doc", "docx", "xls", "xlsx", "ppt",
    "pptx", "txt", "csv", "md", "rtf", "odt", "ods", "odp", "iso", "apk", "jar", "cbz",
    "cbr",
];
const EMBED_HOSTS: &[&str] = &[
    "youtube.com",
    "youtube-nocookie.com",
    "youtu.be",
    "vimeo.com",
    "dailymotion.com",
    "facebook.com",
    "fb.watch",
    "streamable.com",
    "rumble.com",
    "ok.ru",
    "vk.com",
    "tiktok.com",
    "instagram.com",
    "twitter.com",
    "x.com",
    "twitch.tv",
    "bitchute.com",
    "odysee.com",
    "wistia.com",
    "wistia.net",
    "jwplatform.com",
    "brightcove.net",
    "kick.com",
    "reddit.com",
    "redd.it",
    "bilibili.com",
    "loom.com",
    "veoh.com",
    "soundcloud.com",
    "bandcamp.com",
    "mixcloud.com",
    "archive.org",
    "ted.com",
];
const LAZY_IMG_ATTRS: &[&str] = &[
    "data-src",
    "data-original",
    "data-lazy-src",
    "data-url",
    "data-lazy",
    "data-original-src",
    "data-highres",
    "data-full",
    "data-image",
    "src",
    "data-bg",
    "data-background-image",
];
const SRCSET_ATTRS: &[&str] = &["data-srcset", "srcset", "data-lazy-srcset", "imagesrcset"];

fn tracking_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?i)(?:^|[/_.-])(favicon|sprite|spacer|pixel|tracking|beacon|blank|transparent|emoji)(?:[/_.-]|$)")
            .expect("regex de filtros")
    })
}

fn text_media_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        let mut exts: Vec<&str> = Vec::new();
        exts.extend_from_slice(VIDEO_EXTS);
        exts.extend_from_slice(AUDIO_EXTS);
        exts.extend_from_slice(IMAGE_EXTS);
        exts.extend_from_slice(FILE_EXTS);
        exts.push("m3u8");
        exts.push("mpd");
        let pattern = format!(
            r#"(?i)(?:https?:)?//[^\s"'<>\\]+?\.(?:{})(?:\?[^\s"'<>\\]*)?"#,
            exts.join("|")
        );
        Regex::new(&pattern).expect("regex de URLs de medios")
    })
}

fn css_background_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r#"(?is)background(?:-image)?\s*:[^;{}]*?url\(\s*["']?([^"')]+)["']?\s*\)"#)
            .expect("regex de fondos CSS")
    })
}

fn find_css_closing(bytes: &[u8], open: usize) -> Option<usize> {
    let mut depth = 0i32;
    let mut quote: Option<u8> = None;
    let mut i = open;
    while i < bytes.len() {
        let ch = bytes[i];
        if let Some(q) = quote {
            if ch == b'\\' {
                i += 2;
                continue;
            }
            if ch == q {
                quote = None;
            }
        } else if ch == b'"' || ch == b'\'' {
            quote = Some(ch);
        } else if ch == b'(' {
            depth += 1;
        } else if ch == b')' {
            depth -= 1;
            if depth == 0 {
                return Some(i);
            }
        }
        i += 1;
    }
    None
}

fn split_css_top_level(text: &str) -> Vec<String> {
    let bytes = text.as_bytes();
    let mut parts = Vec::new();
    let mut start = 0usize;
    let mut depth = 0i32;
    let mut quote: Option<u8> = None;
    let mut i = 0usize;
    while i < bytes.len() {
        let ch = bytes[i];
        if let Some(q) = quote {
            if ch == b'\\' {
                i += 2;
                continue;
            }
            if ch == q {
                quote = None;
            }
        } else if ch == b'"' || ch == b'\'' {
            quote = Some(ch);
        } else if ch == b'(' {
            depth += 1;
        } else if ch == b')' {
            depth = (depth - 1).max(0);
        } else if ch == b',' && depth == 0 {
            parts.push(text[start..i].to_string());
            start = i + 1;
        }
        i += 1;
    }
    parts.push(text[start..].to_string());
    parts
}

fn leading_css_image_url(entry: &str) -> Option<String> {
    let trimmed = entry.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.as_bytes().starts_with(b"url(") {
        let open = trimmed.find('(')?;
        let close = find_css_closing(trimmed.as_bytes(), open)?;
        let mut raw = trimmed[open + 1..close].trim().to_string();
        if raw.len() >= 2
            && ((raw.starts_with('"') && raw.ends_with('"'))
                || (raw.starts_with('\'') && raw.ends_with('\'')))
        {
            raw = raw[1..raw.len() - 1].trim().to_string();
        }
        return if raw.is_empty() { None } else { Some(raw) };
    }
    let bytes = trimmed.as_bytes();
    if bytes.first() == Some(&b'"') || bytes.first() == Some(&b'\'') {
        let quote = bytes[0] as char;
        let mut value = String::new();
        let mut chars = trimmed[1..].chars();
        while let Some(ch) = chars.next() {
            if ch == '\\' {
                if let Some(next) = chars.next() {
                    value.push(next);
                }
            } else if ch == quote {
                return Some(value);
            } else {
                value.push(ch);
            }
        }
    }
    None
}

fn image_set_urls(text: &str) -> Vec<String> {
    let mut result = Vec::new();
    let bytes = text.as_bytes();
    let lower = text.to_ascii_lowercase();
    let mut cursor = 0usize;
    while let Some(found) = lower[cursor..].find("image-set") {
        let start = cursor + found + "image-set".len();
        let Some(relative_open) = text[start..].find('(') else {
            break;
        };
        let open = start + relative_open;
        let Some(close) = find_css_closing(bytes, open) else {
            break;
        };
        let content = &text[open + 1..close];
        for entry in split_css_top_level(content) {
            if let Some(raw) = leading_css_image_url(&entry) {
                result.push(raw);
            }
        }
        cursor = close + 1;
        if cursor >= text.len() {
            break;
        }
    }
    result
}

fn decode_entities(text: &str) -> String {
    text.replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&nbsp;", " ")
}

fn clean_text(value: &str, max: usize) -> String {
    let text = decode_entities(value);
    let collapsed = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut result = collapsed.trim().to_string();
    if result.chars().count() > max {
        result = result.chars().take(max).collect();
    }
    result
}

fn ext_of(url: &str) -> String {
    Url::parse(url)
        .ok()
        .and_then(|u| {
            u.path_segments()
                .and_then(|mut segments| segments.next_back().map(str::to_string))
        })
        .and_then(|name| name.rsplit_once('.').map(|(_, ext)| ext.to_ascii_lowercase()))
        .unwrap_or_default()
}

fn kind_from_ext(url: &str) -> Option<&'static str> {
    let ext = ext_of(url);
    if ext == "m3u8" {
        Some("hls")
    } else if ext == "mpd" {
        Some("dash")
    } else if VIDEO_EXTS.contains(&ext.as_str()) {
        Some("video")
    } else if AUDIO_EXTS.contains(&ext.as_str()) {
        Some("audio")
    } else if IMAGE_EXTS.contains(&ext.as_str()) {
        Some("image")
    } else if FILE_EXTS.contains(&ext.as_str()) {
        Some("file")
    } else {
        None
    }
}

/// Clasificación rápida de URLs que se pueden descargar sin pasar por yt-dlp.
pub fn direct_media_kind(url: &str) -> Option<&'static str> {
    match kind_from_ext(url)? {
        "image" => Some("image"),
        "file" => Some("file"),
        _ => None,
    }
}

fn image_attr_url(value: &str, base: &Url) -> Option<String> {
    let mut text = decode_entities(value).trim().to_string();
    if text.is_empty() {
        return None;
    }
    if text.to_ascii_lowercase().starts_with("url(") {
        let open = text.find('(')?;
        let close = find_css_closing(text.as_bytes(), open)?;
        text = text[open + 1..close].trim().to_string();
        if text.len() >= 2
            && ((text.starts_with('"') && text.ends_with('"'))
                || (text.starts_with('\'') && text.ends_with('\'')))
        {
            text = text[1..text.len() - 1].trim().to_string();
        }
    } else if text
        .bytes()
        .position(|b| b == b'(')
        .map(|idx| {
            let prefix = &text[..idx];
            prefix
                .bytes()
                .all(|b| b.is_ascii_alphabetic() || b == b'-' || b.is_ascii_whitespace())
                && !prefix.trim().is_empty()
        })
        .unwrap_or(false)
    {
        return None;
    }
    if text.is_empty()
        || text.starts_with('#')
        || text.to_ascii_lowercase().starts_with("none")
        || text.to_ascii_lowercase().starts_with("inherit")
    {
        return None;
    }
    sanitize_url(&text, base)
}

fn sanitize_url(raw: &str, base: &Url) -> Option<String> {
    let text = decode_entities(raw).trim().replace('\n', "").replace('\r', "");
    if text.is_empty()
        || text.starts_with('#')
        || text.to_ascii_lowercase().starts_with("javascript:")
        || text.to_ascii_lowercase().starts_with("data:")
        || text.to_ascii_lowercase().starts_with("blob:")
        || text.to_ascii_lowercase().starts_with("mailto:")
        || text.to_ascii_lowercase().starts_with("tel:")
    {
        return None;
    }
    let mut url = if text.starts_with("//") {
        base.join(&format!("https:{text}")).ok()?
    } else {
        base.join(&text).ok()?
    };
    if url.scheme() != "http" && url.scheme() != "https" {
        return None;
    }
    if !url.username().is_empty() || url.password().is_some() {
        return None;
    }
    url.set_fragment(None);
    Some(url.to_string())
}

fn pick_srcset(srcset: &str, base: &Url) -> Option<String> {
    let mut best: Option<(f64, String)> = None;
    for part in srcset.split(',') {
        let candidate = part.trim();
        if candidate.is_empty() {
            continue;
        }
        let mut pieces = candidate.split_whitespace();
        let raw = pieces.next()?;
        if raw.starts_with("data:") {
            continue;
        }
        let descriptor = pieces.next().unwrap_or("").to_ascii_lowercase();
        let score = descriptor
            .trim_end_matches(|c: char| c.is_ascii_alphabetic())
            .parse::<f64>()
            .unwrap_or(1.0);
        if let Some(url) = sanitize_url(raw, base) {
            if best.as_ref().map(|(s, _)| score > *s).unwrap_or(true) {
                best = Some((score, url));
            }
        }
    }
    best.map(|(_, url)| url)
}

fn attr_value<'a>(node: &'a ElementRef<'_>, name: &str) -> Option<&'a str> {
    node.value().attr(name)
}

fn is_tiny(node: &ElementRef<'_>) -> bool {
    let tiny = |name: &str| {
        node.value()
            .attr(name)
            .and_then(|v| v.trim().trim_end_matches("px").parse::<f64>().ok())
            .map(|v| v <= 2.0)
            .unwrap_or(false)
    };
    tiny("width") || tiny("height")
}

struct Collector<'a> {
    base: &'a Url,
    items: Vec<Candidate>,
    seen: HashSet<String>,
}

impl<'a> Collector<'a> {
    fn add(&mut self, raw: &str, source: &str, fallback: &str, title: Option<&str>) {
        if self.items.len() >= MAX_CANDIDATES {
            return;
        }
        let Some(url) = sanitize_url(raw, self.base) else {
            return;
        };
        if url == self.base.to_string() || self.seen.contains(&url) || tracking_re().is_match(&url) {
            return;
        }
        let kind = kind_from_ext(&url).unwrap_or(fallback);
        self.seen.insert(url.clone());
        self.items.push(Candidate {
            url,
            kind: kind.to_string(),
            title: title.map(|t| clean_text(t, 120)).filter(|t| !t.is_empty()),
            source: source.to_string(),
        });
    }
}

fn meta_kind(key: &str) -> Option<&'static str> {
    match key {
        "og:video" | "og:video:url" | "og:video:secure_url" | "twitter:player:stream" => Some("video"),
        "twitter:player" => Some("embed"),
        "og:audio" | "og:audio:url" | "og:audio:secure_url" => Some("audio"),
        "og:image" | "og:image:url" | "og:image:secure_url" | "twitter:image"
        | "twitter:image:src" | "image" | "thumbnailurl" => Some("image"),
        _ => None,
    }
}

fn collect_json_ld(
    value: &serde_json::Value,
    collector: &mut Collector<'_>,
    fallback_title: Option<&str>,
) {
    if let Some(object) = value.as_object() {
        let types = match object.get("@type") {
            Some(serde_json::Value::String(s)) => vec![s.to_ascii_lowercase()],
            Some(serde_json::Value::Array(items)) => items
                .iter()
                .filter_map(|v| v.as_str().map(|s| s.to_ascii_lowercase()))
                .collect(),
            _ => Vec::new(),
        };
        let title = object
            .get("name")
            .or_else(|| object.get("headline"))
            .and_then(|v| v.as_str())
            .or(fallback_title);
        let kind = if types.iter().any(|t| t.contains("videoobject")) {
            Some("video")
        } else if types.iter().any(|t| t.contains("audioobject") || t.contains("musicrecording")) {
            Some("audio")
        } else if types.iter().any(|t| t.contains("imageobject")) {
            Some("image")
        } else {
            None
        };
        if let Some(kind) = kind {
            for key in ["contentUrl", "embedUrl", "url"] {
                if let Some(url) = object.get(key).and_then(|v| v.as_str()) {
                    let fallback = if key == "embedUrl" { "embed" } else { kind };
                    collector.add(url, "json-ld", fallback, title);
                }
            }
        }
        for value in object.values() {
            if value.is_object() || value.is_array() {
                collect_json_ld(value, collector, title);
            }
        }
    } else if let Some(array) = value.as_array() {
        for value in array {
            collect_json_ld(value, collector, fallback_title);
        }
    }
}

pub fn extract_candidates(html: &str, page_url: &str) -> CandidatesResult {
    let base = Url::parse(page_url).unwrap_or_else(|_| Url::parse("https://localhost/").unwrap());
    let document = Html::parse_document(html);
    let mut collector = Collector {
        base: &base,
        items: Vec::new(),
        seen: HashSet::new(),
    };

    // 1. Metadatos, microdatos y reproductores declarados.
    let meta_sel = Selector::parse("meta").unwrap();
    for node in document.select(&meta_sel) {
        let key = node
            .value()
            .attr("property")
            .or_else(|| node.value().attr("name"))
            .or_else(|| node.value().attr("itemprop"))
            .unwrap_or("")
            .to_ascii_lowercase();
        let Some(content) = node.value().attr("content") else {
            continue;
        };
        if let Some(kind) = meta_kind(&key) {
            collector.add(content, &key, kind, None);
        } else if key == "contenturl" {
            let itemtype = node.value().attr("itemtype").unwrap_or("").to_ascii_lowercase();
            let kind = if itemtype.contains("imageobject") {
                "image"
            } else if itemtype.contains("audioobject") || itemtype.contains("musicrecording") {
                "audio"
            } else {
                "video"
            };
            collector.add(content, &key, kind, None);
        }
    }

    // 2. <video>, <audio> y <source>.
    let av_sel = Selector::parse("video, audio").unwrap();
    for node in document.select(&av_sel) {
        let tag = node.value().name().to_ascii_lowercase();
        let src = attr_value(&node, "src").or_else(|| attr_value(&node, "data-src"));
        if let Some(src) = src {
            collector.add(src, &tag, if tag == "audio" { "audio" } else { "video" }, None);
        }
        if tag == "video" {
            if let Some(poster) = attr_value(&node, "poster") {
                collector.add(poster, "póster", "image", None);
            }
        }
        let id = attr_value(&node, "aria-label").or_else(|| attr_value(&node, "title"));
        if id.is_some() && src.is_none() {
            // Los <source> hijos se leen aparte; no se inventa candidato desde aria-label.
        }
    }
    let source_sel = Selector::parse("source").unwrap();
    for node in document.select(&source_sel) {
        let kind_type = attr_value(&node, "type").unwrap_or("").to_ascii_lowercase();
        let srcset = SRCSET_ATTRS
            .iter()
            .find_map(|key| attr_value(&node, key));
        if let Some(srcset) = srcset {
            if let Some(picked) = pick_srcset(srcset, &base) {
                collector.add(&picked, "srcset", "image", attr_value(&node, "title"));
                continue;
            }
        }
        let Some(source) = attr_value(&node, "src")
            .or_else(|| attr_value(&node, "data-src"))
            .or_else(|| attr_value(&node, "data-video-src"))
            .or_else(|| attr_value(&node, "data-audio-src"))
        else {
            continue;
        };
        let fallback = if kind_type.starts_with("image/") {
            "image"
        } else if kind_type.starts_with("audio/") {
            "audio"
        } else if kind_type.contains("mpegurl") {
            "hls"
        } else if kind_type.contains("dash+xml") {
            "dash"
        } else {
            "video"
        };
        collector.add(source, "source", fallback, None);
    }

    // 3. JSON-LD.
    let ld_sel = Selector::parse("script").unwrap();
    let page_title = extract_title(&document);
    for node in document.select(&ld_sel) {
        let kind = node.value().attr("type").unwrap_or("").to_ascii_lowercase();
        if !kind.contains("application/ld+json") {
            continue;
        }
        let text = node.text().collect::<Vec<_>>().join("");
        if let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) {
            collect_json_ld(&value, &mut collector, Some(page_title.as_str()));
        }
    }

    // 4. Imágenes.
    let img_sel = Selector::parse("img").unwrap();
    for node in document.select(&img_sel) {
        if collector.items.len() >= MAX_CANDIDATES {
            break;
        }
        if node.value().attr("aria-hidden") == Some("true") || is_tiny(&node) {
            continue;
        }
        let title = attr_value(&node, "alt").or_else(|| attr_value(&node, "title"));
        let srcset = SRCSET_ATTRS
            .iter()
            .find_map(|key| attr_value(&node, key));
        if let Some(srcset) = srcset {
            if let Some(picked) = pick_srcset(srcset, &base) {
                collector.add(&picked, "imagen", "image", title);
                continue;
            }
        }
        for key in LAZY_IMG_ATTRS {
            if let Some(value) = attr_value(&node, key) {
                if let Some(href) = image_attr_url(value, &base) {
                    collector.add(&href, "imagen", "image", title);
                    break;
                }
            }
        }
    }

    // 5. <link>: precargas e image_src.
    let link_sel = Selector::parse("link").unwrap();
    for node in document.select(&link_sel) {
        let Some(href) = attr_value(&node, "href") else {
            continue;
        };
        let rel = attr_value(&node, "rel").unwrap_or("").to_ascii_lowercase();
        if rel.contains("preload") {
            let as_value = attr_value(&node, "as").unwrap_or("").to_ascii_lowercase();
            let kind_type = attr_value(&node, "type").unwrap_or("").to_ascii_lowercase();
            if as_value.starts_with("image") || kind_type.starts_with("image/") {
                collector.add(href, "preload", "image", None);
            } else if as_value == "video" || kind_type.starts_with("video/") {
                collector.add(href, "preload", "video", None);
            } else if as_value == "audio" || kind_type.starts_with("audio/") {
                collector.add(href, "preload", "audio", None);
            }
        } else if rel.contains("image_src") {
            collector.add(href, "image_src", "image", None);
        }
    }

    // 6. iframes de reproductores conocidos.
    let iframe_sel = Selector::parse("iframe").unwrap();
    for node in document.select(&iframe_sel) {
        let src = attr_value(&node, "src")
            .or_else(|| attr_value(&node, "data-src"))
            .or_else(|| attr_value(&node, "data-lazy-src"))
            .or_else(|| attr_value(&node, "data-original"));
        let Some(src) = src else { continue };
        if let Some(url) = sanitize_url(src, &base) {
            if let Ok(parsed) = Url::parse(&url) {
                if let Some(host) = parsed.host_str() {
                    let host_lower = host.to_ascii_lowercase();
                    if EMBED_HOSTS
                        .iter()
                        .any(|d| host_lower == *d || host_lower.ends_with(&format!(".{d}")))
                    {
                        collector.add(&url, "iframe", "embed", attr_value(&node, "title"));
                    }
                }
            }
        }
    }

    // 7. Enlaces directos.
    let a_sel = Selector::parse("a").unwrap();
    for node in document.select(&a_sel) {
        let Some(href) = attr_value(&node, "href") else {
            continue;
        };
        if let Some(url) = sanitize_url(href, &base) {
            if kind_from_ext(&url).is_some() {
                collector.add(&url, "enlace", "file", attr_value(&node, "title"));
            }
        }
    }

    // 8. URLs de medios dentro de scripts, JSON y estilos.
    let decoded = decode_entities(html)
        .replace("\\u002F", "/")
        .replace("\\u002f", "/")
        .replace("\\u0026", "&")
        .replace("\\/", "/");
    let text_urls: Vec<String> = text_media_regex()
        .find_iter(&decoded)
        .map(|m| m.as_str().to_string())
        .collect();
    for url in text_urls {
        if collector.items.len() >= MAX_CANDIDATES {
            break;
        }
        collector.add(&url, "texto", "file", None);
    }
    for caps in css_background_re().captures_iter(&decoded) {
        if collector.items.len() >= MAX_CANDIDATES {
            break;
        }
        if let Some(url) = caps.get(1) {
            collector.add(url.as_str(), "css", "image", None);
        }
    }
    for raw in image_set_urls(&decoded) {
        if collector.items.len() >= MAX_CANDIDATES {
            break;
        }
        collector.add(&raw, "css", "image", None);
    }

    CandidatesResult {
        page_url: page_url.to_string(),
        title: page_title,
        items: collector.items,
    }
}

pub fn extract_title(document: &Html) -> String {
    for node in document.select(&Selector::parse("meta").unwrap()) {
        let key = node
            .value()
            .attr("property")
            .or_else(|| node.value().attr("name"))
            .unwrap_or("")
            .to_ascii_lowercase();
        if matches!(key.as_str(), "og:title" | "twitter:title" | "title" | "name") {
            if let Some(content) = node.value().attr("content") {
                let text = clean_text(content, 200);
                if !text.is_empty() {
                    return text;
                }
            }
        }
    }
    if let Some(node) = document.select(&Selector::parse("title").unwrap()).next() {
        let text = clean_text(&node.text().collect::<Vec<_>>().join(" "), 200);
        if !text.is_empty() {
            return text;
        }
    }
    String::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extract_candidates_detecta_meta_imagenes_y_srcset() {
        let html = r#"
          <html><head>
            <title>Galería de prueba</title>
            <meta property="og:image" content="/portada.jpg">
            <meta name="twitter:player" content="https://player.vimeo.com/video/42">
          </head><body>
            <img src="/img/real.jpg" data-background-image="url('/decorativa.jpg')" alt="Real">
            <img src="/placeholder.jpg" srcset="/img/thumb.jpg 320w, /img/grande.jpg 1600w" alt="Grande">
            <img src="data:image/gif;base64,AAAA" data-src="/img/lazy.webp" alt="Lazy">
            <div style="background-image:image-set('/img/a.jxl' 1x type('image/jxl'), url(&quot;/img/b.jpg&quot;) 2x)"></div>
            <a href="/docs/guia.pdf">Guía</a>
          </body></html>"#;
        let result = extract_candidates(html, "https://sitio.example/galeria");
        let urls: Vec<&str> = result.items.iter().map(|c| c.url.as_str()).collect();
        assert!(urls.contains(&"https://sitio.example/portada.jpg"));
        assert!(urls.contains(&"https://sitio.example/img/real.jpg"));
        assert!(!urls.contains(&"https://sitio.example/decorativa.jpg"));
        assert!(urls.contains(&"https://sitio.example/img/grande.jpg"));
        assert!(!urls.contains(&"https://sitio.example/img/thumb.jpg"));
        assert!(urls.contains(&"https://sitio.example/img/lazy.webp"));
        assert!(urls.contains(&"https://sitio.example/img/a.jxl"));
        assert!(urls.contains(&"https://sitio.example/img/b.jpg"));
        assert!(urls.contains(&"https://sitio.example/docs/guia.pdf"));
        assert!(urls.contains(&"https://player.vimeo.com/video/42"));
        assert!(!urls.iter().any(|u| u.contains("image/jxl")));
    }

    #[test]
    fn srcset_elige_el_mayor_y_evita_data_uris() {
        let base = Url::parse("https://a.example/p/").unwrap();
        assert_eq!(
            pick_srcset("/a-320.jpg 320w, /a-1280.jpg 1280w, /a-640.jpg 640w", &base).as_deref(),
            Some("https://a.example/a-1280.jpg")
        );
        assert_eq!(
            pick_srcset("data:image/png;base64,AAAA 1x, /b.jpg 2x", &base).as_deref(),
            Some("https://a.example/b.jpg")
        );
    }
}
