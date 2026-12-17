//! Selección de texto, coordenadas de ratón y transformación de pegado.
//!
//! Las posiciones son `(línea absoluta, columna)` como en `mac.rs`/`app.rs`: la línea
//! absoluta incluye el historial (`sb_base + índice`). Las funciones son puras para
//! probarlas sin ventana; el hilo gráfico las usa con el mutex del VT ya tomado.

use super::dibujo::PAD;
use crate::vt::Term;

pub type Pos = (u64, usize);

pub fn ordenar(a: Pos, b: Pos) -> (Pos, Pos) {
    if a <= b { (a, b) } else { (b, a) }
}

/// Convierte dos celdas (ancla y foco, inclusivas) en un rango `[inicio, fin)` de
/// límites de celda para resaltar/copiar. La columna final es exclusiva (+1).
pub fn seleccion_de_celdas(ancla: Pos, foco: Pos) -> (Pos, Pos) {
    let (a, b) = ordenar(ancla, foco);
    ((a.0, a.1), (b.0, b.1.saturating_add(1)))
}

/// Columna de celda (0..cols-1) bajo un píxel: selección por celda, incluyendo la
/// celda pulsada al arrastrar.
fn columna_desde_pixel(x: f64, cw: f64, cols: usize) -> usize {
    if cw <= 0.0 || cols == 0 {
        return 0;
    }
    (((x - PAD) / cw).floor().max(0.0) as usize).min(cols - 1)
}

/// Si la columna cae en la mitad derecha de un carácter ancho, el ancla debe ser la
/// celda izquierda que contiene el carácter (la mitad derecha tiene `wide == 2`).
fn ajustar_ancho_inicio(term: &Term, p: Pos) -> Pos {
    if let Some(row) = term.line((p.0.saturating_sub(term.sb_base)) as usize) {
        if row.get(p.1).is_some_and(|c| c.wide == 2) && p.1 > 0 {
            return (p.0, p.1 - 1);
        }
    }
    p
}

/// Celda (línea absoluta, columna) bajo un píxel de la vista con `scroll` líneas
/// subidas en el historial. Fuera de la rejilla se acota a la primera/última celda.
pub fn pos_desde_pixel(
    term: &Term,
    scroll: usize,
    x: f64,
    y: f64,
    cw: f64,
    ch: f64,
    cols: usize,
    rows: usize,
) -> Pos {
    if cols == 0 || rows == 0 || cw <= 0.0 || ch <= 0.0 {
        return (term.sb_base, 0);
    }
    let fila = (((y - PAD) / ch).floor().max(0.0) as usize).min(rows - 1);
    let col = columna_desde_pixel(x, cw, cols);
    let top = term.scrollback.len().saturating_sub(scroll.min(term.scrollback.len()));
    let abs = term.sb_base + (top + fila) as u64;
    ajustar_ancho_inicio(term, (abs, col))
}

/// Palabra bajo una celda: letras/dígitos Unicode y caracteres de rutas/URLs. Un
/// doble ancho se trata como un único carácter. Devuelve [inicio, fin) absolutos.
pub fn palabra_en(term: &Term, p: Pos) -> Option<(Pos, Pos)> {
    let li = p.0.checked_sub(term.sb_base)? as usize;
    let row = term.line(li)?;
    if row.is_empty() {
        return None;
    }
    let mut col = p.1.min(row.len() - 1);
    if row.get(col).is_some_and(|c| c.wide == 2) && col > 0 {
        col -= 1;
    }
    let es_palabra = |i: usize| {
        row.get(i).is_some_and(|c| c.wide != 2 && (c.ch.is_alphanumeric() || "\\/.:-_~@%+=#".contains(c.ch)))
    };
    if !es_palabra(col) {
        return None;
    }
    let mut a = col;
    loop {
        if a == 0 {
            break;
        }
        let prev = if a >= 2 && row.get(a - 1).is_some_and(|c| c.wide == 2) { a - 2 } else { a - 1 };
        if es_palabra(prev) {
            a = prev;
        } else {
            break;
        }
    }
    let mut b = col;
    loop {
        let mut siguiente = b + 1;
        if siguiente < row.len() && row[siguiente].wide == 2 {
            siguiente += 1;
        }
        if siguiente < row.len() && es_palabra(siguiente) {
            b = siguiente;
        } else {
            break;
        }
    }
    let mut fin = b + 1;
    while fin > a && row.get(fin - 1).is_some_and(|c| c.wide != 2 && matches!(c.ch, '.' | ':' | ',')) {
        fin -= 1;
    }
    Some(((p.0, a), (p.0, fin)))
}

/// Línea completa para triple clic (columnas 0..cols).
pub fn linea_en(term: &Term, p: Pos) -> Option<(Pos, Pos)> {
    let li = p.0.checked_sub(term.sb_base)? as usize;
    term.line(li)?;
    Some(((p.0, 0), (p.0, term.cols)))
}

/// Texto seleccionado con saltos `\n` (no `\r\n`), conservando espacios interiores.
pub fn texto(term: &Term, sel: (Pos, Pos)) -> Option<String> {
    let (mut a, b) = ordenar(sel.0, sel.1);
    if a == b {
        return None;
    }
    // Si el inicio cae en la mitad derecha de un carácter ancho, incluir el carácter.
    let row = term.line(a.0.saturating_sub(term.sb_base) as usize);
    if let Some(row) = row {
        if row.get(a.1).is_some_and(|c| c.wide == 2) && a.1 > 0 {
            a.1 -= 1;
        }
    }
    let idx = |p: Pos| (p.0.saturating_sub(term.sb_base) as usize, p.1);
    let (a, b) = (idx(a), idx(b));
    if a > b {
        return None;
    }
    let out = term.text_range(a, b).replace("\r\n", "\n");
    (!out.is_empty()).then_some(out)
}

/// Columnas `[inicio, fin)` que deben resaltarse en una fila visible de la vista.
/// `linea_abs` es la línea absoluta de esa fila; el fin de línea de una selección
/// multilínea cubre toda la fila (incluidos espacios).
pub fn seleccion_visible(sel: (Pos, Pos), linea_abs: u64, columnas: usize) -> Option<(usize, usize)> {
    let (a, b) = ordenar(sel.0, sel.1);
    if a == b || linea_abs < a.0 || linea_abs > b.0 {
        return None;
    }
    let inicio = if linea_abs == a.0 { a.1 } else { 0 };
    let fin = if linea_abs == b.0 { b.1 } else { columnas };
    let fin = fin.min(columnas);
    (fin > inicio).then_some((inicio, fin))
}

/// Texto que se envía al PTY al pegar. Convierte CRLF/CR/LF a `\r` como Windows/macOS
/// y envuelve con bracketed paste si el programa lo pidió. No trunca ni modifica el
/// contenido interior (espacios, Unicode, líneas vacías).
pub fn texto_a_pegar(texto: &str, bracketed: bool) -> Vec<u8> {
    let normalizado = texto.replace("\r\n", "\r").replace('\n', "\r");
    if bracketed {
        let mut out = Vec::with_capacity(normalizado.len() + 12);
        out.extend_from_slice(b"\x1b[200~");
        out.extend_from_slice(normalizado.as_bytes());
        out.extend_from_slice(b"\x1b[201~");
        out
    } else {
        normalizado.into_bytes()
    }
}

/// Rectángulos del menú contextual (Copiar, Pegar) en píxeles del widget.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MenuCtx {
    pub x: f64,
    pub y: f64,
    pub ancho: f64,
    pub alto_fila: f64,
}

pub const MENU_ANCHO: f64 = 150.0;
pub const MENU_FILA: f64 = 28.0;

impl MenuCtx {
    pub fn nuevo(x: f64, y: f64, ancho_widget: f64, alto_widget: f64) -> Self {
        let ancho = MENU_ANCHO;
        let alto = MENU_FILA * 2.0;
        let x = x.max(0.0).min((ancho_widget - ancho).max(0.0));
        let y = y.max(0.0).min((alto_widget - alto).max(0.0));
        Self { x, y, ancho, alto_fila: MENU_FILA }
    }

    pub fn dentro(&self, x: f64, y: f64) -> bool {
        x >= self.x && x < self.x + self.ancho && y >= self.y && y < self.y + self.alto_fila * 2.0
    }

    pub fn copiar(&self, x: f64, y: f64) -> bool {
        self.dentro(x, y) && y < self.y + self.alto_fila
    }

    pub fn pegar(&self, x: f64, y: f64) -> bool {
        self.dentro(x, y) && y >= self.y + self.alto_fila
    }

    pub fn rect_fila(&self, indice: usize) -> (f64, f64, f64, f64) {
        (self.x, self.y + indice as f64 * self.alto_fila, self.ancho, self.alto_fila)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vt::Term;

    fn termino() -> Term {
        let mut t = Term::new(30, 4);
        t.feed("hola mundo 中b fin\r\nlinea dos con espacios   \r\nTERCERA\r\nfinal".as_bytes());
        t
    }

    #[test]
    fn posiciones_y_bordes() {
        let t = termino();
        let p = pos_desde_pixel(&t, 0, PAD + 4.0, PAD + 1.0, 10.0, 20.0, 30, 4);
        assert_eq!(p, (t.sb_base, 0));
        let p = pos_desde_pixel(&t, 0, PAD + 10.0 * 3.0 + 1.0, PAD + 20.0 + 1.0, 10.0, 20.0, 30, 4);
        assert_eq!(p, (t.sb_base + 1, 3));
        let p = pos_desde_pixel(&t, 0, -100.0, -100.0, 10.0, 20.0, 30, 4);
        assert_eq!(p, (t.sb_base, 0));
    }

    #[test]
    fn seleccion_multilinea_y_espacios() {
        let t = termino();
        let sel = ((t.sb_base, 5), (t.sb_base + 1, 5));
        assert_eq!(texto(&t, sel).unwrap(), "mundo 中b fin\nlinea");
        let invertida = ((t.sb_base + 1, 5), (t.sb_base, 5));
        assert_eq!(texto(&t, invertida).unwrap(), "mundo 中b fin\nlinea");
        assert!(texto(&t, ((t.sb_base, 2), (t.sb_base, 2))).is_none());
        // Espacios interiores se conservan; los espacios finales vacíos de la fila se
        // recortan como en el resto de Lucqa.
        let fila2 = texto(&t, ((t.sb_base + 1, 0), (t.sb_base + 1, 22))).unwrap();
        assert_eq!(fila2, "linea dos con espacios");
    }

    #[test]
    fn palabra_unicode_y_linea() {
        let mut t = Term::new(24, 2);
        t.feed("hola 中文 fin\r\n/ruta/archivo.txt\r\n".as_bytes());
        let sb = t.sb_base;
        let (a, b) = palabra_en(&t, (sb, 3)).unwrap();
        assert_eq!((a, b), ((sb, 0), (sb, 4)));
        // Palabra con CJK de doble ancho: desde la primera o la segunda mitad incluye
        // el carácter completo, sin perderlo ni duplicar la celda de continuación.
        let (a1, b1) = palabra_en(&t, (sb, 5)).unwrap();
        let (a2, b2) = palabra_en(&t, (sb, 6)).unwrap();
        assert_eq!((a1, b1), (a2, b2));
        assert_eq!(texto(&t, (a1, b1)).unwrap(), "中文");
        let (ra, rb) = palabra_en(&t, (sb + 1, 12)).unwrap();
        assert_eq!(texto(&t, (ra, rb)).unwrap(), "/ruta/archivo.txt");
        let linea = linea_en(&t, (sb + 1, 4)).unwrap();
        assert_eq!(linea, ((sb + 1, 0), (sb + 1, 24)));
        assert_eq!(texto(&t, linea).unwrap(), "/ruta/archivo.txt");
    }

    #[test]
    fn seleccion_sobre_scrollback_y_resaltado() {
        let mut t = Term::new(8, 2);
        t.feed(b"uno\r\ndos\r\ntres\r\ncuatro\r\n");
        // El historial tiene líneas anteriores a la pantalla; la vista con scroll=2
        // enseña dos líneas más arriba.
        let sb = t.scrollback.len();
        assert!(sb >= 2);
        let sel = ((t.sb_base + (sb - 2) as u64, 0), (t.sb_base + (sb - 1) as u64, 3));
        let txt = texto(&t, sel).unwrap();
        assert!(txt.contains("dos") && txt.contains("tre"));
        let p = pos_desde_pixel(&t, 2, PAD + 1.0, PAD + 1.0, 10.0, 20.0, 8, 2);
        assert_eq!(p.0, t.sb_base + (sb - 2) as u64);
        let linea_abs = t.sb_base + (sb - 2) as u64;
        assert_eq!(seleccion_visible(sel, linea_abs, 8), Some((0, 8)));
        assert_eq!(seleccion_visible(sel, linea_abs + 1, 8), Some((0, 3)));
        assert_eq!(seleccion_visible(sel, linea_abs + 2, 8), None);
    }

    #[test]
    fn pegado_multilinea_y_bracketed() {
        assert_eq!(texto_a_pegar("uno\ndos", false), b"uno\rdos");
        assert_eq!(texto_a_pegar("uno\r\ndos\r", false), b"uno\rdos\r");
        assert_eq!(texto_a_pegar("  ñ中  \n\nfin", false), "  ñ中  \r\rfin".as_bytes());
        let br = texto_a_pegar("a\nb", true);
        assert!(br.starts_with(b"\x1b[200~"));
        assert!(br.ends_with(b"\x1b[201~"));
        assert_eq!(&br[6..br.len() - 6], b"a\rb");
        // Texto grande: se conserva íntegro (sin recortes).
        let grande = "x".repeat(300_000);
        let out = texto_a_pegar(&grande, true);
        assert_eq!(out.len(), 300_000 + 12);
    }

    #[test]
    fn seleccion_de_celdas_inclusiva_y_ancho() {
        assert_eq!(seleccion_de_celdas((2, 1), (2, 4)), ((2, 1), (2, 5)));
        assert_eq!(seleccion_de_celdas((2, 4), (2, 1)), ((2, 1), (2, 5)));
        assert_eq!(seleccion_de_celdas((3, 2), (7, 0)), ((3, 2), (7, 1)));
        // Un clic en la segunda mitad de un CJK se ancla a su primera celda.
        let mut t = Term::new(8, 2);
        t.feed("中".as_bytes());
        let p = pos_desde_pixel(&t, 0, PAD + 10.6 * 1.2, PAD + 5.0, 10.6, 24.0, 8, 2);
        assert_eq!(p, (t.sb_base, 0));
        assert_eq!(seleccion_de_celdas(p, p), ((t.sb_base, 0), (t.sb_base, 1)));
        assert_eq!(texto(&t, seleccion_de_celdas(p, p)).unwrap(), "中");
    }

    #[test]
    fn menu_contextual_geometria() {
        let m = MenuCtx::nuevo(1000.0, 700.0, 400.0, 300.0);
        assert!(m.dentro(m.x, m.y));
        assert!(m.copiar(m.x + 5.0, m.y + 5.0));
        assert!(!m.copiar(m.x + 5.0, m.y + MENU_FILA + 5.0));
        assert!(m.pegar(m.x + 5.0, m.y + MENU_FILA + 5.0));
        assert!(!m.dentro(m.x - 1.0, m.y));
        let r = m.rect_fila(1);
        assert_eq!((r.1, r.3), (m.y + MENU_FILA, MENU_FILA));
    }
}
