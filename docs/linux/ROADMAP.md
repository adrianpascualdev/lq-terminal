# Roadmap para Linux

Estado de partida auditado el 2026-12-16: la shell `lucqa` ya compilaba en
Linux con un aviso FFI; `lucqa-term` no compilaba por la ausencia de
`mono_fonts()` en Linux y no tenía backend gráfico Linux.

## Fase 0 — Base compilable y FFI de fuentes (actual)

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

## Fase 1 — Backend gráfico Linux mínimo (no iniciada)

Objetivo: primera ventana real de `lucqa-term` en Linux con GTK3 + Cairo + Pango
por FFI.

- Ventana GTK3 y bucle de eventos por FFI, con Wayland nativo como prioridad y
  compatibilidad X11 mediante la selección de backend de GDK.
- Superficie Cairo y renderizado básico con Pango para texto Unicode básico y
  CJK inicial.
- Conectar una pestaña al `pty/unix.rs` existente sin reescribir el PTY.
- Entrada de teclado, salida, redimensionado y cierre limpio.
- Múltiples instancias sin bloqueo global.
- Pruebas de humo en Wayland/Hyprland y verificación de compilación/enlazado.

Criterio de salida: abrir una shell real en una ventana Linux, escribir comandos
y ver su salida, con cierre y redimensionado correctos; documentar lo no probado.

## Fase 2 — Paridad funcional de terminal Linux

- Pestañas, barra de estado, sesión y restauración.
- Menús y pantalla de opciones Linux (incluida la selección de fuentes de la
  Fase 0).
- Enlaces con Ctrl+clic usando el comportamiento Linux ya separado.
- Portapapeles (`wl-copy`/`xclip`/`xsel`) y búsqueda en historial.
- Notificaciones de escritorio y progreso cuando corresponda.
- Pruebas de integración y modo de prueba de teclas con el PTY Unix.

## Fase 3 — Texto y experiencia Linux

- Mejor soporte CJK y fallback de fuentes.
- Grafemas complejos y clusters combinados.
- Ajustes finos de Wayland/Hyprland y compatibilidad X11.
- Accesibilidad y rendimiento de renderizado.

## Fase 4 — Escritorio, empaquetado y otras arquitecturas

- Modo Quake y atajos globales (mecanismo Wayland/portal y alternativa X11).
- ARM64 Linux.
- Herramientas de instalación/desinstalación y empaquetado de releases Linux.
- Documentación de usuario Linux en el README cuando la funcionalidad exista.

Cada fase debe actualizar `PROGRESS.md` y, si cambia una decisión, `DECISIONS.md`.
