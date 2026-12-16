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
- **Estado:** aprobada para fases posteriores. En Fase 0 solo se usa PangoCairo
  para enumerar fuentes; **no** se implementa Gtk3 ni ventana.

## D-003 — Wayland nativo prioritario, con compatibilidad X11

- **Decisión:** Wayland nativo (Hyprland) es el objetivo principal, manteniendo
  compatibilidad con X11.
- **Estado:** se aplicará al backend gráfico de la Fase 1.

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
  ni de la Fase 1 inicial; quedan para una fase posterior.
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

## D-013 — Sin backend gráfico Linux simulado en Fase 0

- **Decisión:** `lucqa-term` en Linux no presenta una ventana ni simula el
  backend. `main` informa por stderr de que el backend gráfico aún no existe y
  termina con código de error.
- **Motivo:** cumplir el alcance de Fase 0 y no declarar implementado algo que
  no existe.

## D-014 — Documentación persistente de sesión

- **Decisión:** `AGENTS.md` obliga a consultar `docs/linux/*` al iniciar
  sesiones de desarrollo Linux y a actualizar `PROGRESS.md` con resultados
  reales y `DECISIONS.md` con decisiones nuevas.
