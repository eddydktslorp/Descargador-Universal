//! Actualizador integrado de ORBIS.
//!
//! Consulta la última release pública, avisa si hay una versión nueva y solo
//! descarga cuando el usuario lo pide. El paquete se verifica por SHA-256 y la
//! instalación se lanza como una acción explícita desde Ajustes.

use crate::net;
use crate::sha256;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fs;
use std::io::{BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

pub const DEFAULT_API_URL: &str =
    "https://api.github.com/repos/eddydktslorp/ORBIS/releases/latest";
pub const MANIFEST_ASSET: &str = "ORBIS-update.json";
pub const UPDATE_EXE_NAME: &str = "ORBIS.exe";
const MAX_RELEASE_JSON: u64 = 2 * 1024 * 1024;
const MAX_MANIFEST_JSON: u64 = 128 * 1024;
const MAX_UPDATE_BYTES: u64 = 512 * 1024 * 1024;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct UpdateManifest {
    pub version: String,
    pub asset: String,
    pub url: String,
    pub sha256: String,
    pub size: u64,
    #[serde(default)]
    pub notes: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum CheckOutcome {
    UpToDate { current: String, latest: String },
    Available(UpdateManifest),
}

pub fn api_url() -> String {
    std::env::var("ORBIS_UPDATE_API_URL")
        .ok()
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| DEFAULT_API_URL.to_string())
}

fn get_text(url: &str, limit: u64, context: &str) -> Result<String, String> {
    let response = net::http_agent()
        .get(url)
        .set("Accept", "application/vnd.github+json")
        .set("X-GitHub-Api-Version", "2022-11-28")
        .call()
        .map_err(|error| net::describe_ureq_error(context, &error))?;
    let mut bytes = Vec::new();
    response
        .into_reader()
        .take(limit + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| format!("{context}: no se pudo leer la respuesta ({error})."))?;
    if bytes.len() as u64 > limit {
        return Err(format!("{context}: la respuesta supera el tamaño permitido."));
    }
    String::from_utf8(bytes).map_err(|_| format!("{context}: la respuesta no es UTF-8 válido."))
}

fn version_parts(raw: &str) -> Vec<u64> {
    raw.trim()
        .trim_start_matches(['v', 'V'])
        .split(['.', '-', '+'])
        .take(3)
        .map(|part| {
            part.chars()
                .take_while(|character| character.is_ascii_digit())
                .collect::<String>()
                .parse::<u64>()
                .unwrap_or(0)
        })
        .collect()
}

pub fn is_newer(latest: &str, current: &str) -> bool {
    let latest = version_parts(latest);
    let current = version_parts(current);
    for index in 0..3 {
        let next = latest.get(index).copied().unwrap_or(0);
        let now = current.get(index).copied().unwrap_or(0);
        if next != now {
            return next > now;
        }
    }
    false
}

pub fn parse_manifest(text: &str) -> Result<UpdateManifest, String> {
    let mut manifest: UpdateManifest = serde_json::from_str(text)
        .map_err(|error| format!("El manifiesto de actualización no es válido: {error}."))?;
    manifest.version = manifest.version.trim().trim_start_matches(['v', 'V']).to_string();
    manifest.sha256 = manifest.sha256.trim().to_ascii_lowercase();
    if manifest.version.is_empty()
        || manifest.url.trim().is_empty()
        || manifest.sha256.len() != 64
        || !manifest.sha256.chars().all(|character| character.is_ascii_hexdigit())
    {
        return Err("El manifiesto de actualización está incompleto o tiene un SHA-256 inválido.".into());
    }
    if !manifest.url.starts_with("https://") {
        return Err("El manifiesto de actualización no usa una URL HTTPS.".into());
    }
    Ok(manifest)
}

fn manifest_asset_url(release: &Value) -> Option<String> {
    release
        .get("assets")?
        .as_array()?
        .iter()
        .find(|asset| {
            asset
                .get("name")
                .and_then(Value::as_str)
                .is_some_and(|name| name.eq_ignore_ascii_case(MANIFEST_ASSET))
        })
        .and_then(|asset| asset.get("browser_download_url"))
        .and_then(Value::as_str)
        .map(ToOwned::to_owned)
}

pub fn check_for_updates() -> Result<CheckOutcome, String> {
    check_from_url(&api_url(), env!("CARGO_PKG_VERSION"))
}

pub fn check_from_url(api_url: &str, current: &str) -> Result<CheckOutcome, String> {
    let release_text = get_text(api_url, MAX_RELEASE_JSON, "No se pudo consultar la actualización")?;
    let release: Value = serde_json::from_str(&release_text)
        .map_err(|error| format!("La respuesta de GitHub no es JSON válido: {error}."))?;
    let tag = release
        .get("tag_name")
        .and_then(Value::as_str)
        .ok_or_else(|| "La última release no tiene una etiqueta de versión.".to_string())?;
    let latest = tag.trim().trim_start_matches(['v', 'V']);
    if !is_newer(latest, current) {
        return Ok(CheckOutcome::UpToDate {
            current: current.to_string(),
            latest: latest.to_string(),
        });
    }
    let manifest_url = manifest_asset_url(&release)
        .ok_or_else(|| "La última release no publica ORBIS-update.json.".to_string())?;
    let manifest_text = get_text(&manifest_url, MAX_MANIFEST_JSON, "No se pudo leer el manifiesto")?;
    let manifest = parse_manifest(&manifest_text)?;
    if !is_newer(&manifest.version, current) {
        return Ok(CheckOutcome::UpToDate {
            current: current.to_string(),
            latest: manifest.version,
        });
    }
    if manifest.version != latest {
        return Err("La versión del manifiesto no coincide con la release publicada.".into());
    }
    Ok(CheckOutcome::Available(manifest))
}

fn safe_asset_name(manifest: &UpdateManifest) -> String {
    let raw = Path::new(&manifest.asset)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("ORBIS-update.zip");
    if raw.is_empty()
        || !raw
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || matches!(character, '.' | '-' | '_'))
    {
        format!("ORBIS-{}-update.zip", manifest.version)
    } else {
        raw.to_string()
    }
}

/// Descarga el ZIP a `data/updates`, comprueba tamaño y SHA-256 y lo renombra
/// de forma atómica al nombre final. `progress` recibe (recibidos, total).
pub fn download_update<F: FnMut(u64, u64)>(
    manifest: &UpdateManifest,
    data_dir: &Path,
    mut progress: F,
) -> Result<PathBuf, String> {
    let updates_dir = data_dir.join("updates");
    fs::create_dir_all(&updates_dir)
        .map_err(|error| format!("No se pudo crear la carpeta de actualizaciones: {error}."))?;
    let final_path = updates_dir.join(safe_asset_name(manifest));
    let temp_path = final_path.with_extension("part");
    let _ = fs::remove_file(&temp_path);
    let agent = net::agent_builder()
        .timeout_connect(Duration::from_secs(15))
        .timeout_read(Duration::from_secs(120))
        .timeout_write(Duration::from_secs(30))
        .build();
    let response = agent
        .get(&manifest.url)
        .set("Accept", "application/octet-stream")
        .call()
        .map_err(|error| net::describe_ureq_error("No se pudo descargar la actualización", &error))?;
    let total = if manifest.size > 0 {
        manifest.size
    } else {
        response
            .header("content-length")
            .and_then(|value| value.parse::<u64>().ok())
            .unwrap_or(0)
    };
    if total > MAX_UPDATE_BYTES {
        return Err("El paquete de actualización supera el tamaño máximo permitido.".into());
    }
    let file = fs::File::create(&temp_path)
        .map_err(|error| format!("No se pudo crear el archivo temporal: {error}."))?;
    let mut writer = BufWriter::new(file);
    let mut reader = response.into_reader();
    let mut received: u64 = 0;
    let mut buffer = [0u8; 64 * 1024];
    loop {
        let read = reader
            .read(&mut buffer)
            .map_err(|error| format!("Se cortó la descarga de la actualización: {error}."))?;
        if read == 0 {
            break;
        }
        received += read as u64;
        if received > MAX_UPDATE_BYTES || (total > 0 && received > total) {
            let _ = fs::remove_file(&temp_path);
            return Err("El paquete recibido es más grande de lo anunciado.".into());
        }
        writer
            .write_all(&buffer[..read])
            .map_err(|error| format!("No se pudo escribir la actualización: {error}."))?;
        progress(received, total);
    }
    writer
        .flush()
        .map_err(|error| format!("No se pudo guardar la actualización: {error}."))?;
    drop(writer);
    if manifest.size > 0 && received != manifest.size {
        let _ = fs::remove_file(&temp_path);
        return Err("La descarga quedó incompleta; vuelve a intentarlo.".into());
    }
    let actual = sha256::file_hex(&temp_path)
        .map_err(|error| format!("No se pudo verificar la actualización: {error}."))?;
    if !actual.eq_ignore_ascii_case(&manifest.sha256) {
        let _ = fs::remove_file(&temp_path);
        return Err("El SHA-256 de la actualización no coincide con el publicado.".into());
    }
    if final_path.exists() {
        let _ = fs::remove_file(&final_path);
    }
    fs::rename(&temp_path, &final_path)
        .map_err(|error| format!("No se pudo preparar la actualización descargada: {error}."))?;
    progress(received, received);
    Ok(final_path)
}

pub fn install_script() -> &'static str {
    r#"param([int]$ProcessId, [string]$ZipPath, [string]$TargetDir, [string]$ExeName)
$ErrorActionPreference = 'Stop'
$log = Join-Path (Split-Path $ZipPath -Parent) 'install-update.log'
try {
  try { Wait-Process -Id $ProcessId -Timeout 30 -ErrorAction Stop } catch {}
  Start-Sleep -Milliseconds 650
  $staging = Join-Path $env:TEMP ("ORBIS-update-" + [guid]::NewGuid().ToString("N"))
  New-Item -ItemType Directory -Force -Path $staging | Out-Null
  Expand-Archive -LiteralPath $ZipPath -DestinationPath $staging -Force
  $newExe = Get-ChildItem -LiteralPath $staging -Filter $ExeName -Recurse -File | Select-Object -First 1
  if (-not $newExe) { throw "El paquete no contiene $ExeName." }
  $source = $newExe.DirectoryName
  Copy-Item -Path (Join-Path $source '*') -Destination $TargetDir -Recurse -Force
  Start-Process -FilePath (Join-Path $TargetDir $ExeName) -WorkingDirectory $TargetDir | Out-Null
  Set-Content -LiteralPath $log -Value ("OK " + (Get-Date -Format o)) -Encoding UTF8
} catch {
  Set-Content -LiteralPath $log -Value ("ERROR " + $_.Exception.Message) -Encoding UTF8
  try { Start-Process -FilePath (Join-Path $TargetDir $ExeName) -WorkingDirectory $TargetDir } catch {}
}
"#
}

/// Lanza el asistente que espera a que ORBIS se cierre, sustituye el portable
/// y lo vuelve a abrir. La app debe cerrarse justo después de llamar aquí.
pub fn install_update(zip_path: &Path, data_dir: &Path) -> Result<(), String> {
    if !zip_path.is_file() {
        return Err("El paquete de actualización ya no está en la carpeta de datos.".into());
    }
    let exe = std::env::current_exe()
        .map_err(|error| format!("No se pudo localizar el ejecutable actual: {error}."))?;
    let target = exe
        .parent()
        .ok_or_else(|| "El ejecutable no tiene una carpeta de instalación.".to_string())?;
    let updates_dir = data_dir.join("updates");
    fs::create_dir_all(&updates_dir)
        .map_err(|error| format!("No se pudo crear la carpeta de actualizaciones: {error}."))?;
    let script_path = updates_dir.join("install-update.ps1");
    fs::write(&script_path, install_script())
        .map_err(|error| format!("No se pudo preparar el instalador: {error}."))?;
    let mut command = std::process::Command::new("powershell.exe");
    command
        .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-WindowStyle", "Hidden", "-File"])
        .arg(&script_path)
        .arg("-ProcessId")
        .arg(std::process::id().to_string())
        .arg("-ZipPath")
        .arg(zip_path)
        .arg("-TargetDir")
        .arg(target)
        .arg("-ExeName")
        .arg(UPDATE_EXE_NAME);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    command
        .spawn()
        .map_err(|error| format!("No se pudo iniciar el instalador de la actualización: {error}."))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_manifest() -> UpdateManifest {
        UpdateManifest {
            version: "2.0.1".into(),
            asset: "ORBIS-2.0.1-win64.zip".into(),
            url: "https://github.com/eddydktslorp/ORBIS/releases/download/2.0.1/ORBIS-2.0.1-win64.zip".into(),
            sha256: "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef".into(),
            size: 123,
            notes: "Correcciones.".into(),
        }
    }

    #[test]
    fn comparar_versiones() {
        assert!(is_newer("2.0.1", "2.0.0"));
        assert!(is_newer("v2.1", "2.0.9"));
        assert!(!is_newer("2.0.0", "2.0.0"));
        assert!(!is_newer("1.9.9", "2.0.0"));
        assert!(is_newer("3", "2.99.99"));
    }

    #[test]
    fn manifiesto_y_nombre_seguro() {
        let manifest = parse_manifest(&serde_json::to_string(&sample_manifest()).unwrap()).unwrap();
        assert_eq!(manifest.version, "2.0.1");
        assert_eq!(safe_asset_name(&manifest), "ORBIS-2.0.1-win64.zip");
        let mut bad = sample_manifest();
        bad.asset = "../../otro.exe".into();
        assert_eq!(safe_asset_name(&bad), "otro.exe");
        let mut bad = sample_manifest();
        bad.sha256 = "no-es-hash".into();
        assert!(parse_manifest(&serde_json::to_string(&bad).unwrap()).is_err());
    }

    #[test]
    fn encaja_con_el_manifiesto_de_la_release() {
        let manifest = sample_manifest();
        assert_eq!(manifest.version, "2.0.1");
        assert!(install_script().contains("Expand-Archive"));
        assert!(install_script().contains("ORBIS-update-"));
    }
}
