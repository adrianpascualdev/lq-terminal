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
