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
- Añadir un módulo Linux de monitorización por `/proc` reutilizable por la GUI.
- Implementar `lucqa-term --test` headless sin DISPLAY ni WAYLAND_DISPLAY, con
  autoverificación acotada y modo de archivos equivalente al de macOS.
- Añadir pruebas de PTY, señales, control de trabajos, concurrencia, estrés,
  fugas de descriptores y sesiones/restauración con fixtures aislados.
- Mantener intacta la interfaz normal: en Linux sigue avisando de que el
  backend gráfico no existe.

Criterio de salida: compilación y pruebas sin avisos, modo headless verificado
sin servidor gráfico, shells disponibles comprobadas y documentación con
resultados reales. La interfaz gráfica **no** pertenece a esta fase.

## Fase 2 — Interfaz gráfica Linux mínima (no iniciada)

Objetivo: primera ventana real de `lucqa-term` en Linux con GTK3 + Cairo + Pango
por FFI, sobre el núcleo de la Fase 1.

- Ventana GTK3 y bucle de eventos por FFI, con Wayland nativo como prioridad y
  compatibilidad X11 mediante la selección de backend de GDK.
- Superficie Cairo y renderizado básico con Pango para texto Unicode básico y
  CJK inicial.
- Conectar una pestaña al `pty/unix.rs` y al módulo `/proc` ya existentes, sin
  reescribir el PTY.
- Entrada de teclado, salida, redimensionado y cierre limpio usando los
  mecanismos seguros de sesión de la Fase 1.
- Múltiples instancias sin bloqueo global.
- Pruebas de humo en Wayland/Hyprland y verificación de compilación/enlazado.

Criterio de salida: abrir una shell real en una ventana Linux, escribir comandos
y ver su salida, con cierre y redimensionado correctos; documentar lo no probado.

## Fase 3 — Paridad funcional de terminal Linux

- Pestañas, barra de estado, sesión y restauración visual.
- Menús y pantalla de opciones Linux (incluida la selección de fuentes de la
  Fase 0).
- Enlaces con Ctrl+clic usando el comportamiento Linux ya separado.
- Portapapeles (`wl-copy`/`xclip`/`xsel`) y búsqueda en historial.
- Notificaciones de escritorio y progreso cuando corresponda.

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
