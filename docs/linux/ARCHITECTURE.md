# Arquitectura para Linux

## Principios

- **Sin dependencias externas de Cargo.** `Cargo.toml` no declara crates. Las
  bibliotecas del sistema se usan mediante FFI manual (`extern "C"` /
  `extern "system"` y `#[link(...)]`), igual que en Windows y macOS.
- **Filosofía Lucqa.** Código compacto, legible, en español, con el mínimo de
  capas posible y bajo consumo en reposo.
- **Portabilidad por ramas explícitas.** Las diferencias de plataforma se
  separan con `#[cfg(...)]` explícitos para Windows, macOS y Linux.
- **Backend real.** Linux tiene desde la Fase 2 una ventana GTK3 real con
  renderizado Cairo/Pango; no hay ventana simulada ni electron/webview/VTE.

## Plataforma objetivo

| Aspecto | Decisión |
| --- | --- |
| Primera arquitectura verificada | Linux x86_64 con glibc |
| Arquitectura posterior | ARM64 |
| Distribución de desarrollo | CachyOS / Arch Linux |
| Entorno gráfico | Hyprland |
| Servidor gráfico | Wayland nativo prioritario; compatibilidad X11 |
| Shell del desarrollador | Fish |
| Instancias | Se permiten múltiples procesos/ventanas |
| Texto | Unicode básico y CJK inicialmente; grafemas complejos después |
| Modo Quake y atajos globales | Fase posterior |

## Stack gráfico implementado (Fase 2)

La interfaz Linux se implementa con **GTK3 + GDK + Cairo + Pango + GLib +
GObject** mediante FFI manual, sin crates:

- `#[link(name = "gtk-3")]`, `gdk-3`, `pangocairo-1.0`, `pango-1.0`, `cairo`,
  `gobject-2.0`, `glib-2.0` (y las dependencias transitivas del sistema).
- GDK selecciona el backend gráfico respetando `GDK_BACKEND`; Wayland es el
  camino principal y X11 funciona a través de XWayland en el entorno probado.
- No se enlaza ni usa GTK4, VTE, WebKit, Electron, Tauri ni procesos de
  navegador. No se necesita XWayland para ejecutar en Wayland.

## Estructura del backend Linux

`src/bin/lucqa-term/linux/`:

| Módulo | Responsabilidad |
| --- | --- |
| `mod.rs` | Entrada `linux::main(args)`, que delega en la ventana |
| `ffi.rs` | Tipos opacos, declaraciones FFI, `conectar` de señales, wrappers RAII de Pango/Cairo y decodificador PNG por stream de Cairo |
| `fuentes.rs` | Selección de fuente (`LUCQA_FONT` o `monospace`), descripciones normal/negrita/cursiva, métricas fijas de celda y verificación de avance para agrupar runs ASCII |
| `dibujo.rs` | Paleta ANSI/256/truecolor, atributos, fondo, texto, cursor, iconos PNG, powerline, preedit, captura de vista, detección de filas cambiadas y render con clip |
| `entrada.rs` | Mapeo puro de teclas GDK y ratón a secuencias del PTY (funciones probables sin ventana), códigos de movimiento y acumulador de rueda suave en unidades GDK |
| `seleccion.rs` | Lógica pura de selección (celdas inclusivas, palabras/paths Unicode/CJK, línea, texto, scrollback, geometría del menú contextual y pegado con bracketed paste) |
| `salida.rs` | Cola acotada de salida GUI→PTY, coalescencia de movimientos, conservación de parciales, descarte de movimientos/rueda bajo sobrecarga y protección de teclas/pegado |
| `sesion.rs` | Hilo lector PTY → `vt.rs`, respuestas al PTY, escritura no bloqueante `try_escribir`, aviso al hilo principal mediante pipe no bloqueante y cierre acotado |
| `diagnostico.rs` | Instrumentación opcional `LUCQA_GUI_DIAG=1` (contadores por segundo y métricas de `/proc`) |
| `ventana.rs` | Ventana GTK3, configuración de eventos, bucle GTK, callbacks seguros, IME, cola de salida, redibujado agrupado/filas, título y ciclo de vida |

Módulos compartidos reutilizados sin duplicar el motor: `vt.rs`, `width.rs`,
`glyphs.rs`, `pty/unix.rs`, `procfs.rs`, `opts.rs`, `status.rs`, `session.rs` y
`headless.rs`. `pty/unix.rs` sigue siendo el único PTY; no se reescribió.

## Seguridad FFI y callbacks

- Objetos nativos representados por tipos opacos (`GtkWidget`, `GdkEvent`,
  `PangoLayout`, `Cairo`, `CairoSurface`, etc.). Cada retorno que puede ser nulo
  se comprueba antes de usarlo.
- Ownership explícito: descripciones Pango, layouts, métricas y superficies PNG
  están en wrappers con `Drop` (`pango_font_description_free`,
  `g_object_unref`, `pango_font_metrics_unref`, `cairo_surface_destroy`). Los
  iconos se cachean en un `HashMap` acotado por `ICON_PNGS.len()`.
- `g_signal_connect_data` se encapsula en `conectar`; el puntero de callback se
  convierte al `GCallback` de GLib en un único punto documentado.
- El estado de la app vive en `Box<RefCell<App>>`; los callbacks usan
  `try_borrow_mut` y `catch_unwind` para que un panic de Rust no cruce a C. Si
  un callback intenta reentrar mientras `App` está prestada, no se corrompe el
  estado.
- Los callbacks `commit`/`preedit-changed` del `GtkIMContext` pueden ejecutarse
  anidadamente dentro de `gtk_im_context_filter_keypress`: dejan el texto en un
  buzón `thread_local` y el callback exterior lo drena al volver. Así no se
  crea un alias `&mut App`.
- No se invoca ninguna función GTK o GDK desde el hilo lector del PTY. El lector
  solo escribe bytes en el pipe del `Despertador`; el hilo principal recibe el
  aviso mediante un `GIOChannel` añadido con `g_io_add_watch`.
- Al cerrar se eliminan las fuentes GLib (IO, timeout de sincronización,
  timeout de repintado, reintento de cola y diagnóstico), se desconectan los
  handlers del IME, se limpia el cliente GDK del IME, se vacía la cola, se
  termina/recoge el PTY, se une el lector y se liberan IME/canal en `Drop`. Los
  callbacks pendientes no pueden tocar objetos ya destruidos.

## Ciclo de vida y PTY

- `ventana.rs` llama a `opts::load()` y prepara el entorno explícito del hijo
  antes de crear hilos; el PTY se crea con `Pty::spawn_with_env`.
- El hilo lector usa `wait_readable(50 ms)` + `read_chunk`, alimenta `Term` bajo
  su mutex, escribe las respuestas del VT (`t.replies`) con `write_all`
  (bloqueante con `poll(POLLOUT)` sobre maestro no bloqueante) y avisa al pipe.
  No toca GTK.
- En Linux el maestro del PTY es `O_NONBLOCK`; el hilo gráfico nunca hace
  escrituras bloqueantes: encola en `ColaSalida` acotada y drena con
  `try_escribir`, con reintento GLib de 5 ms solo mientras haya pendientes. Una
  secuencia parcialmente escrita se conserva al frente y no se coalesce.
- La captura de la vista para dibujar clona solo las filas visibles bajo el
  mutex; el render ocurre después sin bloquear al lector.
- Cuando la shell termina (EOF/EIO), el lector marca `eof` y avisa; el hilo
  principal destruye la ventana, `Sesion::cerrar` termina la sesión, recoge el
  código, detiene y une el lector, y se libera el último `Arc<Pty>` (cierre del
  maestro). El mismo camino se usa al cerrar la ventana.
- `Sesion::cerrar` es idempotente y acotado; si la shell ya había salido, se
  recoge su código. No se cierra el descriptor maestro mientras el lector lo
  usa porque el `Arc` se suelta solo después del `join`.
- La limitación de la Fase 1 sigue vigente: procesos que se desacoplan con
  `setsid` no los alcanza `Pty::terminate`; y si la shell ya fue recogida, no se
  buscan residuales por `sid` para no arriesgar PIDs reutilizados.

## Renderizado

- **Rejilla fija:** `Fuentes` mide el avance de `MMMMMMMMMM` y la altura de
  línea con Pango una sola vez; cada celda se posiciona con
  `PAD + columna * ancho` / `PAD + fila * alto`. El ancho de Pango por glifo
  nunca decide la posición de la siguiente columna.
- **Colores:** paleta de 16 colores ANSI de Lucqa, cubo 6×6×6 y grises de 256,
  truecolor 24 bits, default fg/bg, `DIM` por mezcla con el fondo, `INVERSE`
  por intercambio, `BOLD`/`ITALIC` por descripción Pango y `UNDER` por rectángulo
  Cairo. Temas coherentes con Windows/macOS.
- **Celdas:** se saltan las mitades `wide == 2`; los caracteres de ancho 2 se
  dibujan desde la primera celda y ocupan dos columnas de fondo. Los iconos PNG
  existentes (`glyphs::icon_index`) se dibujan escalados sobre dos celdas y los
  separadores powerline (`U+E0B0..E0B7`) con trazados Cairo a medida.
- **Cursor:** visible, oculto, bloque/barra/subrayado según `cursor_style` del
  VT; con foco invertido en bloque o barra/subrayado, sin foco contorno. No hay
  bitácora de parpadeo continua (sin actividad en reposo).
- **Scrollback y pantalla alternativa:** la vista captura desde el historial
  según `scroll`; la rueda recorre historial en pantalla normal, envía flechas
  al programa en pantalla alternativa y eventos de ratón cuando el modo está
  activo.
- **Salida sincronizada:** si `Term.sync` está activo se difiere el repintado y
  se programa un respaldo de 100 ms; al limpiarse se dibuja.
- **Rendimiento:** los avisos de salida se agrupan con un timeout de 16 ms; un
  diff por filas (`filas_cambiadas`) usa `gtk_widget_queue_draw_area` solo en la
  franja modificada (incluyendo cursor anterior/nuevo y preedit). El render
  respeta el rectángulo de recorte de Cairo y calcula las filas intersectadas.
  Los tramos ASCII del mismo color/estilo se dibujan con un solo layout Pango
  solo si `Fuentes` verificó al arrancar que su avance coincide con la rejilla;
  si no, se dibuja celda a celda.

## Entrada

- Se conectan `key-press-event`, `button-press-event`, `button-release-event`,
  `motion-notify-event`, `scroll-event`, `focus-in/out-event`,
  `size-allocate`, `realize` y `destroy` sobre el `GtkDrawingArea`.
- **Teclado:** `GtkIMContext` multicontexto procesa primero las teclas sin
  Ctrl/Alt/Compositor: esto cubre teclas muertas, composición, `ñ`, tildes,
  símbolos y caracteres de teclados internacionales. Ctrl/Alt se mapean
  explícitamente con `entrada::mapear_tecla`; Ctrl+C/D/Z/L llegan como bytes de
  control al PTY. Flechas, Home/End, Page Up/Down, Insert/Delete, F1-F12,
  keypad y modificadores xterm están cubiertos y probados; el modo de cursor de
  aplicación del VT se respeta. Shift+PageUp/PageDown recorre el historial.
  Shift+Tab envía `ESC[Z`. No se intercepta globalmente el teclado de Hyprland.
- **IME:** commit envía los bytes al PTY; preedit se guarda y se muestra en la
  celda del cursor; la ubicación del cursor se comunica a GTK para la ventana
  de candidatos.
- **Ratón:** botones 1/2/3 con modos 1000/1002/1003 y formato 1006 SGR o
  clásico; movimiento deduplicado por celda/modificadores/botón/modo y coalescido
  en la cola; rueda como botones 64/65 al programa si pidió ratón, con deltas
  suaves en unidades GDK acumulados a 0.5 unidades por línea (muesca ~1.5 => 3
  líneas) y reinicio del resto al cambiar de signo; los retornos de
  `gdk_event_get_scroll_direction`/`deltas` se comprueban porque los eventos
  `GDK_SCROLL_SMOOTH` devuelven falso en el primero y dejan un 0 que coincide con
  `GDK_SCROLL_UP`; arrastre con botón; coordenadas 1-based calculadas desde la
  celda. Con una aplicación TUI capturando el ratón, `Shift` inicia selección
  local en vez de enviar el evento.
- **Selección y portapapeles:** clic+arrastre, multilínea, doble clic en
  palabra/path y triple clic en línea; los glifos decorativos Nerd Font/
  Powerline/uso privado actúan como separadores explícitos en la selección
  inteligente y los indicadores finales `ls -F` (`/`, `@`, `=`, `*`) se recortan
  solo al final del token, preservando puntos/guiones/guiones bajos y `/`, `@`,
  `=` internos; además `texto_inteligente` limpia por línea prefijos de icono y
  separación tanto en arrastre como en doble clic, y `Ctrl+Shift+C`/PRIMARY lo
  aplican; el menú contextual ofrece **«Copiar literal»** para copiar el texto
  crudo con iconos. Resaltado Cairo; selección
  absoluta sobre scrollback con auto-scroll por timer de 40 ms solo en bordes
  durante arrastre; `Ctrl+Shift+C/V`, botón central (PRIMARY con respaldo
  CLIPBOARD), menú contextual propio y pegado bracketed. El portapapeles usa
  GTK3/GDK por FFI con lectura asíncrona (`gtk_clipboard_request_text` +
  `g_idle_add`) y contexto de vida `Arc<AtomicBool>`; no intervienen
  `wl-copy`/`xclip`. Los pegados grandes se trocean en 32 KiB y se conservan
  íntegros en la cola. Diagnóstico opcional de rueda con `LUCQA_MOUSE_DIAG=1`.
  En Fase 2.4 no hay pestañas múltiples ni selección/copia/pegado de imágenes
  (fases posteriores).

## Ventana, tamaño y escalado

- `gtk_window_new(GTK_WINDOW_TOPLEVEL)`, título inicial `lucqa`, tamaño inicial
  100×30 celdas calculado con las métricas de la fuente, mínimo 20×5 celdas y
  redimensionable; decoraciones nativas cuando el gestor las pone.
- `size-allocate` y el propio draw recalculan columnas/filas con
  `dimensiones_rejilla`, actualizan `Term` y solo llaman a `ioctl(TIOCSWINSZ)`
  cuando cambian las dimensiones, propagando `SIGWINCH` a la shell.
- Se respeta el factor de escala entero de GDK: GTK/Cairo escalan el contexto
  de dibujo y las métricas lógicas se mantienen. `GDK_SCALE=2` se comprobó en
  X11/XWayland (la rejilla se reduce a la mitad de columnas/filas físicas y el
  texto se ve al doble). GTK3 en Wayland no implementa escalado fraccional
  nativo completo (el compositor escala la superficie o usa enteros); es una
  limitación conocida de GTK3, no se modifica Hyprland.
- El título se actualiza con las secuencias OSC existentes (`Term.title`),
  recortando el prefijo `lucqa` como el resto de plataformas; un título vacío
  vuelve a `lucqa`.

## Limitaciones conocidas de la Fase 2

- Una sola pestaña/ventana por proceso; no hay pestañas múltiples, restauración
  gráfica completa de sesiones, panel de agentes, notificaciones, modo Quake ni
  atajos globales (fases posteriores).
- Sin selección de texto, portapapeles, arrastrar y soltar ni apertura de
  enlaces (Fase 3).
- `vt.rs` no implementa grafemas complejos, marcas combinantes ni secuencias
  ZWJ; los caracteres combinantes de ancho cero se ignoran como en el resto de
  plataformas. Unicode básico y CJK de doble ancho sí se renderizan.
- La pantalla alternativa y el scrollback dependen del emulador existente; no
  se añadió búsqueda visual (Fase 3).
- No hay soporte de `pidfd` (ventana mínima de comprobación de `start_time`) ni
  terminación de procesos que hayan hecho `setsid`; se mantiene la limitación
  documentada de la Fase 1.
- El escalado fraccional de GTK3 en Wayland no está resuelto; no se tocó la
  configuración del compositor.
- Windows y macOS no se ejecutaron en esta máquina Linux; sus ramas no se
  modificaron funcionalmente.
