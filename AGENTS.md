# AGENTS.md

Este repositorio contiene `lucqa`, una shell ligera, y `lucqa-term`, su terminal,
sin dependencias externas de Cargo. El idioma del proyecto, la documentación y los
mensajes visibles es el español.

## Antes de desarrollar en Linux

Al iniciar una sesión de desarrollo relacionada con Linux, consulta y respeta:

- [AGENTS.md](AGENTS.md) (este archivo)
- [docs/linux/ARCHITECTURE.md](docs/linux/ARCHITECTURE.md)
- [docs/linux/ROADMAP.md](docs/linux/ROADMAP.md)
- [docs/linux/PROGRESS.md](docs/linux/PROGRESS.md)
- [docs/linux/TESTING.md](docs/linux/TESTING.md)
- [docs/linux/DECISIONS.md](docs/linux/DECISIONS.md)

También es documentación existente del proyecto, y no debe romperse:

- [README.md](README.md)
- [docs/PORTAR-MAC-LINUX.md](docs/PORTAR-MAC-LINUX.md)

## Reglas del proyecto

- **Cero dependencias externas de Cargo**: `Cargo.toml` solo usa `std` y FFI
  declarado a mano con `extern "C"` / `extern "system"` y `#[link(...)]`.
- Mantener la filosofía original de Lucqa: binario ligero, código claro, sin
  frameworks ni peso innecesario.
- Mantener el estilo, la organización, la nomenclatura y el idioma español del
  repositorio. No hacer refactorizaciones masivas fuera de la fase en curso.
- Mantener intacta la funcionalidad de Windows y macOS. No afirmar que funcionan
  si solo se ha revisado estáticamente: indicar siempre qué se ha compilado,
  probado o no verificado.
- No desactivar avisos del compilador para ocultar problemas. Corregir la causa.
- No eliminar pruebas existentes.
- No modificar la configuración del sistema operativo ni de Hyprland.
- No ejecutar instalaciones con `sudo`.
- No crear commits automáticamente ni hacer push.
- No implementar una fase posterior ni simular un backend gráfico Linux que aún
  no exista.
- Actualizar `docs/linux/PROGRESS.md` con los resultados reales de cada fase y
  `docs/linux/DECISIONS.md` cuando se apruebe una decisión técnica nueva.

## Arquitectura y alcance acordados

- Linux x86_64 con glibc es la primera arquitectura verificada; ARM64 es un
  objetivo posterior.
- Distribución de desarrollo y referencia: CachyOS / Arch Linux, con Fish,
  Hyprland y Wayland.
- Wayland nativo es prioritario desde el inicio, manteniendo compatibilidad con
  X11.
- El stack gráfico elegido es **GTK3 + Cairo + Pango mediante FFI**, sin crates.
- Se permiten múltiples instancias.
- Unicode básico y CJK inicialmente; los grafemas complejos quedan para más
  adelante.
- Modo Quake y atajos globales quedan para una fase posterior.

## Verificación obligatoria

Antes de cerrar un cambio en Linux, ejecuta y documenta:

```sh
cargo check --bin lucqa
cargo check --bin lucqa-term
cargo check --all-targets
cargo test --bin lucqa
cargo test --bin lucqa-term
cargo test
cargo build --release
git diff --check
git diff --stat
git status --short
```

Comprueba también si el proyecto tiene configuración propia de formato o lint.
En la Fase 0 no se encontró ninguna; si se añade más adelante, respétala.
