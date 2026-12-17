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

/// Líneas de scrollback que produce un evento de rueda.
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
}
