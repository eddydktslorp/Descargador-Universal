use std::io::Read;
use std::sync::Arc;
use std::time::Duration;
use url::Url;

pub const USER_AGENT: &str =
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/132.0 Safari/537.36";
pub const MAX_PAGE_BYTES: u64 = 3 * 1024 * 1024;
pub const MAX_IMAGE_BYTES: u64 = 16 * 1024 * 1024;

/// Construye un agente con el TLS del sistema (Schannel en Windows).
///
/// `ureq` solo instala su backend TLS automáticamente cuando se habilita la
/// feature `tls` (rustls). Al usar `native-tls`, el conector debe pasarse de
/// forma explícita o cualquier petición HTTPS falla en tiempo de ejecución.
pub fn agent_builder() -> ureq::AgentBuilder {
    let connector = native_tls::TlsConnector::builder()
        .build()
        .expect("No se pudo inicializar el conector TLS del sistema");
    ureq::AgentBuilder::new()
        .user_agent(USER_AGENT)
        .tls_connector(Arc::new(connector))
}

pub fn agent() -> ureq::Agent {
    agent_builder()
        .timeout_connect(Duration::from_secs(15))
        .timeout_read(Duration::from_secs(45))
        .timeout_write(Duration::from_secs(20))
        .build()
}

pub fn http_agent() -> ureq::Agent {
    agent_builder()
        .timeout_connect(Duration::from_secs(15))
        .timeout_read(Duration::from_secs(30))
        .timeout_write(Duration::from_secs(20))
        .build()
}

pub fn validate_http_url(raw: &str) -> Result<Url, String> {
    let trimmed = raw.trim();
    let parsed = Url::parse(trimmed).map_err(|_| "El enlace no es una URL válida.".to_string())?;
    if parsed.scheme() != "http" && parsed.scheme() != "https" {
        return Err("Solo se admite HTTP y HTTPS.".to_string());
    }
    if parsed.host_str().is_none() {
        return Err("El enlace no tiene un dominio válido.".to_string());
    }
    Ok(parsed)
}

pub struct PageResponse {
    pub body: String,
    pub content_type: String,
    pub final_url: String,
}

pub fn fetch_text(url: &str, referer: Option<&str>) -> Result<PageResponse, String> {
    let agent = agent();
    let mut request = agent
        .get(url)
        .set("Accept", "text/html,application/xhtml+xml,application/json;q=0.9,*/*;q=0.5")
        .set("Accept-Language", "es-ES,es;q=0.9,en;q=0.7");
    if let Some(referer) = referer.filter(|r| !r.trim().is_empty()) {
        request = request.set("Referer", referer.trim());
    }
    let response = request
        .call()
        .map_err(|error| describe_ureq_error("No se pudo leer la página", &error))?;
    let content_type = response
        .header("content-type")
        .unwrap_or("")
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    let final_url = response.get_url().to_string();
    let mut reader = response.into_reader().take(MAX_PAGE_BYTES + 1);
    let mut bytes = Vec::new();
    reader
        .read_to_end(&mut bytes)
        .map_err(|e| format!("No se pudo leer la página: {e}"))?;
    if bytes.len() as u64 > MAX_PAGE_BYTES {
        return Err("La página supera el límite de tamaño permitido.".into());
    }
    let body = String::from_utf8_lossy(&bytes).to_string();
    Ok(PageResponse {
        body,
        content_type,
        final_url,
    })
}

pub fn fetch_image_bytes(url: &str) -> Result<image::DynamicImage, String> {
    let agent = http_agent();
    let response = agent
        .get(url)
        .set("Accept", "image/avif,image/webp,image/*;q=0.8")
        .call()
        .map_err(|error| describe_ureq_error("No se pudo cargar la miniatura", &error))?;
    let content_type = response
        .header("content-type")
        .unwrap_or("")
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    if !content_type.starts_with("image/") {
        return Err("La URL no devolvió una imagen.".into());
    }
    if content_type.contains("svg") {
        return Err("SVG no se usa como miniatura remota.".into());
    }
    let mut reader = response.into_reader().take(MAX_IMAGE_BYTES + 1);
    let mut bytes = Vec::new();
    reader
        .read_to_end(&mut bytes)
        .map_err(|e| format!("No se pudo leer la miniatura: {e}"))?;
    if bytes.len() as u64 > MAX_IMAGE_BYTES {
        return Err("La miniatura supera el tamaño máximo.".into());
    }
    image::load_from_memory(&bytes).map_err(|e| format!("Imagen no válida: {e}"))
}

pub fn describe_ureq_error(prefix: &str, error: &ureq::Error) -> String {
    match error {
        ureq::Error::Status(code, _) => format!("{prefix}: el servidor respondió HTTP {code}."),
        ureq::Error::Transport(transport) => format!("{prefix}: {transport}"),
    }
}
