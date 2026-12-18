//! Dibujo de la terminal con Cairo y Pango: paleta ANSI/256/truecolor, fondo,
//! rejilla de celdas, cursor, iconos PNG y separadores powerline.
//!
//! La captura de la vista clona solo las filas visibles antes de dibujar; así el hilo
//! lector no queda bloqueado por el renderizado. Las columnas se colocan con la
//! métrica fija de la celda, nunca acumulando el ancho que devuelve Pango por glifo.

use super::ffi::*;
use super::fuentes::Fuentes;
use crate::glyphs::{icon_index, is_powerline};
use crate::vt::{Attr, Cell, Color, Term, BOLD, DIM, INVERSE, ITALIC, UNDER};
use std::collections::HashMap;

pub const BG: u32 = 0x16161E;
pub const FG: u32 = 0xC8D0F0;
pub const CURSOR: u32 = 0xE8B86C;
pub const SELECCION_BG: u32 = 0x3B4E7A;
pub const MENU_BG: u32 = 0x24283B;
pub const MENU_BORDE: u32 = 0x7AA2F7;
pub const MENU_TEXTO: u32 = 0xE0E6FF;
pub const MENU_TEXTO_INACTIVO: u32 = 0x565F89;
pub const ANSI: [u32; 16] = [
    0x1F2030, 0xF7768E, 0x9ECE6A, 0xE0AF68, 0x7AA2F7, 0xBB9AF7, 0x7DCFFF, 0xA9B1D6, //
    0x545C7E, 0xFF8FA3, 0xB5E07F, 0xF0C27F, 0x91B4FF, 0xCBB0FF, 0x9EDBFF, 0xE0E6FF,
];
pub const PAD: f64 = 6.0;
pub const MIN_COLS: usize = 20;
pub const MIN_ROWS: usize = 5;

include!(concat!(env!("OUT_DIR"), "/icon_pngs.rs"));

/// Color 0xRRGGBB de un índice de la paleta de 256.
pub fn color_paleta(i: u8) -> u32 {
    match i {
        0..=15 => ANSI[i as usize],
        16..=231 => {
            let i = i as u32 - 16;
            let nivel = |v: u32| if v == 0 { 0 } else { 55 + v * 40 };
            (nivel(i / 36) << 16) | (nivel((i / 6) % 6) << 8) | nivel(i % 6)
        }
        _ => {
            let g = 8 + (i as u32 - 232) * 10;
            (g << 16) | (g << 8) | g
        }
    }
}

pub fn resolver_color(c: Color, defecto: u32) -> u32 {
    match c {
        Color::Default => defecto,
        Color::Idx(i) => color_paleta(i),
        Color::Rgb(r, g, b) => (r as u32) << 16 | (g as u32) << 8 | b as u32,
    }
}

pub fn mezclar(a: u32, b: u32) -> u32 {
    let canal = |s: u32| ((((a >> s) & 0xFF) + ((b >> s) & 0xFF)) / 2) << s;
    canal(0) | canal(8) | canal(16)
}

/// Colores efectivos de primer plano y fondo de una celda (invierte y atenúa como el
/// resto de Lucqa).
pub fn colores_attr(attr: Attr) -> (u32, u32) {
    let mut fg = resolver_color(attr.fg, FG);
    let mut bg = resolver_color(attr.bg, BG);
    if attr.flags & INVERSE != 0 {
        std::mem::swap(&mut fg, &mut bg);
    }
    if attr.flags & DIM != 0 {
        fg = mezclar(fg, bg);
    }
    (fg, bg)
}

pub fn rgb(c: u32) -> (f64, f64, f64) {
    (((c >> 16) & 0xFF) as f64 / 255.0, ((c >> 8) & 0xFF) as f64 / 255.0, (c & 0xFF) as f64 / 255.0)
}

/// Dimensiones de la rejilla para el área de dibujo, respetando mínimos.
pub fn dimensiones_rejilla(ancho: f64, alto: f64, cw: f64, ch: f64) -> (usize, usize) {
    if cw <= 0.0 || ch <= 0.0 || !ancho.is_finite() || !alto.is_finite() {
        return (MIN_COLS, MIN_ROWS);
    }
    let cols = ((ancho - 2.0 * PAD) / cw).floor().max(0.0) as usize;
    let rows = ((alto - 2.0 * PAD) / ch).floor().max(0.0) as usize;
    (cols.max(MIN_COLS), rows.max(MIN_ROWS))
}

/// Celda de pantalla bajo un punto del widget (0-based, acotada a la rejilla).
pub fn celda_desde_pixel(x: f64, y: f64, cw: f64, ch: f64, cols: usize, rows: usize) -> (usize, usize) {
    if cw <= 0.0 || ch <= 0.0 || cols == 0 || rows == 0 {
        return (0, 0);
    }
    let col = ((x - PAD) / cw).floor().max(0.0) as usize;
    let fila = ((y - PAD) / ch).floor().max(0.0) as usize;
    (col.min(cols - 1), fila.min(rows - 1))
}

/// Columnas que ocupa una celda: 2 para la primera mitad de un ancho, 1 normal,
/// 0 para la segunda mitad (que no se dibuja por separado).
pub fn ancho_celda(wide: u8) -> usize {
    match wide {
        1 => 2,
        2 => 0,
        _ => 1,
    }
}

pub fn celda_dibujable(wide: u8) -> bool {
    wide != 2
}

fn celda_igual(a: &Cell, b: &Cell) -> bool {
    a.ch == b.ch && a.wide == b.wide && a.link == b.link && a.attr.fg == b.attr.fg && a.attr.bg == b.attr.bg && a.attr.flags == b.attr.flags
}

/// Rango inclusivo de filas que cambiaron entre dos vistas, o `None` si son iguales.
pub fn filas_cambiadas(prev: &[Vec<Cell>], cur: &[Vec<Cell>]) -> Option<(usize, usize)> {
    let mut rango: Option<(usize, usize)> = None;
    let n = prev.len().max(cur.len());
    for y in 0..n {
        let igual = match (prev.get(y), cur.get(y)) {
            (Some(a), Some(b)) => a.len() == b.len() && a.iter().zip(b).all(|(x, y)| celda_igual(x, y)),
            _ => false,
        };
        if !igual {
            rango = Some(match rango {
                Some((a, b)) => (a.min(y), b.max(y)),
                None => (y, y),
            });
        }
    }
    rango
}

/// Copia ligera de lo visible que usa el hilo principal para pintar sin mantener el
/// mutex del emulador VT durante las operaciones de Cairo/Pango.
pub struct Vista {
    pub filas: Vec<Vec<Cell>>,
    pub cols: usize,
    pub rows: usize,
    pub cursor_col: usize,
    pub cursor_row: usize,
    pub cursor_visible: bool,
    pub cursor_style: u8,
    pub enfocada: bool,
    pub scroll: usize,
    pub preedit: String,
    pub linea_arriba: u64,
    pub seleccion: Option<((u64, usize), (u64, usize))>,
}

pub fn capturar_vista(term: &Term, scroll: usize, enfocada: bool, preedit: String) -> Vista {
    capturar_vista_sel(term, scroll, enfocada, preedit, None)
}

pub fn capturar_vista_sel(
    term: &Term,
    scroll: usize,
    enfocada: bool,
    preedit: String,
    seleccion: Option<((u64, usize), (u64, usize))>,
) -> Vista {
    let scroll = scroll.min(term.scrollback.len());
    let top = term.scrollback.len() - scroll;
    let linea_arriba = term.sb_base + top as u64;
    let mut filas = Vec::with_capacity(term.rows);
    for y in 0..term.rows {
        filas.push(term.line(top + y).cloned().unwrap_or_default());
    }
    Vista {
        filas,
        cols: term.cols,
        rows: term.rows,
        cursor_col: term.cx,
        cursor_row: term.cy,
        cursor_visible: term.cursor_visible,
        cursor_style: term.cursor_style,
        enfocada,
        scroll,
        preedit,
        linea_arriba,
        seleccion: seleccion.map(|(a, b)| super::seleccion::ordenar(a, b)),
    }
}

/// Caché acotada de superficies de iconos: como máximo hay una entrada por PNG de
/// `ICON_PNGS`; los índices fuera de rango se ignoran.
pub struct Iconos {
    cache: HashMap<usize, SuperficieCairo>,
}

impl Iconos {
    pub fn nuevos() -> Self {
        Iconos { cache: HashMap::new() }
    }

    pub fn obtener(&mut self, indice: usize) -> Option<*mut CairoSurface> {
        if indice >= ICON_PNGS.len() {
            return None;
        }
        if !self.cache.contains_key(&indice) {
            let superficie = SuperficieCairo::desde_png(ICON_PNGS[indice])?;
            self.cache.insert(indice, superficie);
        }
        self.cache.get(&indice).map(|s| s.as_ptr())
    }

    pub fn entradas(&self) -> usize {
        self.cache.len()
    }
}

unsafe fn fijar_color(cr: *mut Cairo, color: u32) {
    let (r, g, b) = rgb(color);
    cairo_set_source_rgb(cr, r, g, b);
}

unsafe fn rellenar_rect(cr: *mut Cairo, x: f64, y: f64, ancho: f64, alto: f64, color: u32) {
    if ancho <= 0.0 || alto <= 0.0 {
        return;
    }
    fijar_color(cr, color);
    cairo_rectangle(cr, x, y, ancho, alto);
    cairo_fill(cr);
}

unsafe fn dibujar_icono(cr: *mut Cairo, superficie: *mut CairoSurface, x: f64, y: f64, lado: f64) {
    if superficie.is_null() || lado <= 0.0 {
        return;
    }
    let iw = cairo_image_surface_get_width(superficie);
    let ih = cairo_image_surface_get_height(superficie);
    if iw <= 0 || ih <= 0 {
        return;
    }
    cairo_save(cr);
    cairo_translate(cr, x, y);
    cairo_scale(cr, lado / iw as f64, lado / ih as f64);
    cairo_set_source_surface(cr, superficie, 0.0, 0.0);
    cairo_rectangle(cr, 0.0, 0.0, iw as f64, ih as f64);
    cairo_fill(cr);
    cairo_restore(cr);
}

unsafe fn dibujar_powerline(cr: *mut Cairo, c: char, x: f64, y: f64, w: f64, h: f64, color: u32) {
    fijar_color(cr, color);
    cairo_set_line_width(cr, (w / 8.0).max(1.0));
    cairo_new_path(cr);
    let triangulo = |cr: *mut Cairo, pts: [(f64, f64); 3], cerrar: bool| {
        cairo_move_to(cr, pts[0].0, pts[0].1);
        cairo_line_to(cr, pts[1].0, pts[1].1);
        cairo_line_to(cr, pts[2].0, pts[2].1);
        if cerrar {
            cairo_close_path(cr);
        }
    };
    let mid = y + h / 2.0;
    match c as u32 {
        0xE0B0 => triangulo(cr, [(x - 0.5, y), (x + w, mid), (x - 0.5, y + h)], true),
        0xE0B2 => triangulo(cr, [(x + w + 0.5, y), (x, mid), (x + w + 0.5, y + h)], true),
        0xE0B1 => triangulo(cr, [(x, y), (x + w, mid), (x, y + h)], false),
        0xE0B3 => triangulo(cr, [(x + w, y), (x, mid), (x + w, y + h)], false),
        _ => {
            let derecha = matches!(c as u32, 0xE0B4 | 0xE0B5);
            cairo_save(cr);
            cairo_translate(cr, if derecha { x - 0.5 } else { x + w + 0.5 }, mid);
            cairo_scale(cr, w + 0.5, h / 2.0);
            let half = std::f64::consts::FRAC_PI_2;
            if derecha {
                cairo_arc(cr, 0.0, 0.0, 1.0, -half, half);
            } else {
                cairo_arc(cr, 0.0, 0.0, 1.0, half, 3.0 * half);
            }
            cairo_restore(cr);
        }
    }
    if matches!(c as u32, 0xE0B1 | 0xE0B3 | 0xE0B5 | 0xE0B7) {
        cairo_stroke(cr);
    } else {
        cairo_fill(cr);
    }
}

fn colores_celda(cell: &Cell, x: usize, y: usize, cursor: Option<(usize, usize)>, bloque: bool) -> (u32, u32) {
    let (mut fg, mut bg) = colores_attr(cell.attr);
    if bloque && cursor == Some((x, y)) {
        fg = BG;
        bg = CURSOR;
    }
    (fg, bg)
}

/// Pinta una vista capturada en el contexto Cairo actual. El rectángulo de recorte
/// actual (el que GTK entrega al redibujar) se respeta al calcular las filas tocadas.
pub unsafe fn dibujar(cr: *mut Cairo, _ancho: i32, _alto: i32, fuentes: &Fuentes, vista: &Vista, iconos: &mut Iconos) {
    if cr.is_null() || fuentes.ancho <= 0.0 || fuentes.alto <= 0.0 {
        return;
    }
    // Fondo base de toda la terminal (solo en la región recortada si GTK la acota).
    fijar_color(cr, BG);
    cairo_paint(cr);

    let (cw, ch) = (fuentes.ancho, fuentes.alto);
    let mut x1 = 0.0;
    let mut y1 = 0.0;
    let mut x2 = 0.0;
    let mut y2 = 0.0;
    cairo_clip_extents(cr, &mut x1, &mut y1, &mut x2, &mut y2);
    let fila_ini = (((y1 - PAD) / ch).floor().max(0.0) as usize).min(vista.rows);
    let fila_fin = (((y2 - PAD) / ch).ceil().max(0.0) as usize + 1).min(vista.rows);

    let Some(layout) = LayoutPango::desde_cairo(cr) else {
        return;
    };
    let layout_ptr = layout.as_ptr();
    pango_layout_set_single_paragraph_mode(layout_ptr, 1);
    pango_layout_set_auto_dir(layout_ptr, 0);
    pango_layout_set_width(layout_ptr, -1);
    pango_layout_set_wrap(layout_ptr, PANGO_WRAP_CHAR);

    let cursor_visible = vista.scroll == 0 && vista.cursor_visible;
    let cursor = (cursor_visible && vista.cursor_col < vista.cols && vista.cursor_row < vista.rows)
        .then_some((vista.cursor_col, vista.cursor_row));
    let bloque = vista.enfocada && !matches!(vista.cursor_style, 3..=6);
    let mut run = String::new();
    let mut ultimo_estilo = 255u8;

    for y in fila_ini..fila_fin {
        let py = PAD + y as f64 * ch;
        let ph = ((PAD + (y + 1) as f64 * ch) - py).max(1.0);
        let Some(fila) = vista.filas.get(y) else {
            continue;
        };
        let seleccion_fila = vista
            .seleccion
            .and_then(|s| super::seleccion::seleccion_visible(s, vista.linea_arriba + y as u64, vista.cols));
        // Pasada 1: fondos, subrayado, iconos y powerline.
        for x in 0..vista.cols {
            let Some(cell) = fila.get(x) else {
                continue;
            };
            if !celda_dibujable(cell.wide) {
                continue;
            }
            let columnas = ancho_celda(cell.wide).max(1);
            let px = PAD + x as f64 * cw;
            let pw = ((PAD + (x + columnas) as f64 * cw) - px).max(1.0);
            let (fg, mut bg) = colores_celda(cell, x, y, cursor, bloque);
            let seleccionada = seleccion_fila.is_some_and(|(a, b)| x >= a && x < b);
            if seleccionada && !(bloque && cursor == Some((x, y))) {
                bg = SELECCION_BG;
            }
            if bg != BG {
                rellenar_rect(cr, px, py, pw, ph, bg);
            }
            if cell.attr.flags & UNDER != 0 {
                let grosor = (ph / 14.0).clamp(1.0, 2.0);
                rellenar_rect(cr, px, py + ph - grosor, pw, grosor, fg);
            }
            if let Some(indice) = icon_index(cell.ch) {
                if let Some(superficie) = iconos.obtener(indice) {
                    let lado = (2.0 * cw).min(ch) * 0.94;
                    dibujar_icono(cr, superficie, px + (2.0 * cw - lado) / 2.0, py + (ph - lado) / 2.0, lado);
                }
                continue;
            }
            if is_powerline(cell.ch) {
                dibujar_powerline(cr, cell.ch, px, py, cw * columnas as f64, ph, fg);
            }
        }

        // Pasada 2: texto. Los tramos ASCII del mismo estilo/color se dibujan con un
        // solo layout Pango si se verificó que su avance coincide con la rejilla; los
        // caracteres anchos, Unicode y glifos especiales se posicionan celda a celda.
        let mut x = 0usize;
        while x < vista.cols {
            let Some(cell) = fila.get(x) else {
                x += 1;
                continue;
            };
            if !celda_dibujable(cell.wide) || icon_index(cell.ch).is_some() || is_powerline(cell.ch) {
                x += 1;
                continue;
            }
            let negrita = cell.attr.flags & BOLD != 0;
            let cursiva = cell.attr.flags & ITALIC != 0;
            let (fg, _) = colores_celda(cell, x, y, cursor, bloque);
            if cell.ch.is_ascii() && cell.ch >= ' ' && fuentes.agrupa_ascii(negrita, cursiva) {
                run.clear();
                let mut fin = x;
                let mut ultimo_no_espacio = 0usize;
                while fin < vista.cols {
                    let Some(c2) = fila.get(fin) else {
                        break;
                    };
                    if !celda_dibujable(c2.wide)
                        || !c2.ch.is_ascii()
                        || c2.ch < ' '
                        || icon_index(c2.ch).is_some()
                        || is_powerline(c2.ch)
                    {
                        break;
                    }
                    let (fg2, _) = colores_celda(c2, fin, y, cursor, bloque);
                    let b2 = c2.attr.flags & BOLD != 0;
                    let i2 = c2.attr.flags & ITALIC != 0;
                    if fg2 != fg || b2 != negrita || i2 != cursiva {
                        break;
                    }
                    run.push(c2.ch);
                    if c2.ch != ' ' {
                        ultimo_no_espacio = run.len();
                    }
                    fin += 1;
                }
                if fin > x {
                    if ultimo_no_espacio > 0 {
                        let estilo = (negrita as u8) | ((cursiva as u8) << 1);
                        if estilo != ultimo_estilo {
                            pango_layout_set_font_description(layout_ptr, fuentes.descripcion(negrita, cursiva));
                            ultimo_estilo = estilo;
                        }
                        pango_layout_set_text(layout_ptr, run.as_ptr() as *const std::ffi::c_char, ultimo_no_espacio as i32);
                        fijar_color(cr, fg);
                        cairo_move_to(cr, PAD + x as f64 * cw, py + fuentes.desfase_base);
                        pango_cairo_show_layout(cr, layout_ptr);
                    }
                    x = fin;
                    continue;
                }
            }
            if cell.ch != ' ' {
                let estilo = (negrita as u8) | ((cursiva as u8) << 1);
                if estilo != ultimo_estilo {
                    pango_layout_set_font_description(layout_ptr, fuentes.descripcion(negrita, cursiva));
                    ultimo_estilo = estilo;
                }
                let mut buf = [0u8; 4];
                let texto = cell.ch.encode_utf8(&mut buf);
                pango_layout_set_text(layout_ptr, texto.as_ptr() as *const std::ffi::c_char, texto.len() as i32);
                fijar_color(cr, fg);
                cairo_move_to(cr, PAD + x as f64 * cw, py + fuentes.desfase_base);
                pango_cairo_show_layout(cr, layout_ptr);
            }
            x += 1;
        }
    }

    if let Some((cx, cy)) = cursor {
        let py = PAD + cy as f64 * ch;
        let ph = ((PAD + (cy + 1) as f64 * ch) - py).max(1.0);
        let fila = vista.filas.get(cy);
        let cell = fila.and_then(|r| r.get(cx));
        let columnas = cell.map_or(1, |c| ancho_celda(c.wide).max(1));
        let px = PAD + cx as f64 * cw;
        let pw = ((PAD + (cx + columnas) as f64 * cw) - px).max(1.0);
        if !vista.enfocada {
            fijar_color(cr, CURSOR);
            cairo_set_line_width(cr, 1.0);
            cairo_rectangle(cr, px + 0.5, py + 0.5, (pw - 1.0).max(1.0), (ph - 1.0).max(1.0));
            cairo_stroke(cr);
        } else if !bloque {
            if matches!(vista.cursor_style, 3 | 4) {
                let grosor = (ph / 8.0).clamp(1.5, 3.0);
                rellenar_rect(cr, px, py + ph - grosor, pw, grosor, CURSOR);
            } else {
                let grosor = (cw / 8.0).clamp(1.5, 3.0);
                rellenar_rect(cr, px, py, grosor, ph, CURSOR);
            }
        } else if cell.is_none() || fila.is_some_and(|r| cx >= r.len()) {
            rellenar_rect(cr, px, py, pw, ph, CURSOR);
        }

        if !vista.preedit.is_empty() {
            pango_layout_set_font_description(layout_ptr, fuentes.descripcion(false, false));
            pango_layout_set_text(layout_ptr, vista.preedit.as_ptr() as *const std::ffi::c_char, vista.preedit.len() as i32);
            fijar_color(cr, CURSOR);
            cairo_move_to(cr, px, py + fuentes.desfase_base);
            pango_cairo_show_layout(cr, layout_ptr);
        }
    }
}

/// Dibuja el menú contextual (Copiar/Pegar) sobre el área ya pintada.
pub unsafe fn dibujar_menu(cr: *mut Cairo, fuentes: &Fuentes, menu: &super::seleccion::MenuCtx, copiar_activo: bool) {
    if cr.is_null() {
        return;
    }
    for (i, texto) in ["Copiar", "Pegar", "Copiar literal"].iter().enumerate() {
        let (x, y, w, h) = menu.rect_fila(i);
        rellenar_rect(cr, x, y, w, h, MENU_BG);
        let color = if matches!(i, 0 | 2) && !copiar_activo { MENU_TEXTO_INACTIVO } else { MENU_TEXTO };
        fijar_color(cr, color);
        cairo_set_line_width(cr, 1.0);
        cairo_rectangle(cr, x + 0.5, y + 0.5, (w - 1.0).max(1.0), (h - 1.0).max(1.0));
        cairo_stroke(cr);
        let Some(layout) = LayoutPango::desde_cairo(cr) else {
            continue;
        };
        pango_layout_set_font_description(layout.as_ptr(), fuentes.descripcion(false, false));
        pango_layout_set_text(layout.as_ptr(), texto.as_ptr() as *const std::ffi::c_char, texto.len() as i32);
        fijar_color(cr, color);
        cairo_move_to(cr, x + 12.0, y + (h - fuentes.alto).max(0.0) / 2.0 + fuentes.desfase_base);
        pango_cairo_show_layout(cr, layout.as_ptr());
    }
    fijar_color(cr, MENU_BORDE);
    cairo_set_line_width(cr, 1.0);
    cairo_rectangle(cr, menu.x + 0.5, menu.y + 0.5, (menu.ancho - 1.0).max(1.0), (menu.alto_fila * super::seleccion::MENU_FILAS as f64 - 1.0).max(1.0));
    cairo_stroke(cr);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vt::{Attr, Color, Term};

    #[test]
    fn paleta_ansi_256_y_truecolor() {
        assert_eq!(color_paleta(0), ANSI[0]);
        assert_eq!(color_paleta(15), ANSI[15]);
        assert_eq!(color_paleta(16), 0x000000);
        assert_eq!(color_paleta(21), 0x0000FF);
        assert_eq!(color_paleta(196), 0xFF0000);
        assert_eq!(color_paleta(231), 0xFFFFFF);
        assert_eq!(color_paleta(232), 0x080808);
        assert_eq!(color_paleta(255), 0xEEEEEE);
        assert_eq!(resolver_color(Color::Rgb(1, 2, 3), FG), 0x010203);
        assert_eq!(resolver_color(Color::Default, FG), FG);
        assert_eq!(resolver_color(Color::Idx(1), FG), ANSI[1]);
    }

    #[test]
    fn inverso_y_atenuado() {
        let a = Attr { fg: Color::Rgb(200, 100, 50), bg: Color::Rgb(10, 20, 30), flags: 0 };
        assert_eq!(colores_attr(a), (0xC86432, 0x0A141E));
        let inv = Attr { flags: INVERSE, ..a };
        assert_eq!(colores_attr(inv), (0x0A141E, 0xC86432));
        let dim = Attr { flags: DIM, ..a };
        let (fg, bg) = colores_attr(dim);
        assert_eq!(bg, 0x0A141E);
        assert_ne!(fg, 0xC86432);
        assert_eq!(mezclar(0, 200), 100);
    }

    #[test]
    fn dimensiones_de_la_rejilla() {
        assert_eq!(dimensiones_rejilla(800.0, 600.0, 8.0, 16.0), (98, 36));
        assert_eq!(dimensiones_rejilla(10.0, 10.0, 8.0, 16.0), (MIN_COLS, MIN_ROWS));
        assert_eq!(dimensiones_rejilla(0.0, 0.0, 8.0, 16.0), (MIN_COLS, MIN_ROWS));
        assert_eq!(dimensiones_rejilla(800.0, 600.0, 0.0, 16.0), (MIN_COLS, MIN_ROWS));
    }

    #[test]
    fn coordenadas_de_raton() {
        let (col, fila) = celda_desde_pixel(PAD + 1.0, PAD + 1.0, 8.0, 16.0, 80, 24);
        assert_eq!((col, fila), (0, 0));
        let (col, fila) = celda_desde_pixel(PAD + 8.0 * 3.0 + 0.1, PAD + 16.0 * 4.0 + 0.1, 8.0, 16.0, 80, 24);
        assert_eq!((col, fila), (3, 4));
        let (col, fila) = celda_desde_pixel(-100.0, -100.0, 8.0, 16.0, 80, 24);
        assert_eq!((col, fila), (0, 0));
        let (col, fila) = celda_desde_pixel(99999.0, 99999.0, 8.0, 16.0, 80, 24);
        assert_eq!((col, fila), (79, 23));
    }

    #[test]
    fn caracteres_de_doble_ancho_en_la_vista() {
        let mut t = Term::new(6, 2);
        t.feed("a中b".as_bytes());
        let v = capturar_vista(&t, 0, false, String::new());
        let fila = &v.filas[0];
        assert_eq!((fila[0].ch, fila[0].wide), ('a', 0));
        assert_eq!((fila[1].ch, fila[1].wide), ('中', 1));
        assert_eq!(fila[2].wide, 2);
        assert_eq!((fila[3].ch, fila[3].wide), ('b', 0));
        assert_eq!(ancho_celda(fila[1].wide), 2);
        assert!(celda_dibujable(fila[1].wide));
        assert_eq!(ancho_celda(fila[2].wide), 0);
        assert!(!celda_dibujable(fila[2].wide));
    }

    #[test]
    fn deteccion_de_filas_cambiadas() {
        let mut t = Term::new(6, 4);
        t.feed(b"hola\r\nmundo");
        let a = capturar_vista(&t, 0, true, String::new()).filas;
        let b = a.clone();
        assert_eq!(filas_cambiadas(&a, &b), None);
        let mut c = a.clone();
        c[2][1].ch = 'X';
        assert_eq!(filas_cambiadas(&a, &c), Some((2, 2)));
        let mut d = a.clone();
        d[0][0].attr.flags |= BOLD;
        d[3][0].ch = 'Z';
        assert_eq!(filas_cambiadas(&a, &d), Some((0, 3)));
        let mut e = a.clone();
        e[2][0].wide = 1;
        e[2][1].wide = 2;
        assert_eq!(filas_cambiadas(&a, &e), Some((2, 2)));
        assert_eq!(filas_cambiadas(&a[..3], &a), Some((3, 3)));
    }

    #[test]
    fn iconos_png_se_decodifican() {
        let mut iconos = Iconos::nuevos();
        for i in 0..ICON_PNGS.len() {
            assert!(iconos.obtener(i).is_some(), "icono {i} inválido");
        }
        assert_eq!(iconos.entradas(), ICON_PNGS.len());
        assert!(iconos.obtener(ICON_PNGS.len()).is_none());
        assert!(ICON_PNGS.len() >= 50);
    }

    #[test]
    fn dibujo_offscreen_sin_ventana() {
        unsafe {
            let superficie = cairo_image_surface_create(CAIRO_FORMAT_ARGB32, 120, 60);
            assert!(!superficie.is_null());
            let cr = cairo_create(superficie);
            assert!(!cr.is_null());
            let contexto = pango_cairo_create_context(cr);
            assert!(!contexto.is_null());
            let fuentes = Fuentes::nuevas(contexto, 13.0).expect("fuentes");
            g_object_unref(contexto as *mut std::ffi::c_void);

            let mut term = Term::new(8, 3);
            term.feed(b"\x1b[48;2;10;200;30m \x1b[0m\x1b[31mX\x1b[0m \xe4\xb8\xad");
            let vista = capturar_vista(&term, 0, false, String::new());
            let mut iconos = Iconos::nuevos();
            dibujar(cr, 120, 60, &fuentes, &vista, &mut iconos);
            cairo_surface_flush(superficie);

            let datos = cairo_image_surface_get_data(superficie);
            let stride = cairo_image_surface_get_stride(superficie) as usize;
            assert!(!datos.is_null());
            let px = (PAD + fuentes.ancho * 0.5) as usize;
            let py = (PAD + fuentes.alto * 0.5) as usize;
            let pixel = datos.add(py * stride + px * 4);
            // ARGB32 nativo little-endian: B, G, R, A (premultiplicado; aquí opaco).
            assert_eq!(*pixel, 30);
            assert_eq!(*pixel.add(1), 200);
            assert_eq!(*pixel.add(2), 10);

            // En la zona del texto debe haber algún píxel distinto del fondo.
            let mut distinto = false;
            for y in 0..(fuentes.alto as usize + 2) {
                for x in (PAD as usize)..((PAD + fuentes.ancho * 6.0) as usize) {
                    let p = datos.add((PAD as usize + y) * stride + (x + fuentes.ancho as usize) * 4);
                    if *p != (BG & 0xFF) as u8 || *p.add(1) != ((BG >> 8) & 0xFF) as u8 || *p.add(2) != ((BG >> 16) & 0xFF) as u8 {
                        distinto = true;
                        break;
                    }
                }
                if distinto {
                    break;
                }
            }
            assert!(distinto, "el texto no se pintó en la superficie");

            cairo_destroy(cr);
            cairo_surface_destroy(superficie);
        }
    }

    #[test]
    fn seleccion_resalta_fondo_y_menu_se_pinta() {
        unsafe {
            let superficie = cairo_image_surface_create(CAIRO_FORMAT_ARGB32, 240, 80);
            assert!(!superficie.is_null());
            let cr = cairo_create(superficie);
            assert!(!cr.is_null());
            let contexto = pango_cairo_create_context(cr);
            let fuentes = Fuentes::nuevas(contexto, 13.0).expect("fuentes");
            g_object_unref(contexto as *mut std::ffi::c_void);
            let mut term = Term::new(8, 2);
            term.feed(b"hola mundo");
            let sb = term.sb_base;
            let vista = capturar_vista_sel(&term, 0, false, String::new(), Some(((sb, 0), (sb, 4))));
            let mut iconos = Iconos::nuevos();
            dibujar(cr, 240, 80, &fuentes, &vista, &mut iconos);
            let menu = super::super::seleccion::MenuCtx::nuevo(10.0, 10.0, 220.0, 70.0);
            dibujar_menu(cr, &fuentes, &menu, true);
            cairo_surface_flush(superficie);
            let datos = cairo_image_surface_get_data(superficie);
            let stride = cairo_image_surface_get_stride(superficie) as usize;
            let mut seleccionado = false;
            let x0 = PAD as usize;
            let y0 = PAD as usize;
            for y in y0..(y0 + fuentes.alto as usize) {
                for x in x0..(x0 + fuentes.ancho as usize * 4) {
                    let p = datos.add(y * stride + x * 4);
                    if *p == (SELECCION_BG & 0xFF) as u8
                        && *p.add(1) == ((SELECCION_BG >> 8) & 0xFF) as u8
                        && *p.add(2) == ((SELECCION_BG >> 16) & 0xFF) as u8
                    {
                        seleccionado = true;
                    }
                }
            }
            assert!(seleccionado, "la selección debe resaltar el fondo de las celdas");
            // El menú se dibuja encima del fondo del terminal.
            let mut hay_menu = false;
            for y in 10..66usize {
                for x in 10..160usize {
                    let p = datos.add(y * stride + x * 4);
                    if *p == (MENU_BG & 0xFF) as u8
                        && *p.add(1) == ((MENU_BG >> 8) & 0xFF) as u8
                        && *p.add(2) == ((MENU_BG >> 16) & 0xFF) as u8
                    {
                        hay_menu = true;
                    }
                }
            }
            assert!(hay_menu, "el menú contextual debe pintarse");
            cairo_destroy(cr);
            cairo_surface_destroy(superficie);
        }
    }
}
