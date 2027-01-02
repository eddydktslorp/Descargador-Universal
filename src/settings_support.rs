//! Recursos de apoyo y autoría que se muestran dentro de Ajustes.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

pub const KOFI_URL: &str = "https://ko-fi.com/eddydktslorp";
pub const AUTHOR_GITHUB_URL: &str = "https://github.com/eddydktslorp";
pub const QR_SOURCE_URL: &str =
    "https://raw.githubusercontent.com/eddydktslorp/ORBIS/main/assets/apoyo_qr.png";
pub const QR_BYTES: &[u8] = include_bytes!("../assets/apoyo_qr.png");
pub const QR_FILE_NAME: &str = "ORBIS-apoyo-QR.png";

/// Guarda el QR de apoyo en la carpeta de descargas sin sobrescribir uno previo.
pub fn save_support_qr(downloads_dir: &Path) -> io::Result<PathBuf> {
    fs::create_dir_all(downloads_dir)?;
    let mut target = downloads_dir.join(QR_FILE_NAME);
    let mut suffix = 2;
    while target.exists() && suffix < 1000 {
        target = downloads_dir.join(format!("ORBIS-apoyo-QR-{suffix}.png"));
        suffix += 1;
    }
    fs::write(&target, QR_BYTES)?;
    Ok(target)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn qr_de_apoyo_se_guarda_sin_pisar_el_anterior() {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join(".tmp")
            .join(format!("qr-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let first = save_support_qr(&dir).unwrap();
        let second = save_support_qr(&dir).unwrap();
        assert_ne!(first, second);
        assert_eq!(fs::read(&first).unwrap(), QR_BYTES);
        let _ = fs::remove_dir_all(&dir);
    }
}
