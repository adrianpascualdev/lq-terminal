# Roadmap para Linux

Estado de partida auditado el 2026-12-16: la shell `lucqa` ya compilaba en
Linux con un aviso FFI; `lucqa-term` no compilaba por la ausencia de
`mono_fonts()` en Linux y no tenía backend gráfico Linux.

## Fase 0 — Base compilable y FFI de fuentes (completada)

Objetivo: dejar Linux listo como base de trabajo sin implementar todavía la
interfaz gráfica.

- Conseguir que `lucqa-term` compile en Linux.
- Implementar `mono_fonts()` para Linux mediante FFI nativo (PangoCairo/Pango).
- Separar explícitamente ramas Windows, macOS y Linux.
- Eliminar referencias y comportamientos de macOS que afectaban a Linux.
- Corregir la declaración FFI de `read` sin cambiar su comportamiento.
- Mantener intactas las ramas de Windows y macOS.
- Mantener `Cargo.toml` sin dependencias externas.
- Añadir pruebas específicas para los cambios.
- No simular un backend gráfico Linux ni declarar que existe.

Criterio de salida: los comandos de verificación de `docs/linux/TESTING.md`
pasan en Linux x86_64, sin avisos pendientes, y la documentación de progreso
refleja los resultados reales.

## Fase 1 — Núcleo PTY, gestión de procesos y modo headless (completada)

Objetivo: un núcleo de terminal Linux estable, seguro y verificable **sin
interfaz gráfica**, reutilizando al máximo el código existente.

- Auditar y adaptar `pty/unix.rs` manteniendo `forkpty` como base.
- Restaurar señales y máscara en el hijo; pasar entorno explícito sin tocar
  variables globales una vez iniciados los hilos.
- Gestionar lectura/escritura, EOF/EIO/EINTR, redimensionado, SIGWINCH,
  reaping y cierre acotado de la sesión.
- Terminar procesos de la sesión (incluidos grupos de trabajos distintos al de
  la shell) verificando identidad frente a reutilización de PID.
- Añadir un módulo Linux de monitorización por `/proc` reutilizable.
- Implementar `lucqa-term --test` headless sin DISPLAY ni WAYLAND_DISPLAY, con
  autoverificación acotada y modo de archivos equivalente al de macOS.
- Añadir pruebas de PTY, señales, control de trabajos, concurrencia, estrés,
  fugas de descriptores y sesiones/restauración con fixtures aislados.
- Mantener intacta la interfaz normal.

Criterio de salida: compilación y pruebas sin avisos, modo headless verificado
sin servidor gráfico, shells disponibles comprobadas y documentación con
resultados reales.

## Fase 2 — Interfaz gráfica Linux mínima (completada)

Objetivo: primera ventana real de `lucqa-term` en Linux con GTK3 + Cairo + Pango
por FFI, sobre el núcleo de la Fase 1.

- Ventana GTK3 y bucle de eventos por FFI, con Wayland nativo prioritario y
  compatibilidad X11 mediante `GDK_BACKEND`.
- Renderizado con Cairo y Pango: ANSI/256/truecolor, atributos, cursor, Unicode
  básico, CJK de doble ancho, iconos PNG, powerline, scrollback y pantalla
  alternativa.
- PTY integrado con `spawn_with_env`, hilo lector con `poll`, respuestas VT,
  redimensionado/SIGWINCH y cierre acotado; sin GTK desde el hilo lector.
- Entrada de teclado con `GtkIMContext` (teclas muertas, composición e
  internacional), teclas especiales/función, Ctrl/Alt, ratón SGR/clásico y
  rueda; foco y título OSC.
- Reducción de consumo con repintado dirigido por eventos, agrupación de
  actualizaciones (16 ms), diff de filas, caché acotada de iconos y sin timers
  en reposo.
- Pruebas unitarias/offscreen sin servidor gráfico y verificación real en
  Wayland/Hyprland y X11/XWayland.
- Sin pestañas múltiples, restauración gráfica completa, panel de agentes,
  notificaciones, Quake ni atajos globales.

Criterio de salida: ventana real abierta en Wayland, shell interactiva
funcionando, renderizado/teclado/ratón/redimensionado/scrollback/alternativa
verificados, cierre limpio, headless conservado y pruebas visuales pendientes
identificadas explícitamente.

## Fase 2.3 — Ratón completo, selección y portapapeles (completada)

- Corregir la escala de rueda suave GDK (unidades de scroll, no píxeles) para
  ratón/touchpad físico, con deltas fraccionarios, cambios de dirección y
  diagnóstico opt-in `LUCQA_MOUSE_DIAG=1`.
- Selección de texto local: arrastre bidireccional/multilínea, doble/triple clic,
  resaltado, scrollback, auto-scroll en bordes, Unicode/CJK y cancelación;
  `Shift`+selección con aplicaciones que capturan el ratón.
- Portapapeles nativo GTK3 por FFI: `Ctrl+Shift+C/V`, PRIMARY y botón central,
  bracketed paste, textos grandes sin truncar, menú contextual y lectura
  asíncrona segura al cerrar.
- Mantener cola no bloqueante, coalescencia, modos de ratón VT y pruebas; validar
  Wayland y XWayland, dejando explícita la prueba con hardware físico pendiente.

## Fase 2.4 — Precisión de selección con iconos Nerd Fonts (completada)

- Tratar explícitamente como separadores los glifos decorativos Nerd Font/
  Powerline/uso privado en la selección inteligente, conservándolos en la
  selección manual.
- Recortar indicadores de clasificación `ls`/eza al final del nombre sin perder
  puntos, guiones, guiones bajos ni separadores internos de rutas.
- Añadir pruebas con iconos adyacentes/separados, extensión múltiple, ocultos,
  rutas, Unicode/CJK, ANSI y selección manual/multilínea; menú «Copiar literal»
  para conservar iconos y copia inteligente para nombres limpios.

## Fase 3 — Paridad funcional de terminal Linux (no iniciada)

- Pestañas y barra de pestañas Linux.
- Restauración visual de sesiones (la persistencia base ya existe).
- Menús y pantalla de opciones Linux (incluida la selección de fuentes).
- Enlaces con Ctrl+clic usando el comportamiento Linux ya separado.
- Búsqueda en historial y notificaciones de escritorio/progreso cuando
  corresponda.
- Panel de estadísticas de agentes reutilizando `procfs.rs`.

## Fase 4 — Texto y experiencia Linux

- Mejor soporte CJK y fallback de fuentes.
- Grafemas complejos y clusters combinados.
- Ajustes finos de Wayland/Hyprland y compatibilidad X11.
- Accesibilidad y rendimiento de renderizado.

## Fase 5 — Escritorio, empaquetado y otras arquitecturas

- Modo Quake y atajos globales (mecanismo Wayland/portal y alternativa X11).
- ARM64 Linux.
- Herramientas de instalación/desinstalación y empaquetado de releases Linux.
- Documentación de usuario Linux en el README cuando la funcionalidad exista.

Cada fase debe actualizar `PROGRESS.md` y, si cambia una decisión, `DECISIONS.md`.
