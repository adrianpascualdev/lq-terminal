# Pruebas y verificación en Linux

## Entorno de referencia

- Sistema: CachyOS Linux, x86_64, glibc, kernel 7.3.8-1-cachyos.
- Rust/Cargo: 1.100.1 (edición 2021).
- Sesión gráfica: Hyprland 0.57.2, Wayland (`WAYLAND_DISPLAY=wayland-1`),
  XWayland (`DISPLAY=:1`); no es una sesión Xorg real.
- Bibliotecas del sistema: GTK3/GDK3 3.24.52, Pango/PangoCairo 1.59.0,
  GLib/GObject 2.90.2, Cairo 1.18.6, Fontconfig 2.18.4.
- Shells disponibles: Fish 4.9.3, Bash 5.3.20, Zsh 5.9.2, POSIX `/bin/sh` y
  `lucqa` (binario release hermano). `htop` no está instalado. `opencode`
  v2.3.2 está en `~/.opencode/bin/opencode` (solo se ejecutó `--version` con
  `HOME` temporal aislado; su TUI con configuración real queda manual).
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

Modo headless conservado (no requiere servidor gráfico):

```sh
env -u DISPLAY -u WAYLAND_DISPLAY ./target/release/lucqa-term --test
```

Dependencias dinámicas del binario release:

```sh
ldd target/release/lucqa-term
readelf -d target/release/lucqa-term | grep NEEDED
```

## Formato y lint

No existe `rustfmt.toml`, `.rustfmt.toml`, `clippy.toml` ni configuración de
lint propia del proyecto. Se respeta el estilo existente y no se reformatea
masivamente. No se añaden `allow` nuevos para ocultar avisos; los callbacks y
errores se corrigen en la causa.

## Pruebas automatizadas sin servidor gráfico

`cargo test` no abre ventana ni requiere `DISPLAY`/`WAYLAND_DISPLAY`. Las
pruebas Linux de Fase 2 son 18 y se ejecutan sin sesión gráfica:

- **Colores (`linux::dibujo`):** paleta ANSI 16, cubo 256, grises, truecolor,
  `INVERSE`, `DIM` y totales de mezcla.
- **Rejilla y geometría:** `dimensiones_de_la_rejilla` con mínimos; coordenadas
  de ratón con `PAD`, redondeo y acotación; detección de `filas_cambiadas` con
  cambios de carácter, atributo y ancho.
- **Doble ancho:** captura de `Term` con `a中b`, comprobación de `wide`
  1/2/0, `ancho_celda` y celda no dibujable de la segunda mitad.
- **Renderizado offscreen:** superficie de imagen Cairo sin ventana; se dibuja
  fondo truecolor, texto y CJK con PangoCairo y se comprueban píxeles reales;
  decodificación de todos los PNG de `ICON_PNGS` con la caché acotada.
- **Teclado (`linux::entrada`):** flechas en modo normal/aplicación,
  modificadores xterm, F1-F12, Home/End/Page/Insert/Delete, keypad, Return/Tab/
  Escape/Backspace, Ctrl+C/D/Z/L y Ctrl+Shift+C, Alt+letra, `ñ`, `á`, `€`.
- **Ratón:** SGR press/release/mods, formato clásico, rueda 64/65 y
  `lineas_rueda` para disco/suave.
- **Fuentes:** métricas PangoCairo reales desde contexto offscreen y
  verificación de avance ASCII.
- **Sesión/ciclo de vida (`linux::sesion`):** pipe de aviso no bloqueante y
  liberación de descriptores; lectura VT/cierre con código 3; redimensionado
  PTY/VT con `stty size`; cierre idempotente; salida masiva sin bloqueo.
- **Fases anteriores conservadas:** PTY, señales, job control, concurrencia,
  estrés, fugas de descriptores, `/proc`, sesiones y headless siguen en las 40
  pruebas previas de `lucqa-term` y las 27 de `lucqa`.

## Verificación gráfica real

### Wayland nativo

```sh
GDK_BACKEND=wayland ./target/release/lucqa-term
GDK_BACKEND=wayland ./target/release/lucqa-term /usr/bin/fish --no-config -i
```

Comprobar en Hyprland que el cliente es nativo:

```sh
hyprctl -j clients
```

En las pruebas realizadas apareció `class: "lucqa-term"`, `xwayland: false`,
`title` actualizado por OSC (`~/P/lq-terminal` con Fish) y cierre limpio, con
código 0 al salir la shell o cerrar la ventana. Para inyectar teclas en Wayland
sin instalar utilidades se usó la API Lua de Hyprland:

```sh
hyprctl dispatch 'hl.dsp.send_shortcut({ mods = "", key = "e" })'
hyprctl dispatch 'hl.dsp.send_shortcut({ mods = "CTRL", key = "c" })'
hyprctl dispatch 'hl.dsp.window.close()'
hyprctl dispatch 'hl.dsp.window.float({ action = "toggle" })'
hyprctl dispatch 'hl.dsp.window.resize({ x = 700, y = 500 })'
```

### X11

```sh
GDK_BACKEND=x11 ./target/release/lucqa-term /usr/bin/fish --no-config -i
```

En este entorno `GDK_BACKEND=x11` usa **XWayland** (`xwayland: true`), no una
sesión Xorg real. Se usó `xdotool` para teclado, `windowactivate`, `windowsize`
y botones 1/3/4/5. Si la ventana está en mosaico, para redimensionar desde el
cliente se activa flotante con Hyprland antes de `xdotool windowsize`.

### Capturas

`grim -g "$AT $SIZE" /tmp/opencode/captura.png` (Wayland y XWayland bajo
Hyprland) sirvió para inspeccionar visualmente colores, texto, cursor, iconos,
CJK, pantalla alternativa y scrollback. No se usaron credenciales,
conversaciones ni configuraciones privadas de agentes.

### Pruebas manuales realizadas

- **Fish en Wayland:** teclado inyectado por Hyprland, `echo`, Ctrl+C, `exit`;
  el proceso salió con código 0 y la ventana se cerró.
- **Lucqa por defecto en Wayland:** sin argumentos usa el binario hermano
  `lucqa`; se visualizaron iconos PNG en color, prompt powerline, entrada y
  `exit` con cierre limpio.
- **Fish con tildes/ñ/€/中文 y tecla muerta:** en X11/XWayland se escribieron
  `tilde:ñ acento:á euro:€ cjk:中文` y se comprobó `á` mediante tecla muerta.
- **Bash:** Ctrl+C interrumpe `sleep 5`; Ctrl+Z detiene el trabajo y el prompt
  vuelve; Ctrl+L limpia la pantalla; Ctrl+D cierra la shell y la ventana.
- **Zsh:** comando `echo ZSH_OK` y `exit`; ventana cerrada con código 0.
- **Vim:** edición de un archivo temporal, inserción de `hola vim ñ`, Escape y
  `:wq`; el archivo quedó escrito y la ventana se cerró con código 0.
- **Less:** pantalla alternativa, flechas, salida con `q` y restauración de la
  pantalla normal con `ANTES_LESS`/`DESPUES_LESS`.
- **Ratón (X11/XWayland):** clic izquierdo/derecho y rueda entregaron SGR
  (`<0;...M/m`, `<2;...M/m`, `<64;...M`, `<65;...M`); rueda recorrió el
  scrollback de 120 líneas; redimensionado actualizó el PTY (`30 100`→`41 49`→
  `19 68`) y entregó `SIGWINCH`.
- **Cierre y salida:** cierre por Hyprland con hijo `sleep 30` en segundo plano
  terminó el proceso y no dejó hijos vivos; cierre por salida de Fish también.
- **Múltiples instancias:** dos procesos Wayland simultáneos con dos clientes
  `lucqa-term` independientes, ambos con código 0.
- **Escalado entero:** `GDK_SCALE=2` en X11/XWayland redujo las celdas lógicas
  a 20×24 frente a 41×49 con escala 1, manteniendo el texto nítido.
- **OpenCode:** `HOME` temporal aislado, `opencode --version` mostró
  `opencode v2.3.2` en la terminal; la TUI real no se probó con credenciales.
- **Omitidas:** `htop` no está instalado.

### Pruebas manuales pendientes en Hyprland

- Ratón físico/portapapeles/gestos sobre Wayland nativo (la inyección de ratón
  Wayland no se hizo sin herramientas adicionales; ratón se verificó en
  XWayland y el código de eventos es compartido por GDK).
- Composición IME de idiomas CJK con un método de entrada real (se verificaron
  commit/preedit, teclas muertas y caracteres internacionales).
- Escalado fraccional de GTK3 con el monitor de Hyprland a escala no entera
  (no se modificó la configuración de Hyprland; limitación conocida de GTK3).
- OpenCode TUI completa con una configuración aislada/credenciales del usuario.
- Revisión visual subjetiva de fuentes/tamaños y aplicaciones que el usuario
  use a diario.
- Prueba en Xorg real (aquí solo se dispuso de XWayland).

## Mediciones de rendimiento

Metodología real en release con `GDK_BACKEND=wayland`, ventana mapeada en
Hyprland, `/proc/<pid>/stat` (ticks de 100 Hz), `/proc/<pid>/smaps_rollup`
(RSS/PSS), `/proc/<pid>/task` y `/proc/<pid>/fd`. La carga se genera en un
proceso hijo distinto y la CPU de `lucqa-term` no incluye la del generador.

- **Arranque:** desde `Popen` hasta que `hyprctl -j clients` muestra la ventana
  (incluye el coste variable de consultar Hyprland): 144.7–154.1 ms en la
  primera serie y 157.7–181.8 ms en la segunda; método de sondeo cada ~5 ms.
- **Reposo (5 s tras 0,8 s de calentamiento):** CPU 0 ticks (0,000 % de un
  núcleo); RSS 50 960 kB, PSS 24 406 kB, 12 hilos, 20 descriptores abiertos.
  El shell hijo `sleep 30` suma RSS 2 736 kB / PSS 206 kB (PSS comparte
  bibliotecas; no se suma como memoria privada).
- **Reposo prolongado (10 s tras 3 s):** 0–1 tick en 10 s según la muestra
  (<0,1 % de un núcleo); sin repintados ni temporizadores periódicos propios.
- **Salida continua controlada (generador escribe cada 10 ms durante 4 s):**
  300 líneas/s: 24,00 % de un núcleo, RSS ~52,9 MB / PSS ~26,1 MB;
  1 000 líneas/s: 24,75 %, RSS ~56,9 MB / PSS ~30,2 MB;
  3 000 líneas/s: 27,50 %, RSS ~65,9 MB / PSS ~39,0 MB. El scrollback está
  acotado por `vt.rs` (10 000 líneas); la memoria sube con la salida acumulada.
- **Estrés de salida máxima (sin límite de tasa, 4 s):** CPU ~127,7 % de un
  núcleo (lector + repintado), RSS ~66 MB. Es una prueba de saturación, no un
  uso interactivo típico.
- Tras optimizar runs ASCII, agrupar repintados a 16 ms e invalidar filas, la
  misma carga controlada bajó de ~44–45 % a ~24–27 % de CPU y la salida máxima
  de ~187 % a ~128 %.

## Limitaciones de la verificación

- Las pruebas unitarias/offscreen no abren ventana; las gráficas reales se
  hicieron con Hyprland/Wayland y X11 vía XWayland, no Xorg real.
- La RAM/CPU medida corresponde a este entorno y fuente Pango; no se fijan
  objetivos universales.
- Windows y macOS no se ejecutaron en esta máquina; solo se revisó estática y
  funcionalmente que sus ramas no cambian.
- La restauración real de conversaciones Claude Code/OpenCode no se prueba con
  datos reales; solo fixtures temporales aislados.
