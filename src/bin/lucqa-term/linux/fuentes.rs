//! Fuentes y métricas de la rejilla mediante Pango por FFI.
//!
//! La métrica de celda se calcula una vez a partir de una fuente monoespaciada y se
//! usa como rejilla fija; Pango no decide la posición de las columnas al dibujar.
//! Las cuatro variantes (normal, negrita, cursiva y negrita+cursiva) se guardan como
//! descripciones Pango con liberación RAII.

use super::ffi::*;
use std::env;
use std::ffi::CString;

pub struct Fuentes {
    pub ancho: f64,
    pub alto: f64,
    pub ascenso: f64,
    pub desfase_base: f64,
    pub tamano_pt: f64,
    pub familia: String,
    descripciones: [DescripcionPango; 4],
    agrupa: [bool; 4],
}

impl Fuentes {
    /// Crea las métricas de la fuente `LUCQA_FONT` (o `monospace`) al tamaño en puntos
    /// indicado. `contexto` es un PangoContext prestado o poseído por quien llama.
    pub fn nuevas(contexto: *mut PangoContext, tamano_pt: f64) -> Option<Self> {
        if contexto.is_null() {
            return None;
        }
        let tamano_pt = if tamano_pt.is_finite() { tamano_pt.clamp(6.0, 40.0) } else { 13.0 };
        let familia = env::var("LUCQA_FONT")
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "monospace".into());
        let c_familia = CString::new(familia.as_str()).ok().or_else(|| CString::new("monospace").ok())?;

        let crear = |negrita: bool, cursiva: bool| -> Option<DescripcionPango> {
            let desc = DescripcionPango::nueva()?;
            unsafe {
                pango_font_description_set_family(desc.as_ptr(), c_familia.as_ptr());
                let tamano = (tamano_pt * PANGO_SCALE as f64).round().clamp(1.0, i32::MAX as f64) as i32;
                pango_font_description_set_size(desc.as_ptr(), tamano);
                if negrita {
                    pango_font_description_set_weight(desc.as_ptr(), PANGO_WEIGHT_BOLD);
                }
                if cursiva {
                    pango_font_description_set_style(desc.as_ptr(), PANGO_STYLE_ITALIC);
                }
            }
            Some(desc)
        };
        let descripciones = [
            crear(false, false)?,
            crear(true, false)?,
            crear(false, true)?,
            crear(true, true)?,
        ];

        let metricas = MetricasPango::desde_contexto(contexto, descripciones[0].as_ptr())?;
        let escala = PANGO_SCALE as f64;
        let asc = metricas.ascenso() as f64 / escala;
        let desc = metricas.descenso() as f64 / escala;
        let altura_linea = (asc + desc).max(1.0);
        let alto = altura_linea.ceil().max(1.0);
        let ascenso = asc + ((alto - altura_linea) / 2.0).floor();

        let layout = LayoutPango::nuevo(contexto)?;
        let (ancho_pango, base_layout) = unsafe {
            let l = layout.as_ptr();
            pango_layout_set_font_description(l, descripciones[0].as_ptr());
            pango_layout_set_single_paragraph_mode(l, 1);
            let muestra = b"MMMMMMMMMM";
            pango_layout_set_text(l, muestra.as_ptr() as *const std::ffi::c_char, muestra.len() as i32);
            let mut ancho = 0i32;
            let mut alto = 0i32;
            pango_layout_get_size(l, &mut ancho, &mut alto);
            (ancho, pango_layout_get_baseline(l))
        };
        let medido = ancho_pango as f64 / (10.0 * escala);
        let ancho = if medido.is_finite() && medido >= 1.0 { medido } else { (tamano_pt * 0.6).max(1.0) };
        let desfase_base = ascenso - base_layout as f64 / escala;

        // Solo se agrupan runs ASCII si el avance real de una muestra de 26 letras
        // coincide con 26 celdas (sin kerning ni desplazamiento de columnas).
        let mut agrupa = [false; 4];
        for (i, desc) in descripciones.iter().enumerate() {
            let mut w = 0i32;
            let mut h = 0i32;
            unsafe {
                let l = layout.as_ptr();
                pango_layout_set_font_description(l, desc.as_ptr());
                let muestra = b"abcdefghijklmnopqrstuvwxyz";
                pango_layout_set_text(l, muestra.as_ptr() as *const std::ffi::c_char, muestra.len() as i32);
                pango_layout_get_size(l, &mut w, &mut h);
            }
            let medido = w as f64 / escala;
            agrupa[i] = (medido - 26.0 * ancho).abs() <= 0.02;
        }

        Some(Fuentes { ancho, alto, ascenso, desfase_base, tamano_pt, familia, descripciones, agrupa })
    }

    pub fn agrupa_ascii(&self, negrita: bool, cursiva: bool) -> bool {
        let i = (negrita as usize) | ((cursiva as usize) << 1);
        self.agrupa[i]
    }

    /// Descripción Pango para normal/negrita/cursiva. El índice es 0 normal,
    /// 1 negrita, 2 cursiva, 3 negrita+cursiva.
    pub fn descripcion(&self, negrita: bool, cursiva: bool) -> *mut PangoFontDescription {
        let i = (negrita as usize) | ((cursiva as usize) << 1);
        self.descripciones[i].as_ptr()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn metricas_pango_sin_servidor_grafico() {
        // PangoCairo puede crear un contexto a partir de una superficie de imagen; no
        // necesita DISPLAY ni WAYLAND_DISPLAY para medir la fuente.
        unsafe {
            let superficie = cairo_image_surface_create(CAIRO_FORMAT_ARGB32, 64, 32);
            assert!(!superficie.is_null());
            let cr = cairo_create(superficie);
            assert!(!cr.is_null());
            let contexto = pango_cairo_create_context(cr);
            assert!(!contexto.is_null());
            let fuentes = Fuentes::nuevas(contexto, 13.0).expect("fuente Pango");
            assert!(fuentes.ancho >= 1.0 && fuentes.alto >= 1.0);
            assert!(fuentes.ascenso > 0.0);
            g_object_unref(contexto as *mut std::ffi::c_void);
            cairo_destroy(cr);
            cairo_surface_destroy(superficie);
        }
    }
}
