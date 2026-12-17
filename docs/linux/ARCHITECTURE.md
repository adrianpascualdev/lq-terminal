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

La interfaz gráfica Linux se implementará en la **Fase 2** con:

- **GTK3** para ventana, eventos y ciclo de vida por FFI.
- **Cairo** para dibujo de la superficie.
- **Pango** para maquetación y fuentes por FFI.

En la Fase 0 solo se usó PangoCairo mediante FFI para enumerar familias
monoespaciadas (`opts::mono_fonts()`). En la Fase 1 **no se enlaza ni se
implementa GTK3 ni ninguna ventana Linux**.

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
| `opts.rs` | Opciones y `mono_fonts()` con Pango por FFI (Fase 0) |
| `links.rs` | Lógica portable; apertura de enlaces separada por plataforma (Linux con `xdg-open`) |
| `session.rs` | Guardado atómico y carga de sesión; rutas de Claude/OpenCode con pruebas de fixtures aislados |
| `status.rs` | Estado de agente portable; la ficha visual depende del backend gráfico |
| `pty/unix.rs` | Núcleo PTY Unix con `forkpty`; en Linux incluye entorno explícito, señales, reaping, resize, terminación de sesión verificada y cierre seguro |
| `procfs.rs` | Monitorización Linux por `/proc` sin `ps`/comandos externos; reutilizable por la GUI |
| `headless.rs` | Modo `lucqa-term --test` Linux sin DISPLAY/WAYLAND_DISPLAY y autoverificación acotada |
| `agents.rs`, `app.rs`, `gdip.rs`, `menu.rs`, `taskbar.rs`, `win.rs` | Solo Windows |
| `mac.rs`, `mac/sistema.rs` | Solo macOS |
| Backend gráfico Linux | **No existe todavía** (Fase 2) |

`main.rs` de `lucqa-term` mantiene ramas explícitas: Windows llama a `app`,
macOS llama a `mac`, Linux atiende `--test` con el modo headless y, para la
ejecución normal, informa de que el backend gráfico aún no está implementado y
termina con error, sin simular una ventana.

## Núcleo PTY Linux (Fase 1)

- Se mantiene **`forkpty`**: el hijo queda como líder de sesión y adquiere la
  terminal de control. No se ha reescrito el backend con `openpty`/`fork`.
- `Pty::spawn()` conserva el comportamiento Unix existente (entorno heredado).
  `Pty::spawn_with_env()` (Linux) prepara el `envp` y resuelve el PATH en el
  padre antes del fork y usa `execve`, sin modificar variables de entorno
  globales. `chdir` falla con código 126 si el directorio no se puede usar.
- `SPAWN_LOCK` serializa `forkpty` y la activación de `FD_CLOEXEC` del maestro
  para evitar que otro hilo que cree un PTY herede el descriptor antes de
  marcarlo.
- Entre `fork` y `exec` solo se usan `CString`/punteros ya preparados, `chdir`,
  `execve`/`execvp`, `_exit` y, en Linux, restauración de señales con
  `signal`/`sigemptyset`/`sigprocmask`. No se reserva memoria.
- En Linux el hijo restaura señales comunes a `SIG_DFL` (especialmente
  `SIGPIPE`, que el runtime de Rust ignora) y vacía la máscara de bloqueo.
- `read_chunk`/`write_all` distinguen EOF/EIO (`Ok(0)`), reintentan EINTR y
  propagan errores reales. Los wrappers históricos `read`/`write` conservan su
  firma para macOS y los llamadores existentes.
- `resize_result` devuelve el resultado de `TIOCSWINSZ`; el kernel propaga
  `SIGWINCH` al grupo en primer plano (comprobado en pruebas).
- `wait_exit`/`try_wait_exit`/`wait_exit_timeout` serializan `waitpid` con un
  mutex y guardan el código una sola vez, evitando dobles recogidas y
  bloqueos indefinidos. `alive` comprueba `/proc` en Linux (estado y tiempo de
  inicio) en lugar de fiarse solo de `kill(pid, 0)`.
- `Pty` no ofrece un `close` que cierre el maestro mientras otro hilo lo usa:
  el cierre ocurre en `Drop` cuando ya no queda ninguna `Arc`; el patrón del
  modo headless es terminar la sesión, recoger el hijo, parar/unir el hilo
  lector y soltar el último `Arc`.

### Terminación segura de la sesión

`Pty::terminate(grace)` en Linux:

1. Toma una foto de `/proc`, localiza la shell y verifica su `start_time` y que
   siga siendo líder de sesión (`sid == pid`).
2. Reúne a los procesos vivos con `sid == pid_shell` (así incluye trabajos de
   job control con otro grupo de procesos, no solo `pgid` de la shell).
3. Envía `SIGTERM` proceso a proceso verificando `start_time` justo antes de
   cada señal.
4. Espera hasta `grace`, reescanea la sesión por si aparecieron nuevos
   procesos y envía `SIGKILL` a los que sigan vivos.
5. No persigue procesos que hayan creado otra sesión con `setsid`: quedan
   fuera por decisión de diseño. Tampoco se señala una sesión si la shell ya
   fue recogida, para no arriesgar un PID reutilizado.

## Monitorización `/proc`

`procfs.rs` ofrece `ProcInfo` y `Snapshot` con PID, PPID, grupo, sesión,
nombre, estado, tiempo de inicio, RSS en bytes, ticks de CPU, CPU% entre
muestras, árbol de descendientes (`subtree`), miembros de sesión
(`session_members`) y utilidades de agregación. No lanza `ps`, `top` ni ningún
comando externo.

- `/proc/<pid>/stat` se parsea tomando el nombre entre el primer `(` y el
  último `)`, de modo que nombres con espacios o paréntesis no rompen los
  campos.
- Los procesos que desaparecen o no se pueden leer se omiten sin pánico.
- Los cálculos usan aritmética saturante; el tamaño de página y los ticks de
  CPU se obtienen con `sysconf(_SC_PAGESIZE)` y `sysconf(_SC_CLK_TCK)`.
- La memoria agregada es la suma de RSS y puede duplicar páginas compartidas
  entre procesos. La CPU% es por proceso entre dos `Snapshot` con el mismo
  `(pid, start_time)`; puede superar 100 % en procesos multihilo y la suma de
  un árbol es la suma de sus procesos.

## Sesiones y modo headless

- `session.rs` separa codificación/decodificación de las funciones de archivo
  (`save_to`/`load_from`) para pruebas aisladas. La escritura usa temporal
  único en la misma carpeta, `sync_all` y renombrado atómico; al guardar una
  sesión vacía se elimina el archivo. Un archivo corrupto o inexistente no
  provoca pánico; la pestaña activa fuera de rango se ajusta.
- Las rutas de Claude Code se derivan de `~/.claude/projects/<slug>` con el
  mismo criterio de sustitución de caracteres, y OpenCode usa `opencode -c`.
  Las pruebas usan fixtures temporales; la restauración real de conversaciones
  con agentes instalados no se declara verificada.
- `lucqa-term --test` sin argumentos ejecuta una autoverificación acotada: PTY,
  entorno explícito, cwd con espacios, texto procesado por `vt.rs`,
  redimensionado 80x24→100x30, código de salida y cierre limpio. Con
  `teclas.txt salida.txt [orden...]` usa el formato de pulsaciones de macOS y
  añade `codigo_salida` al volcado final.

## Limitaciones conocidas de la Fase 1

- No hay backend gráfico Linux ni renderizado de terminal en Linux.
- Wayland nativo/X11 en GTK3 y el renderizado Unicode/CJK quedan para Fase 2+.
- Los procesos que se desacoplan de la sesión con `setsid` no los termina
  `Pty::terminate`; si la shell ya fue recogida tampoco se buscan miembros
  residuales por `sid` para evitar señalar PIDs reutilizados.
- La verificación de identidad antes de `kill` reduce el riesgo de PID
  reutilizado pero no sustituye a `pidfd`; la ventana residual es mínima y se
  documenta como limitación conocida.
- La suma de RSS puede contar varias veces memoria compartida.
- Windows y macOS se conservan por revisión estática y ramas `cfg`; no se han
  ejecutado en esta máquina Linux.
