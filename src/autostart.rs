//! Inicio automático opcional de ORBIS mediante el registro de usuario de Windows.

use std::path::Path;
use std::process::Command;

pub const RUN_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
pub const VALUE_NAME: &str = "ORBIS";

fn quote_executable(path: &Path) -> String {
    format!("\"{}\"", path.display())
}

fn autostart_command(path: &Path, start_hidden: bool) -> String {
    if start_hidden {
        format!("{} --tray", quote_executable(path))
    } else {
        quote_executable(path)
    }
}

fn run_reg(args: &[&str]) -> Result<std::process::Output, String> {
    let mut command = Command::new("reg.exe");
    command.args(args);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    command
        .output()
        .map_err(|error| format!("No se pudo consultar el inicio automático: {error}."))
}

fn query_autostart(key: &str, value_name: &str) -> Result<bool, String> {
    let output = run_reg(&["query", key, "/v", value_name])?;
    Ok(output.status.success())
}

/// Registra o quita el valor de arranque del usuario actual. Solo toca
/// HKCU\Software\Microsoft\Windows\CurrentVersion\Run, nunca Machine.
pub fn set_autostart(enabled: bool, start_hidden: bool) -> Result<(), String> {
    let key = RUN_KEY;
    if enabled {
        let exe = std::env::current_exe()
            .map_err(|error| format!("No se pudo localizar ORBIS para el inicio automático: {error}."))?;
        let value = autostart_command(&exe, start_hidden);
        let output = run_reg(&[
            "add", key, "/v", VALUE_NAME, "/t", "REG_SZ", "/d", &value, "/f",
        ])?;
        if !output.status.success() {
            return Err("Windows no permitió registrar el inicio automático.".into());
        }
        return Ok(());
    }
    if !query_autostart(key, VALUE_NAME)? {
        return Ok(());
    }
    let output = run_reg(&["delete", key, "/v", VALUE_NAME, "/f"])?;
    if !output.status.success() {
        return Err("Windows no permitió quitar el inicio automático.".into());
    }
    Ok(())
}

/// Comprueba si el valor actual de arranque de ORBIS existe.
pub fn is_autostart_enabled() -> bool {
    query_autostart(RUN_KEY, VALUE_NAME).unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn el_mecanismo_usa_la_clave_de_usuario_y_la_ruta_entre_comillas() {
        assert_eq!(RUN_KEY, r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run");
        assert!(RUN_KEY.contains("CurrentVersion\\Run"));
        assert_eq!(VALUE_NAME, "ORBIS");
        assert_eq!(quote_executable(Path::new(r"C:\Program Files\ORBIS\ORBIS.exe")), r#""C:\Program Files\ORBIS\ORBIS.exe""#);
        assert_eq!(
            autostart_command(Path::new(r"C:\Program Files\ORBIS\ORBIS.exe"), true),
            r#""C:\Program Files\ORBIS\ORBIS.exe" --tray"#
        );
    }
}
