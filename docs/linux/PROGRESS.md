# Progreso del port a Linux

## Auditoría inicial (2026-12-16, antes de los cambios de Fase 0)

Entorno: CachyOS Linux x86_64 (glibc), Rust/Cargo 1.100.1, Fish, sesión Linux.

### Estado de compilación y pruebas

| Comando | Resultado inicial |
| --- | --- |
| `cargo check --bin lucqa` | OK con 1 aviso: `suspicious_runtime_symbol_definitions` en `src/term/unix.rs:103` (`read` con `*mut u8`) |
| `cargo check --bin lucqa-term` | ERROR `E0425`: `mono_fonts` no encontrada en `src/bin/lucqa-term/opts.rs:75`; aviso de import sin usar `unix::*` en `pty.rs:11` |
| `cargo check --all-targets` | ERROR `E0425` anterior + aviso de `read` |
| `cargo test --bin lucqa` | 26 pruebas superadas, 0 fallidas, con el aviso de `read` |
| `cargo test --bin lucqa-term` | ERROR de compilación `E0425` anterior |
| `cargo test` | No completado por el error de `lucqa-term` |

### Hallazgos de auditoría

- La shell `lucqa` ya tenía una base Unix parcial/funcional: `src/term/unix.rs`,
  `src/unix.rs`, `src/procs.rs`, `src/ai.rs`, `src/builtins.rs` y `src/exec.rs`
  con ramas Unix; `src/guard.rs` incluye pruebas Unix.
- `lucqa-term` ya disponía de `pty/unix.rs` con `forkpty` y una prueba, y de
  módulos portables (`vt.rs`, `session.rs`, `status.rs`, `links.rs`), pero:
  - faltaba `mono_fonts()` para Linux (causa del error de compilación);
  - no existía backend gráfico Linux (`main.rs` solo llamaba a Windows o macOS);
  - había referencias de macOS que afectaban a Linux en `opts.rs` (textos
    `Menlo`, `⌘`, `⌥`, cabecera `⌘,`) y en `links.rs` (apertura con `open -R`,
    Finder, rutas `/Applications`);
  - `pty.rs` generaba un aviso de import sin usar en Linux sin backend.
- No existía `AGENTS.md` ni `docs/linux/`; no había configuración propia de
  formato o lint (`rustfmt.toml`, `.rustfmt.toml`, `clippy.toml`).
- Bibliotecas del sistema detectadas para FFI futuro: Pango/PangoCairo 1.59.0,
  GLib 2.90.2, Cairo 1.18.6, GTK3 3.24.52, Fontconfig 2.18.4.
- No se encontraron cambios sin confirmar inicialmente (`git status --short`
  vacío).

## Fase 0 — Completada (2026-12-17)

### Cambios realizados

- **`src/bin/lucqa-term/opts.rs`:**
  - Añadida `mono_fonts()` para Linux con FFI a `pangocairo-1.0`, `pango-1.0` y
    `glib-2.0`: mapa de fuentes por defecto, listado de familias, filtro
    `pango_font_family_is_monospace()`, liberación con `g_free`, ordenación sin
    distinguir mayúsculas y eliminación de duplicados.
  - Separadas explícitamente las ramas Windows/macOS/Linux para textos de ayuda,
    opciones de atajo Quake y cabecera de `~/.lucqa_opciones`. Linux ya no
    muestra `Menlo`, `⌘`, `⌥` ni avisos de macOS; su aviso de notificaciones
    indica que está pendiente el backend gráfico Linux.
  - Añadidas dos pruebas Linux: una sobre el listado real de fuentes y otra que
    comprueba que las opciones Linux no contienen textos de macOS.
- **`src/bin/lucqa-term/main.rs`:**
  - `main` separado en tres ramas explícitas. En Linux imprime por stderr que el
    backend gráfico aún no está implementado y sale con código 1; no simula una
    ventana ni declara el backend implementado.
  - En Linux los módulos compartidos se exponen como módulos públicos del
    binario para que se compilen y prueben mientras el backend de la Fase 1 los
    consume; en Windows/macOS conservan la visibilidad privada original.
- **`src/bin/lucqa-term/links.rs`:**
  - Ramas separadas para macOS (`open`, `open -R`, Finder, `/Applications`) y
    Linux (`xdg-open`, apertura de la carpeta contenedora, detección de `code`
    en `PATH`). Las extensiones ejecutables también se separan por plataforma.
- **`src/term/unix.rs` y `src/bin/lucqa-term/pty/unix.rs`:**
  - Declaraciones FFI de `read` corregidas a `*mut c_void` y de `write` a
    `*const c_void`, con casts explícitos en las llamadas. Sin cambios de
    comportamiento.
  - Añadida prueba Linux de la lectura FFI desde `/dev/null`.
- **`src/bin/lucqa-term/session.rs`, `status.rs`:** comentarios actualizados para
  incluir Linux.
- **Documentación:** creados `AGENTS.md`, `docs/linux/ARCHITECTURE.md`,
  `docs/linux/ROADMAP.md`, `docs/linux/PROGRESS.md`,
  `docs/linux/TESTING.md` y `docs/linux/DECISIONS.md`.
- **Sin cambios:** `Cargo.toml`, `Cargo.lock` y las ramas de Windows/macOS no se
  modificaron funcionalmente.

### Verificación ejecutada

| Comando | Resultado real |
| --- | --- |
| `cargo check --bin lucqa` | OK, 0 avisos |
| `cargo check --bin lucqa-term` | OK, 0 avisos |
| `cargo check --all-targets` | OK, 0 avisos |
| `cargo test --bin lucqa` | 27 superadas, 0 fallidas, 0 ignoradas |
| `cargo test --bin lucqa-term` | 10 superadas, 0 fallidas, 0 ignoradas |
| `cargo test` | 37 superadas, 0 fallidas, 0 ignoradas |
| `cargo build --release` | OK, sin avisos |
| `git diff --check` | OK (código 0) |
| `git diff --stat` | 7 archivos rastreados modificados, 255 inserciones, 50 borrados (antes de docs no rastreados) |
| `git status --short` | 7 archivos modificados y `AGENTS.md` + `docs/linux/` sin rastrear |

Comprobaciones adicionales de ejecución:

- `./target/release/lucqa -c 'echo hola-linux'` imprimió `hola-linux`.
- `./target/release/lucqa-term` imprimió el mensaje de backend Linux no
  implementado y terminó con código 1 (comportamiento esperado y honesto).

Pruebas nuevas: `term::unix::tests::read_ffi_acepta_buffer_c_void`,
`opts::tests::mono_fonts_linux_ordenadas` y
`opts::tests::opciones_linux_sin_textos_de_macos`. Las pruebas existentes de
`lucqa` (26) y de `lucqa-term` (8) siguen pasando.

### Avisos restantes

Ninguno en los comandos de verificación obligatoria. No se añadieron `allow`
nuevos para ocultar avisos; los avisos de `read`/`write` se corrigieron en la
declaración FFI y los de código sin consumir se resolvieron exponiendo los
módulos compartidos en Linux y separando las ramas de plataforma.

### Criterios de aceptación de Fase 0

| Objetivo | Estado |
| --- | --- |
| 1. `lucqa-term` compila en Linux | Cumplido |
| 2. `mono_fonts()` Linux con FFI nativo | Cumplido (PangoCairo/Pango/GLib) |
| 3. Ramas Windows/macOS/Linux separadas | Cumplido en opciones, `main`, enlaces y FFI |
| 4. Sin referencias macOS que afecten a Linux | Cumplido en textos y lógica revisada |
| 5. Aviso FFI de `read` corregido sin cambiar comportamiento | Cumplido (y `write` análogo) |
| 6. Windows y macOS intactos | Revisión estática; no ejecutados en esta máquina |
| 7. `Cargo.toml` sin dependencias externas | Cumplido (`Cargo.toml`/`Cargo.lock` intactos) |
| 8. Pruebas específicas añadidas | Cumplido (3 nuevas) |
| 9. Sin simular backend gráfico Linux | Cumplido (aviso explícito y salida 1) |

### Limitaciones no verificadas

- No hay backend gráfico Linux ni ventana funcional todavía.
- Windows y macOS no se compilaron ni ejecutaron en esta sesión Linux; solo se
  revisaron estáticamente sus ramas y no se cambió su lógica.
- ARM64 Linux no se verificó; las constantes FFI actuales se validaron para
  x86_64 glibc.
- La prueba `mono_fonts()` asume fuentes instaladas (el entorno de desarrollo
  las tiene); en un sistema sin fuentes el listado sería vacío.
- No se probó la apertura real de enlaces Linux con `xdg-open` porque no hay
  interfaz Linux que la invoque todavía.

### Siguiente paso recomendado

Iniciar la Fase 1 solo tras revisar estos cambios: backend gráfico GTK3 + Cairo +
Pango por FFI con Wayland nativo prioritario y compatibilidad X11, integrando el
`pty/unix.rs` existente sin reescribirlo, y manteniendo sin tocar Windows/macOS.

(Nota posterior: el mapa de fases se corrigió en la Fase 1; la interfaz gráfica
es la Fase 2. Ver `ROADMAP.md` y `DECISIONS.md` D-020.)

## Fase 1 — Completada (2026-12-17): núcleo PTY, procesos y headless Linux

### Auditoría del PTY y decisión sobre `forkpty`

Se revisó `pty/unix.rs` antes de modificarlo. `forkpty` ya creaba el
pseudoterminal, la sesión, el grupo de la shell y la terminal de control
correctamente, por lo que **se mantiene `forkpty`** y no se reescribe el PTY.

Problemas encontrados y corregidos:

- El hijo heredaba disposiciones de señales del padre (el runtime de Rust ignora
  `SIGPIPE`) y la máscara de bloqueo; no se restauraban en Linux.
- El entorno solo podía heredarse globalmente, sin forma de pasar variables
  explícitas al hijo sin modificar el entorno del proceso con hilos.
- Un fallo de `chdir` se ignoraba y el hijo continuaba en otra carpeta.
- `FD_CLOEXEC` se activaba después del fork sin serializar contra otros hilos
  que pudieran crear PTYs concurrentemente.
- `waitpid` no estaba serializado; dos hilos podían recoger el mismo hijo y
  `wait_exit` sobrescribía el código con un estado vacío al repetirse.
- `kill(-pid, SIGKILL)` solo cubría el grupo de la shell: no alcanzaba grupos
  de trabajos de job control ni protegía frente a reutilización de PID.
- La lectura/escritura no distinguían errores reales, `write` ignoraba fallos,
  `resize` no devolvía resultado y no había espera acotada con `poll`.
- No había forma de monitorizar procesos Linux sin lanzar `ps` desde el código
  compartido de macOS.

### Cambios realizados

- **`src/bin/lucqa-term/pty/unix.rs` (adaptado, no reescrito desde cero):**
  - `forkpty` conservado; `SPAWN_LOCK` serializa fork + `FD_CLOEXEC`.
  - `spawn` existente preservado; nuevo `spawn_with_env` en Linux con `envp`
    explícito, resolución de PATH en el padre y `execve`.
  - En Linux, restauración de señales comunes y máscara vacía en el hijo;
    `chdir` falla con 126; errores de exec con 127.
  - `read_chunk`/`write_all` con EINTR/EIO/EOF y propagación de errores;
    `wait_readable` con `poll`; `resize_result` y propagación de SIGWINCH.
  - `wait_exit`/`try_wait_exit`/`wait_exit_timeout` con mutex de recogida;
    `alive` verifica `/proc` y `start_time` en Linux.
  - `terminate(grace)` segura y acotada por sesión: verifica identidad,
    incluye grupos de job control distintos, SIGTERM→SIGKILL y reescaneo;
    procesos con `setsid` quedan fuera por diseño.
  - Pruebas Linux de lectura/escritura, códigos, SIGPIPE, entorno/cwd/args,
    resize y SIGWINCH, job control Bash, cierre de hijos, TERM ignorado,
    EOF/errores, 6 sesiones concurrentes, estrés de líneas, 40 ciclos de
    apertura/cierre con recuento exacto de descriptores en subproceso y cierre
    sin bloqueo con hilo lector. La prueba original de CLOEXEC se conserva.
- **`src/bin/lucqa-term/procfs.rs` (nuevo, solo Linux):**
  - Monitorización por `/proc` sin `ps`/`top`: PID, PPID, PGID, SID, nombre,
    estado, `start_time`, RSS en bytes, ticks de CPU, CPU% entre muestras,
    árbol de descendientes, miembros de sesión y agregados saturantes.
  - Parseo robusto de `stat` con nombres que contienen espacios/paréntesis;
    valores de página y ticks por `sysconf`; omisión segura de procesos que
    desaparecen o no se pueden leer.
  - `signal_process` verifica `start_time` antes de señalar.
  - Pruebas de parseo, basura/truncados, proceso actual, desaparición, árbol y
    agregados, memoria/CPU reales y protección por `start_time`.
- **`src/bin/lucqa-term/headless.rs` (nuevo, solo Linux):**
  - `lucqa-term --test` sin argumentos: autoverificación acotada de arranque,
    entorno explícito, cwd con espacios, VT, resize 80x24→100x30, salida 7 y
    cierre limpio; hilo lector con `poll`, `stop` y `eof`, timeouts en todo.
  - Modo `--test teclas.txt salida.txt [orden...]` equivalente al de macOS, con
    `codigo_salida` añadido al volcado y limpieza acotada; `shell_argv` elige
    el `lucqa` hermano, `$SHELL -l` o `/bin/sh -l`.
  - Entorno preparado sin mutar variables globales una vez iniciados hilos.
  - Pruebas de autoverificación, modo de archivos y shells disponibles.
- **`src/bin/lucqa-term/session.rs`:**
  - `save_to`/`load_from` separados para pruebas aisladas; temporal único en la
    misma carpeta, `sync_all`, renombrado atómico y limpieza en error; carga
    tolerante de archivos corruptos/inexistentes y ajuste de activa fuera de
    rango; lista vacía elimina el archivo.
  - Rutas Claude Code/OpenCode revisadas y probadas con fixtures temporales
    aislados (sin conversaciones ni credenciales reales).
  - Pruebas de guardado/recuperación, atomicidad, corruptos, espacios,
    independencia entre sesiones y fixtures de agentes.
- **`src/bin/lucqa-term/main.rs`:**
  - En Linux `--test` despacha al modo headless; la ejecución normal mantiene
    el aviso de backend gráfico no implementado (Fase 2) y sale con código 1.
  - Declarados módulos Linux `procfs` y `headless`.
- **Documentación:** actualizados `ROADMAP.md` (fases corregidas),
  `ARCHITECTURE.md`, `TESTING.md`, `DECISIONS.md` (D-015 a D-020) y este
  `PROGRESS.md`. `Cargo.toml`, `Cargo.lock` y ramas Windows/macOS no se tocaron.

### Verificación real de la Fase 1

| Comando | Resultado real |
| --- | --- |
| `cargo check --bin lucqa` | OK, 0 avisos |
| `cargo check --bin lucqa-term` | OK, 0 avisos |
| `cargo check --all-targets` | OK, 0 avisos |
| `cargo test --bin lucqa` | 27 superadas, 0 fallidas, 0 omitidas |
| `cargo test --bin lucqa-term` | 40 superadas, 0 fallidas, 0 omitidas |
| `cargo test` | 67 superadas, 0 fallidas, 0 omitidas |
| `cargo build --release` | OK, 0 avisos |
| `git diff --check` | OK, código 0 |

Modo headless de release sin servidor gráfico:

- `env -u DISPLAY -u WAYLAND_DISPLAY ./target/release/lucqa-term --test`:
  `lucqa-term --test: OK (PTY, entorno, cwd, vt, 80x24→100x30, salida 7, cierre limpio)`.
- `./target/release/lucqa-term`: aviso de backend gráfico no implementado
  (Fase 2) y código de salida 1, como corresponde.
- El modo de archivos se comprobó con las cinco shells, todas con
  `LUCQA_SHELL_OK`, `shell_viva=false` y `codigo_salida=5`:
  - `lucqa` (binario release hermano, sin orden explícita).
  - Fish 4.9.3 (`--no-config -i`).
  - Bash 5.3.20 (`--norc --noprofile -i`).
  - Zsh 5.9.2 (`-f -i`).
  - POSIX `/bin/sh` (`-i`).

### Estrés, fugas y estado de procesos hijos

- Pruebas automatizadas: 6 sesiones concurrentes aisladas; 4 sesiones
  concurrentes × 40 líneas; 40 ciclos de apertura/cierre con comparación exacta
  del número de descriptores en subproceso aislado.
- Release: 30 ejecuciones secuenciales de `--test` sin fallos en 1614 ms y 8
  ejecuciones concurrentes sin fallos.
- Fugas de descriptores detectadas: **0** (antes == después en el bucle de 40).
- Tras cerrar sesiones, las pruebas verifican que no queda vivo el proceso
  shell ni los hijos en segundo plano, incluido un trabajo de Bash con grupo de
  procesos distinto al de la shell; el volcado de las cinco shells muestra
  `shell_viva=false`. No quedaron bloqueos en los hilos lectores.

### Riesgos y limitaciones pendientes

- No existe interfaz gráfica Linux todavía; GTK3/Cairo/Pango de ventana son
  Fase 2.
- Los procesos que se desacoplan intencionadamente con `setsid` no son
  terminados por `Pty::terminate`; tampoco se buscan residuales por `sid` si la
  shell ya fue recogida, para evitar PIDs reutilizados.
- La comprobación de `start_time` antes de `kill` deja una ventana mínima sin
  `pidfd`; está documentada.
- La memoria agregada por RSS puede duplicar páginas compartidas; la CPU% de
  un proceso multihilo puede superar 100 %.
- Windows y macOS no se ejecutaron en esta máquina Linux; se revisaron
  estáticamente y sus ramas principales no cambiaron de firma/comportamiento.
- La restauración real de conversaciones de Claude Code/OpenCode no se ha
  probado con instalaciones reales, solo con fixtures temporales.

### Criterios de aceptación de la Fase 1

| Criterio | Estado |
| --- | --- |
| Auditoría del PTY y decisión documentada | Cumplido (`forkpty` mantenido) |
| Shells Lucqa, Fish, Bash, Zsh y sh | Cumplido en Linux; 0 omitidas |
| Gestión segura de procesos, señales, CLOEXEC, resize/SIGWINCH | Cumplido |
| Terminación acotada sin asumir un único grupo de procesos | Cumplido con límite `setsid` documentado |
| Monitorización `/proc` reutilizable sin comandos externos | Cumplido |
| Modo headless `--test` sin DISPLAY/WAYLAND_DISPLAY | Cumplido |
| Sesiones atómicas y pruebas con fixtures aislados | Cumplido |
| Pruebas obligatorias y de estrés acotadas | Cumplido (67 pruebas totales) |
| Sin crates externos ni cambios en `Cargo.toml`/`Cargo.lock` | Cumplido |
| Sin ventana GTK ni Fase 2 | Cumplido |
| Windows/macOS sin regresiones deliberadas | Revisión estática; no ejecutados |
| Cero errores y avisos de compilación | Cumplido |

### Recomendación para Fase 2 (interfaz gráfica Linux)

Comenzar la Fase 2 reutilizando `Pty::spawn_with_env`, `Pty::terminate`, el
hilo lector con `poll`/`stop` y `procfs::sample` ya probados. Implementar la
ventana mínima GTK3 + Cairo + Pango por FFI con Wayland nativo prioritario y
compatibilidad X11, manteniendo el aviso sin GUI cuando no haya backend
disponible y sin tocar las ramas Windows/macOS.

## Fase 2 — Completada (2026-12-17): interfaz gráfica Linux GTK3/Cairo/Pango

### Resumen de implementación

Se implementó el backend gráfico nativo Linux en `src/bin/lucqa-term/linux/`
con GTK3, GDK, Cairo, Pango, GLib y GObject por FFI manual, sin crates:

- Ventana real con título, tamaño inicial 100×30 calculado por métricas Pango,
  mínimo 20×5, redimensionable, área de dibujo enfocable y decoraciones del
  gestor. GDK elige Wayland/X11 según `GDK_BACKEND`; no se usa XWayland como
  requisito en Wayland. Si GTK falla al inicializar se muestra error y se sale.
- Renderizado Cairo/Pango de la rejilla de `vt.rs`: ANSI 16, 256, truecolor,
  fondo/primer plano, negrita, cursiva, subrayado, tenue, inverso, cursor
  visible con estilos bloque/barra/subrayado, Unicode básico, CJK de doble
  ancho, iconos PNG existentes, powerline, scrollback, pantalla alternativa y
  preedit de composición.
- Entrada con `GtkIMContext` para teclas muertas/composición/internacional,
  mapeo puro de teclas especiales/función/Keypad/Ctrl/Alt, Ctrl+C/D/Z/L al
  PTY, foco 1004, ratón SGR/legado en modos 1000/1002/1003, rueda, scrollback y
  flechas en pantalla alternativa.
- PTY integrado con `Pty::spawn_with_env`, lector con `poll` + `read_chunk`,
  respuestas VT, `resize_result`/SIGWINCH, terminación/recogida acotada y
  cierre limpio; el hilo lector no llama a GTK, avisa por pipe no bloqueante.
- Rendimiento: repintado dirigido por eventos, agrupación de salida con timeout
  de 16 ms, diff de filas con `gtk_widget_queue_draw_area`, respeto del clip de
  Cairo, runs ASCII solo si Pango confirma avance exacto de rejilla, caché
  acotada de iconos, salida sincronizada con respaldo de 100 ms y sin timer de
  cursor en reposo.
- Archivos creados: `src/bin/lucqa-term/linux/{mod,ffi,fuentes,dibujo,entrada,sesion,ventana}.rs`.
- Archivos modificados: `src/bin/lucqa-term/main.rs` (despacho normal a
  `linux::main`, `--test` sigue headless y documentación de módulo) y la
  documentación `docs/linux/{ARCHITECTURE,ROADMAP,PROGRESS,TESTING,DECISIONS}.md`.
- `Cargo.toml`, `Cargo.lock` y las ramas funcionales de Windows/macOS no se
  modificaron.

### Decisiones y seguridad FFI

- Tipos opacos para GTK/GDK/Pango/Cairo/GLib; wrappers RAII para descripciones,
  layouts, métricas y superficies PNG; todos los punteros críticos validados.
- Callbacks GTK/GLib con `RefCell` + `try_borrow_mut` + `catch_unwind`; el IME
  usa un buzón `thread_local` para commits/preedit reentrantes, evitando aliases
  `&mut App` y pánicos que crucen C.
- Limpieza de fuentes GLib, desconexión del IME y liberación de IME/canal en el
  cierre; sin callbacks sobre objetos destruidos. Orden de cierre: terminar PTY,
  esperar/recoger, parar/unir lector, soltar último `Arc<Pty>`.
- Wayland prioritario y X11 por selección de GDK; sin protocolos exclusivos de
  Hyprland en el código de la app.

### Verificación real de la Fase 2

| Comando | Resultado real |
| --- | --- |
| `cargo check --bin lucqa` | OK, 0 avisos |
| `cargo check --bin lucqa-term` | OK, 0 avisos |
| `cargo check --all-targets` | OK, 0 avisos |
| `cargo test --bin lucqa` | 27 superadas, 0 fallidas, 0 omitidas |
| `cargo test --bin lucqa-term` | 58 superadas, 0 fallidas, 0 omitidas |
| `cargo test` | 85 superadas, 0 fallidas, 0 omitidas |
| `cargo build --release` | OK, 0 avisos |
| `git diff --check` | OK, código 0 |

- `env -u DISPLAY -u WAYLAND_DISPLAY ./target/release/lucqa-term --test`:
  **OK** (conserva el modo headless sin abrir ventana: `PTY, entorno, cwd, vt,
  80x24→100x30, salida 7, cierre limpio`).
- Nuevas pruebas Linux de Fase 2: **18** (colores ANSI/256/truecolor,
  atributos, rejilla, coordenadas de ratón, doble ancho, detección de filas
  cambiadas, render offscreen Cairo/Pango, decodificación de todos los PNG,
  mapeo de teclado/IME básico/Ctrl/Alt/F1-F12/keypad, ratón SGR/clásico/rueda,
  métricas Pango y 4 de sesión/ciclo de vida). Ninguna prueba existente se
  eliminó.
- Dependencias dinámicas directas (`readelf -d`): `libgtk-3.so.0`, `libgdk-3.so.0`,
  `libglib-2.0.so.0`, `libgobject-2.0.so.0`, `libpangocairo-1.0.so.0`,
  `libpango-1.0.so.0`, `libcairo.so.2`, `libgcc_s.so.1`, `libc.so.6`; `ldd`
  muestra las transitivas estándar de GTK/Wayland/X11/Pango (incluida
  `libwayland-client.so.0` y libX11), sin VTE/WebKit/Electron.

### Wayland y X11 realmente comprobados

- **Wayland nativo (Hyprland 0.57.2):** cliente `class: lucqa-term`,
  `xwayland: false`, título OSC actualizado (`~/P/lq-terminal` con Fish);
  renderizado de colores/CJK/estilos/cursor y prompt con iconos Lucqa sobre
  capturas `grim`; teclado inyectado con `hyprctl dispatch
  'hl.dsp.send_shortcut(...)'` en Fish (`echo wayland-fish-ok`), Ctrl+C,
  `exit` y cierre de ventana por `hl.dsp.window.close()` con código 0 y sin
  hijos `sleep 30` vivos; redimensionado Wayland con `hl.dsp.window.float` +
  `hl.dsp.window.resize` actualizó `stty size` de 30×100 a 19×68; múltiples
  instancias simultáneas (dos ventanas Wayland, dos códigos 0).
- **X11 sobre XWayland (`GDK_BACKEND=x11`, no Xorg real):** Fish con teclado
  `xdotool`, tildes/ñ/€/中文, tecla muerta `á`; Bash con Ctrl+C/Z/L/D; Zsh;
  vim editó y guardó `hola vim ñ` con `:wq`; less mostró pantalla alternativa
  y la restauró; ratón SGR clic izquierdo/derecho/rueda con bytes `<0;...M/m`,
  `<2;...M/m`, `<64;...M`, `<65;...M`; rueda de scrollback sobre 120 líneas;
  redimensionado con `xdotool windowsize` en ventana flotante actualizó PTY y
  `SIGWINCH` (`30 100`→`41 49`→`19 68`). Cierre por Hyprland y salida de shell
  con código 0.
- **Escalado:** `GDK_SCALE=2` en X11/XWayland redujo la rejilla lógica a 20×24
  frente a 41×49 con escala 1, respetando el factor entero de GDK. Limitación
  GTK3 Wayland: escalado fraccional no nativo; no se modificó Hyprland.
- **Aplicaciones:** Fish, Lucqa (por defecto), Bash, Zsh, vim, less y sh
  ejecutados; `opencode --version` (`opencode v2.3.2`) con `HOME` temporal
  aislado; TUI real de OpenCode no probada con credenciales/configuración
  privada. `htop` no instalado (omitido).

### Mediciones reales de rendimiento (release, Wayland)

Método: ventana mapeada en Hyprland; CPU por ticks 100 Hz de `/proc/pid/stat`;
memoria por RSS/PSS de `/proc/pid/smaps_rollup`; hilos y descriptores por
`/proc/pid/task` y `/proc/pid/fd`; generador de salida en proceso hijo aparte.

- **Arranque:** 144,7–154,1 ms (primera serie de 3) y 157,7–181,8 ms (segunda),
  de `Popen` a que `hyprctl -j clients` lista la ventana (incluye sondeo ~5 ms
  y latencia de `hyprctl`).
- **Reposo 5 s:** 0 ticks = 0,000 % de un núcleo; RSS 50 960 kB, PSS 24 406 kB,
  12 hilos, 20 fds. Hijo `sleep 30` aparte: RSS 2 736 kB, PSS 206 kB.
- **Salida continua controlada 4 s:** 300 líneas/s → 24,00 % CPU (RSS ~52,9 MB,
  PSS ~26,1 MB); 1 000 líneas/s → 24,75 % (RSS ~56,9 MB, PSS ~30,2 MB);
  3 000 líneas/s → 27,50 % (RSS ~65,9 MB, PSS ~39,0 MB).
- **Estrés de salida máxima 4 s:** ~127,7 % de un núcleo (lector + repintado),
  RSS ~65,9 MB / PSS ~39,1 MB. Es saturación, no uso típico.
- Optimizaciones aplicadas antes de las cifras finales: runs ASCII con avance
  verificado, agrupación de repintados a 16 ms, diff de filas y caché acotada
  de iconos; la carga controlada bajó de ~44–45 % a ~24–27 % y la saturación de
  ~187 % a ~128 %.

### Riesgos y limitaciones pendientes

- Una sola pestaña/ventana por proceso; no pestañas múltiples, restauración
  gráfica completa de sesiones, panel de agentes, notificaciones, Quake,
  atajos globales ni selección/portapapeles/drag-drop/enlaces (fases
  posteriores).
- Grafemas complejos, marcas combinantes y ZWJ siguen sin soporte en `vt.rs`.
- Se mantienen las limitaciones del PTY de Fase 1: procesos con `setsid` no
  terminados y ventana mínima de comprobación de `start_time` sin `pidfd`.
- GTK3/Wayland no ofrece escalado fraccional nativo completo; solo se probó
  escala entera en X11/XWayland.
- Pruebas manuales pendientes: ratón físico Wayland, IME CJK real, escalado
  fraccional del monitor, TUI de OpenCode con configuración/credenciales
  aisladas del usuario, Xorg real (solo XWayland) y revisión visual subjetiva
  de fuentes. Windows/macOS no se ejecutaron en esta máquina.

### Criterios de aceptación de Fase 2

| Criterio | Estado |
| --- | --- |
| Abre ventana gráfica real Linux | Cumplido (Wayland nativo y X11/XWayland) |
| Shell interactiva | Cumplido (Fish, Lucqa, Bash, Zsh, sh) |
| Renderizado texto/colores correctamente | Cumplido con capturas y pruebas offscreen |
| Teclado y ratón básicos | Teclado Wayland/X11 y ratón X11 verificados; ratón físico Wayland pendiente manual |
| Redimensionado actualiza PTY | Cumplido (Wayland y X11, con SIGWINCH) |
| Scrollback | Cumplido (rueda sobre 120 líneas) |
| Pantalla alternativa | Cumplido (less y restauración) |
| Cierre correcto | Cumplido (ventana, salida de shell, hijos en segundo plano) |
| Modo headless sigue funcionando | Cumplido (`env -u DISPLAY -u WAYLAND_DISPLAY … --test`) |
| Sin nuevas dependencias de Cargo | Cumplido |
| Todas las pruebas automatizadas pasan | Cumplido (85/85, 0 fallidas) |
| Pruebas visuales pendientes identificadas | Cumplido en `TESTING.md` y este archivo |
