# Decisiones técnicas (Linux)

Registro de decisiones aprobadas para el port a Linux. Las decisiones se
mantienen salvo revisión explícita.

## D-001 — Sin dependencias externas de Cargo

- **Decisión:** `Cargo.toml` no declara crates externos. Solo se usa `std` y FFI
  manual a bibliotecas del sistema mediante `extern "C"`/`extern "system"` y
  `#[link(...)]`.
- **Motivo:** mantener la filosofía y la promesa original de Lucqa y el tamaño
  reducido de los binarios.
- **Consecuencias:** las bibliotecas nativas (Pango, GTK3, Cairo, libc) se
  declaran a mano; las pruebas y la revisión deben cubrir esos límites FFI.

## D-002 — Stack gráfico GTK3 + Cairo + Pango mediante FFI

- **Decisión:** la interfaz gráfica Linux se construirá con GTK3, Cairo y Pango
  invocados por FFI, sin crates.
- **Estado:** implementada en la Fase 2 en `src/bin/lucqa-term/linux/` con
  GTK3, GDK, Cairo, Pango, GLib y GObject por FFI manual. En Fase 0 solo se usó
  PangoCairo para enumerar fuentes; en Fase 1 no se enlazó GTK3.

## D-003 — Wayland nativo prioritario, con compatibilidad X11

- **Decisión:** Wayland nativo (Hyprland) es el objetivo principal, manteniendo
  compatibilidad con X11.
- **Estado:** aplicado en la Fase 2: GDK elige el backend según `GDK_BACKEND`;
  se verificó `GDK_BACKEND=wayland` (cliente Hyprland `xwayland: false`) y
  `GDK_BACKEND=x11` sobre XWayland.

## D-004 — Linux x86_64 con glibc primero; ARM64 después

- **Decisión:** la primera arquitectura verificada es Linux x86_64 sobre glibc.
  ARM64 queda como objetivo posterior.
- **Consecuencias:** las constantes y layouts FFI de la Fase 0 se verifican para
  x86_64; no se asume que ARM64 esté soportado todavía.

## D-005 — Entorno de desarrollo de referencia

- **Decisión:** CachyOS / Arch Linux, Fish, Hyprland, Wayland.
- **Consecuencias:** las pruebas se ejecutan en ese entorno; no se modifican
  archivos de configuración del usuario ni de Hyprland y no se usa `sudo`.

## D-006 — Múltiples instancias

- **Decisión:** se permiten múltiples instancias de `lucqa-term`.
- **Estado:** requisito de diseño para el backend gráfico futuro.

## D-007 — Texto Unicode básico y CJK primero

- **Decisión:** la primera implementación de texto cubre Unicode básico y CJK;
  los grafemas complejos se abordan en una fase posterior.
- **Estado:** pendiente del backend gráfico; la selección de fuentes Linux de la
  Fase 0 no excluye familias CJK monoespaciadas.

## D-008 — Modo Quake y atajos globales más adelante

- **Decisión:** el modo Quake y los atajos globales no forman parte de la Fase 0
  ni de la Fase 1; quedan para una fase posterior.
- **Consecuencias:** las opciones existentes se mantienen, pero en Linux sus
  etiquetas no heredan símbolos de macOS.

## D-009 — Estilo, organización, nomenclatura e idioma originales

- **Decisión:** mantener el español, la organización por módulos y el estilo
  compacto del repositorio; evitar refactorizaciones masivas.

## D-010 — `mono_fonts()` en Linux con Pango por FFI

- **Decisión:** en Linux, `opts::mono_fonts()` usa PangoCairo/Pango/GLib por FFI:
  obtiene el mapa de fuentes por defecto, lista las familias, filtra con
  `pango_font_family_is_monospace()`, ordena sin distinguir mayúsculas y
  elimina duplicados.
- **Motivo:** encaja con el stack aprobado (Pango) y con la lógica de macOS
  (CoreText) sin añadir crates.
- **Consecuencias:** el binario Linux enlaza las bibliotecas del sistema
  `pangocairo-1.0`, `pango-1.0` y `glib-2.0`.

## D-011 — Ramas de plataforma explícitas

- **Decisión:** separar Windows, macOS y Linux con `#[cfg(...)]` explícitos en
  los puntos divergentes (opciones, textos, apertura de enlaces, `main`). No
  reutilizar textos ni comportamientos de macOS bajo `not(windows)` para Linux.
- **Motivo:** la auditoría encontró textos de macOS (`Menlo`, `⌘`, `⌥`), una
  cabecera de opciones con `⌘` y lógica de apertura con `open -R`/Finder que
  afectaban a Linux.

## D-012 — Firmas FFI correctas de `read` y `write`

- **Decisión:** declarar `read` con búfer `*mut c_void` y `write` con búfer
  `*const c_void`, igual que las firmas de la biblioteca C, y adaptar las
  llamadas con cast explícito.
- **Motivo:** eliminar los avisos `suspicious_runtime_symbol_definitions`
  (el de `write` apareció al compilar `pty/unix.rs` en Linux) sin cambiar el
  comportamiento de lectura/escritura ni silenciar avisos.

## D-013 — Sin backend gráfico Linux simulado

- **Decisión histórica:** en Fases 0/1 `lucqa-term` en Linux no presentaba
  ventana ni simulaba el backend; solo `--test` funcionaba headless.
- **Actualización Fase 2:** la ejecución normal ya abre la ventana GTK3 real;
  `--test` sigue siendo headless y no toca GTK. Si `gtk_init_check` falla se
  muestra un error claro y se sale con código 1.

## D-014 — Documentación persistente de sesión

- **Decisión:** `AGENTS.md` obliga a consultar `docs/linux/*` al iniciar
  sesiones de desarrollo Linux y a actualizar `PROGRESS.md` con resultados
  reales y `DECISIONS.md` con decisiones nuevas.

## D-015 — Mantener `forkpty` y endurecer el núcleo Unix

- **Auditoría:** `forkpty` ya creaba la sesión y terminal de control correctas.
  Faltaban restaurar señales heredadas en el hijo (en particular `SIGPIPE`),
  comprobar fallos de `chdir`, pasar entorno explícito sin tocar variables
  globales y serializar `waitpid`/`FD_CLOEXEC` ante concurrencia.
- **Decisión:** mantener `forkpty` (no se reescribe con `openpty`+`fork`).
  Preparar `argv`/`envp`/PATH antes del fork, usar `execve` cuando se pase
  entorno explícito, restaurar señales y máscara en Linux, y serializar la
  creación con un mutex hasta marcar `FD_CLOEXEC` en el maestro.
- **Consecuencias:** `Pty::spawn` conserva la interfaz y comportamiento
  existentes en macOS; `Pty::spawn_with_env` (Linux) permite entorno explícito
  y es la vía recomendada para el futuro backend gráfico.

## D-016 — Terminación de sesión verificada por `/proc`

- **Decisión:** `Pty::terminate(grace)` en Linux reúne procesos con
  `sid == pid_shell` (incluidos grupos de trabajo distintos al de la shell),
  comprueba `start_time` antes de cada señal, envía `SIGTERM`, espera como
  máximo `grace` y escala a `SIGKILL`. `PID`/`pidfd` no se usan por crate; se
  evita matar tras reaping o con `start_time` distinto.
- **Limitación:** procesos que crean otra sesión con `setsid` quedan fuera;
  tras recoger la shell no se buscan residuales por `sid` para no arriesgar
  PIDs reutilizados. Queda una ventana mínima entre la lectura de `/proc` y
  `kill` sin `pidfd`, documentada en `ARCHITECTURE.md`.

## D-017 — Monitorización Linux por `/proc` reutilizable

- **Decisión:** `procfs.rs` lee `/proc` directamente (sin `ps`/`top`), parsea
  `stat` usando el último `)` del nombre, usa `sysconf` para página y ticks,
  satura sumas y ofrece `Snapshot` con árbol, sesión, memoria, CPU y CPU% entre
  muestras. La memoria agregada es suma de RSS y puede duplicar páginas
  compartidas; la CPU% es por proceso y puede pasar de 100 % en multihilo.

## D-018 — Modo headless `lucqa-term --test` en Linux

- **Decisión:** `--test` sin argumentos ejecuta una autoverificación acotada de
  PTY, entorno, cwd, `vt.rs`, redimensionado, código de salida y cierre; con
  `teclas.txt salida.txt [orden...]` mantiene el formato de macOS/Windows y
  añade `codigo_salida`. Usa un hilo lector con `poll` y `stop` para no quedar
  bloqueado, timeouts en todas las esperas y limpieza acotada.
- **Consecuencias:** funciona sin `DISPLAY` ni `WAYLAND_DISPLAY` y se conserva
  en Fase 2; la ejecución normal sin `--test` abre la interfaz GTK3.

## D-019 — Sesiones atómicas y pruebas con fixtures aislados

- **Decisión:** `session.rs` usa temporal único en la misma carpeta,
  `sync_all`, renombrado atómico y limpieza del temporal en error; expone
  `save_to`/`load_from` para pruebas sin tocar el HOME real. Las rutas de
  Claude Code/OpenCode se prueban con fixtures temporales y no se declara
  verificada la restauración real de conversaciones.

## D-020 — Corrección del mapa de fases

- **Decisión:** la Fase 1 es el núcleo PTY/procesos/headless Linux y la Fase 2
  es la interfaz gráfica GTK3+Cairo+Pango. Se corrige el `ROADMAP.md` de la
  Fase 0, que había adelantado la GUI a la Fase 1.

## D-021 — Backend gráfico Linux en `linux/` con FFI manual

- **Decisión:** dividir el backend en `ffi.rs`, `fuentes.rs`, `dibujo.rs`,
  `entrada.rs`, `sesion.rs`, `ventana.rs` y `mod.rs`. Enlazar directamente
  `gtk-3`, `gdk-3`, `pangocairo-1.0`, `pango-1.0`, `cairo`, `gobject-2.0` y
  `glib-2.0`; sin crates.
- **Consecuencias:** `Cargo.toml`/`Cargo.lock` permanecen sin dependencias.
  `ldd`/`readelf` del release muestran esas bibliotecas del sistema y sus
  transitivas (GTK/Cairo/Pango/GLib/Wayland/X11); no aparece VTE/WebKit/Electron.

## D-022 — Tipos opacos, RAII y callbacks sin pánicos hacia C

- **Decisión:** todas las estructuras nativas son tipos opacos con punteros
  comprobados; descripciones/layouts/métricas Pango y superficies Cairo tienen
  `Drop`; `connect` encapsula la conversión a `GCallback`.
- **Reentrada:** el estado está en `Box<RefCell<App>>`; cada callback usa
  `try_borrow_mut` y `catch_unwind`. Los callbacks del `GtkIMContext` pueden
  anidarse: dejan los datos en un buzón `thread_local` y se drenan al volver,
  evitando alias `&mut App`.
- **Ciclo de vida:** los timeouts y el watch de GLib se eliminan antes de
  liberar objetos; el IME y el canal se liberan después de `gtk_main`. Ningún
  callback pendiente puede tocar objetos destruidos.

## D-023 — Hilo lector desacoplado de GTK con pipe de aviso

- **Decisión:** el lector hace `poll` + `read_chunk`, actualiza `vt.rs`, escribe
  las respuestas del VT y avisa con un byte no bloqueante en un pipe
  (`Despertador`). El hilo principal atiende el pipe con `g_io_add_watch`; no se
  llama a GTK desde el hilo lector.
- **Cierre:** `Sesion::cerrar` es idempotente: termina la sesión, recoge el
  código, marca stop y une el lector antes de soltar el último `Arc<Pty>`.
  El cierre por salida natural de la shell y por ventana usan el mismo camino.

## D-024 — Renderizado por celdas, runs ASCII verificados y rendimiento

- **Decisión:** métricas fijas de celda con Pango; colores ANSI/256/truecolor y
  atributos en Cairo; texto Unicode/CJK celda a celda con fallback Pango; runs
  ASCII solo si el avance medido de 26 letras coincide con la rejilla (evita
  desplazamiento de columnas); iconos PNG con Cairo stream y caché acotada.
- **Rendimiento:** repintado por eventos; agrupación de avisos con timeout de
  16 ms; diff de filas con `gtk_widget_queue_draw_area` (incluye cursor y
  preedit); respeto del clip de Cairo; sin timer de parpadeo de cursor; salida
  sincronizada (2026) con respaldo de 100 ms.
- **Medición:** reposo 0 ticks/5 s; salida continua controlada 24–27,5 % de un
  núcleo; máxima saturación ~128 % de un núcleo (medido, no se fijan objetivos
  universales).

## D-025 — Teclado con GtkIMContext y ratón por modos VT

- **Decisión:** `GtkIMContext` multicontexto procesa teclas sin Ctrl/Alt para
  teclas muertas/composición/internacionales; Ctrl/Alt y teclas especiales se
  mapean de forma pura y probada (Ctrl+C/D/Z/L llegan al PTY). Preedit se
  muestra y se comunica la ubicación del cursor.
- **Ratón:** eventos GDK traducidos a SGR (1006) o formato clásico para modos
  1000/1002/1003; rueda como botones 64/65 o flechas en pantalla alternativa,
  o scrollback en pantalla normal. No se intercepta el teclado globalmente.
- **Alcance:** selección/copiar/pegar/arrastrar quedan para Fase 3.

## D-026 — Redimensionado, mínimos y escalado

- **Decisión:** calcular columnas/filas desde el tamaño asignado con mínimos
  20×5; solo llamar a `resize_result` cuando cambian las dimensiones para evitar
  `SIGWINCH` repetidos.
- **Escalado:** se confía en el escalado entero de GTK/Cairo; `GDK_SCALE=2` se
  probó en X11/XWayland (20×24 celdas lógicas frente a 41×49). No se implementa
  escalado fraccional propio; GTK3 en Wayland tiene la limitación conocida de
  escalado fraccional y no se modifica Hyprland.

## D-027 — Alcance acotado de Fase 2

- **Decisión:** una sola pestaña/ventana por proceso; múltiples instancias
  permitidas (procesos independientes). Sin pestañas múltiples, restauración
  gráfica completa, panel de agentes, notificaciones, Quake ni atajos globales;
  sin selección/portapapeles/drag-drop/enlaces (Fase 3).
- **Limitaciones heredadas:** grafemas complejos/combinantes/ZWJ no soportados
  por `vt.rs`; procesos con `setsid` no terminados por `Pty::terminate`;
  comprobación de `start_time` sin `pidfd`.

## D-028 — Pruebas sin ventana y verificación gráfica separada

- **Decisión:** `cargo test` no abre ventana; las pruebas de render usan Cairo
  offscreen y PangoCairo sin DISPLAY. La verificación gráfica real se hace con
  el release en Hyprland/Wayland y X11/XWayland, usando `hyprctl`, `grim` y
  `xdotool` disponibles, y se documenta lo observado.
- **Pendiente manual:** ratón físico Wayland, IME CJK real, escalado fraccional
  de GTK3, TUI de OpenCode con configuración aislada/credenciales del usuario,
  Xorg real y revisión subjetiva de fuentes; `htop` no está instalado.
