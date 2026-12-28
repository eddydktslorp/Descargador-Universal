# Descargador Universal · 1.0.0

**Autor:** [eddydktslorp](https://github.com/eddydktslorp)

Aplicación **nativa de escritorio para Windows**, escrita en **Rust**, con interfaz
propia en OpenGL mediante `egui`/`eframe`. No usa Electron, Tauri, WebView2 ni un
servidor HTTP local: es una ventana Windows normal que llama directamente a `yt-dlp`,
`ffmpeg` y un descargador HTTP en Rust.

La identidad visual de la etapa anterior se conserva y se adaptó a escritorio:
**cromo líquido, azul cobalto y negro tinta**, tipografías propias Unbounded y Space
Grotesk, ilustración SVG convertida a PNG de alta resolución, fondos con auroras,
retícula, destellos, animación de arte y controles nativos con acabados de metal pulido.

![Descargador Universal nativo en Windows](docs/preview.jpg)

## Uso rápido

La **release 1.0.0** está publicada en
[GitHub Releases](https://github.com/eddydktslorp/Descargador-Universal/releases/tag/1.0.0).

El ejecutable compilado está en:

```text
target\release\descargador-universal.exe
```

También se prepara una carpeta portable en `dist\DescargadorUniversal\` con el `.exe`,
`yt-dlp.exe` y `ffmpeg.exe` en `bin\`. El paquete listo para publicar es
`dist\DescargadorUniversal-1.0.0-win64.zip`.

Requisitos de ejecución:

- Windows 10/11 x64.
- `yt-dlp.exe` y `ffmpeg.exe` en `bin\` junto al ejecutable/proyecto, o en el `PATH`.
  También se pueden indicar con `YTDLP_PATH` y `FFMPEG_PATH`.
- Node.js es **opcional**: si existe en el `PATH`, la app lo pasa a yt-dlp como motor
  JavaScript para los sitios que lo necesitan (por ejemplo YouTube). La interfaz y la
  descarga directa no dependen de Node.

Coloca la aplicación en una carpeta con esta forma:

```text
DescargadorUniversal\
  DescargadorUniversal.exe
  bin\yt-dlp.exe
  bin\ffmpeg.exe
  data\                 (se crea al usar la app)
  downloads\            (salida; configurable)
```

Los binarios externos no se versionan en Git por tamaño. El ZIP de la release los
incluye en `bin\`; si compilas desde el código, colócalos ahí o en el `PATH`.

## Qué hace

- **Tres vistas:** Descargar, Cola y Ajustes, con barra superior fija, tema Sistema /
  Claro / Oscuro y persistencia.
- **Análisis:** yt-dlp obtiene título, canal, duración, miniatura y calidades. Si no hay
  formatos descargables, un escáner HTML en Rust busca imágenes y archivos.
- **Video y audio:** MP4, WebM, MKV, MOV y AVI; MP3, M4A, Opus, FLAC, WAV, Vorbis y
  ALAC; H.264, VP9 y AV1 como preferencia. WebM queda restringido a VP9/AV1 + Opus/Vorbis.
  Sin tope artificial de tamaño por archivo; el único límite real es la capacidad del disco.
- **Opciones por descarga:** calidad máxima, formato de audio, contenedor, códec, nombre
  (`title_id`, `id_title`, `channel_title`), subtítulos por idioma, metadatos, miniatura,
  capítulos, velocidad máxima y fragmentos simultáneos.
- **Galerías:** escaneo de `og:image`, `twitter:image`, JSON-LD, `<img>`, `srcset`,
  atributos lazy (`data-src`, `data-bg`, `data-srcset`…), `<picture>`, fondos CSS,
  `image-set()`, `image_src`, precargas, iframes de reproductores conocidos y enlaces
  directos. Miniaturas remotas con caché, límite de tamaño y carga en segundo plano.
- **Descarga directa:** streaming HTTP en Rust para imágenes y archivos, con progreso,
  cancelación, nombres seguros, extensiones por URL/Content-Type y sin sobrescritura.
- **Cola nativa:** hasta 3 descargas a la vez (configurable), filtros, búsqueda, cancelling,
  reintento, progreso, abrir archivo, mostrar en Explorer, copiar enlace, quitar del
  historial y limpiar finalizadas.
- **Persistencia:** preferencias en `data/preferences.json` e historial en
  `data/native-jobs.json`. Los trabajos activos que quedan al cerrar
  se restauran como interrumpidos y se pueden reintentar. Retención: 7 días; los archivos
  nunca se borran automáticamente.
- **Ajustes:** todos los valores de análisis y descarga, calidad de audio, subtítulos,
  incrustados, velocidad, fragmentos, analizar al pegar, avisos y animaciones.
- **Opciones de acceso:** Referer y cookies de navegador (`chrome`, `edge`, `firefox`,
  `brave`, `chromium`) para yt-dlp.
- **Atajos de escritorio:** Enter analiza, pegar con “Analizar al pegar” inicia el
  análisis, y el arte, los iconos y las fuentes van embebidos en el ejecutable.

## Identidad visual y rendimiento

- Recursos embebidos: `assets/wordmark-*.png`, `chrome-orb.png`, `brand-chrome.png`,
  `icon.png` y fuentes TTF estáticas derivadas de Space Grotesk y Unbounded (SIL OFL,
  licencias en `assets/fonts/`). No hay peticiones a Google Fonts ni CDN.
- Icono propio incrustado como recurso PE (16–256 px) en el `.exe`, además del icono
  de ventana; `assets/app.rc` incluye versión, nombre de producto y autoría.
- Ejecutable release de ~9 MB (sin contar yt-dlp/ffmpeg); perfil con LTO delgado,
  una unidad de código y símbolos eliminados.
- Cola y progreso actualizados por hilos de trabajo; la UI solo lee estado compartido.
- Miniaturas y portadas en un almacén con cola limitada a 4 descargas simultáneas.
- Animaciones suaves con repintado moderado y opción para desactivarlas en Ajustes.

## Desarrollo

Rust estable (probado con 1.101). Desde la raíz:

```powershell
cargo test
cargo build --release
cargo run
```

El build se validó con el target **GNU** (`stable-x86_64-pc-windows-gnu`)
y el kit portable [w64devkit](https://github.com/skeeto/w64devkit) en el `PATH`. Con
w64devkit 2.12.1 fue necesario copiar `libgcc.a` como `libgcc_eh.a` en su carpeta
`lib\gcc\x86_64-w64-mingw32\...` porque el enlazador de Rust pide ese nombre. La ruta
oficial recomendada es usar el toolchain **MSVC** con Visual Studio Build Tools
(componente C++); el código no depende de GNU.

En este entorno se usaron:

```powershell
$env:PATH="$env:USERPROFILE\w64devkit\w64devkit\bin;$env:USERPROFILE\.cargo\bin;$env:PATH"
cargo test
cargo build --release
```

`build.rs` compila `assets/app.rc` con `windres` (GNU) o `rc.exe` (MSVC) para incrustar
el icono y la información de versión en el ejecutable.

Diagnóstico sin interfaz:

```powershell
target\debug\descargador-universal.exe --analyze "https://ejemplo.com/galeria"
```

### Variables de entorno

| Variable | Uso |
|---|---|
| `DESCARGADOR_HOME` | Raíz de la app (por defecto se detecta subiendo desde el cwd/ejecutable) |
| `DESCARGADOR_DATA_DIR` | Carpeta de `preferences.json` y `native-jobs.json` |
| `DOWNLOAD_DIR` | Carpeta de descargas |
| `YTDLP_PATH`, `FFMPEG_PATH` | Rutas explícitas a los binarios |
| `MAX_CONCURRENT` | Descargas simultáneas, 1–16 (3 por defecto) |
| `MAX_JOBS` | Tamaño máximo del historial (500 por defecto) |

### Estructura

```text
src/
  main.rs        Ventana nativa, icono, entorno temporal y modo --analyze
  app.rs         Interfaz egui completa: vistas, widgets, pintura, tema, pruebas visuales
  theme.rs       Paletas clara/oscura, fuentes y estilos
  images.rs      Carga asíncrona de miniaturas con cola limitada
  model.rs       Preferencias, opciones, trabajos, resultados y serialización
  store.rs       Rutas, lectura/escritura atómica JSON y restauración
  analyze.rs     Orquesta yt-dlp → escáner HTML
  scanner.rs     Extracción HTML, srcset, CSS, JSON-LD, image-set y embeds
  ytdlp.rs       Argumentos, proceso yt-dlp, progreso, errores y descarga
  direct.rs      Descarga directa HTTP, nombres seguros y progreso
  engine.rs      Cola, concurrencia, cancelación, reintentos, historial y persistencia
  net.rs         Cliente HTTP, límites de página/imagen y validación de URL
assets/          Arte PNG, icono, fuentes TTF y licencias OFL
  app.rc         Icono y versión incrustados en el ejecutable
  icon.ico       Icono multirresolución (16–256 px)
build.rs         Compilación del recurso Windows de icono/versión
docs/            Vista previa para la documentación
```

## Pruebas

`cargo test` cubre 10 pruebas de lógica:

- análisis de candidatos HTML, lazy images, `image-set` y JSON-LD;
- argumentos de yt-dlp para audio, WebM y contenedores;
- parseo de progreso y rechazo de páginas sin formatos;
- nombres seguros y unicidad de archivos directos;
- preferencias antiguas, BOM, saneamiento WebM/H.264;
- historial: trabajos activos restaurados como interrumpidos;
- análisis de una página local con caída al escáner HTML;
- cancelación en cola.

Además se validó en ejecución real (con un servidor local de fixtures y la app de
escritorio abierta): análisis nativo de video y galería, miniaturas, selección y
descarga en lote de dos fotos, descarga real MKV con metadatos, conversión de audio a
Vorbis/OGG, cola persistente tras reiniciar y las vistas de Descargar, Cola y Ajustes
en tema oscuro y claro. Los scripts temporales de QA no forman parte del producto.

## Límites conocidos

- No se admite DRM ni se eluden pagos, inicios de sesión o restricciones de acceso.
- El escáner no ejecuta JavaScript; páginas que cargan todo dinámicamente pueden
  necesitar yt-dlp o la URL directa del medio.
- Las listas se analizan (hasta 100 elementos) y se muestran como candidatos; no se
  encola una lista completa como un único trabajo.
- Las cookies de navegador solo las usa yt-dlp (video/audio), no la descarga directa.
- Los binarios yt-dlp/ffmpeg se actualizan aparte; si un sitio cambia, actualiza yt-dlp.
- No hay instalador MSI ni firma de código; se entrega ejecutable portable.
- No hay coordinación entre varias instancias que usen la misma carpeta de datos.

## Seguridad y privacidad

- La aplicación de escritorio **no abre ningún puerto HTTP** ni expone una API.
- Preferencias, historial y descargas viven solo en este equipo. No hay telemetría.
- El HTML remoto se interpreta como datos; nunca se ejecuta en la app.
- Los nombres de archivo se sanean y las descargas directas se escriben en temporal y se
  renombran al completar.
- yt-dlp y ffmpeg se ejecutan directamente, sin shell, con `CREATE_NO_WINDOW` y una
  carpeta temporal propia; ffmpeg se usa para unir/convertir medios.
- El modo `--analyze` es una ayuda de diagnóstico y no abre interfaz.

## Licencia

© 2026 **eddydktslorp**. El código original de Descargador Universal se distribuye bajo la [PolyForm Noncommercial License 1.0.0](LICENSE). Puedes usar, copiar, modificar y redistribuir el proyecto sin coste para fines no comerciales, siempre que conserves el aviso de autoría (`Required Notice`) y la licencia. El uso comercial no está permitido. Es una licencia de código disponible, no una licencia de código abierto aprobada por la OSI.

Las fuentes Space Grotesk y Unbounded están bajo SIL Open Font License 1.1; los textos completos están en `assets/fonts/OFL-SpaceGrotesk.txt` y `assets/fonts/OFL-Unbounded.txt`. `yt-dlp` y `ffmpeg` conservan sus licencias respectivas (Unlicense/GPL según su distribución; ffmpeg-static se distribuye como GPL). Las dependencias y recursos de terceros no quedan cubiertos por la licencia del código original.
