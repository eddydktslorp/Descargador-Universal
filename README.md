# ORBIS · 2.0.0

**Autor:** [eddydktslorp](https://github.com/eddydktslorp)

Aplicación **nativa de escritorio para Windows**, escrita en **Rust**, con interfaz
propia en OpenGL mediante `egui`/`eframe`. No usa Electron, Tauri, WebView2 ni un
servidor HTTP local: es una ventana Windows normal que llama directamente a `yt-dlp`,
`ffmpeg` y un descargador HTTP en Rust.

ORBIS es el nuevo nombre de **Descargador Universal**. Conserva la identidad de
**cromo líquido, azul cobalto y negro tinta**, las tipografías Unbounded y Space
Grotesk y el arte orbital. La versión 2.0.0 añade **Studio** (sistema de diseño
propio), actualizador integrado, inicio automático opcional y una tarjeta de apoyo
al proyecto con Ko-fi y QR de Yape.

![ORBIS nativo en Windows](docs/preview.jpg)

## Uso rápido

La **release 2.0.0** está publicada en
[GitHub Releases](https://github.com/eddydktslorp/ORBIS/releases/tag/2.0.0).

Descarga `ORBIS-2.0.0-win64.zip`, descomprímelo y ejecuta `ORBIS.exe`. El paquete
portable incluye `yt-dlp.exe` y `ffmpeg.exe` en `bin\`, junto con `LEEME.txt`,
`LICENSE` y una vista previa.

Si compilas desde el código, el ejecutable local queda en:

```text
target\release\orbis.exe
```

La carpeta preparada para distribuir es `dist\ORBIS\`; el ZIP listo para publicar es
`dist\ORBIS-2.0.0-win64.zip`.

Requisitos de ejecución:

- Windows 10/11 x64.
- `yt-dlp.exe` y `ffmpeg.exe` en `bin\` junto al ejecutable/proyecto, o en el `PATH`.
  También se pueden indicar con `YTDLP_PATH` y `FFMPEG_PATH`.
- Node.js es **opcional**: si existe en el `PATH`, la app lo pasa a yt-dlp como motor
  JavaScript para los sitios que lo necesitan (por ejemplo YouTube). La interfaz y la
  descarga directa no dependen de Node.
- Para la autoactualización en Windows se usa PowerShell y el instalador integrado
  (sin privilegios de administrador).

Estructura portable:

```text
ORBIS\
  ORBIS.exe
  LEEME.txt
  LICENSE
  vista-previa.jpg
  bin\yt-dlp.exe
  bin\ffmpeg.exe
  data\                 (se crea al usar la app)
  downloads\            (salida; configurable)
```

Los binarios externos no se versionan en Git por tamaño. El ZIP de la release los
incluye en `bin\`; si compilas desde el código, colócalos ahí o en el `PATH`.

## Qué hace

- **Tres vistas:** Descargar, Cola y Ajustes, con barra superior fija, tema Seguir al
  sistema / Claro / Oscuro y persistencia.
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
- **Ajustes:** todos los valores de análisis y descarga, calidad de audio, subtítulos,
  incrustados, velocidad, fragmentos, analizar al pegar, avisos, animaciones e inicio
  automático.
- **Opciones de acceso:** Referer y cookies de navegador (`chrome`, `edge`, `firefox`,
  `brave`, `chromium`) para yt-dlp.
- **Estudio de diseño:** `Studio 1.0` centraliza la paleta, tipografía y superficies en
  `StudioProvider`/`StudioTokens`; `assets/studio.css` replica los tokens para diseño.
  En Ajustes → «Diseño · Studio» se muestran los swatches y el estado del sistema.
- **Actualizador integrado:** consulta la última release de GitHub, avisa si hay una
  versión nueva y solo descarga cuando lo pides. Verifica tamaño y SHA-256, instala el
  paquete portable en la carpeta actual y reinicia la app. Nunca actualiza sin tu acción.
- **Inicio con Windows:** casilla opcional en Ajustes que registra/elimina ORBIS en
  `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` (solo el usuario actual).
- **Apoyo y autoría:** en Ajustes, tarjeta «Apoyo y autoría» con botón de
  [Ko-fi](https://ko-fi.com/eddydktslorp), QR de Yape visible y descargable sin
  sobrescribir, y acceso al perfil GitHub de
  [eddydktslorp](https://github.com/eddydktslorp).
- **Accesibilidad:** los controles personalizados publican semántica AccessKit con
  roles/etiquetas (incluidos los checkboxes), el foco es visible con Tab y los atajos de
  teclado funcionan cuando no se está escribiendo: `Ctrl+1` Descargar, `Ctrl+2` Cola,
  `Ctrl+3` Ajustes y `Ctrl+,` Ajustes.
- **Portapapeles y pegado:** al pegar en el campo de URL, ORBIS mantiene la ventana
  visible y enfocada; si «Analizar automáticamente al pegar» está activo, inicia el
  análisis automáticamente. `Enter` también analiza.

![Ajustes de ORBIS: Studio, Ko-fi y QR de Yape](docs/ajustes-apoyo.jpg)

## Identidad visual y rendimiento

- Recursos embebidos: wordmarks ORBIS (`assets/wordmark-*.png`), `chrome-orb.png`,
  `brand-chrome.png`, `icon.png`, `apoyo_qr.png`, `studio.css` y fuentes TTF derivadas
  de Space Grotesk y Unbounded (SIL OFL, licencias en `assets/fonts/`). No hay peticiones
  a Google Fonts ni CDN.
- Icono propio incrustado como recurso PE (16–256 px) en el `.exe`, además del icono
  de ventana; `assets/app.rc` incluye versión de producto 2.0.0 y autoría.
- Perfil release con LTO delgado, una unidad de código y símbolos eliminados.
- Cola y progreso actualizados por hilos de trabajo; la UI solo lee estado compartido.
- Miniaturas y portadas en un almacén con cola limitada a 4 descargas simultáneas.
- Animaciones suaves con repintado moderado y opción para desactivarlas en Ajustes.

## Desarrollo

Rust estable. La compilación se validó con el target **GNU**
(`stable-x86_64-pc-windows-gnu`) y el kit portable
[w64devkit](https://github.com/skeeto/w64devkit) en el `PATH`. En PowerShell:

```powershell
$env:RUSTUP_TOOLCHAIN = "stable-x86_64-pc-windows-gnu"
$env:PATH = "$env:USERPROFILE\w64devkit\w64devkit\bin;$env:USERPROFILE\.cargo\bin;$env:PATH"
cargo test
cargo build --release
cargo run --release
```

Con w64devkit 2.12.1 fue necesario copiar `libgcc.a` como `libgcc_eh.a` en su carpeta
`lib\gcc\x86_64-w64-mingw32\...` porque el enlazador de Rust pide ese nombre. La ruta
oficial recomendada es usar el toolchain **MSVC** con Visual Studio Build Tools
(componente C++); el código no depende de GNU. `build.rs` compila `assets/app.rc` con
`windres` (GNU) o `rc.exe` (MSVC) para incrustar icono y versión. El toolchain MSVC
activo sin `rc.exe` no puede ejecutar ese paso.

Diagnóstico sin interfaz:

```powershell
target\debug\orbis.exe --analyze "https://ejemplo.com/galeria"
target\debug\orbis.exe --check-update
```

### Variables de entorno

| Variable | Uso |
|---|---|
| `ORBIS_HOME` | Raíz de la app (por defecto se detecta subiendo desde el cwd/ejecutable) |
| `ORBIS_DATA_DIR` | Carpeta de `preferences.json`, `native-jobs.json` y `updates/` |
| `DOWNLOAD_DIR` | Carpeta de descargas |
| `YTDLP_PATH`, `FFMPEG_PATH` | Rutas explícitas a los binarios |
| `MAX_CONCURRENT` | Descargas simultáneas, 1–16 (3 por defecto) |
| `MAX_JOBS` | Tamaño máximo del historial (500 por defecto) |
| `ORBIS_UPDATE_API_URL` | URL alternativa de la API de releases para probar el actualizador |
| `ORBIS_ERROR_LOG` | Ruta de un log mínimo de arranque/errores de ventana |

`ORBIS_INITIAL_VIEW`, `ORBIS_AUTO_URL`, `ORBIS_AUTO_DOWNLOAD`, `ORBIS_ADVANCED`,
`ORBIS_SCROLL_Y`, `ORBIS_SCREENSHOT_TO` y `ORBIS_SCREENSHOT_DELAY_MS` son ganchos de
QA usados para capturas reproducibles; no afectan al uso normal.

### Estructura

```text
src/
  main.rs              Ventana nativa, icono, TEMP, --analyze y --check-update
  app.rs               UI egui: vistas, widgets, pintura, atajos y capturas de QA
  theme.rs             StudioTokens, paletas clara/oscura, fuentes y estilos
  studio.rs            StudioProvider y espejo de tokens Studio
  settings_support.rs  Ko-fi, perfil GitHub y guardado del QR de apoyo
  updater.rs           Consulta releases, descarga SHA-256 e instalación portable
  autostart.rs         Registro HKCU para «Iniciar con Windows»
  sha256.rs            SHA-256 propio para verificar actualizaciones
  images.rs            Carga asíncrona de miniaturas con cola limitada
  model.rs             Preferencias, opciones, trabajos, resultados y serialización
  store.rs             Rutas, lectura/escritura atómica JSON y restauración
  analyze.rs           Orquesta yt-dlp → escáner HTML
  scanner.rs           Extracción HTML, srcset, CSS, JSON-LD, image-set y embeds
  ytdlp.rs             Argumentos, proceso yt-dlp, progreso, errores y descarga
  direct.rs            Descarga directa HTTP, nombres seguros y progreso
  engine.rs            Cola, concurrencia, cancelación, reintentos, historial y persistencia
  net.rs               Cliente HTTP, límites de página/imagen y validación de URL
assets/                Arte PNG, icono, QR, Studio CSS, fuentes TTF y licencias OFL
  app.rc               Icono y versión incrustados en el ejecutable
  icon.ico             Icono multirresolución (16–256 px)
build.rs               Compilación del recurso Windows de icono/versión
docs/                  Vista previa y capturas de la documentación
```

### Release 2.0.0

- `dist/ORBIS-2.0.0-win64.zip` y `dist/ORBIS-update.json` se preparan localmente.
- El repositorio publica la release `2.0.0` en GitHub con el ZIP, el manifiesto y las
  notas; la app usa `ORBIS-update.json` para futuras actualizaciones.
- Los binarios `yt-dlp.exe` y `ffmpeg.exe` del paquete son herramientas externas y se
  actualizan aparte cuando cambian los sitios; consulta sus licencias y proyectos de
  origen.

## Pruebas

`cargo test` cubre 17 pruebas de lógica:

- análisis de candidatos HTML, lazy images, `image-set` y JSON-LD;
- argumentos de yt-dlp para audio, WebM y contenedores;
- parseo de progreso y rechazo de páginas sin formatos;
- nombres seguros y unicidad de archivos directos;
- preferencias antiguas, BOM, saneamiento WebM/H.264;
- historial: trabajos activos restaurados como interrumpidos;
- análisis de una página local con caída al escáner HTML;
- cancelación en cola;
- SHA-256, comparación de versiones y manifiesto del actualizador;
- autostart: clave HKCU y ruta entre comillas;
- QR de apoyo: copia sin sobrescribir;
- tokens Studio con contraste en ambos temas.

Además se validó en ejecución real con capturas nativas de las vistas Descargar, Cola y
Ajustes en tema oscuro y claro, y con un servidor local de fixtures para análisis,
galería y descargas directas. Los scripts temporales de QA no forman parte del producto.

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

## Seguridad y privacidad

- La aplicación de escritorio **no abre ningún puerto HTTP** ni expone una API.
- Preferencias, historial y descargas viven solo en este equipo. No hay telemetría.
- El HTML remoto se interpreta como datos; nunca se ejecuta en la app.
- Los nombres de archivo se sanean y las descargas directas se escriben en temporal y se
  renombran al completar.
- yt-dlp y ffmpeg se ejecutan directamente, sin shell, con `CREATE_NO_WINDOW` y una
  carpeta temporal propia; ffmpeg se usa para unir/convertir medios.
- El actualizador y los enlaces externos solo se ejecutan cuando el usuario pulsa una
  acción; las descargas de actualización se verifican por SHA-256 antes de instalarse.
- El inicio automático solo añade un valor en el registro del usuario actual y se puede
  desactivar desde Ajustes.
- El modo `--analyze` y `--check-update` son ayudas de diagnóstico y no abren interfaz.

## Licencia

© 2027 **eddydktslorp**. ORBIS se distribuye bajo la
[PolyForm Noncommercial License 1.0.0](LICENSE). Puedes usar, copiar, modificar y
redistribuir el proyecto sin coste para fines no comerciales, siempre que conserves el
aviso de autoría (`Required Notice`) y la licencia. El uso comercial no está permitido.
Es una licencia de código disponible, no una licencia de código abierto aprobada por la
OSI.

Las fuentes Space Grotesk y Unbounded están bajo SIL Open Font License 1.1; los textos
completos están en `assets/fonts/OFL-SpaceGrotesk.txt` y
`assets/fonts/OFL-Unbounded.txt`. El QR de apoyo procede del proyecto público
[SOLES](https://github.com/eddydktslorp/SOLES). `yt-dlp` y `ffmpeg` conservan sus
licencias respectivas (Unlicense/GPL según su distribución; ffmpeg-static se distribuye
como GPL). Las dependencias y recursos de terceros no quedan cubiertos por la licencia
del código original.
