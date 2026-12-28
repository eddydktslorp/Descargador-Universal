use std::env;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=assets/app.rc");
    println!("cargo:rerun-if-changed=assets/icon.ico");

    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let manifest = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let out_dir = PathBuf::from(env::var_os("OUT_DIR").expect("OUT_DIR"));
    let target_env = env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    let assets = manifest.join("assets");

    let (status, resource) = if target_env == "msvc" {
        let res = out_dir.join("descargador-universal.res");
        let status = Command::new(env::var("RC").unwrap_or_else(|_| "rc.exe".into()))
            .current_dir(&assets)
            .arg("/nologo")
            .arg("/fo")
            .arg(&res)
            .arg("app.rc")
            .status()
            .unwrap_or_else(|e| panic!("No se pudo ejecutar rc.exe para incrustar el icono: {e}"));
        (status, res)
    } else {
        let obj = out_dir.join("descargador-universal-icon.o");
        let windres = env::var("WINDRES").unwrap_or_else(|_| "windres".into());
        let status = Command::new(windres)
            .current_dir(&assets)
            .arg("--input")
            .arg("app.rc")
            .arg("--output")
            .arg(&obj)
            .arg("--output-format=coff")
            .status()
            .unwrap_or_else(|e| panic!("No se pudo ejecutar windres para incrustar el icono: {e}"));
        (status, obj)
    };

    if !status.success() {
        panic!("El compilador de recursos terminó con error al incrustar el icono");
    }
    println!("cargo:rustc-link-arg={}", resource.display());
}
