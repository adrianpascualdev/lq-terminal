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

## D-029 — PTY maestro no bloqueante y cola acotada en el hilo gráfico (Fase 2.1)

- **Decisión Linux:** el maestro del PTY se configura `O_NONBLOCK`;
  `Pty::try_write` devuelve `Ok(0)` si el buffer está lleno. `Pty::write_all`
  conserva la semántica bloqueante esperando `POLLOUT` con `poll` para el hilo
  lector (respuestas VT) y las pruebas; `read_chunk` reintenta `WouldBlock`
  esperando `POLLIN`. Las ramas macOS no cambian.
- **Regla de la GUI:** ningún callback GTK escribe directamente al PTY. Todo sale
  por `ColaSalida` acotada (256 KiB / 4096 eventos), drenada con `try_write` y un
  timeout GLib de 5 ms solo mientras hay pendientes; se elimina al vaciar o cerrar.
  Se coalescen movimientos consecutivos no parciales; una secuencia parcialmente
  escrita nunca se sustituye. En sobrecarga se descartan primero movimientos/rueda
  antiguos, conservando pulsaciones, liberaciones, teclas y foco.
- **Ratón:** deduplicación por modo/celda/modificadores/botón; modo 1000 sin
  movimiento, 1002 solo con botón, 1003 siempre; 1006 SGR y clásico preservados.
- **Rueda suave:** acumular `delta_y` en píxeles por alto de celda, acotado a
  ±20 líneas por evento, seguro ante valores no finitos; los eventos discretos
  reinician el resto y mantienen ±3 líneas.
- **Diagnóstico:** `LUCQA_GUI_DIAG=1` opcional (desactivado por defecto) con
  contadores por segundo y `/proc`; sin `Instant::now` en callbacks cuando está
  apagado.

## D-030 — Alcance y límites de la verificación de Fase 2.1

- **Decisión:** la regresión se prueba en X11/XWayland con ráfagas reales de
  `xdotool`, hijo que no lee, bytes VT capturados, capturas de scrollback y TUIs
  (`vim`, `less`), más pruebas unitarias puras de cola, modos y scroll suave. En
  Wayland nativo se verifica arranque, teclado inyectado por Hyprland y cierre.
- **Limitación registrada:** `hl.dsp.cursor.move` en este Hyprland movió el cursor
  sin entregar eventos GDK de ratón a la app y `ydotool` no tiene acceso a
  `/dev/uinput` sin root/grupo `input`; no se pudo inyectar puntero Wayland real.
  Tampoco hay inyección sintética de scroll suave GDK sin dispositivo real. Queda
  pendiente la prueba manual con ratón/touchpad físico en Wayland y scroll suave.
- **Alcance:** no se inicia Fase 3 ni se cambian dependencias, configuración del
  sistema/Hyprland, Windows o macOS.

## D-031 — Rueda suave GDK: respetar retornos y reiniciar resto al invertir (Fase 2.2)

- **Causa raíz:** `gdk_event_get_scroll_direction` devuelve `FALSE` para
  `GDK_SCROLL_SMOOTH` y escribe `0` (`GDK_SCROLL_UP`). Ignorar el retorno convertía
  todo evento suave en subida de 3 líneas e ignoraba `delta_y`.
- **Decisión:** usar `direccion` solo si el getter devuelve verdadero y es
  UP/DOWN; en caso contrario usar `delta_y` solo si
  `gdk_event_get_scroll_deltas` devuelve verdadero. Si ninguno devuelve
  verdadero, no mover. El acumulador de píxeles reinicia su resto parcial al
  cambiar de signo para que invertir la dirección responda de inmediato; mantiene
  el clamp de ±20 líneas/evento y la seguridad ante valores no finitos.
- **Auxiliares puros:** `codigo_boton_rueda` (64/65) y `mover_scroll` con clamp
  a `[0, maximo]`, usados por `ventana.rs` y cubiertos por pruebas. No se toca la
  cola no bloqueante ni la escritura al PTY de Fases 2.1.

## D-032 — Verificación nativa Wayland con puntero virtual (Fase 2.2)

- **Decisión:** para validar el path Wayland→GDK sin dispositivo físico se usó
  temporalmente un puntero virtual estándar `wlr-virtual-pointer-unstable-v1`
  contra Hyprland y una sonda GTK3; no se añadió ninguna crate ni dependencia al
  repositorio ni se modificó Hyprland. Los resultados separados de Wayland nativo
  y X11/XWayland se documentan en `PROGRESS.md`/`TESTING.md`.
- **Límite:** sigue pendiente la validación manual con ratón/touchpad físico
  (deltas reales, natural scroll y gestos); la inyección sintética no sustituye
  esa prueba. Windows/macOS no se ejecutaron y la rama macOS permanece intacta.

## D-033 — Deltas suaves GDK en unidades de scroll (Fase 2.3)

- **Causa raíz física:** `AcumuladorRueda` dividía `delta_y` por el alto de celda
  asumiendo píxeles. GDK3/Wayland entrega deltas suaves en unidades de scroll
  (una muesca ≈ 1.5; los frames pueden agrupar 3, 4.5…), por lo que una muesca
  física no alcanzaba una línea y las ráfagas de puntero virtual ocultaban el
  fallo.
- **Decisión:** `UNIDAD_RUEDA_LINEA = 0.5` (muesca 1.5 => 3 líneas, igual que
  discreto); deltas pequeños fraccionarios se acumulan; los discretos conservan
  ±3 líneas; los cambios de signo reinician el resto; se siguen comprobando los
  retornos de ambos getters GDK. No se invierte la dirección globalmente.

## D-034 — Selección local y portapapeles GTK3 por FFI (Fase 2.3)

- **Selección:** `linux/seleccion.rs` puro (celdas inclusivas, palabras Unicode/
  CJK, línea, texto con `\n`, rangos visibles, menú, pegado). En `ventana.rs`:
  clic+arrastre, doble/triple clic, resaltado Cairo, scrollback absoluto,
  auto-scroll con timer GLib de 40 ms solo durante arrastre en borde, cancelación
  y PRIMARY al finalizar.
- **Portapapeles:** `gtk_clipboard_get/set_text/request_text` y átomos
  `CLIPBOARD`/`PRIMARY` por FFI; sin `wl-copy`/`xclip`. Lecturas asíncronas
  diferidas con `g_idle_add` y contexto `Arc<AtomicBool>` para no reentrar ni
  acceder a `App` tras cerrar; copiar es síncrono local y no bloquea.
- **Pegado:** normaliza saltos a `\r`, respeta espacios/Unicode, bracketed paste
  `\x1b[200~…\x1b[201~`, botón central PRIMARY con respaldo CLIPBOARD y menú
  contextual propio (clic derecho). Textos grandes se trocean en 32 KiB y la cola
  protege las teclas/pegado sin truncar (`acotar` solo descarta movimiento/rueda y
  se detiene si solo quedan eventos protegidos).
- **Compatibilidad TUI:** modos 1000/1002/1003/1006 conservan clic/arrastre/rueda
  SGR/clásico; `Shift`+clic/arrastre selecciona localmente; doble evento GDK no
  duplica el press al programa; clic derecho normal va a la app y con `Shift`
  abre el menú local.

## D-035 — Diagnóstico y límites de validación de Fase 2.3

- **Diagnóstico:** `LUCQA_MOUSE_DIAG=1` (además de `LUCQA_GUI_DIAG=1`) registra
  por evento de rueda backend, tipo GDK, retornos/dirección/deltas, unidad,
  resto, líneas, modo, pantalla alt, scroll antes/después y eventos/bytes PTY; no
  registra teclas ni contenido. Desactivado por defecto.
- **Límites:** la verificación con puntero virtual Wayland y sonda GTK3 no
  sustituye la prueba con hardware físico; queda pendiente la validación del
  usuario. OpenCode TUI con `HOME` temporal no abrió superficie en el tiempo de
  prueba; Vim/Less/TUI simulada sí. No se inicia Fase 3 ni pestañas.

## D-036 — Separadores decorativos y clasificación `ls` en selección inteligente (Fase 2.4)

- **Contexto:** el alias de `ls` del usuario usa `eza --icons`; eza emite iconos
  Nerd Font en PUA (`U+E5FF`, `U+F48A`, `U+F08DE`…) y puede añadir indicadores
  de clasificación `/`, `*`, `@`, `=`, `|`.
- **Decisión:** `glifo_decorativo` reconoce explícitamente PUA BMP/A/B, iconos
  propios y Powerline como separadores de palabra en doble clic; nunca se filtran
  de una selección manual. Se recortan indicadores de clasificación solo al final
  del token (`/`, `@`, `=`, y `*`/`|` ya no son palabra), preservando `/`, `@`,
  `=` internos y rutas de puntos `.`/`..`. `texto()` descarta controles distintos
  de `\n` al copiar; el parser VT ya elimina ANSI.
- **No heurísticas globales:** no se eliminan caracteres Unicode ni símbolos del
  portapapeles; solo los glifos de uso privado/decorativos actúan como frontera y
  los indicadores finales se recortan únicamente en selección inteligente.
- **Alcance:** solo backend Linux; Windows/macOS revisados como referencia pero
  no modificados. No se cambian Fish, eza, Hyprland, Cargo ni la Fase 3.

## D-037 — Copia inteligente de nombres y opción «Copiar literal» (Fase 2.4)

- **Causa raíz de la corrección incompleta:** Fase 2.4 solo limpiaba el
  resultado de doble clic (`palabra_en`); el arrastre y PRIMARY copiaban
  `texto()` crudo, de modo que ` tools` de eza se pegaba con icono y espacio.
- **Decisión:** `texto_inteligente` + `limpiar_para_copiar` limpian por línea
  los iconos decorativos iniciales y sus espacios de separación, incluso si el
  arrastre empieza en esos espacios sin incluir el icono; conservan espacios
  internos, Unicode y espacios sin icono inicial; recortan indicadores finales
  solo en entradas con icono inicial. `Ctrl+Shift+C` y `publicar_primaria`
  usan esa copia inteligente.
- **Copia literal:** el menú contextual añade «Copiar literal» (tercera fila),
  que usa `texto()` sin limpieza y conserva iconos, espacios y texto exacto. La
  selección visual no cambia respecto al rango arrastrado.
- **No eliminación global:** no se filtran caracteres Unicode ni iconos de la
  terminal o del portapapeles; solo la transformación de copia inteligente
  reconoce prefijos decorativos. Windows/macOS no se modificaron.
