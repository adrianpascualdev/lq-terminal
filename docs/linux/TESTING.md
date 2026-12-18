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

## Fase 2.1 — Pruebas de estrés de entrada, cola y regresiones

### Pruebas automatizadas añadidas

Ejecutar con los comandos obligatorios (`cargo test`, `cargo test --bin lucqa-term`).
Las 10 pruebas nuevas son:

- `pty::unix::linux_tests::escritura_no_bloqueante_con_buffer_lleno`: llena el
  buffer del PTY con un hijo que no lee, comprueba que `try_write` devuelve 0 y no
  bloquea en menos de 1 s.
- `linux::salida::tests`: coalescencia de movimientos consecutivos, conservación de
  pulsaciones/liberaciones entre movimientos, límite de bytes/eventos sin perder
  `press`/`release`, devolución al frente de escritura parcial, movimiento parcial
  que no se coalesce ni corrompe la secuencia, y movimiento no enviado que sí se
  coalesce.
- `linux::entrada::tests::acumulador_de_scroll_suave`: varios deltas suaves
  pequeños producen una sola línea al completar el alto de celda, dirección
  invertida, deltas enormes/`NaN`/infinitos acotados sin envenenar el acumulador, y
  eventos discretos con su valor fijo.
- `linux::entrada::tests::modos_de_movimiento_de_raton`: códigos de movimiento para
  modos 0/1000/1002/1003 con y sin botón.
- `linux::diagnostico::tests::informe_incluye_metricas_y_se_reinicia`: formato de
  todas las métricas y reinicio de contadores por intervalo.

Resultado esperado y verificado: `cargo test` = 27 pruebas de `lucqa` + 68 de
`lucqa-term` = 95 superadas, 0 fallidas, 0 omitidas. Se conservan las 85 pruebas
anteriores.

### Diagnóstico opcional

Activado solo con `LUCQA_GUI_DIAG=1` (ausente/`0`/`off` no imprime ni mide tiempos
en los callbacks):

```sh
LUCQA_GUI_DIAG=1 GDK_BACKEND=x11 ./target/release/lucqa-term
```

Emite una línea por segundo por `stderr` con:

- `mouse_recibidos/s`: eventos de botón/movimiento/rueda recibidos.
- `eventos_pty/s`, `bytes_pty/s`: eventos y bytes escritos al PTY.
- `repintados/s`: repintados Cairo realizados.
- `cola`, `cola_max`, `descartados`: longitud actual/máxima de la cola de salida y
  eventos descartados por sobrecarga en el intervalo.
- `evento_medio_us`, `mutex_espera_ms`: tiempo medio de callback y espera acumulada
  del mutex del VT en el intervalo.
- `cpu%`, `rss_kb`, `pss_kb`, `hilos`, `fds`: lectura de `/proc/self/stat`,
  `/proc/self/smaps_rollup`, `/proc/self/task` y `/proc/self/fd`.

No debe quedar activado por defecto; sirve para comparar antes/después sin `strace`.

### Estrés de ratón y cierre con hijo que no lee (X11/XWayland)

Reproducción representativa de la regresión:

```sh
cat >/tmp/opencode/hold_no_read.py <<'PY'
import os, sys, time, tty
tty.setraw(0)
sys.stdout.write('\x1b[?1003h\x1b[?1006hHOLD_READY\n')
sys.stdout.flush()
open('/tmp/opencode/hold-ready', 'w').write('1')
time.sleep(float(sys.argv[1]))  # no lee: llena el buffer de entrada del PTY
PY
GDK_BACKEND=x11 LUCQA_GUI_DIAG=1 ./target/release/lucqa-term \
  /usr/bin/python3 /tmp/opencode/hold_no_read.py 8 &
# Esperar a que hyprctl -j clients liste el proceso; obtener geometría x,y,w,h.
# Enfocar y mover/clickear dentro de la ventana con xdotool.
```

Generar una ráfaga de 6.000 `mousemove` dentro de la geometría real con una sola
invocación de `xdotool` (o lotes repetidos), inyectar teclas/clic, y cerrar con
`hyprctl dispatch 'hl.dsp.window.close()'`. Comprobar que el proceso sale en menos
de ~0,1 s, sin esperar a que el hijo lea. Resultados observados:

- Antes (HEAD de Fase 2): hilo principal en `wait_woken`, cierre 5,776 s tras la
  ráfaga de 48.000 movimientos (hasta que el hijo leyó), CPU 6,07 %.
- Después: cierre 0,031 s, CPU 78,61 % en saturación sintética (~24.000 eventos/s),
  RSS 41.632 kB / PSS 17.436 kB, 11 hilos, 21–22 fds, cola máxima 2 (movimientos
  coalescidos), 0 descartados.
- Con 6.000 movimientos y espera de 3 s: antes 1,416 s, después 0,031 s.
- Entrega con hijo que deja de leer 2,5 s y luego lee 1,2 s: 20.770 bytes recibidos,
  `abc` presente y pulsación/liberación izquierda conservadas.

### Modos de ratón

Usar un hijo que active el modo, permanezca leyendo y vuelque los bytes recibidos a
un archivo; inyectar movimientos y clic/arrastre con `xdotool`:

- `1000` + `1006`: sin eventos de movimiento; 1 pulsación `<0;…M` y 1 liberación
  `<0;…m` por clic izquierdo.
- `1000` sin `1006`: eventos clásicos `\x1b[M` (2 por clic) y ningún SGR.
- `1002` + `1006`: sin movimiento si no hay botón; con `mousedown 1` + movimientos
  aparecen `<32;…M` de arrastre, más pulsación/liberación.
- `1003` + `1006`: movimientos `<35;…M` sin botón pulsado, más pulsación/liberación.

### Rueda, scrollback y TUIs

- **Scrollback discreto:** hijo que imprime 120 líneas sin activar modo ratón;
  capturar con `grim -g "$x,$y ${w}x${h}"`, enviar 3 clics de rueda 4 (arriba) y 3
  de rueda 5 (abajo). En la verificación los hashes SHA-256 cambiaron al subir y
  volvieron exactamente al inicial al bajar.
- **Rueda en modo ratón bajo sobrecarga:** 1.200 clics arriba + 300 abajo con hijo
  sin leer 2 s; se entregaron 49.511 bytes (`<64;` 3.600, `<65;` 900), cola máxima
  2.615, 0 descartados, cierre 0,015 s. El binario anterior se bloqueó (>2 s) con
  1.500 clics de rueda y cierre inmediato.
- **Vim:** `vim -Nu NONE -c 'set mouse=a' -c 'set ttymouse=sgr' archivo`, ráfaga de
  4.000 movimientos + 80 clics de rueda, `i`, texto, `Esc`, `:wq`. El archivo debe
  contener el texto y el proceso salir con código 0 (verificado: `hola vim ok`,
  cierre 0,164 s).
- **Less:** `less` sobre 300 líneas, 150 clics de rueda + 2.000 movimientos, `q`;
  salida con código 0 (verificado, cierre 0,015 s).

### Límites de la verificación sintética

- En Wayland nativo de este entorno `hyprctl dispatch hl.dsp.cursor.move ...` movió
  el cursor pero no generó eventos GDK de ratón en la aplicación
  (`mouse_recibidos/s=0`); `ydotool` no puede abrir `/dev/uinput` sin root/grupo
  `input`. El estrés de puntero y modos se verificó en X11/XWayland; el teclado, el
  diagnóstico y el cierre limpio sí se verificaron en Wayland nativo.
- `xdotool`/XTest en X11/XWayland genera rueda discreta (botones 4/5), no deltas
  suaves GDK. La acumulación de scroll suave está cubierta por pruebas unitarias;
  queda pendiente probarla con touchpad físico o dispositivo de entrada real.
- No se modificó Hyprland ni se instalaron paquetes; no se usó `sudo`.

## Fase 2.2 — Rueda suave, dirección y regresiones

### Pruebas automatizadas nuevas

- `linux::entrada::tests::rueda_suave_respeta_signo_con_direccion_gdk_falsa`:
  simula el contrato real de GDK (`get_scroll_direction` falso y salida 0 =
  `GDK_SCROLL_UP`; deltas verdaderos) y exige que un `delta_y` positivo baje y
  uno negativo suba, además de discretos y casos sin datos.
- `linux::entrada::tests::acumulador_pequenos_deltas_y_cambio_de_signo`: deltas
  pequeños positivos/negativos, cambio de signo con resto parcial grande y
  vuelta a la dirección original sin bloqueo.
- `linux::entrada::tests::scrollback_limites_y_retorno_exacto`: secuencia de
  subida/bajada/alternancia que vuelve exactamente a 0 y clamping en los límites
  superior/inferior.
- `linux::entrada::tests::secuencias_sgr_64_y_65`: botones de rueda 64/65 y
  bytes SGR generados.
- `linux::salida::tests::rueda_bajo_saturacion_conserva_teclas`: cola acotada con
  5.500 eventos de rueda más la tecla `abc`; sobreviven la tecla y rueda reciente
  arriba/abajo, sin superar los límites.

Ejecutar `cargo test` (resultado verificado: 27 `lucqa` + 73 `lucqa-term` = 100
superadas, 0 fallidas).

### Procedimiento de comprobación manual

1. **Scrollback en Wayland nativo:**

   ```sh
   GDK_BACKEND=wayland LUCQA_GUI_DIAG=1 ./target/release/lucqa-term \
     /usr/bin/fish --no-config -i
   ```

   Generar 500 líneas (p. ej. `seq 1 500`), subir con el touchpad/rueda suave,
   bajar hasta volver al prompt y alternar rápido arriba/abajo. Repetir con
   `GDK_BACKEND=x11` (XWayland) como prueba separada. Comprobar en
   `LUCQA_GUI_DIAG=1` que `repintados/s` aumenta en ambas direcciones y que la
   posición vuelve al prompt; no debe haber eventos de teclado perdidos.
2. **Modos de ratón:** con un hijo que active `1000`, `1002`, `1003` y/o `1006`
   (por ejemplo el `mode_probe.py` usado en las pruebas de sesión), verificar que
   `1000` no informa movimiento, `1002` solo con botón, `1003` siempre, y que la
   rueda suave genera `<64;…M` arriba y `<65;…M` abajo.
3. **TUIs:** repetir vim con `set mouse=a`/`ttymouse=sgr`, `less` en pantalla
   alternativa y OpenCode cuando haya configuración aislada; alternar rueda
   arriba/abajo y comprobar que la pantalla responde en ambos sentidos.
4. **Saturación:** con un hijo en modo `1003` que no lee durante unos segundos,
   enviar una ráfaga de movimientos/rueda, teclas y cerrar la ventana; debe
   responder al teclado y cerrar en décimas de segundo (no bloquearse).

### Verificación Wayland nativa con puntero virtual

En la Fase 2.2 se validó además el path real Wayland→GDK sin dispositivo físico
usando el protocolo estándar `wlr-virtual-pointer-unstable-v1` de Hyprland y una
sonda GTK3 mínima:

- La sonda confirmó `GDK_SCROLL_SMOOTH` (`raw_dir=4`), `ret_dir=0`, `dir_out=0`,
  `ret_deltas=1` y deltas `delta_y` negativos/positivos (`±1.5`, `±0.1`).
- En Wayland nativo y en X11/XWayland, la rueda suave subió y bajó el scrollback
  de 120 líneas cambiando el hash al subir y restaurándolo exactamente al bajar
  y al alternar.
- Los modos `1000`/`1002`/`1003`/`1006`, SGR 64/65 y el cierre bajo saturación
  se comprobaron también en Wayland nativo con ese puntero virtual.

No se requiere ni se añadió ninguna dependencia al repositorio para esta
verificación (herramienta temporal de pruebas en `/tmp/opencode`). Queda
pendiente la prueba con ratón/touchpad físico y natural scroll real, que no
puede sustituirse por esta inyección sintética.

## Fase 2.3 — Ratón físico, selección y portapapeles

### Diagnóstico del ratón físico

Activar solo durante la prueba (no se registra contenido ni teclas):

```sh
LUCQA_MOUSE_DIAG=1 GDK_BACKEND=wayland ./target/release/lucqa-term \
  2>/tmp/lucqa-raton.log
# o sin forzar backend, para que GDK elija Wayland/X11:
LUCQA_MOUSE_DIAG=1 ./target/release/lucqa-term 2>/tmp/lucqa-raton.log
```

Cada evento de rueda escribe una línea `lucqa-term mouse-diag: backend=...
evento=scroll gdk_type=31 tipo=SMOOTH|UP|DOWN ret_dir=... dir=... ret_deltas=...
dx=... dy=... unidad_linea=0.500 resto=... lineas=... modo=... alt=...
scroll=antes->despues eventos_pty=... bytes_pty=...`.

Comprobaciones manuales recomendadas para el usuario:

1. En Wayland nativo con Fish, generar 500 líneas (`seq 1 500`), subir y bajar
   con la rueda física y con el touchpad hasta volver al prompt, alternar rápido
   y repetir en XWayland (`GDK_BACKEND=x11`). En el log cada muesca de rueda debe
   mostrar `dy` de magnitud ~1.5 y `lineas=±3`; el scroll debe cambiar en ambos
   sentidos y volver exactamente al prompt.
2. Con el touchpad, comprobar que `dy` es fraccionario pequeño, `resto` se acumula
   entre eventos, `lineas` aparece al completar `0.5` unidades y no hay que mover
   excesivamente la rueda. `GDK_BACKEND`/`backend` debe coincidir con el entorno.
3. Probar selección: arrastrar en ambas direcciones, doble clic en palabras
   (incluida una palabra CJK), triple clic en línea, seleccionar varias líneas y
   sobre scrollback; arrastrar arriba/abajo fuera del área para ver auto-scroll;
   `Ctrl+Shift+C`, `Ctrl+Shift+V`, botón central (PRIMARY) y menú contextual
   (clic derecho) con Copiar/Pegar.
4. Con Vim (`set mouse=a`/`set ttymouse=sgr`), Less y OpenCode: clic/arrastre/
   rueda deben llegar a la TUI; `Shift`+arrastre debe seleccionar localmente y
   `Ctrl+Shift+C` copiar sin enviar el arrastre a la aplicación. Pegar un texto
   multilínea y uno grande (>256 KiB, por ejemplo 300 KB): no debe truncarse ni
   bloquear la ventana.

### Pruebas automatizadas añadidas (10)

- `linux::entrada::tests::rueda_fisica_en_unidades_gdk_no_en_pixeles`: 1.5
  unidades => 3 líneas, deltas ±0.1 acumulados, cambio de signo con resto.
- `linux::seleccion::tests::{posiciones_y_bordes,seleccion_multilinea_y_espacios,
  palabra_unicode_y_linea,seleccion_sobre_scrollback_y_resaltado,
  pegado_multilinea_y_bracketed,menu_contextual_geometria,
  seleccion_de_celdas_inclusiva_y_ancho}`: coordenadas, rangos, palabras/CJK,
  scrollback, pegado bracketed/grande, geometría de menú y celdas inclusivas.
- `linux::salida::tests::pegado_grande_no_se_trunca_ni_se_descarta`: un pegado
  mayor que `MAX_BYTES` se conserva íntegro.
- `linux::dibujo::tests::seleccion_resalta_fondo_y_menu_se_pinta`: pintado
  offscreen del resaltado y del menú contextual.

Resultado verificado: 27 `lucqa` + 83 `lucqa-term` = 110 superadas, 0 fallidas.

### Verificación sintética y límites

- El scroll suave Wayland se comprobó con `wlr-virtual-pointer-unstable-v1` y
  una sonda GTK3: `ret_dir=0`, `ret_deltas=1`, `delta_y` ±1.5/±3/±4.5. La sonda
  y el puntero virtual son herramientas temporales de prueba, no dependencias
  del proyecto.
- La selección y el portapapeles Wayland se verificaron entre dos instancias
  reales de `lucqa-term` (A copia/PRIMARY, B pega); un helper GTK sin superficie
  enfocada no recibe la selección Wayland, limitación del helper y no de la app.
- Vim, Less y el modo TUI con captura de ratón/Shift se verificaron; la TUI de
  OpenCode no abrió ventana con `HOME` temporal en el tiempo de prueba (el CLI
  quedó en «Starting background server…»), por lo que queda pendiente de
  validación manual.
- La inyección virtual **no sustituye** la validación con ratón/touchpad físico:
  queda pendiente que el usuario ejecute el comando de diagnóstico anterior y
  confirme el comportamiento real.

## Fase 2.4 — Selección con iconos Nerd Fonts y clasificación de `ls`

### Pruebas automatizadas añadidas (6 en Fase 2.4)

- `glifos_nerd_fonts_son_separadores_no_parte_de_la_palabra`: iconos
  `U+E5FF`, `U+F48A`, `U+E68B`, `U+F02D`, `U+F08DE` con espacio, sin espacio,
  con varios espacios y junto a CJK; el doble clic devuelve solo el nombre.
- `indicadores_de_clasificacion_de_ls_se_distinguen`: recorta `/`, `@`, `=` y
  `*` finales de `mi-proyecto/`, `README.md*`, `enlace@`, `socket=`; conserva
  `src/main.rs`, `~/Projects/lq-terminal`, `archivo_config.json`,
  `archive.tar.gz`, `usuario@host`, `clave=valor`, `.gitignore` y `..`.
- `seleccion_manual_conserva_iconos_y_ansi_no_se_copia`: selección manual que
  incluye icono conserva el glifo; salida ANSI coloreada no copia ESC/controles;
  selección multilínea conserva `\n`.
- `ejemplo_real_eza_carpeta_al_copiar_inteligente`: regresión exacta del caso
  ` tools` → `cd tools`, múltiples iconos/espacios, espacios internos,
  Unicode y multilínea.
- `arrastre_y_doble_clic_comparten_limpieza_y_literal_se_conserva`: arrastre de
  la entrada completa, selección empezando tras el icono y doble clic producen
  el mismo nombre limpio; `texto()` crudo conserva el icono para «Copiar
  literal».
- `menu_contextual_tiene_copiar_literal`: el menú tiene tercera fila
  «Copiar literal» y su geometría/hit-test.

Resultado verificado: 27 pruebas de `lucqa` + 89 de `lucqa-term` = **116
superadas**, 0 fallidas (se conservan las 113 anteriores).

### Comprobación manual con el `ls` real

1. En Fish (sin cambiar el alias), ejecutar en un directorio con archivos
   variados. Probar `Cargo.toml`, `README.md`, `.gitignore`, `archivo-test.rs`,
   `archivo_config.json`, `mi-proyecto/`, `src/main.rs`, `~/Projects/lq-terminal`
   y un nombre Unicode.
2. Hacer doble clic o arrastrar la entrada de eza (incluido el icono si se
   arrastra) y copiar con `Ctrl+Shift+C` y con botón central/PRIMARY: debe
   obtenerse solo el nombre, sin icono Nerd Font, sin espacios exteriores y sin
   indicadores finales `/`, `@`, `=`, `*`. Probar el caso exacto `cd ` + pegar
   `tools` → `cd tools`.
3. Arrastrar manualmente incluyendo un icono y usar el menú contextual →
   **«Copiar literal»**: el icono y la separación deben conservarse.
4. Seleccionar varias líneas con `Shift`/arrastre y comprobar que se conservan
   los saltos de línea y que no aparecen códigos ANSI.
5. Probar `Shift`+selección dentro de Vim/Less/OpenCode sin cambios de
   comportamiento respecto a Fase 2.3.

No se modificó la configuración de Fish, eza ni Hyprland.
