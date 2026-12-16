# Pruebas y verificación en Linux

## Entorno de referencia de la Fase 0

- Sistema: CachyOS Linux, x86_64, glibc.
- Rust/Cargo: 1.100.1 (edición 2021).
- Bibliotecas del sistema detectadas: Pango/PangoCairo 1.59.0, GLib 2.90.2,
  Cairo 1.18.6, GTK3 3.24.52, Fontconfig 2.18.4.
- No se modificó la configuración del sistema ni de Hyprland.
- No se ejecutaron instalaciones con `sudo`.

## Comandos obligatorios

Ejecutar desde la raíz del repositorio:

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

## Formato y lint

En la Fase 0 no existe `rustfmt.toml`, `.rustfmt.toml`, `clippy.toml` ni
configuración de lint propia del proyecto. Se respeta el estilo existente del
repositorio y no se hace un reformateo masivo. No se añaden `allow` para ocultar
avisos: cualquier aviso debe corregirse en la causa.

## Pruebas específicas de la Fase 0

Además de las pruebas existentes, se añaden pruebas que cubren los cambios:

- `opts` en Linux: `mono_fonts()` devuelve una lista ordenada, sin duplicados,
  sin cadenas vacías y con al menos una familia monoespaciada instalada en el
  entorno con fuentes; se ejecuta el FFI de PangoCairo/Pango real.
- `opts` en Linux: las opciones y textos de ayuda de Linux no contienen
  referencias de macOS (`Menlo`, `⌘`, `⌥`) y usan atajos de teclado Linux.
- `term/unix.rs`: la declaración FFI corregida de `read` lee desde un descriptor
  válido (`/dev/null`) con búfer `*mut c_void`, verificando la ABI sin cambiar
  el comportamiento.
- `pty/unix.rs`: la prueba existente `master_closes_on_exec` sigue ejecutándose
  en Linux y cubre el PTY Unix tras corregir también la firma FFI de `write`.

## Dependencias del sistema para compilar

- La shell `lucqa` y la Fase 0 de `lucqa-term` no requieren crates externos.
- `lucqa-term` en Linux enlaza PangoCairo/Pango/GLib para `mono_fonts()`. En
  Arch/CachyOS esto corresponde a los paquetes de desarrollo de Pango y GLib
  (por ejemplo `pango` y `glib2`, ya presentes en el entorno de desarrollo).
- GTK3 y Cairo no se enlazan todavía en la Fase 0; se usarán en la Fase 1.

## Limitaciones de la verificación

- Las pruebas de esta fase son unitarias y de compilación/enlazado en Linux.
- `lucqa-term` en Linux no abre ventana: el backend gráfico no existe todavía.
- No se ejecutó ni se verificó en tiempo de ejecución Windows ni macOS; solo se
  revisó estáticamente que sus ramas `cfg`, FFI y lógica no se alteren.
- La prueba de `mono_fonts()` requiere fuentes instaladas en el sistema; en un
  entorno sin fuentes el listado puede ser vacío.
- El modo de prueba de punta a punta `lucqa-term --test` depende de que exista
  un backend/pty integrado; no se usa como verificación de la Fase 0 en Linux.
