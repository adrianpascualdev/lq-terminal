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
- **Estado:** aprobada para la Fase 2 (interfaz gráfica). En Fase 0 solo se usa
  PangoCairo para enumerar fuentes; en Fase 1 **no** se enlaza ni implementa
  GTK3 ni ventana.

## D-003 — Wayland nativo prioritario, con compatibilidad X11

- **Decisión:** Wayland nativo (Hyprland) es el objetivo principal, manteniendo
  compatibilidad con X11.
- **Estado:** se aplicará al backend gráfico de la Fase 2.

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

- **Decisión:** `lucqa-term` en Linux no presenta una ventana ni simula el
  backend. Salvo el modo headless `--test`, `main` informa por stderr de que el
  backend gráfico aún no existe y termina con código de error.
- **Motivo:** no declarar implementado algo que no existe. La interfaz gráfica
  pertenece a la Fase 2.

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
- **Consecuencias:** funciona sin `DISPLAY` ni `WAYLAND_DISPLAY`; la ejecución
  normal sigue informando de que el backend gráfico no existe. No se enlaza ni
  implementa GTK3.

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
