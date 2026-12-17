//! Mapeo de teclado y ratón a las secuencias que espera el PTY.
//!
//! Las funciones de este módulo son puras para poder probarlas sin sesión gráfica. El
//! IME/GtkIMContext se encarga de las teclas muertas, composición e internacionales
//! antes de llegar al mapeo directo de teclas especiales o Ctrl/Alt.

use super::ffi::*;

pub fn modificadores(estado: u32) -> (bool, bool, bool) {
    ((estado & GDK_SHIFT_MASK) != 0, (estado & GDK_CONTROL_MASK) != 0, (estado & GDK_MOD1_MASK) != 0)
}

pub fn modificadores_raton(estado: u32) -> u8 {
    let mut m = 0;
    if estado & GDK_SHIFT_MASK != 0 {
        m |= 4;
    }
    if estado & GDK_MOD1_MASK != 0 {
        m |= 8;
    }
    if estado & GDK_CONTROL_MASK != 0 {
        m |= 16;
    }
    m
}

fn parametro_mods(estado: u32) -> u8 {
    let (shift, ctrl, alt) = modificadores(estado);
    1 + shift as u8 + 2 * alt as u8 + 4 * ctrl as u8
}

fn tilde(n: u8, estado: u32) -> Vec<u8> {
    let m = parametro_mods(estado);
    if m > 1 { format!("\x1b[{n};{m}~").into_bytes() } else { format!("\x1b[{n}~").into_bytes() }
}

/// Secuencias de teclas especiales (flechas, navegación, función, etc.).
pub fn secuencia_especial(keyval: u32, estado: u32, app_cursor: bool) -> Option<Vec<u8>> {
    let m = parametro_mods(estado);
    let (shift, ctrl, alt) = modificadores(estado);
    let flecha = |letra: char| -> Vec<u8> {
        if m > 1 {
            format!("\x1b[1;{m}{letra}").into_bytes()
        } else if app_cursor {
            format!("\x1bO{letra}").into_bytes()
        } else {
            format!("\x1b[{letra}").into_bytes()
        }
    };
    Some(match keyval {
        GDK_KEY_UP | GDK_KEY_KP_UP => flecha('A'),
        GDK_KEY_DOWN | GDK_KEY_KP_DOWN => flecha('B'),
        GDK_KEY_RIGHT | GDK_KEY_KP_RIGHT => flecha('C'),
        GDK_KEY_LEFT | GDK_KEY_KP_LEFT => flecha('D'),
        GDK_KEY_HOME | GDK_KEY_KP_HOME => flecha('H'),
        GDK_KEY_END | GDK_KEY_KP_END => flecha('F'),
        GDK_KEY_INSERT | GDK_KEY_KP_INSERT => tilde(2, estado),
        GDK_KEY_DELETE | GDK_KEY_KP_DELETE => tilde(3, estado),
        GDK_KEY_PAGE_UP | GDK_KEY_KP_PAGE_UP => tilde(5, estado),
        GDK_KEY_PAGE_DOWN | GDK_KEY_KP_PAGE_DOWN => tilde(6, estado),
        GDK_KEY_F1..=GDK_KEY_F12 => {
            let idx = (keyval - GDK_KEY_F1) as usize;
            if idx < 4 {
                let c = b"PQRS"[idx] as char;
                if m > 1 { format!("\x1b[1;{m}{c}").into_bytes() } else { format!("\x1bO{c}").into_bytes() }
            } else {
                const F: [u8; 8] = [15, 17, 18, 19, 20, 21, 23, 24];
                tilde(F[idx - 4], estado)
            }
        }
        GDK_KEY_RETURN | GDK_KEY_KP_ENTER | GDK_KEY_ISO_ENTER => vec![b'\r'],
        GDK_KEY_BACKSPACE => {
            if ctrl {
                vec![0x08]
            } else if alt {
                b"\x1b\x7f".to_vec()
            } else {
                vec![0x7f]
            }
        }
        GDK_KEY_TAB | GDK_KEY_KP_TAB => {
            if shift && !ctrl && !alt { b"\x1b[Z".to_vec() } else { vec![b'\t'] }
        }
        GDK_KEY_ISO_LEFT_TAB => b"\x1b[Z".to_vec(),
        GDK_KEY_ESCAPE => vec![0x1b],
        _ => return None,
    })
}

/// Mapea una tecla GDK a bytes para el PTY. Para Ctrl/Alt usa el carácter Unicode de
/// la tecla (así Ctrl+C/D/Z/L llegan como controles y Alt+ñ como ESC + UTF-8).
pub fn mapear_tecla(keyval: u32, estado: u32, app_cursor: bool) -> Option<Vec<u8>> {
    if let Some(seq) = secuencia_especial(keyval, estado, app_cursor) {
        return Some(seq);
    }
    let (_, ctrl, alt) = modificadores(estado);
    let unicode = unsafe { gdk_keyval_to_unicode(keyval) };
    let caracter = char::from_u32(unicode).filter(|c| !c.is_control() && *c != '\u{7f}');
    if ctrl {
        let c = caracter?;
        let lower = c.to_ascii_lowercase();
        let byte = match lower {
            'a'..='z' => Some(lower as u8 - b'a' + 1),
            '@' | ' ' => Some(0),
            '[' => Some(0x1b),
            '\\' => Some(0x1c),
            ']' => Some(0x1d),
            '^' => Some(0x1e),
            '_' => Some(0x1f),
            '?' => Some(0x7f),
            _ => None,
        }?;
        let mut out = Vec::with_capacity(2);
        if alt {
            out.push(0x1b);
        }
        out.push(byte);
        return Some(out);
    }
    if alt {
        let c = caracter?;
        let mut out = vec![0x1b];
        let mut buf = [0u8; 4];
        out.extend_from_slice(c.encode_utf8(&mut buf).as_bytes());
        return Some(out);
    }
    let c = caracter?;
    let mut buf = [0u8; 4];
    Some(c.encode_utf8(&mut buf).as_bytes().to_vec())
}

/// Código de movimiento que corresponde según el modo de ratón activo:
/// 1000 no informa movimiento; 1002 solo con botón pulsado; 1003 siempre (35 sin botón,
/// 32+botón durante arrastre).
pub fn codigo_movimiento(modo: u16, boton_activo: Option<u8>) -> Option<u8> {
    match (modo, boton_activo) {
        (1003, Some(b)) | (1002, Some(b)) => Some(32 + b),
        (1003, None) => Some(35),
        _ => None,
    }
}

/// Bytes de un evento de ratón. En SGR (1006) las coordenadas son 1-based y se usa
/// `M`/`m`; en el formato clásico se codifican como bytes (coordenadas acotadas a 223).
pub fn reporte_raton(boton: u8, columna: usize, fila: usize, soltar: bool, sgr: bool, mods: u8) -> Vec<u8> {
    if sgr {
        let b = boton | mods;
        format!("\x1b[<{b};{columna};{fila}{}", if soltar { 'm' } else { 'M' }).into_bytes()
    } else {
        let b = if soltar { 3 | mods } else { boton | mods };
        let enc = |v: usize| (v.min(223) + 32) as u8;
        vec![0x1b, b'[', b'M', enc(b as usize), enc(columna), enc(fila)]
    }
}

/// Líneas de scrollback que produce un evento de rueda discreto o de un solo delta.
pub fn lineas_rueda(direccion: i32, delta_y: f64) -> i32 {
    match direccion {
        GDK_SCROLL_UP => 3,
        GDK_SCROLL_DOWN => -3,
        GDK_SCROLL_SMOOTH => {
            if delta_y < 0.0 {
                1
            } else if delta_y > 0.0 {
                -1
            } else {
                0
            }
        }
        _ => 0,
    }
}

pub const MAX_LINEAS_RUEDA: i32 = 20;

/// Unidades GDK de rueda suave por línea de scrollback. Verificado con GDK3 en
/// Wayland: una muesca de rueda llega como `delta_y ≈ ±1.5` (unidades de scroll, no
/// píxeles) y debe desplazar las mismas 3 líneas que el evento discreto.
pub const UNIDAD_RUEDA_LINEA: f64 = 0.5;

/// Acumula los deltas suaves GDK en unidades de scroll hasta completar líneas de
/// scrollback. Evita que cada evento táctil mínimo genere un desplazamiento completo,
/// responde a deltas fraccionarios y acota ráfagas enormes. Un cambio de signo
/// reinicia el resto parcial para que invertir la dirección responda de inmediato.
pub struct AcumuladorRueda {
    resto: f64,
}

impl AcumuladorRueda {
    pub fn nuevo() -> Self {
        Self { resto: 0.0 }
    }

    pub fn resto(&self) -> f64 {
        self.resto
    }

    pub fn reiniciar(&mut self) {
        self.resto = 0.0;
    }

    pub fn lineas(&mut self, direccion: i32, delta_y: f64, unidad_linea: f64) -> i32 {
        match direccion {
            GDK_SCROLL_UP => {
                self.resto = 0.0;
                3
            }
            GDK_SCROLL_DOWN => {
                self.resto = 0.0;
                -3
            }
            GDK_SCROLL_SMOOTH => {
                if !delta_y.is_finite() || !unidad_linea.is_finite() || unidad_linea <= 0.0 {
                    return 0;
                }
                // En GDK el delta hacia arriba es negativo; `resto` positivo = scroll arriba.
                let delta_arriba = -delta_y;
                if delta_arriba != 0.0
                    && self.resto != 0.0
                    && delta_arriba.signum() != self.resto.signum()
                {
                    self.resto = 0.0;
                }
                self.resto += delta_arriba;
                let bruto = (self.resto / unidad_linea).trunc();
                if !bruto.is_finite() {
                    self.resto = 0.0;
                    return 0;
                }
                let pasos = bruto.clamp(-(MAX_LINEAS_RUEDA as f64), MAX_LINEAS_RUEDA as f64) as i32;
                self.resto -= pasos as f64 * unidad_linea;
                let max_resto = unidad_linea * MAX_LINEAS_RUEDA as f64;
                if !self.resto.is_finite() || self.resto.abs() > max_resto {
                    self.resto = 0.0;
                }
                pasos
            }
            _ => 0,
        }
    }
}

/// Interpreta un evento de rueda GDK comprobando los retornos de los dos getters.
///
/// Importante: en GDK un evento `GDK_SCROLL_SMOOTH` hace que
/// `gdk_event_get_scroll_direction` devuelva `FALSE` y escriba `0` en la dirección;
/// `0` coincide con `GDK_SCROLL_UP`. No se debe usar ese valor si el retorno es falso:
/// en ese caso los deltas de `gdk_event_get_scroll_deltas` son los que mandan.
pub fn lineas_evento_rueda(
    acumulador: &mut AcumuladorRueda,
    tiene_direccion: bool,
    direccion: i32,
    tiene_deltas: bool,
    delta_y: f64,
    unidad_linea: f64,
) -> i32 {
    if tiene_direccion {
        match direccion {
            GDK_SCROLL_UP | GDK_SCROLL_DOWN => acumulador.lineas(direccion, 0.0, unidad_linea),
            _ => 0,
        }
    } else if tiene_deltas {
        acumulador.lineas(GDK_SCROLL_SMOOTH, delta_y, unidad_linea)
    } else {
        0
    }
}

/// Código de botón SGR para un evento de rueda: 64 arriba, 65 abajo.
pub fn codigo_boton_rueda(lineas: i32) -> u8 {
    if lineas > 0 { 64 } else { 65 }
}

/// Posición de scrollback tras desplazarse `lineas` (positivo = hacia arriba/antiguo,
/// negativo = hacia abajo/reciente) acotada a `[0, maximo]`.
pub fn mover_scroll(actual: usize, lineas: i64, maximo: usize) -> usize {
    (actual as i64 + lineas).clamp(0, maximo as i64) as usize
}

#[cfg(test)]
mod tests {
    use super::*;

    const CTRL: u32 = GDK_CONTROL_MASK;
    const ALT: u32 = GDK_MOD1_MASK;
    const SHIFT: u32 = GDK_SHIFT_MASK;

    #[test]
    fn flechas_y_navegacion() {
        assert_eq!(mapear_tecla(GDK_KEY_UP, 0, false).unwrap(), b"\x1b[A");
        assert_eq!(mapear_tecla(GDK_KEY_UP, 0, true).unwrap(), b"\x1bOA");
        assert_eq!(mapear_tecla(GDK_KEY_DOWN, SHIFT, false).unwrap(), b"\x1b[1;2B");
        assert_eq!(mapear_tecla(GDK_KEY_LEFT, CTRL | ALT, false).unwrap(), b"\x1b[1;7D");
        assert_eq!(mapear_tecla(GDK_KEY_HOME, 0, false).unwrap(), b"\x1b[H");
        assert_eq!(mapear_tecla(GDK_KEY_END, 0, true).unwrap(), b"\x1bOF");
        assert_eq!(mapear_tecla(GDK_KEY_PAGE_UP, 0, false).unwrap(), b"\x1b[5~");
        assert_eq!(mapear_tecla(GDK_KEY_PAGE_DOWN, 0, false).unwrap(), b"\x1b[6~");
        assert_eq!(mapear_tecla(GDK_KEY_INSERT, 0, false).unwrap(), b"\x1b[2~");
        assert_eq!(mapear_tecla(GDK_KEY_DELETE, SHIFT, false).unwrap(), b"\x1b[3;2~");
        assert_eq!(mapear_tecla(GDK_KEY_KP_LEFT, 0, false).unwrap(), b"\x1b[D");
    }

    #[test]
    fn teclas_de_funcion() {
        assert_eq!(mapear_tecla(GDK_KEY_F1, 0, false).unwrap(), b"\x1bOP");
        assert_eq!(mapear_tecla(GDK_KEY_F4, 0, false).unwrap(), b"\x1bOS");
        assert_eq!(mapear_tecla(GDK_KEY_F5, 0, false).unwrap(), b"\x1b[15~");
        assert_eq!(mapear_tecla(GDK_KEY_F12, 0, false).unwrap(), b"\x1b[24~");
        assert_eq!(mapear_tecla(GDK_KEY_F1, SHIFT, false).unwrap(), b"\x1b[1;2P");
    }

    #[test]
    fn teclas_basicas_y_controles() {
        assert_eq!(mapear_tecla(GDK_KEY_RETURN, 0, false).unwrap(), b"\r");
        assert_eq!(mapear_tecla(GDK_KEY_KP_ENTER, 0, false).unwrap(), b"\r");
        assert_eq!(mapear_tecla(GDK_KEY_TAB, 0, false).unwrap(), b"\t");
        assert_eq!(mapear_tecla(GDK_KEY_TAB, SHIFT, false).unwrap(), b"\x1b[Z");
        assert_eq!(mapear_tecla(GDK_KEY_ISO_LEFT_TAB, 0, false).unwrap(), b"\x1b[Z");
        assert_eq!(mapear_tecla(GDK_KEY_ESCAPE, 0, false).unwrap(), b"\x1b");
        assert_eq!(mapear_tecla(GDK_KEY_BACKSPACE, 0, false).unwrap(), b"\x7f");
        assert_eq!(mapear_tecla(GDK_KEY_BACKSPACE, CTRL, false).unwrap(), b"\x08");
        assert_eq!(mapear_tecla(GDK_KEY_BACKSPACE, ALT, false).unwrap(), b"\x1b\x7f");
        // Ctrl+C, Ctrl+D, Ctrl+Z y Ctrl+L deben llegar al PTY como controles.
        assert_eq!(mapear_tecla('c' as u32, CTRL, false).unwrap(), vec![0x03]);
        assert_eq!(mapear_tecla('d' as u32, CTRL, false).unwrap(), vec![0x04]);
        assert_eq!(mapear_tecla('z' as u32, CTRL, false).unwrap(), vec![0x1a]);
        assert_eq!(mapear_tecla('l' as u32, CTRL, false).unwrap(), vec![0x0c]);
        assert_eq!(mapear_tecla('C' as u32, CTRL | SHIFT, false).unwrap(), vec![0x03]);
        assert_eq!(mapear_tecla(' ' as u32, CTRL, false).unwrap(), vec![0]);
        assert_eq!(mapear_tecla('[' as u32, CTRL, false).unwrap(), vec![0x1b]);
    }

    #[test]
    fn texto_unicode_y_alt() {
        assert_eq!(mapear_tecla('x' as u32, 0, false).unwrap(), b"x");
        assert_eq!(mapear_tecla('x' as u32, ALT, false).unwrap(), b"\x1bx");
        assert_eq!(mapear_tecla(0x00f1, 0, false).unwrap(), "ñ".as_bytes());
        assert_eq!(mapear_tecla(0x00e1, 0, false).unwrap(), "á".as_bytes());
        assert_eq!(mapear_tecla(0x20ac, 0, false).unwrap(), "€".as_bytes());
        assert_eq!(mapear_tecla(0x00f1, ALT, false).unwrap(), "\x1bñ".as_bytes());
        assert_eq!(mapear_tecla(0x00e1, ALT, false).unwrap(), "\x1bá".as_bytes());
        // Una tecla modificadora suelta no produce bytes.
        assert!(mapear_tecla(0xffe1, 0, false).is_none());
    }

    #[test]
    fn raton_y_rueda() {
        assert_eq!(reporte_raton(0, 5, 3, false, true, 0), b"\x1b[<0;5;3M");
        assert_eq!(reporte_raton(0, 5, 3, true, true, 16), b"\x1b[<16;5;3m");
        assert_eq!(reporte_raton(64, 1, 1, false, true, 4), b"\x1b[<68;1;1M");
        assert_eq!(reporte_raton(0, 1, 1, false, false, 0), vec![0x1b, b'[', b'M', 32, 33, 33]);
        assert_eq!(reporte_raton(0, 1, 1, true, false, 0), vec![0x1b, b'[', b'M', 35, 33, 33]);
        assert_eq!(modificadores_raton(SHIFT | ALT | CTRL), 4 | 8 | 16);
        assert_eq!(lineas_rueda(GDK_SCROLL_UP, 0.0), 3);
        assert_eq!(lineas_rueda(GDK_SCROLL_DOWN, 0.0), -3);
        assert_eq!(lineas_rueda(GDK_SCROLL_SMOOTH, -2.0), 1);
        assert_eq!(lineas_rueda(GDK_SCROLL_SMOOTH, 2.0), -1);
        assert_eq!(lineas_rueda(GDK_SCROLL_LEFT, 0.0), 0);
    }

    #[test]
    fn modos_de_movimiento_de_raton() {
        assert_eq!(codigo_movimiento(0, None), None);
        assert_eq!(codigo_movimiento(1000, None), None);
        assert_eq!(codigo_movimiento(1000, Some(0)), None);
        assert_eq!(codigo_movimiento(1002, None), None);
        assert_eq!(codigo_movimiento(1002, Some(0)), Some(32));
        assert_eq!(codigo_movimiento(1002, Some(2)), Some(34));
        assert_eq!(codigo_movimiento(1003, None), Some(35));
        assert_eq!(codigo_movimiento(1003, Some(1)), Some(33));
    }

    #[test]
    fn acumulador_de_scroll_suave() {
        let mut a = AcumuladorRueda::nuevo();
        // Cuatro eventos de -4 px con celdas de 16 px producen una sola línea hacia arriba.
        assert_eq!(a.lineas(GDK_SCROLL_SMOOTH, -4.0, 16.0), 0);
        assert_eq!(a.lineas(GDK_SCROLL_SMOOTH, -4.0, 16.0), 0);
        assert_eq!(a.lineas(GDK_SCROLL_SMOOTH, -4.0, 16.0), 0);
        assert_eq!(a.lineas(GDK_SCROLL_SMOOTH, -4.0, 16.0), 1);
        // Hacia abajo invierte el signo.
        let mut b = AcumuladorRueda::nuevo();
        assert_eq!(b.lineas(GDK_SCROLL_SMOOTH, 32.0, 16.0), -2);
        // Deltas enormes o no finitos quedan acotados y no envenenan el acumulador.
        let mut c = AcumuladorRueda::nuevo();
        assert_eq!(c.lineas(GDK_SCROLL_SMOOTH, -1.0e9, 16.0), MAX_LINEAS_RUEDA);
        assert_eq!(c.lineas(GDK_SCROLL_SMOOTH, f64::NAN, 16.0), 0);
        assert_eq!(c.lineas(GDK_SCROLL_SMOOTH, f64::INFINITY, 16.0), 0);
        // Discretos no dependen de la acumulación.
        assert_eq!(c.lineas(GDK_SCROLL_UP, 0.0, 16.0), 3);
        assert_eq!(c.lineas(GDK_SCROLL_DOWN, 0.0, 16.0), -3);
    }

    #[test]
    fn rueda_suave_respeta_signo_con_direccion_gdk_falsa() {
        let mut a = AcumuladorRueda::nuevo();
        // GDK con GDK_SCROLL_SMOOTH: gdk_event_get_scroll_direction devuelve FALSE y
        // escribe 0 (que coincide con GDK_SCROLL_UP). No debe tratarse como UP.
        assert_eq!(lineas_evento_rueda(&mut a, false, GDK_SCROLL_UP, true, 32.0, 16.0), -2);
        assert_eq!(lineas_evento_rueda(&mut a, false, GDK_SCROLL_DOWN, true, -32.0, 16.0), 2);
        // Eventos discretos: mandan dirección verdadera y no los deltas.
        assert_eq!(lineas_evento_rueda(&mut a, true, GDK_SCROLL_UP, false, 0.0, 16.0), 3);
        assert_eq!(lineas_evento_rueda(&mut a, true, GDK_SCROLL_DOWN, false, 0.0, 16.0), -3);
        // Sin ninguno de los dos datos, o con dirección horizontal, no se mueve.
        assert_eq!(lineas_evento_rueda(&mut a, false, GDK_SCROLL_UP, false, 0.0, 16.0), 0);
        assert_eq!(lineas_evento_rueda(&mut a, true, GDK_SCROLL_LEFT, false, 0.0, 16.0), 0);
    }

    #[test]
    fn acumulador_pequenos_deltas_y_cambio_de_signo() {
        // Deltas suaves pequeños hacia abajo se acumulan hasta completar una línea.
        let mut abajo = AcumuladorRueda::nuevo();
        assert_eq!(abajo.lineas(GDK_SCROLL_SMOOTH, 4.0, 16.0), 0);
        assert_eq!(abajo.lineas(GDK_SCROLL_SMOOTH, 4.0, 16.0), 0);
        assert_eq!(abajo.lineas(GDK_SCROLL_SMOOTH, 4.0, 16.0), 0);
        assert_eq!(abajo.lineas(GDK_SCROLL_SMOOTH, 4.0, 16.0), -1);

        // Cambio de signo con resto parcial grande: -31 px deja resto +15 tras una
        // línea arriba; al invertir no debe quedar bloqueado por esos 15 px.
        let mut rev = AcumuladorRueda::nuevo();
        assert_eq!(rev.lineas(GDK_SCROLL_SMOOTH, -31.0, 16.0), 1);
        assert_eq!(rev.lineas(GDK_SCROLL_SMOOTH, 10.0, 16.0), 0);
        assert_eq!(rev.lineas(GDK_SCROLL_SMOOTH, 10.0, 16.0), -1);
        // Y de nuevo arriba con resto parcial negativo: responde al completar celda.
        assert_eq!(rev.lineas(GDK_SCROLL_SMOOTH, -10.0, 16.0), 0);
        assert_eq!(rev.lineas(GDK_SCROLL_SMOOTH, -10.0, 16.0), 1);
    }

    #[test]
    fn scrollback_limites_y_retorno_exacto() {
        let alto = 16.0;
        let max = 500usize;
        let mut acc = AcumuladorRueda::nuevo();
        let mut pos = 0usize;

        // En la parte inferior, bajar no sale de 0.
        let l = lineas_evento_rueda(&mut acc, false, GDK_SCROLL_UP, true, 16.0, alto);
        assert_eq!(l, -1);
        pos = mover_scroll(pos, l as i64, max);
        assert_eq!(pos, 0);

        // Subir con deltas pequeños (-4 px × 16 = 4 líneas) y bajar en bloques
        // alternos, volviendo exactamente a la misma posición cada vez.
        for _ in 0..16 {
            let l = lineas_evento_rueda(&mut acc, false, GDK_SCROLL_UP, true, -4.0, alto);
            pos = mover_scroll(pos, l as i64, max);
        }
        assert_eq!(pos, 4);
        for _ in 0..4 {
            for _ in 0..4 {
                let l = lineas_evento_rueda(&mut acc, false, GDK_SCROLL_UP, true, 4.0, alto);
                pos = mover_scroll(pos, l as i64, max);
            }
            assert_eq!(pos, 3);
            for _ in 0..4 {
                let l = lineas_evento_rueda(&mut acc, false, GDK_SCROLL_UP, true, -4.0, alto);
                pos = mover_scroll(pos, l as i64, max);
            }
            assert_eq!(pos, 4);
        }
        // Bajar hasta el final devuelve exactamente el prompt (0).
        for _ in 0..16 {
            let l = lineas_evento_rueda(&mut acc, false, GDK_SCROLL_UP, true, 4.0, alto);
            pos = mover_scroll(pos, l as i64, max);
        }
        assert_eq!(pos, 0);
        // Límites superior e inferior explícitos.
        assert_eq!(mover_scroll(499, 10, max), max);
        assert_eq!(mover_scroll(1, -10, max), 0);
        assert_eq!(mover_scroll(10, -3, max), 7);
        assert_eq!(mover_scroll(10, 5, max), 15);
    }

    #[test]
    fn secuencias_sgr_64_y_65() {
        assert_eq!(codigo_boton_rueda(3), 64);
        assert_eq!(codigo_boton_rueda(-3), 65);
        assert_eq!(
            reporte_raton(codigo_boton_rueda(3), 1, 2, false, true, 0),
            b"\x1b[<64;1;2M"
        );
        assert_eq!(
            reporte_raton(codigo_boton_rueda(-3), 1, 2, false, true, 0),
            b"\x1b[<65;1;2M"
        );
    }

    #[test]
    fn rueda_fisica_en_unidades_gdk_no_en_pixeles() {
        // Una muesca de rueda física/Wayland llega como delta_y ≈ ±1.5 unidades de
        // scroll (no píxeles). Con UNIDAD_RUEDA_LINEA debe dar 3 líneas como el
        // evento discreto, no exigir ~alto_celda eventos.
        let mut a = AcumuladorRueda::nuevo();
        assert_eq!(lineas_evento_rueda(&mut a, false, GDK_SCROLL_UP, true, 1.5, UNIDAD_RUEDA_LINEA), -3);
        assert_eq!(lineas_evento_rueda(&mut a, false, GDK_SCROLL_UP, true, -1.5, UNIDAD_RUEDA_LINEA), 3);
        // Deltas pequeños fraccionarios: 0.1 acumula hasta 0.5 = 1 línea, en ambos sentidos.
        let mut b = AcumuladorRueda::nuevo();
        for _ in 0..4 {
            assert_eq!(lineas_evento_rueda(&mut b, false, GDK_SCROLL_UP, true, -0.1, UNIDAD_RUEDA_LINEA), 0);
        }
        assert_eq!(lineas_evento_rueda(&mut b, false, GDK_SCROLL_UP, true, -0.1, UNIDAD_RUEDA_LINEA), 1);
        for _ in 0..4 {
            assert_eq!(lineas_evento_rueda(&mut b, false, GDK_SCROLL_UP, true, 0.1, UNIDAD_RUEDA_LINEA), 0);
        }
        assert_eq!(lineas_evento_rueda(&mut b, false, GDK_SCROLL_UP, true, 0.1, UNIDAD_RUEDA_LINEA), -1);
        // Cambio de dirección con resto parcial: no se queda frenado por el resto.
        let mut c = AcumuladorRueda::nuevo();
        assert_eq!(c.lineas(GDK_SCROLL_SMOOTH, -0.3, UNIDAD_RUEDA_LINEA), 0);
        assert_eq!(c.lineas(GDK_SCROLL_SMOOTH, 0.5, UNIDAD_RUEDA_LINEA), -1);
        assert_eq!(c.lineas(GDK_SCROLL_SMOOTH, -1.5, UNIDAD_RUEDA_LINEA), 3);
    }
}
