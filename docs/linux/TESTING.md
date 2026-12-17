# Pruebas y verificación en Linux

## Entorno de referencia

- Sistema: CachyOS Linux, x86_64, glibc, kernel 7.3.8-1-cachyos.
- Rust/Cargo: 1.100.1 (edición 2021).
- Bibliotecas del sistema detectadas en Fase 0: Pango/PangoCairo 1.59.0,
  GLib 2.90.2, Cairo 1.18.6, GTK3 3.24.52, Fontconfig 2.18.4. En la Fase 1 no
  se añaden bibliotecas nuevas ni se enlaza GTK3.
- Shells disponibles comprobadas: `lucqa` (binario release junto a
  `lucqa-term`), Fish 4.9.3, Bash 5.3.20, Zsh 5.9.2 y `/bin/sh`.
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

Verificación headless de release (sin servidor gráfico):

```sh
env -u DISPLAY -u WAYLAND_DISPLAY ./target/release/lucqa-term --test
```

La ejecución normal `./target/release/lucqa-term` debe seguir avisando de que
el backend gráfico Linux no existe y salir con código 1.

Pruebas de estrés controladas de release: repetir la autoverificación headless
en bucle secuencial y en varios procesos concurrentes, con timeout externo si
se desea acotar aún más. Las pruebas unitarias ya incluyen bucles acotados de
sesiones concurrentes, apertura/cierre y líneas de salida.

## Formato y lint

No existe `rustfmt.toml`, `.rustfmt.toml`, `clippy.toml` ni configuración de
lint propia del proyecto. Se respeta el estilo existente y no se hace un
reformateo masivo. No se añaden `allow` nuevos para ocultar avisos: los avisos
se corrigen en la causa.

## Pruebas específicas por área

### PTY y procesos (`pty/unix.rs`)

Todas con timeouts y limpieza de la sesión; la prueba de fugas usa un proceso
hijo aislado para contar `/proc/self/fd` sin interferencia de otras pruebas en
paralelo.

- `master_closes_on_exec`: `FD_CLOEXEC` del maestro.
- `lectura_escritura_y_comando`: escritura, lectura y `read` interactivo.
- `codigos_salida_y_sigpipe_por_defecto`: códigos 0/42 y que el hijo recibe
  `SIGPIPE` por defecto (141).
- `entorno_directorio_y_argumentos`: entorno explícito, variables ausentes,
  cwd con espacios y argumentos posicionales.
- `redimensionado_ioctl` y `redimensionado_propaga_sigwinch`: tamaño visto por
  el hijo y entrega de `SIGWINCH`.
- `control_de_trabajos_y_terminacion_de_sesion`: Bash interactivo con trabajo
  en segundo plano en otro grupo de procesos de la misma sesión; al terminar la
  sesión no queda proceso vivo.
- `cierre_de_hijos_en_shell_sin_control_de_trabajos`: hijo de `sh` también se
  termina al cerrar la sesión.
- `terminacion_acotada_con_term_ignorado`: `SIGTERM` ignorado y escalada a
  `SIGKILL` en tiempo acotado.
- `eof_eio_y_errores_de_lectura_escritura`: EOF/EIO y propagación de errores en
  descriptor inválido.
- `multiples_sesiones_concurrentes_y_aislamiento`: 6 sesiones concurrentes con
  entorno/cwd/salida/código aislados.
- `estres_sesiones_concurrentes_muchas_lineas`: 4 sesiones concurrentes con 40
  líneas cada una.
- `estres_apertura_cierre_y_fugas_fd`: 40 aperturas/cierres y comparación exacta
  del número de descriptores antes/después; también comprueba estrés de
  apertura/cierre repetida.
- `cierre_sin_bloqueo_con_hilo_lector`: hilo lector con `poll` y cierre acotado.

### `/proc` (`procfs.rs`)

- `parse_stat_nombres_con_espacios_y_parentesis` y
  `parse_stat_rechaza_basura_y_truncados`.
- `valores_del_sistema` (tamaño de página y ticks de CPU por `sysconf`).
- `proceso_actual_legible` y `proceso_que_desaparece_no_provoca_panico`.
- `memoria_y_cpu_entre_muestras`: RSS, ticks y CPU% > 0 de un hijo que consume
  CPU entre dos fotos.
- `proceso_mismo_pid_y_arbol`: árbol, sesión, agregados de memoria/CPU.
- `signal_process_respeta_start_time`: no señala si el `start_time` no coincide.

### Sesiones (`session.rs`)

- `guarda_y_recupera_sesion`, `escritura_atomica_y_sin_temporales`,
  `archivo_inexistente_y_corrupto`, `directorios_con_espacios_y_saneado`,
  `independencia_entre_sesiones`.
- `claude_y_opencode_con_fixtures_aislados`: rutas de Claude Code y comando de
  OpenCode usando un HOME temporal simulado; no usa conversaciones, credenciales
  ni datos personales reales. No declara verificada la restauración real de
  conversaciones con agentes instalados.

### Modo headless (`headless.rs`)

- `autoverificacion_headless`: ejecuta la misma autoverificación que
  `lucqa-term --test`, incluyendo PTY, cwd con espacios, `vt.rs`, resize,
  código de salida 7 y cierre.
- `modo_script_archivos`: modo `--test teclas.txt salida.txt /bin/sh` y volcado
  con `codigo_salida=3`.
- `shells_linux_disponibles`: ejecuta sh, Bash, Zsh y Fish si están instalados,
  envía un comando, comprueba la salida y código de salida 4.

## Dependencias del sistema para compilar y probar

- Cero crates externos; `Cargo.toml`/`Cargo.lock` permanecen sin dependencias.
- `lucqa-term` en Linux enlaza PangoCairo/Pango/GLib por `mono_fonts()` (Fase 0).
- El modo headless y las pruebas Linux usan `/proc`, `forkpty`, `poll` y
  `sysconf`; requieren `/bin/sh`, `/proc` y fuentes instaladas para la prueba de
  `mono_fonts()`.

## Limitaciones de la verificación

- Las pruebas son unitarias y de integración headless en Linux; no abren
  ventana porque no existe backend gráfico Linux.
- No se ejecutó ni se verificó en tiempo de ejecución Windows ni macOS; solo se
  revisó estáticamente que sus ramas `cfg`, FFI y lógica no se alteren.
- La prueba de fuentes requiere fuentes instaladas; la de resultados de shells
  omite una shell si su binario no existe en el entorno.
- La restauración real de conversaciones de Claude Code/OpenCode no se prueba
  contra instalaciones reales, solo con fixtures temporales.
