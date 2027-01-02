# Verificación de ORBIS 2.0.0

Revisión del 1 de enero de 2027 contra los 22 criterios de
`criterios-proyectos-eddydktslorp.md`. Los resultados de comprobación se
refieren al commit al que apunta la etiqueta pública `2.0.0`.

## Entorno y alcance

- **Sistema probado:** Windows 11 Pro, versión 10.0.26200, x64.
- **Compilador:** Rust 1.101.0, toolchain `stable-x86_64-pc-windows-gnu`, con
  w64devkit 2.12.1.
- **No probado:** Windows 10, Windows ARM, macOS, Linux, Android e iOS. La
  documentación lo declara en lugar de dar por hecho compatibilidad.
- **App:** Rust + OpenGL/egui. El paquete lleva `ORBIS.exe`, `LEEME.txt`,
  `LICENSE`, `vista-previa.jpg`, `yt-dlp.exe` y `ffmpeg.exe`.

## Comprobaciones ejecutadas

| Comprobación | Resultado |
| --- | --- |
| `cargo test --locked` | 22 pruebas correctas: 20 unitarias y 2 de integración; 0 fallos. |
| `cargo build --release --locked` mediante `scripts/build-release.ps1` | Correcto. |
| `.\dist\ORBIS\ORBIS.exe` desde su carpeta | Abrió la ventana nativa y se capturó la vista Descargar. |
| `.\target\release\orbis.exe --check-update` | `ORBIS 2.0.0: estás al día (última versión publicada: 2.0.0).` |
| Descarga HTTPS con el ejecutable final | 788 493 bytes recibidos; el historial quedó en `done` con el mismo tamaño. |
| Análisis HTTPS de una página de galería | 32 fotos detectadas en W3Schools. |
| Búsqueda de rutas personales en el código rastreado | Sin coincidencias de `C:\Users\...`, `C:/Users/...` ni `\Users\User`. |
| Búsqueda en los miembros del ZIP | Sin rutas personales. |
| Búsqueda en los bytes del ejecutable | Sin `C:\Users\User`, `C:/Users/User` ni `\Users\User`. |
| `git status` al cerrar | Árbol limpio; `target/`, `dist/`, `bin/`, `data/`, `downloads/` y `.tmp/` están ignorados. |

Se revisaron visualmente las pantallas de Descargar, Cola y Ajustes en tema
oscuro y claro, incluidas las tarjetas de Studio, apoyo, respaldo y
actualizador. La captura de respaldo se repitió con la carpeta montada en una
letra de unidad de ejemplo (`Z:\downloads`) para no publicar la ruta de usuario
que aparecía en la versión anterior de esa imagen.

## Artefactos finales

| Activo | Tamaño | SHA-256 |
| --- | ---: | --- |
| `ORBIS-2.0.0-win64.zip` | 58 553 634 bytes | `a704053793d590eb2a4c08e955855ba9eb427641f3fd56e79d17348c975262b4` |
| `ORBIS.exe` dentro del ZIP | 10 198 016 bytes | `64920a35921a1cc3d02dc962d6a90202a1d73dfaadce0254b014e2f327eb3947` |
| `ORBIS-update.json` | 588 bytes | `5d534e8af70094149bbfd85279e8e2bba1f36ba8bdaa82beb1c52a95a75bcb73` |
| `SHA256SUMS.txt` | 172 bytes | `71c54739748358e91a9df476a80410a0f3cc1c5ddbc6e19e62991c4b07d8e829` |

El manifiesto contiene el mismo SHA-256 y tamaño que el ZIP. Los tres activos
se publican juntos en la release `2.0.0`; la etiqueta se mueve al commit final
y se comprueba por API que el ZIP tenga ese commit como objetivo.

## Matriz de criterios

| # | Criterio | Estado | Evidencia y notas |
| ---: | --- | --- | --- |
| 1 | Rust de escritorio | Cumple | `Cargo.toml`, `src/*.rs`, `build.rs`, icono y versión PE; `cargo build --release --locked`, `scripts/build-release.ps1`, `docs/COMPILACION.md`, ejecutable en la release 2.0.0. |
| 2 | Higiene | Cumple | 22 pruebas sin avisos del compilador; sin `dbg!`, `todo!`, `FIXME` ni código comentado sin uso; las salidas de consola son solo de las órdenes `--analyze` y `--check-update` y del reporte de errores de runtime. `.gitignore` excluye `target/`, `dist/`, `bin/`, `data/`, `downloads/` y `.tmp/`; `git status` limpio. Las variables de QA están documentadas y solo generan capturas reproducibles. |
| 3 | Privacidad | Cumple | Búsqueda en archivos rastreados, ZIP y ejecutable sin rutas de usuario, correos, tokens ni secretos. Capturas sin datos personales. La app es local-first: preferencias e historial en `data/`, sin cuentas ni telemetría; las salidas de red son las URLs de los medios, miniaturas, GitHub para actualizar y enlaces de apoyo que el usuario pulsa. |
| 4 | Autoría en documentación y configuración | Cumple | `Cargo.toml` (`authors`, `repository`), `assets/app.rc`, `LICENSE`, `README.md` y la release identifican a `eddydktslorp`. |
| 5 | Apoyo dentro de la app | Cumple | `support_section` en `src/app.rs` con Ko-fi, QR visible y botón «Descargar QR de Yape»; `src/settings_support.rs` incluye el PNG y lo copia a `downloads` sin sobrescribir. Prueba `qr_de_apoyo_se_guarda_sin_pisar_el_anterior` y captura `docs/ajustes-apoyo.jpg`. En escritorio las acciones son abrir Ko-fi, descargar el QR y abrir el perfil. |
| 6 | Licencia no comercial y año vigente | Cumple | `LICENSE` es PolyForm Noncommercial 1.0.0 con `Copyright (c) 2027 eddydktslorp`; `Cargo.toml` la declara y el README la explica en una frase. Se conservan las licencias OFL de las fuentes y las de yt-dlp/ffmpeg. |
| 7 | Studio explícito | Cumple | `src/studio.rs` (`StudioProvider`, `StudioTokens`), `assets/studio.css` y uso real desde `src/theme.rs`; la sección visible «Diseño · Studio» aparece en `docs/ajustes-apoyo.jpg`. Prueba de contraste de tokens en ambos temas. |
| 8 | Release pública coherente | Cumple | Release pública no borrador `2.0.0` en `eddydktslorp/ORBIS`, etiqueta movida al commit final. Incluye ZIP, manifiesto y sumas con los tamaños y hashes de la tabla anterior; versión 2.0.0 en `Cargo.toml`, `assets/app.rc`, `LEEME.txt` y manifiesto. El cuerpo de la release describe la bandeja y el cierre tal como funcionan. |
| 9 | Recursos base, extras y pruebas | Cumple | README, licencia, Cargo, assets y binarios en el ZIP. Dos pruebas de integración con servidor HTTP local más 20 unitarias cubren análisis, descarga directa, persistencia, respaldo, cancelación, argumentos de yt-dlp, actualizador, QR, autostart y bandeja. Guía de compilación adicional. |
| 10 | Capturas reales | Cumple | Cuatro capturas reales en `docs/`: `preview.jpg` (Descargar), `cola.jpg` (Cola), `ajustes-apoyo.jpg` (Studio y apoyo) y `ajustes-respaldo.jpg` (respaldo y actualizador); enlazadas desde el README con texto descriptivo. Se regeneraron las de Ajustes afectadas por cambios visibles y la de respaldo ya no muestra ninguna ruta de usuario. |
| 11 | Actualizador integrado | Cumple | `src/updater.rs` consulta la release de GitHub, valida nombre de activo y SHA-256, guarda en `data/updates` y solo continúa tras la acción del usuario; el script de instalación sustituye el portable sin borrar `data/` ni `downloads/`. El empaquetador produce `ORBIS-update.json`, publicado con el ZIP y las sumas. Prueba de integración de manifiesto, descarga y verificación. La aplicación en vivo se comprobó con `--check-update`; la sustitución real de una versión anterior no se ejecutó en esta máquina. |
| 12 | Marca de autoría dentro de la app | Cumple | Botón visible «Por eddydktslorp» en Ajustes; `AUTHOR_GITHUB_URL` es `https://github.com/eddydktslorp` y el clic llama a `engine::open_url`. Captura `docs/ajustes-apoyo.jpg`. No se automatizó la apertura del navegador para no interferir con la sesión del usuario. |
| 13 | README claro y honesto | Cumple | `README.md` empieza por qué hace y para quién; orden: qué hace, inicio rápido con PowerShell copiable, requisitos, enlace a la guía, estructura y pruebas, capturas, límites, licencia y autoría, y «Apoyo» como última sección, única y breve. El QR se ve como imagen discreta de 180 px y es clicable; no se repite en la introducción. Los límites, las plataformas no probadas y la dependencia de yt-dlp/ffmpeg están explicados. |
| 14 | Commits legibles | Cumple | Los últimos diez commits usan prefijos Conventional y asuntos de 72 caracteres o menos; los commits de interfaz, documentación y empaquetado llevan cuerpo con el motivo o el efecto. Árbol limpio. |
| 15 | Datos persistentes y migraciones | Cumple | `src/store.rs` guarda preferencias, historial y respaldo en `data/` junto a la app o en las rutas de entorno indicadas; escritura JSON atómica, restauración de trabajos activos como interrumpidos, exportación e importación de respaldo. Pruebas `preferencias_antiguas...`, `respaldo_exporta_y_restaura...`, `respaldo_inexistente...` y la de integración de persistencia. El actualizador copia encima sin borrar `data/` ni `downloads/`. |
| 16 | Sincronización fiable | No aplica | ORBIS no sincroniza entre dispositivos ni usa cuentas o nube. |
| 17 | Control de cambios entrantes | No aplica | Sin sincronización no hay cambios entrantes ni notificaciones remotas. |
| 18 | Autoarranque y segundo plano | Cumple | Inicio automático opcional en Ajustes, desactivado por defecto (`Preferences::default`); `src/autostart.rs` usa la clave `Run` de HKCU y una prueba cubre la ruta entrecomillada. `--tray` arrancó oculto; el icono permite mostrar/ocultar, buscar actualizaciones o salir; al cerrar se cancelan los trabajos activos y se espera su fin. El README advierte que políticas, antivirus o Windows pueden bloquear la clave Run. Los clics reales del menú de bandeja no se automatizaron: se probó el mapeo de identificadores y el arranque oculto. |
| 19 | Interfaz usable y accesible | Cumple | Capturas reales de las tres vistas en ambos temas; controles egui con semántica AccessKit y etiquetas, foco visible con Tab, atajos Ctrl+1/2/3 y Ctrl+,; botones de al menos 34 px de alto (la mayoría 36–44) y campos de 44. No hay modales, rejilla horaria ni selector de color; las acciones de apoyo mostradas funcionan en escritorio. |
| 20 | Código legible | Cumple | Módulos separados por responsabilidad (`app`, `engine`, `store`, `updater`, `tray`, `autostart`, etc.), tipos serde y resultados con errores en español. Sin fechas de día en JS; no aplica. Sin logs de depuración en la app publicada. |
| 21 | Pruebas reales y documentación honesta | Cumple | 22 pruebas y compilación release pasan; se abrió el ejecutable empaquetado y se revisaron las pantallas clave; descarga y análisis HTTPS se comprobaron con el binario release. El README, `docs/COMPILACION.md`, `LEEME.txt` y este documento declaran que solo se probó Windows 11 Pro x64 y no Windows 10, ARM u otros sistemas. |
| 22 | Cierre y publicación reproducible | Cumple | El script ejecuta pruebas, compila, empaqueta, genera manifiesto y sumas; se reconstruyó tras los últimos cambios, se revisaron los hashes, se creó el commit final, se movieron `main` y la etiqueta `2.0.0` y se publicaron los tres activos. La comprobación por API de etiqueta, commit, nombres, tamaños y hashes se hace al publicar. |

## Limitaciones de esta verificación

- No se probó en Windows 10, Windows ARM, macOS, Linux, Android ni iOS.
- El menú contextual de la bandeja no se pulsó mediante automatización; se
  verificaron el código de sus acciones, la prueba unitaria del mapeo y el
  arranque oculto con `--tray`.
- No se abrió el navegador desde los botones de apoyo ni del perfil para no
  interrumpir la sesión de escritorio; se revisó que los botones llamen a las
  URL públicas correctas.
- La actualización real de una instalación 1.0.0 mediante el actualizador
  integrado no se ejecutó de extremo a extremo en esta sesión. Sí se probaron
  el manifiesto, la descarga, la verificación SHA-256 y el script de
  instalación. La app solo se actualiza tras pulsar la acción correspondiente.

