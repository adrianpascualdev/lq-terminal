//! Selección de texto, coordenadas de ratón y transformación de pegado.
//!
//! Las posiciones son `(línea absoluta, columna)` como en `mac.rs`/`app.rs`: la línea
//! absoluta incluye el historial (`sb_base + índice`). Las funciones son puras para
//! probarlas sin ventana; el hilo gráfico las usa con el mutex del VT ya tomado.

use super::dibujo::PAD;
use crate::glyphs::{icon_index, is_powerline};
use crate::vt::Term;

pub type Pos = (u64, usize);

/// Glifos decorativos que no forman parte de un nombre de archivo/ruta: iconos
/// Nerd Font (áreas de uso privado), iconos propios de Lucqa y separadores
/// powerline. Se usan como separadores en la selección inteligente, pero una
/// selección manual por arrastre los conserva porque la extracción no los filtra.
pub fn glifo_decorativo(c: char) -> bool {
    let u = c as u32;
    icon_index(c).is_some()
        || is_powerline(c)
        || matches!(
            u,
            0xE000..=0xF8FF      // Private Use Area (Nerd Fonts, powerline, etc.)
                | 0xF0000..=0xFFFFD // Supplementary Private Use Area-A
                | 0x100000..=0x10FFFD // Supplementary Private Use Area-B
        )
}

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
        row.get(i).is_some_and(|c| {
            c.wide != 2
                && !glifo_decorativo(c.ch)
                && (c.ch.is_alphanumeric() || "\\/.:-_~@%+=#".contains(c.ch))
        })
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
    // `ls -F`/eza añaden indicadores de clasificación al final: dir `/`, enlace `@`,
    // socket `=`, ejecutable `*`, fifo `|`. Los que pueden aparecer dentro de la
    // palabra (`/`, `@`, `=`) solo se recortan si están al final; los internos
    // (rutas, `archivo_config`, `user@host`, `clave=valor`) se conservan.
    while fin > a + 1 {
        let Some(ultimo) = row.get(fin - 1).map(|c| c.ch) else { break };
        if matches!(ultimo, '/' | '@' | '=') {
            fin -= 1;
        } else {
            break;
        }
    }
    // Puntuación final de frase (`archivo.txt.`): se recorta salvo que el token sea
    // una ruta de puntos legítima (`.`, `..`, `...`).
    let solo_puntos = (a..fin).all(|i| row.get(i).is_some_and(|c| c.ch == '.'));
    if !solo_puntos {
        while fin > a + 1 && row.get(fin - 1).is_some_and(|c| c.wide != 2 && matches!(c.ch, '.' | ':' | ',')) {
            fin -= 1;
        }
    }
    if fin <= a {
        return None;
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
/// No filtra glifos decorativos: es la base para la copia literal/manual y para la
/// transformación inteligente de nombres.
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
    let out: String = term
        .text_range(a, b)
        .replace("\r\n", "\n")
        .chars()
        .filter(|c| *c == '\n' || !c.is_control())
        .collect();
    (!out.is_empty()).then_some(out)
}

/// Limpia una línea seleccionada para copiar un nombre de archivo/carpeta: si la
/// línea empieza (tras espacios iniciales opcionales) por uno o más glifos
/// decorativos, elimina esos glifos y los espacios de separación posteriores.
/// Conserva los espacios internos del nombre. Si la línea no empieza por un glifo
/// decorativo no se toca (no se eliminan espacios ni Unicode legítimos).
fn limpiar_linea_inteligente(linea: &str) -> String {
    let mut ws = 0usize;
    while ws < linea.len() {
        let Some(c) = linea[ws..].chars().next() else { break };
        if c == ' ' || c == '\t' {
            ws += c.len_utf8();
        } else {
            break;
        }
    }
    let Some(primero) = linea[ws..].chars().next() else {
        return linea.to_string();
    };
    if !glifo_decorativo(primero) {
        return linea.to_string();
    }
    let mut pos = ws;
    while pos < linea.len() {
        let Some(c) = linea[pos..].chars().next() else { break };
        if glifo_decorativo(c) || c == ' ' || c == '\t' {
            pos += c.len_utf8();
        } else {
            break;
        }
    }
    let mut contenido = &linea[pos..];
    // Indicadores de clasificación de `ls -F`/eza al final de una entrada con icono.
    // Solo se recortan si queda nombre antes; no se toca el interior de rutas.
    while let Some(c) = contenido.chars().next_back() {
        let resto_len = contenido.len() - c.len_utf8();
        if matches!(c, '/' | '*' | '@' | '=' | '|') && resto_len > 0 {
            contenido = &contenido[..resto_len];
        } else {
            break;
        }
    }
    contenido.to_string()
}

/// Limpieza para selección inteligente (Ctrl+Shift+C, PRIMARY y menú «Copiar»):
/// elimina iconos decorativos iniciales y sus espacios de separación, línea a
/// línea. Los iconos internos o seleccionados sin ser prefijo se conservan; para
/// copiar el texto literal completo está el menú «Copiar literal».
pub fn limpiar_para_copiar(texto: &str) -> String {
    texto
        .split('\n')
        .map(limpiar_linea_inteligente)
        .collect::<Vec<_>>()
        .join("\n")
}

/// Texto de una selección aplicando la limpieza inteligente de nombres.
pub fn texto_inteligente(term: &Term, sel: (Pos, Pos)) -> Option<String> {
    let mut bruto = texto(term, sel)?;
    let (inicio, _) = ordenar(sel.0, sel.1);
    if bruto.starts_with([' ', '\t']) && hay_icono_antes(term, inicio) {
        bruto = bruto.trim_start_matches(|c| c == ' ' || c == '\t').to_string();
    }
    let limpio = limpiar_para_copiar(&bruto);
    (!limpio.is_empty()).then_some(limpio)
}

/// ¿La selección empieza en los espacios de separación que siguen a un icono
/// decorativo no incluido en la selección? En ese caso también se limpian.
fn hay_icono_antes(term: &Term, inicio: Pos) -> bool {
    let Some(row) = term.line(inicio.0.saturating_sub(term.sb_base) as usize) else {
        return false;
    };
    let mut i = inicio.1;
    while i > 0 {
        i -= 1;
        let Some(c) = row.get(i) else { break };
        if c.ch == ' ' || c.ch == '\t' {
            continue;
        }
        return glifo_decorativo(c.ch);
    }
    false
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
pub const MENU_FILAS: usize = 3;

impl MenuCtx {
    pub fn nuevo(x: f64, y: f64, ancho_widget: f64, alto_widget: f64) -> Self {
        let ancho = MENU_ANCHO;
        let alto = MENU_FILA * MENU_FILAS as f64;
        let x = x.max(0.0).min((ancho_widget - ancho).max(0.0));
        let y = y.max(0.0).min((alto_widget - alto).max(0.0));
        Self { x, y, ancho, alto_fila: MENU_FILA }
    }

    pub fn dentro(&self, x: f64, y: f64) -> bool {
        x >= self.x && x < self.x + self.ancho && y >= self.y && y < self.y + self.alto_fila * MENU_FILAS as f64
    }

    pub fn copiar(&self, x: f64, y: f64) -> bool {
        self.dentro(x, y) && y < self.y + self.alto_fila
    }

    pub fn pegar(&self, x: f64, y: f64) -> bool {
        self.dentro(x, y) && y >= self.y + self.alto_fila && y < self.y + self.alto_fila * 2.0
    }

    pub fn copiar_literal(&self, x: f64, y: f64) -> bool {
        self.dentro(x, y) && y >= self.y + self.alto_fila * 2.0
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

    fn palabra_en_fila(term: &Term, fila: usize, col: usize) -> Option<String> {
        let p = (term.sb_base + fila as u64, col);
        let sel = palabra_en(term, p)?;
        texto(term, sel)
    }

    #[test]
    fn glifos_nerd_fonts_son_separadores_no_parte_de_la_palabra() {
        assert!(glifo_decorativo('\u{E5FF}'));
        assert!(glifo_decorativo('\u{F48A}'));
        assert!(glifo_decorativo('\u{F08DE}'));
        assert!(glifo_decorativo('\u{E0B0}'));
        assert!(!glifo_decorativo('C'));
        assert!(!glifo_decorativo('.'));
        assert!(!glifo_decorativo('中'));

        let mut t = Term::new(80, 16);
        let lineas = [
            "\u{E5FF} src/main.rs",
            "\u{F48A} README.md",
            "\u{E68B} Cargo.toml",
            "\u{F02D} .gitignore",
            "\u{F08DE} archivo-test.rs",
            "\u{E5FF} archivo_config.json",
            "\u{E5FF} configuración.json",
            "\u{F48A}Cargo.toml",
            "\u{E5FF}   src/main.rs",
            "\u{E5FF} 中文.txt",
        ];
        t.feed((lineas.join("\r\n")).as_bytes());
        let esperado = [
            "src/main.rs",
            "README.md",
            "Cargo.toml",
            ".gitignore",
            "archivo-test.rs",
            "archivo_config.json",
            "configuración.json",
            "Cargo.toml",
            "src/main.rs",
            "中文.txt",
        ];
        for (fila, esperado) in esperado.iter().enumerate() {
            let col = if fila == 7 { 5 } else { 4 };
            let got = palabra_en_fila(&t, fila, col).expect("palabra");
            assert_eq!(got, *esperado, "fila {fila}");
            assert!(!got.chars().any(glifo_decorativo), "icono decorativo copiado en fila {fila}: {got:?}");
            assert!(!got.starts_with(' ') && !got.ends_with(' '), "espacios exteriores en fila {fila}: {got:?}");
        }
    }

    #[test]
    fn indicadores_de_clasificacion_de_ls_se_distinguen() {
        let mut t = Term::new(80, 16);
        let lineas = [
            "\u{E5FF} mi-proyecto/",
            "\u{E5FF} README.md*",
            "\u{E5FF} enlace@",
            "\u{E5FF} socket=",
            "\u{E5FF} src/main.rs",
            "\u{E5FF} ~/Projects/lq-terminal",
            "\u{E5FF} archivo_config.json",
            "\u{F48A} archive.tar.gz",
            "\u{E5FF} usuario@host",
            "\u{E5FF} clave=valor",
            "\u{E5FF} .gitignore",
            "\u{E5FF} ..",
        ];
        t.feed((lineas.join("\r\n")).as_bytes());
        let esperado = [
            "mi-proyecto",
            "README.md",
            "enlace",
            "socket",
            "src/main.rs",
            "~/Projects/lq-terminal",
            "archivo_config.json",
            "archive.tar.gz",
            "usuario@host",
            "clave=valor",
            ".gitignore",
            "..",
        ];
        for (fila, esperado) in esperado.iter().enumerate() {
            let col = if fila == 11 { 2 } else { 4 };
            let got = palabra_en_fila(&t, fila, col).expect("palabra");
            assert_eq!(got, *esperado, "fila {fila}");
        }
    }

    #[test]
    fn seleccion_manual_conserva_iconos_y_ansi_no_se_copia() {
        // Selección manual deliberada de icono + nombre: no se elimina el icono.
        let mut t = Term::new(40, 4);
        t.feed("\u{1b}[1;33m\u{F48A}Cargo.toml\u{1b}[0m\r\n\u{E5FF} README.md\r\n".as_bytes());
        let sb = t.sb_base;
        // Icono U+F48A + "Cargo.toml" = 11 celdas.
        let sel = ((sb, 0), (sb, 11));
        let txt = texto(&t, sel).unwrap();
        assert_eq!(txt, "\u{F48A}Cargo.toml");
        assert!(txt.chars().any(glifo_decorativo));

        // Selección manual de otra fila con espacio e icono también conserva ambos.
        let sel2 = ((sb + 1, 0), (sb + 1, 11));
        let txt2 = texto(&t, sel2).unwrap();
        assert_eq!(txt2, "\u{E5FF} README.md");

        // Doble clic en el nombre no copia el icono ni espacios exteriores.
        let mut t2 = Term::new(80, 8);
        t2.feed("\u{1b}[38;2;122;162;247m\u{E5FF}   src/main.rs\u{1b}[0m\r\n\u{1b}[1;32m\u{F48A} configuración.json\u{1b}[0m\r\n".as_bytes());
        let got = palabra_en_fila(&t2, 0, 7).unwrap();
        assert_eq!(got, "src/main.rs");
        let got2 = palabra_en_fila(&t2, 1, 4).unwrap();
        assert_eq!(got2, "configuración.json");
        // Nada de secuencias ANSI ni controles en el texto copiado.
        for s in [txt, txt2, got, got2] {
            assert!(s.chars().all(|c| c == '\n' || !c.is_control()), "control/ANSI filtrado: {s:?}");
            assert!(!s.contains('\u{1b}'));
        }

        // Multilínea: el salto se conserva y, al ser selección manual, el icono de la
        // línea final también se conserva (no hay filtrado global de glifos).
        let mut t3 = Term::new(40, 4);
        t3.feed("\u{E5FF} uno.txt\r\n\u{E5FF} dos.txt\r\n".as_bytes());
        let sb3 = t3.sb_base;
        let sel3 = ((sb3, 2), (sb3 + 1, 9));
        assert_eq!(texto(&t3, sel3).unwrap(), "uno.txt\n\u{E5FF} dos.txt");
    }

    #[test]
    fn ejemplo_real_eza_carpeta_al_copiar_inteligente() {
        // Caso exacto comunicado: copiar una carpeta de eza y pegar «cd …».
        let limpio = limpiar_para_copiar("\u{E5FF} tools");
        assert_eq!(limpio, "tools");
        assert_eq!(format!("cd {limpio}"), "cd tools");
        assert_eq!(limpiar_para_copiar("\u{E5FF}   tools"), "tools");
        assert_eq!(limpiar_para_copiar("\u{E5FF}\u{F115}  tools"), "tools");
        // Espacios internos del nombre y Unicode legítimo se conservan.
        assert_eq!(limpiar_para_copiar("\u{E5FF} mi archivo.txt"), "mi archivo.txt");
        assert_eq!(limpiar_para_copiar("\u{E5FF} configuración.json"), "configuración.json");
        // Varias entradas de eza seleccionadas: se limpia cada prefijo y se conservan
        // los saltos de línea.
        assert_eq!(
            limpiar_para_copiar("\u{E5FF} tools/\n\u{E5FF} src/main.rs"),
            "tools\nsrc/main.rs"
        );
        // Un icono en medio del texto o espacios sin icono inicial no se eliminan.
        assert_eq!(limpiar_para_copiar("uno \u{E5FF} dos"), "uno \u{E5FF} dos");
        assert_eq!(limpiar_para_copiar("  tools"), "  tools");
    }

    #[test]
    fn arrastre_y_doble_clic_comparten_limpieza_y_literal_se_conserva() {
        let mut t = Term::new(60, 4);
        t.feed("\u{E5FF} tools\r\n\u{E5FF} mi archivo.txt\r\n".as_bytes());
        let sb = t.sb_base;
        // Arrastre manual de toda la entrada (incluido icono y separación).
        let arrastre = ((sb, 0), (sb, 7));
        assert_eq!(texto(&t, arrastre).unwrap(), "\u{E5FF} tools");
        assert_eq!(texto_inteligente(&t, arrastre).unwrap(), "tools");
        // Doble clic sobre el nombre produce el mismo resultado limpio.
        let (a, b) = palabra_en(&t, (sb, 4)).unwrap();
        assert_eq!(texto(&t, (a, b)).unwrap(), "tools");
        assert_eq!(texto_inteligente(&t, (a, b)).unwrap(), "tools");
        // Nombre con espacio interno: el arrastre de la entrada conserva el espacio.
        let arrastre2 = ((sb + 1, 0), (sb + 1, 16));
        assert_eq!(texto(&t, arrastre2).unwrap(), "\u{E5FF} mi archivo.txt");
        assert_eq!(texto_inteligente(&t, arrastre2).unwrap(), "mi archivo.txt");
        // Arrastre que empieza en la separación posterior al icono (sin incluir el
        // icono): también se limpian los espacios de separación exteriores.
        let tras_icono = ((sb, 1), (sb, 7));
        assert_eq!(texto(&t, tras_icono).unwrap(), " tools");
        assert_eq!(texto_inteligente(&t, tras_icono).unwrap(), "tools");
        // La copia literal sigue teniendo el icono y la separación original.
        assert_eq!(texto(&t, arrastre).unwrap(), "\u{E5FF} tools");
    }

    #[test]
    fn menu_contextual_tiene_copiar_literal() {
        let m = MenuCtx::nuevo(100.0, 100.0, 400.0, 300.0);
        assert!(m.copiar(m.x + 5.0, m.y + 5.0));
        assert!(m.pegar(m.x + 5.0, m.y + MENU_FILA + 5.0));
        assert!(m.copiar_literal(m.x + 5.0, m.y + MENU_FILA * 2.0 + 5.0));
        assert!(!m.copiar_literal(m.x + 5.0, m.y + MENU_FILA + 5.0));
        assert!(m.dentro(m.x + 5.0, m.y + MENU_FILA * 3.0 - 1.0));
        assert!(!m.dentro(m.x + 5.0, m.y + MENU_FILA * 3.0 + 1.0));
    }
}
