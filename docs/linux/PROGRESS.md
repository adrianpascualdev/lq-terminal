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

## Fase 2.1 — Completada (2026-12-17): bloqueo de la GUI por escritura al PTY

### Problema y causa raíz confirmada

Síntoma: durante movimientos rápidos de ratón o ráfagas de rueda la ventana dejaba
de atender teclado y el cierre de ventana; el proceso parecía congelado.

Reproducción real en X11/XWayland: un hijo Python activaba los modos de ratón
`1003` y `1006`, no leía su entrada durante 6 s y se le enviaban 12.000
`xdotool mousemove`. El hilo principal de `lucqa-term` quedó en `wchan=wait_woken`
(bloqueado en `write` al maestro del PTY), el hilo lector seguía en `poll` y el
cierre de ventana no se procesó hasta que el hijo empezó a leer.

Causa raíz confirmada: los callbacks de GTK del hilo principal llamaban a
`Sesion::escribir` → `Pty::write_all`, que hacía una escritura bloqueante al maestro
del PTY. Si el buffer de entrada del PTY estaba lleno porque el programa no leía (o
leía más despacio), el hilo gráfico quedaba bloqueado en el kernel. El problema se
amplificaba porque cada movimiento dentro de la misma celda se reenviaba, no había
cola de salida acotada y la rueda suave trataba cada delta como una línea completa.

### Cambios realizados

- **`src/bin/lucqa-term/pty/unix.rs`:**
  - En Linux el maestro del PTY se configura `O_NONBLOCK` al crearlo, bajo el
    bloqueo de `spawn` existente y con limpieza del hijo si `fcntl` falla.
  - Nuevo `try_write`: intento no bloqueante que devuelve `Ok(0)` cuando el buffer
    está lleno; propaga errores reales y reintenta `EINTR`.
  - `write_all` conserva la semántica bloqueante esperando con `poll(POLLOUT)`
    cuando aparece `WouldBlock` (lo usan el lector para respuestas VT y las
    pruebas); `read_chunk` reintenta `WouldBlock` esperando legible con `poll`.
  - `wait_readable`/nuevo `wait_writable` comparten `esperar_evento(POLLIN/POLLOUT)`.
  - Las ramas macOS no se modificaron funcionalmente; los cambios Linux están bajo
    `#[cfg(target_os = "linux")]`. Nueva prueba de `try_write` con buffer lleno.
- **`src/bin/lucqa-term/linux/sesion.rs`:** expone `try_escribir` no bloqueante
  para el hilo gráfico; las respuestas VT del hilo lector siguen usando `write_all`.
- **`src/bin/lucqa-term/linux/salida.rs` (nuevo):**
  - `ColaSalida` acotada a 256 KiB y 4096 eventos, propiedad del hilo principal.
  - Coalesce movimientos consecutivos solo si el evento anterior no salió parcialmente;
    si ya se escribió un prefijo de una secuencia de escape, el resto se conserva al
    frente marcado como parcial para no corromper la secuencia.
  - Ante sobrecarga descarta primero movimientos/rueda antiguos; pulsaciones,
    liberaciones, teclas y foco sobreviven a una ráfaga de movimiento.
  - Seis pruebas: coalescencia, orden con botones, límite sin perder pulsaciones,
    escritura parcial, movimiento parcial no coalescido y movimiento no enviado.
- **`src/bin/lucqa-term/linux/entrada.rs`:**
  - `codigo_movimiento` hace explícitos los modos: `1000` no informa movimiento,
    `1002` solo con botón pulsado, `1003` siempre (35 sin botón, 32+botón al arrastrar).
  - `AcumuladorRueda`: para `GDK_SCROLL_SMOOTH` acumula `delta_y` en píxeles y lo
    divide por el alto de celda; acota a ±20 líneas por evento, es seguro con
    `NaN`/infinitos y reinicia el resto con eventos discretos. Pruebas de
    acumulación, dirección, clamping y modos de movimiento.
- **`src/bin/lucqa-term/linux/ventana.rs`:**
  - Todas las escrituras del hilo gráfico (`enviar_pty`, foco, botones, movimiento,
    rueda y flechas de pantalla alternativa) pasan por la cola y se drenan con
    `try_escribir`; nunca se llama a una escritura bloqueante desde un callback GTK.
  - Temporizador GLib de 5 ms solo mientras haya pendientes; se elimina al vaciar
    la cola y al cerrar la ventana (junto con los demás timers y el IME).
  - Movimiento: ignora modos 1000/1002 sin botón, ignora repetir la misma celda con
    los mismos modificadores/botón/modo y encola como movimiento coalescible.
  - Rueda: usa `AcumuladorRueda`; en modo ratón envía 64/65 acotados, en pantalla
    alternativa encola flechas y en pantalla normal desplaza scrollback.
- **`src/bin/lucqa-term/linux/diagnostico.rs` (nuevo):** instrumentación opt-in
  con `LUCQA_GUI_DIAG=1` (desactivada por defecto, sin `Instant::now` en el camino
  caliente cuando está apagada). Informa una vez por segundo: eventos de ratón/s,
  eventos y bytes enviados al PTY/s, repintados/s, longitud/cola máxima/descartados,
  tiempo medio por callback, espera de mutex, CPU% y RSS/PSS/hilos/fds de `/proc`.
- Documentación actualizada en `docs/linux/{PROGRESS,TESTING,DECISIONS}.md` y
  resumen de módulos en `ARCHITECTURE.md`.
- Sin cambios en `Cargo.toml`/`Cargo.lock`, sin dependencias nuevas, sin tocar la
  configuración de Hyprland ni el sistema, sin iniciar Fase 3.

### Verificación real antes/después

Método: release Linux, `GDK_BACKEND=x11` (XWayland), hijo Python que activa
`1003`+`1006` y no lee durante 8 s; 8 lotes de 6.000 `xdotool mousemove` (~48.000
movimientos en 1,65–1,96 s) y luego cierre de ventana por Hyprland.

| Medición | Antes (HEAD Fase 2) | Después (Fase 2.1) |
| --- | --- | --- |
| Estado del hilo principal | `wait_woken` bloqueado en `write` al PTY | atendiendo callbacks GTK |
| Cierre de ventana tras la ráfaga | >0,6 s; 5,776 s hasta que el hijo leyó | **0,031 s**, código 0 |
| CPU durante la ráfaga (medida externa) | 6,07 % (bloqueado) | 78,61 % (saturación sintética ~24.000 eventos/s) |
| RSS / PSS al final | 41.692 / 17.279 kB | 41.632 / 17.436 kB |
| Hilos / fds | 11 / 21 | 11 / 21–22 |
| Cola de salida | no existía | longitud 2, máximo 2; 0 descartados (movimientos coalescidos) |

- Ráfaga de 6.000 movimientos con hijo sin leer 3 s: cierre **0,031 s** frente a
  **1,416 s** en el binario de Fase 2; el hijo no tuvo que leer para cerrar.
- Prueba de entrega con hijo que deja de leer 2,5 s y luego lee: se recibieron
  20.770 bytes; se conservaron pulsación/liberación izquierda y las teclas `abc`
  entre 1.893 movimientos informados; cierre 0,031 s.
- Rueda bajo sobrecarga (hijo sin leer 2 s): 1.200 rueda arriba + 300 abajo
  entregaron 49.511 bytes (`up64=3600`, `down65=900`), cola máxima 2.615,
  0 descartados, cierre 0,015 s. Con 1.500 clics de rueda y hijo sin leer, el
  binario anterior quedó bloqueado (`cierre>2 s` esperando lectura) y el actual
  cerró en 0,031 s.
- Diagnóstico opt-in durante el sondeo (5.174 eventos de ratón/s): 1.718 eventos
  PTY/s, 19.285 bytes/s, cola máxima 7, tiempo medio de callback 3,4 µs, espera de
  mutex 0,901 ms, CPU 21 %, RSS 41.844 kB, PSS 17.472 kB, 11 hilos, 22 fds.

### Modos de ratón, rueda y aplicaciones reales (X11/XWayland)

- Modos verificados con hijo leyendo y análisis de bytes:
  - `1000` SGR: 0 movimientos, 1 pulsación y 1 liberación izquierda (`<0;…M/m`).
  - `1000` clásico sin `1006`: 2 eventos `\x1b[M` y 0 SGR; sin movimientos.
  - `1002` SGR: 0 movimientos sin botón; con arrastre 31 movimientos `<32;…M`
    más pulsación/liberación.
  - `1003` SGR: 73 movimientos `<35;…M` más pulsación/liberación.
  - Todos cerraron en 0,031 s con código 0.
- Scrollback con 120 líneas y rueda discreta: el hash de captura cambió al subir y
  volvió exactamente al inicial al bajar (`ff21f649…` → `526671fa…` → `ff21f649…`);
  cierre 0,015 s.
- `vim -Nu NONE` con `mouse=a`/`ttymouse=sgr`: 4.000 movimientos + 80 clics de
  rueda, edición y `:wq`; archivo escrito con `hola vim ok`, código 0, cierre
  0,164 s (diag ~1.493 eventos/s, CPU 10 %).
- `less` sobre 300 líneas: 150 clics de rueda + 2.000 movimientos, salida con `q`,
  código 0, cierre 0,015 s.
- **Wayland nativo:** arranque real, teclado inyectado por Hyprland (`abc`
  entregado), diagnóstico y cierre limpio en 0,031–0,064 s. Limitación de
  verificación: en este entorno `hl.dsp.cursor.move` movió el cursor pero no generó
  eventos GDK de ratón (`mouse_recibidos/s=0`), y `ydotool` no puede abrir
  `/dev/uinput` sin grupo `input`/root; por tanto el estrés de puntero real se
  ejecutó en X11/XWayland. El camino de eventos de ratón es el mismo callback GDK y
  los modos/acumulador tienen pruebas unitarias.
- **Rueda suave:** no hay herramienta sin privilegios para inyectar deltas suaves
  GDK en X11/XWayland en este entorno; la acumulación por píxeles/alto de celda,
  signos, clamping y reinicio con eventos discretos están cubiertos por pruebas
  unitarias. Queda pendiente la prueba manual con touchpad físico.

### Verificación obligatoria final

| Comando | Resultado real |
| --- | --- |
| `cargo check --bin lucqa` | OK, 0 avisos |
| `cargo check --bin lucqa-term` | OK, 0 avisos |
| `cargo check --all-targets` | OK, 0 avisos |
| `cargo test --bin lucqa` | 27 superadas, 0 fallidas |
| `cargo test --bin lucqa-term` | 68 superadas, 0 fallidas |
| `cargo test` | 95 superadas, 0 fallidas |
| `cargo build --release` | OK, 0 avisos |
| `git diff --check` | OK, código 0 |
| `git diff --stat` | 9 archivos rastreados modificados (5 de código + 4 de docs) y 2 nuevos en `linux/` sin rastrear |
| `git status --short` | 9 archivos modificados y 2 nuevos sin confirmar (no se hizo commit) |
| `env -u DISPLAY -u WAYLAND_DISPLAY ./target/release/lucqa-term --test` | OK (PTY, entorno, cwd, vt, 80×24→100×30, salida 7, cierre limpio) |

Nuevas pruebas automatizadas: 10 (1 de `try_write` no bloqueante + 6 de cola de
salida + 2 de `entrada.rs` + 1 de diagnóstico). Se conservaron todas las pruebas
anteriores: 85 → 95 superadas, 0 fallidas, 0 omitidas. Windows/macOS no se
compilaron ni ejecutaron en esta máquina; sus ramas quedaron intactas por revisión
estática.

### Criterios de aceptación de Fase 2.1

| Criterio | Estado |
| --- | --- |
| Causa raíz reproducida y confirmada | Cumplido (`wait_woken` en `write` al PTY) |
| La GUI no bloquea durante ratón/rueda bajo presión | Cumplido en X11/XWayland; cierre 0,031 s |
| Cola acotada sin perder botones/teclas | Cumplido (pruebas y entrega real) |
| Movimiento coalescido y deduplicado coherente | Cumplido |
| Rueda suave acumula deltas y discreta conserva semántica | Cumplido en lógica y pruebas; pendiente touchpad físico |
| Modos `1000/1002/1003/1006` preservados | Cumplido en X11/XWayland |
| Instrumentación opcional desactivada por defecto | Cumplido (`LUCQA_GUI_DIAG=1`) |
| Regresiones y headless | Cumplido (95/95 y `--test` OK) |
| Sin dependencias nuevas ni Fase 3 iniciada | Cumplido |

## Fase 2.2 — Completada (2026-12-17): rueda suave unidireccional

### Causa raíz confirmada

Síntoma en Wayland nativo: la rueda suave hacia arriba funcionaba, pero hacia
abajo no bajaba por el historial.

La causa estaba en la lectura de eventos GDK, no en el acumulador ni en el
scrollback. En GTK3, para un evento `GDK_SCROLL_SMOOTH`,
`gdk_event_get_scroll_direction()` devuelve **`FALSE`** y escribe `0` en la salida,
valor que coincide con `GDK_SCROLL_UP`. `ventana.rs` ignoraba el retorno y pasaba
ese `0` como dirección a `lineas_rueda`/`AcumuladorRueda`, así que **todo evento
suave se interpretaba como `GDK_SCROLL_UP` (+3 líneas)** e ignoraba `delta_y`; los
deltas positivos (hacia abajo) también subían. En XWayland con `xdotool` solo se
habían probado eventos discretos (botones 4/5), que sí tienen dirección verdadera.

Comprobación con GDK real en Wayland usando un puntero virtual del compositor
(`wlr-virtual-pointer-unstable-v1`) y una sonda GTK3 mínima: cada evento de eje
suave produjo `raw_dir=4 (GDK_SCROLL_SMOOTH)`, `ret_dir=0`, `dir_out=0`,
`ret_deltas=1`, con `delta_y` de signos opuestos (`-1.5`/`+1.5` y `-0.1`/`+0.1`).
La sonda reprodujo exactamente el contrato de GDK que el código estaba ignorando.

### Solución implementada

- **`src/bin/lucqa-term/linux/entrada.rs`:**
  - Nuevo `lineas_evento_rueda`: solo usa `direccion` si
    `gdk_event_get_scroll_direction` devolvió verdadero (y únicamente UP/DOWN);
    si fue falso, usa `delta_y` cuando `gdk_event_get_scroll_deltas` devolvió
    verdadero; si ninguno devolvió verdadero, no mueve.
  - `AcumuladorRueda` reinicia el resto fraccionario cuando cambia el signo de la
    dirección para que invertir el gesto no quede frenado por el resto anterior.
  - Nuevos `codigo_boton_rueda` (64 arriba / 65 abajo) y `mover_scroll` (clamp a
    `[0, maximo]`), usados por `ventana.rs`.
  - Cinco pruebas nuevas: regresión del retorno falso de dirección, deltas
    pequeños y cambio de signo con resto parcial, límites/retorno exacto del
    scrollback, secuencias SGR 64/65, y rueda bajo saturación conservando teclas.
- **`src/bin/lucqa-term/linux/ventana.rs`:**
  - Captura los retornos de `gdk_event_get_scroll_direction` y
    `gdk_event_get_scroll_deltas` y delega en `lineas_evento_rueda`.
  - Usa `codigo_boton_rueda` para SGR y `mover_scroll` para el scrollback.
  - Se mantienen intactas la escritura no bloqueante al PTY, la cola acotada de
    Fase 2.1, la coalescencia/dedupe de movimiento y los temporizadores.
- **`src/bin/lucqa-term/linux/salida.rs`:** prueba de saturación con rueda arriba
  y abajo y teclas conservadas; sin cambios de comportamiento.
- Documentación actualizada: `PROGRESS.md`, `TESTING.md`, `DECISIONS.md` y
  `ARCHITECTURE.md`.
- Sin cambios en `Cargo.toml`/`Cargo.lock`, sin dependencias nuevas, sin tocar
  Hyprland/configuración del sistema, sin `sudo`, sin commits ni Fase 3.

### Resultados de desplazamiento (release final)

- **Wayland nativo, rueda suave, scrollback de 120 líneas** (puntero virtual del
  compositor; deltas +/-40 repetidos 20 veces, ASCII/arriba→abajo→alternado):
  - Fase 2 (mismo defecto): `h0=5724504fa7469dbf`, arriba=`f71973928c2e9c0c`,
    abajo=`2170705db11037bf`, alternado=`9775ed0d4b2b5778`; no restaura.
  - Fase 2.2: `h0=5724504fa7469dbf`, arriba=`784b7186fb9d88ea`, abajo=`5724504fa7469dbf`
    (restaurado exacto), alternado=`5724504fa7469dbf`; cierre 0,032 s.
- **X11/XWayland, mismos eventos suaves**:
  - Fase 2: `h0=9be097d0d7268b47`, arriba=`197c343f35167879`,
    abajo=`371d39fdc56e1244`, alternado=`0d149706fa837a74`; no restaura.
  - Fase 2.2: `h0=9be097d0d7268b47`, arriba=`a6e4a59c80f7f5c1`,
    abajo=`9be097d0d7268b47`, alternado=`9be097d0d7268b47`; cierre 0,031 s.
- **Modos en Wayland nativo con puntero virtual** (todos cierre 0,031–0,064 s,
  código 0):
  - `1000` SGR: 0 movimientos, pulsación/liberación `<0;…M/m`.
  - `1000` clásico sin `1006`: 2 eventos `\x1b[M`, 0 SGR.
  - `1002` SGR: 0 movimientos sin botón; 10 `<32;…M` durante arrastre más
    pulsación/liberación.
  - `1003` SGR: 11 `<35;…M`, pulsación/liberación y rueda suave con 3 `<64;…M`
    (arriba) y 3 `<65;…M` (abajo).
- **Modos en X11/XWayland** (regresión Fase 2.1 repetida): `1000` SGR/clásico,
  `1002` (37 `<32;…M`) y `1003` (67 `<35;…M`) correctos; cierres 0,031–0,032 s.
- **Saturación y teclado en Wayland nativo:** hijo sin leer 2,5 s con modo `1003`;
  ráfaga de movimientos + teclas `abc` por Hyprland + clic con puntero virtual:
  llegaron `abc`, pulsación/liberación y movimientos (`bytes=61`, `keys_abc=1`);
  cierre 0,031 s. Con hijo sin leer 8 s, 1.500 movimientos + 1.500 eventos de
  rueda suave: cierre inmediato en 0,032 s (sin bloqueo).
- **Saturación X11/XWayland (regresión Fase 2.1):** 1.200 rueda arriba + 300
  abajo entregaron `up64=3600`/`down65=900`, cola máxima 2.780, 0 descartados;
  cierre 0,064 s. Ráfaga de 6.000 movimientos con hijo sin leer: cierre 0,031 s.

### Pruebas automatizadas

Nuevas: 5 (`rueda_suave_respeta_signo_con_direccion_gdk_falsa`,
`acumulador_pequenos_deltas_y_cambio_de_signo`,
`scrollback_limites_y_retorno_exacto`, `secuencias_sgr_64_y_65`,
`rueda_bajo_saturacion_conserva_teclas`). Total: 27 de `lucqa` + 73 de
`lucqa-term` = **100 superadas**, 0 fallidas, 0 omitidas; se conservan las 95
anteriores.

### Verificación obligatoria final

| Comando | Resultado real |
| --- | --- |
| `cargo check --all-targets` | OK, 0 avisos |
| `cargo check --bin lucqa` / `--bin lucqa-term` | OK, 0 avisos |
| `cargo test --bin lucqa` | 27 superadas |
| `cargo test --bin lucqa-term` | 73 superadas |
| `cargo test` | 100 superadas, 0 fallidas |
| `cargo build --release` | OK, 0 avisos |
| `git diff --check` | OK, código 0 |
| `git diff --stat` | cambios de Fase 2.1 + Fase 2.2 sin confirmar |
| `git status --short` | archivos modificados/nuevos esperados, sin commit |
| `env -u DISPLAY -u WAYLAND_DISPLAY ./target/release/lucqa-term --test` | OK (PTY, entorno, cwd, vt, 80×24→100×30, salida 7, cierre limpio) |

### Limitaciones y validación pendiente

- La verificación Wayland nativa usó un puntero virtual del compositor
  (`wlr-virtual-pointer-unstable-v1`) que atraviesa el path real Wayland→GDK
  (`GDK_SCROLL_SMOOTH`), no un ratón/touchpad físico. **Queda pendiente** validar
  con ratón/touchpad físico en Wayland nativo y XWayland, incluyendo deltas
  fraccionarios reales, natural scroll y gestos de dos dedos.
- No se probó Wayland con otro compositor distinto de Hyprland 0.57.2 ni Xorg
  real; Windows/macOS no se compilaron ni ejecutaron (rama macOS intacta).
- La Fase 3 no se ha iniciado; pestañas, portapapeles y selección siguen fuera
  de alcance.

## Fase 2.3 — Completada (2026-12-17): ratón físico, selección y portapapeles

### Causa raíz del scroll físico

El fallo restante no era de signo ni de los getters GDK (corregidos en Fase 2.2):
`AcumuladorRueda` dividía `delta_y` por `self.fuentes.alto` (alto de celda en
píxeles, ~24 px) como si los deltas GDK fueran píxeles. En GTK3/GDK sobre Wayland
los deltas suaves se expresan en **unidades de scroll**: una muesca de rueda llega
como `delta_y ≈ ±1.5` (comprobado con sonda GTK3 y eventos de eje reales de
Hyprland; también pueden acumularse en un mismo frame como ±3, ±4.5…), no como
~24 px. Por eso hacían falta ~16 muescas para una línea y una muesca física aislada
no movía nada; las pruebas con puntero virtual sí pasaban porque enviaban ráfagas
de 20 eventos. Además, `pos_desde_pixel`/selección inexistentes impedían cualquier
selección local.

### Cambios realizados

- **Scroll (`linux/entrada.rs`, `linux/ventana.rs`):**
  - Nueva `UNIDAD_RUEDA_LINEA = 0.5`: una muesca de rueda (`delta_y = 1.5`)
    desplaza 3 líneas, igual que `GDK_SCROLL_UP/DOWN`; deltas pequeños (±0.1)
    se acumulan fraccionariamente y los cambios de signo reinician el resto.
  - Se conserva la comprobación de los retornos de
    `gdk_event_get_scroll_direction`/`gdk_event_get_scroll_deltas` de Fase 2.2.
  - Nueva `seleccion.rs` (módulo puro): posición de celda, ancla/foco inclusivos,
    palabras Unicode/CJK, línea completa, texto con `\n`, rango visible, rectángulos
    de menú y transformación de pegado con bracketed paste.
- **Selección (`linux/ventana.rs`, `linux/seleccion.rs`, `linux/dibujo.rs`):**
  - Clic izquierdo + arrastre, selección hacia arriba/abajo, multilínea,
    doble clic (palabra/paths) y triple clic (línea); resaltado de fondo en Cairo
    (`SELECCION_BG`) respetando celdas de doble ancho y cursor.
  - Selección sobre scrollback con coordenadas absolutas y auto-scroll por
    temporizador GLib de 40 ms solo mientras el puntero está en el borde durante
    un arrastre; se detiene al soltar o cerrar.
  - Cancelación al pulsar sin arrastrar, al teclear o al perder foco; selección
    primaria publicada al finalizar; `Shift`+arrastre selecciona localmente aunque
    la aplicación TUI tenga capturado el ratón.
- **Portapapeles nativo GTK3 (`ffi.rs`, `ventana.rs`):**
  - FFI manual de `gtk_clipboard_get`, `gtk_clipboard_set_text`,
    `gtk_clipboard_request_text`, `gdk_atom_intern_static_string` y `g_idle_add`.
    Sin `wl-copy`, `xclip` ni procesos externos.
  - `Ctrl+Shift+C` copia, `Ctrl+Shift+V` pega, botón central pega PRIMARY con
    respaldo a CLIPBOARD; menú contextual propio con Copiar/Pegar (clic derecho en
    terminal local o `Shift`+clic derecho con ratón capturado).
  - Petición de lectura asíncrona diferida con `g_idle_add` (evita reentrada en
    `RefCell<App>`); contexto con `Arc<AtomicBool>` de vida para no tocar `App` si
    la ventana se cierra con una petición pendiente.
  - Pegado multilínea normaliza CRLF/CR/LF a `\r`, respeta espacios/Unicode y
    envuelve con `\x1b[200~…\x1b[201~` si bracketed paste está activo.
  - Pegado grande troceado en bloques de 32 KiB; `ColaSalida` protege las teclas
    frente a descartes de movimiento/rueda y nunca trunca/descarta el pegado: si
    solo quedan eventos protegidos se drena sin bloquear al PTY.
- **Compatibilidad TUI:** los modos 1000/1002/1003/1006 siguen recibiendo clic,
  arrastre, rueda 64/65 y movimiento; doble pulsación GDK no duplica el press al
  programa; `Shift` selecciona local; el menú contextual local no intercepta el
  clic derecho normal de la app.
- **Diagnóstico (`LUCQA_MOUSE_DIAG=1`, `linux/diagnostico.rs`):** registro opcional
  por evento de rueda con backend, tipo GDK, retornos/dirección/deltas originales,
  unidad, resto acumulado, líneas calculadas, modo de ratón, pantalla normal/alt,
  posición de scroll antes/después y eventos/bytes enviados al PTY. No registra
  teclas, comandos ni contenido.
- **Pruebas:** 10 nuevas (detalladas en `TESTING.md`), incluidas selección/
  portapapeles puro, resaltado offscreen, cola con pegado grande y scroll en
  unidades GDK.
- **Documentación:** `ARCHITECTURE.md`, `ROADMAP.md`, `PROGRESS.md`,
  `TESTING.md`, `DECISIONS.md`. Sin crates nuevas, sin tocar Cargo, sin tocar
  Hyprland ni Fase 3.

### Resultados reales de la Fase 2.3

- **Scroll suave en unidades GDK:** en Wayland nativo con puntero virtual del
  compositor, `delta_y=-1.5` produjo `lineas=3` y `scroll 0->3`; `+1.5` produjo
  `lineas=-3` y volvió al final; hashes de captura restaurados exactamente en
  Wayland y X11/XWayland. En XWayland con `xdotool` discreto se mantienen 3
  líneas por muesca y el retorno exacto.
- **Selección X11/XWayland (release final, 13/13):** arrastre -> `ALFA BETA GAMMA`;
  primaria -> mismo texto; botón central -> pegado bracketed; doble clic -> `ALFA`;
  triple clic -> `SEGUNDA LINEA CON ESPACIOS`; multilínea -> dos líneas con `\n`;
  doble clic CJK -> `中文`; pegado multilínea externo bracketed -> bytes exactos;
  menú contextual Copiar/Pegar -> correcto; pegado grande de 306.012 bytes ->
  íntegro; cierre limpio.
- **Auto-scroll:** arrastre mantenido fuera del borde superior sobre 120 líneas
  seleccionó `L094…L120` (27 líneas) en una ventana de ~8 filas; el temporizador
  se detuvo al soltar.
- **TUI (`1002`/`1006`):** clic `<0;…M/m>`, arrastre `<32;…M>`, rueda `<64;>`/`<65;>`
  (3 eventos por muesca); `Shift`+arrastre no envió eventos al programa y copió
  `ALFA BETA GAMMA` localmente (6/6).
- **Vim y Less:** vim con `mouse=a`/`ttymouse=sgr` recibió 4.000 movimientos + 80
  clics de rueda, editó y guardó `hola vim ok`, código 0; less con 150 clics de
  rueda + 2.000 movimientos salió con `q`, código 0.
- **Wayland nativo:** scroll suave restaurado; modos 1000/1002/1003/1006
  verificados con puntero virtual; selección drag/doble/triple/CJK/multilínea
  copiada y pegada entre dos instancias reales (portapapeles y PRIMARY con botón
  central entregaron `ALFA BETA GAMMA`); pegado externo multilínea bracketed,
  menú contextual y pegado grande de 306.012 bytes correctos; cierre bajo pegado y
  durante operación de portapapeles en 0,031 s.
- **Cierre durante portapapeles:** petición de pegado seguida de cierre inmediato
  terminó en 0,031 s con código 0 y sin tocar objetos destruidos.

### Pruebas y rendimiento final

- Pruebas automatizadas: **27 de `lucqa` + 83 de `lucqa-term` = 110 superadas**,
  0 fallidas, 0 omitidas (se conservan las 100 anteriores; 10 nuevas).
- Estrés de ratón X11/Wayland tras los cambios: 48.000 movimientos en 2,13 s con
  hijo sin leer; CPU 77,08 % (saturación sintética ~21.821 eventos/s), RSS
  41.712 kB, PSS 17.330 kB, 11 hilos, 21 fds, cola máxima 2, 0 descartados, cierre
  0,016 s.
- Reposo Wayland (5 s): 1 tick = 0,2 % de un núcleo, RSS 48.876 kB, PSS 22.976 kB,
  12 hilos, 23 fds; sin temporizadores periódicos nuevos (el de auto-scroll solo
  existe durante un arrastre en borde y el de diagnóstico solo con opt-in).

### Limitaciones pendientes

- **No se declara validado el hardware físico**: la validación con ratón/touchpad
  real en Wayland nativo queda en manos del usuario con `LUCQA_MOUSE_DIAG=1`.
- La sonda temporal `gclip` de Wayland sin superficie enfocada no pudo leer el
  portapapeles de otro cliente; la transferencia real se verificó entre dos
  instancias de `lucqa-term` (A copia/primaria, B pega con teclado y botón
  central), que es el caso de uso real.
- La TUI completa de OpenCode no se pudo probar: con `HOME` temporal el CLI quedó
  en «Starting background server…» sin abrir superficie en el tiempo de prueba;
  no se usaron credenciales ni configuración privada. Vim y Less sí se probaron.
- No se probó Xorg real ni otro compositor Wayland; Windows/macOS no se
  compilaron (revisión estática de sus ramas intactas).
- No se inició la Fase 3 ni el sistema de pestañas; quedan para la siguiente fase.

## Fase 2.4 — Completada (2026-12-18): selección precisa con iconos Nerd Fonts

### Investigación y causa raíz

El alias de `ls` del usuario (en `~/.config/fish/config.fish`, sin modificarlo) es
`eza --icons --group-directories-first -1`. Eza emite un icono Nerd Font en áreas
de uso privado (`U+E5FF`, `U+F48A`, `U+E68B`, `U+F02D`, `U+F08DE`, `U+F00BA`…),
seguido de espacio y del nombre; con `--group-directories-first`/clasificación
también pueden aparecer indicadores finales `/`, `*`, `@`, `=`, `|`.

En `linux/seleccion.rs`, `palabra_en` construía la palabra solo con
`char::is_alphanumeric()` y la lista de caracteres de rutas, sin una regla
explícita sobre glifos decorativos, y el recorte final solo contemplaba `.`, `:`
y `,`:

- Los iconos dependían de que `is_alphanumeric()` resultase falso y de que un
  espacio los separase; no había garantía explícita para glifos decorativos
  adyacentes o rangos Nerd Font/Powerline.
- `/`, `@` y `=` sí estaban dentro del conjunto de palabra, por lo que un nombre
  de directorio/enlace/socket con indicador de `ls` (`mi-proyecto/`, `enlace@`,
  `socket=`) copiaba el indicador final.
- `texto()` no filtraba explícitamente caracteres de control en la copia (aunque
  el parser VT ya descarta las secuencias CSI/OSC).

Las versiones Windows/macOS usan la misma idea simple de `word_at`; se revisaron
como referencia y la mejora se aplicó solo al backend Linux para no alterar sus
ramas.

### Cambios realizados

- **`src/bin/lucqa-term/linux/seleccion.rs`:**
  - Nueva `glifo_decorativo(c)`: áreas de uso privado Unicode (BMP y planos
    suplementarios A/B), iconos propios de Lucqa y separadores Powerline. Se usa
    como separador explícito en la selección inteligente; nunca se elimina del
    texto una selección manual.
  - `palabra_en` excluye glifos decorativos como celdas de palabra, conserva
    puntos, guiones, guiones bajos, rutas relativas/absolutas y Unicode/CJK.
  - Recorta indicadores finales de clasificación `/`, `@`, `=` (y `*`/`|` ya no
    son caracteres de palabra) solo al final del token: conserva `/` interno de
    rutas, `@` interno (`usuario@host`) y `=` interno (`clave=valor`).
  - Conserva rutas de puntos legítimas (`.`, `..`, `...`) sin recortarlas como
    puntuación final.
  - `texto()` ignora caracteres de control distintos de `\n` al copiar.
  - Tres pruebas nuevas: iconos Nerd Font con y sin espacio y Unicode/CJK,
    indicadores de `ls` frente a caracteres internos, selección manual que
    conserva iconos y salida con colores ANSI sin ESC.
- **Documentación:** `PROGRESS.md`, `TESTING.md`, `DECISIONS.md`,
  `ARCHITECTURE.md` y `ROADMAP.md`.
- Sin cambios en `Cargo.toml`/`Cargo.lock`, sin crates externas, sin tocar Fish,
  eza, Hyprland ni el sistema, sin iniciar Fase 3.

### Resultados de pruebas

- Pruebas automatizadas: **27 de `lucqa` + 89 de `lucqa-term` = 116 superadas**,
  0 fallidas, 0 omitidas (se conservan las 113 anteriores; 3 nuevas de la
  corrección final de copia inteligente/literal).
- Casos verificados por `cargo test`: `Cargo.toml`, `README.md`, `.gitignore`,
  `archivo-test.rs`, `archivo_config.json`, `mi-proyecto`, `src/main.rs`,
  `~/Projects/lq-terminal`, `configuración.json`, `archive.tar.gz`, `中文.txt`,
  `usuario@host`, `clave=valor`, `..`, con iconos `U+E5FF`, `U+F48A`, `U+E68B`,
  `U+F02D`, `U+E0FF` y `U+F08DE`.
- Doble clic excluye iconos y espacios exteriores; selección manual de icono +
  nombre conserva el icono; multilínea conserva `\n`; salida ANSI coloreada no
  copia ESC ni controles.

### Limitaciones pendientes

- La validación visual/manual final con `ls` en el escritorio real queda para
  el usuario; no se modificó su alias de Fish ni eza.
- No se probó Xorg real ni otro compositor; Windows/macOS no se tocaron.

### Corrección posterior tras validación manual (mismo alcance Fase 2.4)

Reproducción exacta con el alias real de Fish (`eza --icons=always
--group-directories-first -1 .`): la línea de la carpeta `tools` son los bytes
`ee 97 bf 20 74 6f 6f 6c 73`, es decir `U+E5FF` + espacio + `tools`. Al pegar en
`cd ...` aparecía `cd  tools`.

Causa raíz de la corrección incompleta anterior: la limpieza solo se aplicaba
al resultado de `palabra_en` (doble clic). El arrastre y la publicación de
PRIMARY seguían usando `texto()` crudo, por lo que seleccionar la entrada
completa copiaba ` tools`. Ahora:

- `seleccion::limpiar_para_copiar` / `texto_inteligente` eliminan por línea
  iconos decorativos iniciales y sus espacios de separación, conservan espacios
  internos, Unicode y espacios sin icono inicial, y recortan indicadores de
  clasificación finales solo en entradas que empezaron con icono.
- `App::copiar` (`Ctrl+Shift+C`) y `App::publicar_primaria` (PRIMARY / botón
  central) usan la copia inteligente; tanto arrastre como doble clic pasan por
  la misma limpieza.
- El menú contextual tiene una tercera opción explícita **«Copiar literal»**
  que copia el texto crudo con iconos/espacios mediante `seleccion::texto`.
- `Architecture`/`TESTING`/`DECISIONS` actualizados; nuevas pruebas:
  `ejemplo_real_eza_carpeta_al_copiar_inteligente`,
  `arrastre_y_doble_clic_comparten_limpieza_y_literal_se_conserva` y
  `menu_contextual_tiene_copiar_literal`.
- Verificación final: 27 + 89 = **116 pruebas superadas**, 0 fallidas.
- Sin cambios en Fish, eza, zoxide ni Hyprland; sin iniciar Fase 3.
