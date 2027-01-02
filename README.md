# ORBIS

ORBIS es un **estudio de descargas nativo para Windows 10/11 x64**, para uso personal:
guarda video, música, galerías de fotos y archivos directos desde una URL sin crear
cuentas. Está escrito en Rust con una interfaz OpenGL propia (`egui`/`eframe`). No usa
Electron, Tauri, WebView2 ni un servidor HTTP local: es una ventana Windows que habla
directamente con `yt-dlp`, `ffmpeg` y un descargador HTTP en Rust.

ORBIS es el nuevo nombre de **Descargador Universal**. Conserva la dirección de arte de
cromo líquido, azul cobalto y negro tinta, las tipografías Unbounded y Space Grotesk y
el arte orbital. La versión 2.0.0 añade **Studio 1.0** (sistema de diseño propio),
bandeja del sistema, respaldo local, actualizador integrado, inicio automático opcional y
mejoras de accesibilidad y pegado.

## Qué hace

- **Tres vistas:** Descargar, Cola y Ajustes, con barra superior fija, tema Seguir al
  sistema / Claro / Oscuro y preferencias persistentes.
- **Análisis:** yt-dlp obtiene título, canal, duración, miniatura y calidades. Si no hay
  formatos descargables, un escáner HTML en Rust busca imágenes y archivos.
- **Video y audio:** MP4, WebM, MKV, MOV y AVI; MP3, M4A, Opus, FLAC, WAV, Vorbis y
  ALAC; H.264, VP9 y AV1 como preferencia. WebM queda restringido a VP9/AV1 + Opus/Vorbis.
- **Opciones por descarga:** calidad máxima, formato de audio, contenedor, códec, nombre
  (`title_id`, `id_title`, `channel_title`), subtítulos por idioma, metadatos, miniatura,
  capítulos, velocidad máxima y fragmentos simultáneos.
- **Galerías:** escaneo de `og:image`, `twitter:image`, JSON-LD, `<img>`, `srcset`,
  atributos lazy (`data-src`, `data-bg`, `data-srcset`…), `<picture>`, fondos CSS,
  `image-set()`, `image_src`, precargas, iframes de reproductores conocidos y enlaces
  directos. Miniaturas remotas con caché y carga en segundo plano.
- **Descarga directa:** streaming HTTP en Rust para imágenes y archivos, con progreso,
  cancelación, nombres seguros, extensiones por URL/Content-Type y sin sobrescritura.
- **Cola nativa:** hasta 3 descargas a la vez (configurable), filtros, búsqueda, cancelar,
  reintentar, progreso, abrir archivo, mostrar en Explorer, copiar enlace, quitar del
  historial y limpiar finalizadas.
- **Persistencia:** preferencias en `data/preferences.json` e historial en
  `data/native-jobs.json`. Los trabajos activos que quedan al cerrar se restauran como
  interrumpidos y se pueden reintentar. Retención: 7 días; los archivos nunca se borran
  automáticamente.
- **Bandeja del sistema y cierre controlado:** desde el icono se puede mostrar u ocultar
  la ventana, buscar actualizaciones o salir. Al cerrar la ventana se cancelan las
  descargas activas, se espera a que se detengan (máximo 8 s) y se cierra la app. Si
  ORBIS se inicia con Windows y la opción de bandeja está activa, arranca oculto.
- **Respaldo local:** exporta e importa ajustes e historial en un único JSON dentro de
  `downloads\`. Restaurar no borra los archivos descargados.
- **Ajustes:** todos los valores de análisis y descarga, calidad de audio, subtítulos,
  incrustados, velocidad, fragmentos, analizar al pegar, avisos, animaciones, inicio
  automático y respaldo.
- **Opciones de acceso:** Referer y cookies de navegador (`chrome`, `edge`, `firefox`,
  `brave`, `chromium`) para yt-dlp.
- **Studio 1.0:** `StudioProvider`/`StudioTokens` centralizan paleta, tipografía y
  superficies; `assets/studio.css` replica los tokens para diseño. En Ajustes →
  «Diseño · Studio» se muestran los swatches y el estado del sistema.
- **Actualizador integrado:** consulta la última release de GitHub, avisa si hay una
  versión nueva y solo descarga cuando lo pides. Verifica tamaño y SHA-256, instala el
  paquete portable en la carpeta actual y reinicia la app. Nunca actualiza sin tu acción.
- **Inicio con Windows:** casilla opcional en Ajustes que registra/elimina ORBIS en
  `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` (solo usuario actual). ORBIS puede
  arrancar oculto en la bandeja.
- **Accesibilidad:** los controles publican semántica AccessKit con roles y etiquetas
  (incluidos los checkboxes); foco visible con Tab y atajos `Ctrl+1` Descargar, `Ctrl+2`
  Cola, `Ctrl+3` o `Ctrl+,` Ajustes cuando no se está escribiendo.
- **Pegado:** ORBIS mantiene la ventana visible y enfocada al pegar en el campo de URL; si
  «Analizar automáticamente al pegar» está activo, inicia el análisis. `Enter` analiza.
- **Autoría visible:** en Ajustes, el botón «Por eddydktslorp» abre el perfil de GitHub
  del creador.

## Inicio rápido

1. Descarga el paquete de la
   [release 2.0.0](https://github.com/eddydktslorp/ORBIS/releases/tag/2.0.0).
2. Descomprímelo en una carpeta con permisos de escritura.
3. Ejecuta `ORBIS.exe`.

Comandos equivalentes en PowerShell:

```powershell
Invoke-WebRequest "https://github.com/eddydktslorp/ORBIS/releases/download/2.0.0/ORBIS-2.0.0-win64.zip" -OutFile "ORBIS-2.0.0-win64.zip"
Expand-Archive .\ORBIS-2.0.0-win64.zip -DestinationPath .\ORBIS
cd .\ORBIS
.\ORBIS.exe
```

El paquete portable contiene `ORBIS.exe`, `LEEME.txt`, `LICENSE`,
`vista-previa.jpg` y los binarios externos `bin\yt-dlp.exe` y `bin\ffmpeg.exe`. Al
ejecutarlo se crean `data\` (preferencias e historial), `downloads\` (salida) y `.tmp\`
(temporal) junto al ejecutable.

## Requisitos de ejecución

- **Windows 10/11 x64** y controladores de GPU compatibles con OpenGL (la interfaz usa
  `glow`).
- **yt-dlp.exe y ffmpeg.exe**: se incluyen en el ZIP. Desde el código deben estar en
  `bin\` junto al proyecto/ejecutable o en el `PATH`; también se pueden indicar con
  `YTDLP_PATH` y `FFMPEG_PATH`.
- **Node.js, Deno o Bun (opcional):** si están en el `PATH`, se pasan a yt-dlp como
  motor JavaScript para sitios que lo necesitan. La interfaz y la descarga directa no
  dependen de Node.
- **PowerShell integrado en Windows** para la autoactualización portable; no requiere
  privilegios de administrador.
- Para compilar, consulta la guía siguiente.

## Compilar desde el código

La guía completa, con requisitos de MSVC/GNU, w64devkit, `libgcc_eh`, recursos PE,
pruebas y empaquetado, está en **[docs/COMPILACION.md](docs/COMPILACION.md)**. Resumen:

```powershell
git clone https://github.com/eddydktslorp/ORBIS.git
cd ORBIS
# coloca yt-dlp.exe y ffmpeg.exe en bin\ (ver la guía)
cargo test --locked
cargo build --release --locked
.\target\release\orbis.exe
```

Si usas el toolchain GNU, activa antes `stable-x86_64-pc-windows-gnu` y w64devkit en el
`PATH` como se explica en la guía. Para preparar el ZIP y el manifiesto:

```powershell
powershell -ExecutionPolicy Bypass -File .\scripts\build-release.ps1
```

La salida queda en `dist\ORBIS\`, `dist\ORBIS-2.0.0-win64.zip`, `dist\ORBIS-update.json`
y `dist\SHA256SUMS.txt`. El script ejecuta las pruebas y compila en modo release.

## Estructura y arquitectura

```text
src/
  main.rs              Ventana nativa, icono, TEMP, --analyze, --check-update y --tray
  app.rs               UI egui: vistas, widgets, pintura, atajos, bandeja y QA
  tray.rs              Icono de bandeja, menú y eventos
  theme.rs             StudioTokens, paletas clara/oscura, fuentes y estilos
  studio.rs            StudioProvider y espejo de tokens Studio
  settings_support.rs  Ko-fi, perfil GitHub y guardado del QR de apoyo
  updater.rs           Consulta releases, descarga SHA-256 e instalación portable
  autostart.rs         Registro HKCU para «Iniciar con Windows»
  sha256.rs            SHA-256 propio para verificar actualizaciones
  images.rs            Carga asíncrona de miniaturas con cola limitada
  model.rs             Preferencias, opciones, trabajos, resultados y serialización
  store.rs             Rutas, JSON atómico, restauración y respaldo
  analyze.rs           Orquesta yt-dlp → escáner HTML
  scanner.rs           Extracción HTML, srcset, CSS, JSON-LD, image-set y embeds
  ytdlp.rs             Argumentos, proceso yt-dlp, progreso, errores y descarga
  direct.rs            Descarga directa HTTP, nombres seguros y progreso
  engine.rs            Cola, concurrencia, cancelación, reintentos, historial y persistencia
  net.rs               Cliente HTTP, límites de página/imagen y validación de URL
  integration_tests.rs Servidor HTTP local para pruebas de integración
assets/                Arte PNG, icono, QR, Studio CSS, fuentes TTF y licencias OFL
  app.rc / icon.ico     Icono y versión incrustados en el ejecutable
build.rs               Compilación del recurso Windows de icono/versión
docs/                  Guía de compilación, capturas, LEEME y notas de release
scripts/               Empaquetado reproducible de la release
```

- **Rendimiento:** perfil release con LTO delgado, una unidad de código y símbolos
  eliminados. Cola, descargas y miniaturas trabajan en hilos; la UI solo lee estado
  compartido. Las animaciones se pueden desactivar en Ajustes.
- **Recursos embebidos:** wordmarks ORBIS (`assets/wordmark-*.png`), `chrome-orb.png`,
  `brand-chrome.png`, `icon.png`, `apoyo_qr.png`, `studio.css` y fuentes TTF derivadas de
  Space Grotesk y Unbounded (SIL OFL, licencias en `assets/fonts/`). No hay peticiones a
  Google Fonts ni CDN.
- **Sin puertos locales:** la app no abre un servidor HTTP ni una API.
- **Datos locales:** preferencias, historial y respaldo son archivos JSON legibles que
  puedes copiar o respaldar. No hay telemetría.
- **Privacidad de red:** el HTML remoto se interpreta como datos y nunca se ejecuta;
  las cookies de navegador solo las usa yt-dlp para video/audio, no la descarga directa.
- **Actualizador:** el ZIP y su SHA-256 se verifican antes de reemplazar la carpeta
  portable y reiniciar; solo se descarga tras pulsar «Actualizar» o solicitar la
  comprobación. No hay rollback automático ni firma Authenticode.

## Desarrollo y pruebas

`cargo test --locked` ejecuta **22 pruebas**: 20 unitarias y 2 de integración con un
servidor TCP local, sin Internet. Cubren:

- análisis de candidatos HTML, lazy images, `image-set` y JSON-LD;
- argumentos de yt-dlp para audio, WebM y contenedores; parseo de progreso;
- nombres seguros y unicidad de archivos directos;
- preferencias antiguas, BOM, saneamiento WebM/H.264 y tokens Studio;
- historial, restauración de trabajos interrumpidos y respaldo local;
- cancelación en cola, SHA-256 y manifiesto del actualizador;
- análisis → descarga directa → persistencia en disco con servidor local;
- inicio automático (clave HKCU y ruta entre comillas);
- copia del QR de apoyo sin sobrescribir.

Además se validó en ejecución real con capturas nativas de las vistas Descargar, Cola y
Ajustes en tema oscuro y claro, análisis HTTPS, descarga directa HTTPS y paquete
portable. `--analyze URL`, `--check-update` y `--tray` permiten diagnóstico sin abrir la
interfaz. Los ganchos `ORBIS_INITIAL_VIEW`, `ORBIS_AUTO_URL`, `ORBIS_AUTO_DOWNLOAD`,
`ORBIS_ADVANCED`, `ORBIS_SCROLL_Y`, `ORBIS_SCREENSHOT_TO` y
`ORBIS_SCREENSHOT_DELAY_MS` son solo para QA reproducible; no afectan al uso normal.

## Capturas

![ORBIS nativo en Windows: vista Descargar](docs/preview.jpg)

![ORBIS: cola de descargas con un video completado](docs/cola.jpg)

![ORBIS: Ajustes con Studio, apoyo y autoría](docs/ajustes-apoyo.jpg)

![ORBIS: respaldo local y actualizador en Ajustes](docs/ajustes-respaldo.jpg)

## Límites conocidos

- No se admite DRM ni se eluden pagos, inicios de sesión o restricciones de acceso.
- El escáner no ejecuta JavaScript; páginas que cargan todo dinámicamente pueden
  necesitar yt-dlp o la URL directa del medio.
- Las listas se analizan (hasta 100 elementos) y se muestran como candidatos; no se
  encola una lista completa como un único trabajo.
- Las cookies de navegador solo las usa yt-dlp (video/audio), no la descarga directa.
- Los binarios yt-dlp/ffmpeg se actualizan aparte; si un sitio cambia, actualiza yt-dlp.
- El actualizador sustituye la carpeta del ejecutable portable; si ejecutas desde
  `target\debug` o `cargo run`, no está pensado para instalarse encima. No hay rollback
  automático ni instalador MSI firmado.
- No hay coordinación entre varias instancias que usen la misma carpeta de datos.
- No sincroniza entre equipos ni usa cuentas o nube.
- El inicio con Windows depende de la clave `Run` del usuario; políticas, antivirus o
  el propio Windows pueden bloquearlo.
- Solo existe para Windows x64; no hay versiones para Windows 10 verificadas, Windows
  ARM, macOS, Linux, Android ni iOS. Esta entrega se ejecutó y revisó en Windows 11 Pro
  (10.0.26200) x64; no se probó en Windows 10.
- No se reproduce video dentro de ORBIS; tras descargar, el botón «Abrir archivo» usa la
  aplicación asociada de Windows.

## Licencia y autoría

© 2027 **eddydktslorp**. Repositorio:
[https://github.com/eddydktslorp/ORBIS](https://github.com/eddydktslorp/ORBIS).

ORBIS se distribuye bajo [PolyForm Noncommercial License 1.0.0](LICENSE). Puedes usar,
copiar, modificar y redistribuir el proyecto sin coste para fines no comerciales,
siempre que conserves el aviso de autoría y la licencia. El uso comercial no está
permitido. Es una licencia de código disponible, no una licencia aprobada por la OSI
como código abierto.

Las fuentes Space Grotesk y Unbounded están bajo SIL Open Font License 1.1; los textos
completos están en `assets/fonts/OFL-SpaceGrotesk.txt` y
`assets/fonts/OFL-Unbounded.txt`. `yt-dlp` y `ffmpeg` conservan sus licencias
respectivas (Unlicense/GPL según su distribución). Las dependencias y recursos de
terceros no quedan cubiertos por la licencia del código original.

## Apoyo

ORBIS es gratuito y no comercial. Si te sirve, puedes apoyar su desarrollo en
[Ko-fi](https://ko-fi.com/eddydktslorp) o con
[Yape (QR)](https://raw.githubusercontent.com/eddydktslorp/ORBIS/main/assets/apoyo_qr.png).
El apoyo es opcional y no desbloquea funciones.

<a href="https://raw.githubusercontent.com/eddydktslorp/ORBIS/main/assets/apoyo_qr.png">
  <img src="https://raw.githubusercontent.com/eddydktslorp/ORBIS/main/assets/apoyo_qr.png" alt="QR de apoyo de eddydktslorp (Yape)" width="180">
</a>
