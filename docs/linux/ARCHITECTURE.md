# Arquitectura para Linux

## Principios

- **Sin dependencias externas de Cargo.** `Cargo.toml` no declarará crates. Las
  bibliotecas del sistema se usan mediante FFI manual (`extern "C"` /
  `extern "system"` y `#[link(...)]`), igual que en Windows y macOS.
- **Filosofía Lucqa.** Código compacto, legible, en español, con el menor
  número de capas posible y binarios ligeros.
- **Portabilidad por ramas explícitas.** Las diferencias de plataforma se
  separan con `#[cfg(...)]` explícitos para Windows, macOS y Linux. Una rama
  `not(windows)` no debe suponer comportamiento de macOS en Linux.
- **Backend real, sin simulaciones.** Hasta que exista un backend gráfico Linux,
  `lucqa-term` no finge abrir una ventana ni declara implementada la interfaz.

## Plataforma objetivo

| Aspecto | Decisión |
| --- | --- |
| Primera arquitectura verificada | Linux x86_64 con glibc |
| Arquitectura posterior | ARM64 |
| Distribución de desarrollo | CachyOS / Arch Linux |
| Entorno gráfico | Hyprland |
| Servidor gráfico | Wayland |
| Shell del desarrollador | Fish |
| Compatibilidad | Wayland nativo prioritario, manteniendo X11 |
| Instancias | Se permiten múltiples instancias |
| Texto | Unicode básico y CJK inicialmente; grafemas complejos después |
| Modo Quake y atajos globales | Fase posterior |

## Stack gráfico previsto

La interfaz gráfica Linux se implementará en una fase posterior con:

- **GTK3** para ventana, eventos y ciclo de vida por FFI.
- **Cairo** para dibujo de la superficie.
- **Pango** para maquetación y fuentes por FFI.

En la Fase 0 **no se implementa GTK3 ni ninguna ventana Linux**. Solo se usa
PangoCairo mediante FFI para enumerar las familias monoespaciadas instaladas
que alimentan `opts::mono_fonts()`.

## Estructura actual del repositorio

### Shell: `lucqa` (`src/`)

- `src/term.rs`: interfaz común de terminal. Las ramas específicas viven en
  `src/term/windows.rs` (kernel32) y `src/term/unix.rs` (termios, ioctl,
  secuencias ANSI; sirve a macOS y Linux).
- `src/procs.rs`, `src/ai.rs`, `src/builtins.rs`, `src/exec.rs`: contienen
  ramas Windows y Unix ya separadas en su mayor parte.
- Módulos portables sin sistema: parser, aritmética, regex, script, editor,
  historial, completado, temas, prompt, anchos y utilidades tipo Linux (`unix.rs`).
- La shell compila y sus pruebas unitarias ejecutan en Linux. Esto no equivale
  a una validación interactiva completa de todas sus funciones.

### Terminal: `lucqa-term` (`src/bin/lucqa-term/`)

| Módulo | Estado en Linux |
| --- | --- |
| `vt.rs` | Emulador VT portable; compila y tiene pruebas |
| `opts.rs` | Opciones y `mono_fonts()`; en Fase 0 se añade la rama Linux con Pango por FFI |
| `links.rs` | Lógica portable; apertura de enlaces separada por plataforma (Linux con `xdg-open`) |
| `session.rs`, `status.rs` | Lógica portable con rutas de usuario Unix |
| `pty/unix.rs` | PTY con `forkpty` para Unix; existe y tiene prueba, pero aún no está conectado a una interfaz Linux |
| `agents.rs`, `app.rs`, `gdip.rs`, `menu.rs`, `taskbar.rs`, `win.rs` | Solo Windows |
| `mac.rs`, `mac/sistema.rs` | Solo macOS |
| Backend gráfico Linux | **No existe todavía** (Fase 1 o posterior) |

`main.rs` de `lucqa-term` mantiene ramas explícitas: Windows llama a `app`,
macOS llama a `mac` y Linux informa de que el backend gráfico aún no está
implementado y termina con error, sin simular una ventana.

## FFI y tipos

- Las declaraciones FFI usan tipos compatibles con la ABI del sistema. En
  particular, `read(2)` se declara con `*mut c_void` para coincidir con la
  firma de la biblioteca C y evitar el aviso
  `suspicious_runtime_symbol_definitions`.
- Para `mono_fonts()` en Linux se enlazan `pangocairo-1.0`, `pango-1.0` y
  `glib-2.0` con `#[link(name = ...)]`. Se obtiene el mapa de fuentes por
  defecto de PangoCairo, se listan sus familias, se filtran con
  `pango_font_family_is_monospace`, se ordenan sin distinguir mayúsculas y se
  eliminan duplicados.
- Las bibliotecas del sistema son dependencias de enlazado/ejecución, no
  dependencias de Cargo; `Cargo.toml` y `Cargo.lock` permanecen sin crates.

## Limitaciones conocidas de la Fase 0

- No hay backend gráfico Linux ni renderizado de terminal en Linux.
- Wayland nativo/X11 en GTK3 no están implementados todavía.
- El PTY de Unix existe pero no está integrado en `lucqa-term` para Linux.
- Unicidad de grafemas complejos, CJK en renderizado, portapapeles y notificaciones
  de escritorio Linux quedan pendientes de fases posteriores.
- Windows y macOS se conservan por revisión estática y por ramas `cfg`; no se
  han ejecutado en esta máquina Linux.
