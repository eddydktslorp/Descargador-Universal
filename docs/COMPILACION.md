# Compilar ORBIS 2.0.0

Esta guía permite reproducir el ejecutable nativo y el paquete portable desde el
código fuente. Si solo quieres usar ORBIS, descarga el ZIP de
[GitHub Releases](https://github.com/eddydktslorp/ORBIS/releases/latest).

## 1. Requisitos de compilación

- Windows 10/11 x64.
- [Rust](https://rustup.rs/) estable. El proyecto se validó con Rust 1.101.0.
- Un enlazador y compilador de recursos de Windows. Hay dos rutas soportadas:
  - **MSVC (recomendada):** Visual Studio Build Tools con la carga «Desarrollo de
    escritorio con C++». Incluye `rc.exe` para incrustar icono y versión.
  - **GNU:** toolchain `stable-x86_64-pc-windows-gnu` y
    [w64devkit](https://github.com/skeeto/w64devkit/releases). Incluye el enlazador
    y `windres`. La compilación se validó con w64devkit 2.12.1.
- Los binarios externos de descarga, para ejecutar todas las funciones y para el ZIP:
  `bin\yt-dlp.exe` y `bin\ffmpeg.exe`.

`yt-dlp.exe` y `ffmpeg.exe` no se versionan. Descarga `yt-dlp.exe` de sus releases
oficiales y un `ffmpeg.exe` estático para Windows x64 (por ejemplo una build esencial
de gyan.dev) y colócalos en `bin\`. Las versiones usadas al preparar 2.0.0 fueron
yt-dlp 2026.12.12 y ffmpeg 6.1.1; sus hashes están en la sección final.

Node.js, Deno o Bun son opcionales: si yt-dlp encuentra uno en el `PATH`, lo usa como
motor JavaScript para sitios que lo requieren. La interfaz, el análisis HTML y las
descargas directas en Rust no necesitan Node.

## 2. Compilar con MSVC

Abre una **Developer PowerShell for VS 2022** (así `rc.exe` y el enlazador están en el
`PATH`):

```powershell
rustup toolchain install stable-msvc
rustup override set stable-msvc
cargo test --locked
cargo build --release --locked
```

El resultado es `target\release\orbis.exe`. `build.rs` compila `assets\app.rc` con
`rc.exe` para incrustar el icono multirresolución, la versión 2.0.0 y la autoría.

## 3. Compilar con GNU y w64devkit

Instala el target GNU y descomprime w64devkit en
`%USERPROFILE%\w64devkit\w64devkit`:

```powershell
rustup toolchain install stable-x86_64-pc-windows-gnu
$env:RUSTUP_TOOLCHAIN = "stable-x86_64-pc-windows-gnu"
$env:PATH = "$env:USERPROFILE\w64devkit\w64devkit\bin;$env:USERPROFILE\.cargo\bin;$env:PATH"
cargo test --locked
cargo build --release --locked
```

Con w64devkit 2.12.1 y este target fue necesario proporcionar el nombre
`libgcc_eh.a` que pide el enlazador: se copia `libgcc.a` con ese nombre en la carpeta
del GCC de w64devkit.

```powershell
$gcc = Get-ChildItem "$env:USERPROFILE\w64devkit\w64devkit\lib\gcc\x86_64-w64-mingw32" -Directory | Select-Object -First 1
Copy-Item "$($gcc.FullName)\libgcc.a" "$($gcc.FullName)\libgcc_eh.a"
```

`build.rs` usará `windres` para el mismo recurso PE del icono y la versión.

> Nota: si el `rc.exe` de MSVC no está disponible, `build.rs` falla con un mensaje
> claro. Usa una Developer PowerShell o instala el componente C++ de Build Tools. Si
> usas el target GNU sin w64devkit en el `PATH`, verás un error de `windres` o del
> enlazador.

## 4. Ejecutar y probar

Desde la raíz del repositorio:

```powershell
cargo run --release --locked
cargo test --locked
target\release\orbis.exe --check-update
target\release\orbis.exe --analyze "https://ejemplo.com/galeria"
```

La versión compilada también se puede lanzar directamente con
`target\release\orbis.exe`. Para que encuentre `bin\` y `assets\`, inicia desde la raíz
del repositorio o usa `ORBIS_HOME`. El arranque normal crea `data\`, `downloads\` y una
carpeta temporal `.tmp\` junto a la raíz detectada. `--tray` inicia oculto en la
bandeja. `--check-update` y `--analyze` son ayudas de diagnóstico sin interfaz.

La versión 2.0.0 se compiló y ejecutó en Windows 11 Pro (10.0.26200) x64. No se probó
en Windows 10 ni en Windows ARM.

Pruebas: `cargo test` ejecuta 20 pruebas unitarias y 2 de integración con un servidor
HTTP local y datos temporales. No necesitan Internet. Las pruebas de integración cubren
análisis, descarga directa, persistencia y la verificación SHA-256 del actualizador.

## 5. Preparar la release portable

Coloca `yt-dlp.exe` y `ffmpeg.exe` en `bin\` y ejecuta desde la raíz:

```powershell
powershell -ExecutionPolicy Bypass -File scripts\build-release.ps1
```

El script ejecuta las pruebas, compila `--release --locked`, arma
`dist\ORBIS\` (ejecutable, binarios, `LEEME.txt`, `LICENSE`, vista previa), crea
`dist\ORBIS-2.0.0-win64.zip`, calcula SHA-256 y escribe `dist\ORBIS-update.json` y
`dist\SHA256SUMS.txt`. El manifiesto es el que consulta el actualizador integrado.
Para omitir las pruebas cuando ya las ejecutaste: `-SkipTests`. Las notas del manifiesto
se leen de `docs\RELEASE_NOTES.txt`.

Antes de compilar, el script añade `--remap-path-prefix` para sustituir `%USERPROFILE%`
por `~` en las rutas que Rust incrusta en el ejecutable. Así el binario publicado no
expone la carpeta personal usada durante la compilación.

El empaquetado no versiona `dist\`, `bin\`, `data\`, `downloads\`, `target\` ni
`.tmp\`. Publica en la release de GitHub el ZIP, `ORBIS-update.json` y
`SHA256SUMS.txt` del mismo número de versión. La URL de descarga del manifiesto sigue
el formato `releases/download/<versión>/<activo>`.

## 6. Variables útiles

| Variable | Uso |
|---|---|
| `ORBIS_HOME` | Raíz de la app; normalmente se detecta desde el cwd o el ejecutable |
| `ORBIS_DATA_DIR` | Carpeta de preferencias, historial y actualizaciones |
| `DOWNLOAD_DIR` | Carpeta de descargas |
| `YTDLP_PATH`, `FFMPEG_PATH` | Rutas explícitas a los binarios externos |
| `MAX_CONCURRENT`, `MAX_JOBS` | Concurrencia (1–16) y tamaño del historial |
| `ORBIS_UPDATE_API_URL` | API de releases alternativa para probar el actualizador |
| `ORBIS_ERROR_LOG` | Log mínimo de errores de arranque o ventana |
| `ORBIS_INITIAL_VIEW`, `ORBIS_AUTO_URL`, `ORBIS_AUTO_DOWNLOAD`, `ORBIS_ADVANCED`, `ORBIS_SCROLL_Y`, `ORBIS_SCREENSHOT_TO`, `ORBIS_SCREENSHOT_DELAY_MS` | Ganchos de QA para capturas reproducibles; no afectan al uso normal |

Las variables de QA solo se usan para generar capturas de documentación. No son
necesarias para usar ORBIS.

## 7. Problemas frecuentes

- **`Could not create temporary directory!` al ejecutar yt-dlp:** yt-dlp es un
  ejecutable PyInstaller que necesita `TEMP` escribible. ORBIS crea y fija `.tmp\`
  automáticamente para sus procesos hijos. Si lanzas `bin\yt-dlp.exe` a mano desde la
  terminal, define `TEMP` y `TMP` a una carpeta escribible.
- **`windres`/`rc.exe` no encontrado:** revisa que el kit o la Developer PowerShell
  correspondiente estén en el `PATH` antes de invocar Cargo.
- **`libgcc_eh.a` no encontrado con GNU:** aplica la copia de la sección 3.
- **La actualización no aparece:** confirma que `Cargo.toml`, `assets\app.rc`,
  `LEEME.txt` y el manifiesto publicado usan la misma versión, y que la release de
  GitHub tiene el ZIP y `ORBIS-update.json` adjuntos.
- **Descarga de un sitio concreto falla:** actualiza `yt-dlp.exe`; es la herramienta que
  mantiene los extractores. La app no necesita recompilarse para ello.

## 8. Datos de referencia de los binarios usados

| Archivo | Versión | SHA-256 |
|---|---|---|
| `bin\yt-dlp.exe` | 2026.12.12 | `4ecf269cf8d492df9a1e5c8b52658a2b531bb18cb7739045229707fa3d8c76b6` |
| `bin\ffmpeg.exe` | 6.1.1-essentials_build-www.gyan.dev | `04e1307997530f9cf2fe35cba2ca7e8875ca91da02f89d6c7243df819c94ad00` |

Estos binarios conservan sus licencias originales. Consulta las páginas oficiales de
[yt-dlp](https://github.com/yt-dlp/yt-dlp) y [FFmpeg](https://ffmpeg.org/) para
actualizarlos. ORBIS no ejecuta shell para llamarlos: pasa argumentos directamente.
