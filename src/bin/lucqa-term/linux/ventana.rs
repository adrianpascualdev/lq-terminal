//! Ventana GTK3 y bucle de eventos del backend Linux.
//!
//! Todos los callbacks de GTK/GLib se ejecutan en el hilo principal y acceden al estado
//! mediante un `RefCell<App>`; cada callback está protegido con `catch_unwind` para que
//! ningún panic de Rust cruce hacia C. Los callbacks del IME pueden anidarse dentro de
//! `gtk_im_context_filter_keypress`: en ese caso dejan el texto/preedit en un buzón del
//! hilo principal que el callback exterior drena al volver, sin reentrar en `App`.
//!
//! El hilo lector del PTY no llama a GTK: solo escribe en el pipe del `Despertador`, y
//! el `GIOChannel` avisa al hilo principal.

use super::diagnostico::{Diagnostico, DiagRaton};
use super::dibujo::{self, Iconos, MIN_COLS, MIN_ROWS, PAD};
use super::entrada;
use super::ffi::*;
use super::fuentes::Fuentes;
use super::salida::{ColaSalida, TipoSalida};
use super::seleccion::{self, MenuCtx};
use super::sesion::{Despertador, Sesion};
use crate::opts;
use std::cell::{Cell as StdCell, RefCell};
use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use std::env;

thread_local! {
    static PENDIENTE_IM: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    static PREEDIT_CAMBIADO: StdCell<bool> = const { StdCell::new(false) };
}

struct PeticionClipboard {
    data: *mut c_void,
    vivo: Arc<AtomicBool>,
    respaldo: bool,
}

struct SolicitudPegado {
    data: *mut c_void,
    vivo: Arc<AtomicBool>,
    primario: bool,
}

extern "C" fn idle_pegar_cb(user_data: *mut c_void) -> c_int {
    if user_data.is_null() {
        return 0;
    }
    let solicitud = unsafe { Box::from_raw(user_data as *mut SolicitudPegado) };
    solicitar_portapapeles(solicitud.data, solicitud.vivo.clone(), solicitud.primario, solicitud.primario);
    0
}

fn atomo_clipboard(nombre: &str) -> *mut c_void {
    let Ok(c) = CString::new(nombre) else {
        return std::ptr::null_mut();
    };
    unsafe { gdk_atom_intern_static_string(c.as_ptr()) }
}

fn portapapeles(primario: bool) -> *mut GtkClipboard {
    let atomo = atomo_clipboard(if primario { "PRIMARY" } else { "CLIPBOARD" });
    if atomo.is_null() {
        std::ptr::null_mut()
    } else {
        unsafe { gtk_clipboard_get(atomo) }
    }
}

/// Escribe texto en el portapapeles de GTK sin usar utilidades externas. Si el texto
/// contiene NUL se elimina solo ese byte (GTK espera UTF-8 terminado en NUL).
fn portapapeles_copiar(texto: &str, primario: bool) {
    let cb = portapapeles(primario);
    if cb.is_null() {
        return;
    }
    let limpio = texto.replace('\0', "");
    let Ok(c) = CString::new(limpio) else {
        return;
    };
    unsafe { gtk_clipboard_set_text(cb, c.as_ptr(), c.as_bytes().len().min(i32::MAX as usize) as c_int) };
}

fn solicitar_portapapeles(data: *mut c_void, vivo: Arc<AtomicBool>, primario: bool, respaldo: bool) {
    if data.is_null() || !vivo.load(Ordering::Acquire) {
        return;
    }
    let cb = portapapeles(primario);
    if cb.is_null() {
        if primario && respaldo {
            solicitar_portapapeles(data, vivo, false, false);
        }
        return;
    }
    let ctx = Arc::new(PeticionClipboard { data, vivo, respaldo: primario && respaldo });
    let ptr = Arc::into_raw(ctx) as *mut c_void;
    unsafe { gtk_clipboard_request_text(cb, Some(clipboard_texto_cb), ptr) };
}

extern "C" fn clipboard_texto_cb(_clipboard: *mut GtkClipboard, texto: *const c_char, user_data: *mut c_void) {
    if user_data.is_null() {
        return;
    }
    let ctx = unsafe { Arc::from_raw(user_data as *const PeticionClipboard) };
    if !ctx.vivo.load(Ordering::Acquire) || ctx.data.is_null() {
        return;
    }
    let recibido = if texto.is_null() {
        String::new()
    } else {
        unsafe { CStr::from_ptr(texto) }.to_string_lossy().into_owned()
    };
    if recibido.is_empty() {
        if ctx.respaldo {
            solicitar_portapapeles(ctx.data, ctx.vivo.clone(), false, false);
        }
        return;
    }
    let celda = unsafe { &*(ctx.data as *const RefCell<App>) };
    if let Ok(mut app) = celda.try_borrow_mut() {
        if !app.cerrada {
            app.pegar_texto(&recibido);
        }
    }
}

struct App {
    ventana: *mut GtkWidget,
    area: *mut GtkWidget,
    im: *mut GtkIMContext,
    fuentes: Fuentes,
    iconos: Iconos,
    sesion: Sesion,
    despertador: Arc<Despertador>,
    data: *mut c_void,
    io_source: u32,
    sync_source: u32,
    redraw_source: u32,
    flush_source: u32,
    cola: ColaSalida,
    ultimo_movimiento: Option<(u16, usize, usize, u8, Option<u8>)>,
    rueda: entrada::AcumuladorRueda,
    diag: Option<Diagnostico>,
    diag_source: u32,
    diag_raton: Option<DiagRaton>,
    seleccion: Option<(seleccion::Pos, seleccion::Pos)>,
    seleccion_ancla: Option<seleccion::Pos>,
    seleccionando: bool,
    ultimo_puntero: Option<(f64, f64)>,
    scroll_sel_source: u32,
    menu_ctx: Option<MenuCtx>,
    clipboard_vivo: Arc<AtomicBool>,
    im_commit_id: usize,
    im_preedit_id: usize,
    canal: *mut GIOChannel,
    scroll: usize,
    mouse_btn: Option<u8>,
    enfocada: bool,
    preedit: String,
    titulo: String,
    cols: usize,
    rows: usize,
    cerrada: bool,
    ultimas_filas: Vec<Vec<crate::vt::Cell>>,
    ultimo_cursor: Option<(usize, usize)>,
    ultimo_scroll: usize,
    ultimo_cols: usize,
    ultimo_rows: usize,
    ultimo_preedit: String,
    ultimo_enfocada: bool,
    ultimo_cursor_style: u8,
}

impl App {
    fn redibujar(&mut self) {
        if !self.cerrada && !self.area.is_null() {
            // Un repintado inmediato (redimensionado, scroll, foco, preedit) invalida la
            // caché de filas; el siguiente aviso de salida comparará de nuevo.
            self.ultimas_filas.clear();
            unsafe { gtk_widget_queue_draw(self.area) };
        }
    }

    /// Agrupa la salida y, si solo cambiaron algunas filas, pide a GTK que redibuje solo
    /// esa franja. El cursor se incluye tanto en su posición anterior como en la nueva.
    fn repintar_coalescido(&mut self) {
        if self.cerrada || self.area.is_null() {
            return;
        }
        let t0 = self.medir_inicio();
        let vista = {
            let t = self.sesion.term();
            let s = self.scroll.min(t.scrollback.len());
            dibujo::capturar_vista_sel(&t, s, self.enfocada, self.preedit.clone(), self.seleccion)
        };
        self.anotar_mutex(t0);
        let cursor_actual = (vista.scroll == 0
            && vista.cursor_visible
            && vista.cursor_col < vista.cols
            && vista.cursor_row < vista.rows)
            .then_some((vista.cursor_col, vista.cursor_row));
        let lleno = self.ultimas_filas.is_empty()
            || self.ultimo_cols != vista.cols
            || self.ultimo_rows != vista.rows
            || self.ultimo_scroll != vista.scroll;
        if lleno {
            unsafe { gtk_widget_queue_draw(self.area) };
        } else {
            let mut rango = dibujo::filas_cambiadas(&self.ultimas_filas, &vista.filas);
            let afecta_cursor = self.ultimo_cursor != cursor_actual
                || self.ultimo_preedit != vista.preedit
                || self.ultimo_enfocada != vista.enfocada
                || self.ultimo_cursor_style != vista.cursor_style;
            if afecta_cursor {
                for (_, fila) in [self.ultimo_cursor, cursor_actual].into_iter().flatten() {
                    rango = Some(match rango {
                        Some((a, b)) => (a.min(fila), b.max(fila)),
                        None => (fila, fila),
                    });
                }
            }
            if let Some((a, b)) = rango {
                let y = (PAD + a as f64 * self.fuentes.alto).floor().max(0.0) as i32 - 1;
                let y2 = (PAD + (b + 1) as f64 * self.fuentes.alto).ceil() as i32 + 1;
                let ancho = unsafe { gtk_widget_get_allocated_width(self.area) }.max(1);
                unsafe { gtk_widget_queue_draw_area(self.area, 0, y.max(0), ancho, (y2 - y.max(0)).max(1)) };
            }
        }
        self.ultimas_filas = vista.filas;
        self.ultimo_cursor = cursor_actual;
        self.ultimo_scroll = vista.scroll;
        self.ultimo_cols = vista.cols;
        self.ultimo_rows = vista.rows;
        self.ultimo_preedit = vista.preedit;
        self.ultimo_enfocada = vista.enfocada;
        self.ultimo_cursor_style = vista.cursor_style;
    }

    fn enviar_pty(&mut self, datos: &[u8]) {
        if datos.is_empty() {
            return;
        }
        self.scroll = 0;
        self.seleccion = None;
        self.seleccion_ancla = None;
        self.seleccionando = false;
        self.cancelar_auto_scroll();
        self.encolar_pty(TipoSalida::Tecla, datos.to_vec());
        self.programar_redibujo(self.data);
    }

    fn encolar_pty(&mut self, tipo: TipoSalida, datos: Vec<u8>) {
        if self.cerrada || datos.is_empty() {
            return;
        }
        self.cola.encolar(tipo, datos);
        if let Some(d) = self.diag.as_mut() {
            d.observar_cola(self.cola.longitud());
        }
        self.drenar_cola_pty();
    }

    fn medir_inicio(&self) -> Option<Instant> {
        self.diag.as_ref().map(|_| Instant::now())
    }

    fn anotar_mutex(&mut self, inicio: Option<Instant>) {
        if let (Some(d), Some(t0)) = (self.diag.as_mut(), inicio) {
            d.tiempo_mutex(t0.elapsed());
        }
    }

    fn informar_diag(&mut self) {
        let (longitud, descartados) = (self.cola.longitud(), self.cola.descartados);
        if let Some(d) = self.diag.as_mut() {
            let linea = d.informe(longitud, descartados);
            eprintln!("{linea}");
        }
    }

    /// Vacía la cola con escrituras no bloqueantes. Si el PTY está lleno se conserva el
    /// resto y se programa un reintento (solo mientras haya pendientes); el hilo gráfico
    /// nunca queda esperando en write.
    fn drenar_cola_pty(&mut self) {
        if self.cerrada {
            self.cola.vaciar();
            return;
        }
        let mut cerrar_cola = false;
        while let Some(mut evento) = self.cola.pop_frente() {
            let longitud = evento.datos.len();
            let mut off = 0usize;
            while off < evento.datos.len() {
                match self.sesion.try_escribir(&evento.datos[off..]) {
                    Ok(0) => break,
                    Ok(n) => off += n,
                    Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                    Err(_) => {
                        // PTY cerrado o roto: no reintentar en bucle; el lector marcará
                        // EOF y la ventana se cerrará por el camino normal.
                        cerrar_cola = true;
                        break;
                    }
                }
            }
            if cerrar_cola {
                break;
            }
            if off < evento.datos.len() {
                let parcial = off > 0;
                evento.datos.drain(..off);
                self.cola.devolver_frente(evento, parcial);
                break;
            } else if let Some(d) = self.diag.as_mut() {
                d.evento_pty(longitud);
            }
        }
        if cerrar_cola {
            self.cola.vaciar();
        }
        if let Some(d) = self.diag.as_mut() {
            d.observar_cola(self.cola.longitud());
        }
        if self.cola.esta_vacia() {
            if self.flush_source != 0 {
                unsafe { g_source_remove(self.flush_source) };
                self.flush_source = 0;
            }
        } else if self.flush_source == 0 && !self.cerrada {
            self.flush_source = unsafe { g_timeout_add(5, Some(timeout_flush_cb), self.data) };
        }
    }

    fn fijar_titulo(&mut self, titulo: String) {
        if titulo == self.titulo {
            return;
        }
        self.titulo = titulo;
        if let Ok(c) = CString::new(self.titulo.as_str()) {
            unsafe { gtk_window_set_title(self.ventana, c.as_ptr()) };
        }
    }

    fn actualizar_desde_term(&mut self) {
        let (titulo, lineas_nuevas) = {
            let mut t = self.sesion.term();
            let titulo = t.title.take();
            let lineas = std::mem::take(&mut t.sb_added);
            (titulo, lineas)
        };
        if self.scroll > 0 {
            self.scroll = self.scroll.saturating_add(lineas_nuevas);
        }
        if let Some(titulo) = titulo {
            let etiqueta = if titulo.trim().is_empty() {
                "lucqa".to_string()
            } else {
                crate::status::tab_label(&titulo).to_string()
            };
            self.fijar_titulo(etiqueta);
        }
    }

    /// Ajusta la rejilla al tamaño asignado por GTK; solo redimensiona si cambian las
    /// dimensiones (evita ioctl/SIGWINCH repetidos).
    fn ajustar_tamano(&mut self) -> bool {
        if self.cerrada || self.area.is_null() {
            return false;
        }
        let ancho = unsafe { gtk_widget_get_allocated_width(self.area) } as f64;
        let alto = unsafe { gtk_widget_get_allocated_height(self.area) } as f64;
        if ancho <= 0.0 || alto <= 0.0 {
            return false;
        }
        let (cols, rows) = dibujo::dimensiones_rejilla(ancho, alto, self.fuentes.ancho, self.fuentes.alto);
        if cols == self.cols && rows == self.rows {
            return false;
        }
        if let Err(e) = self.sesion.redimensionar(cols, rows) {
            eprintln!("lucqa-term: no se pudo redimensionar el PTY: {e}");
        }
        self.cols = cols;
        self.rows = rows;
        let max_scroll = self.sesion.term().scrollback.len();
        self.scroll = self.scroll.min(max_scroll);
        true
    }

    fn tamano_cambiado(&mut self) {
        if self.ajustar_tamano() {
            self.redibujar();
        }
    }

    fn scroll_by(&mut self, lineas: i64) {
        let max = self.sesion.term().scrollback.len();
        let nuevo = entrada::mover_scroll(self.scroll, lineas, max);
        if nuevo != self.scroll {
            self.scroll = nuevo;
            self.redibujar();
        }
    }

    fn pos_seleccion(&self, x: f64, y: f64) -> seleccion::Pos {
        let t = self.sesion.term();
        seleccion::pos_desde_pixel(
            &t,
            self.scroll,
            x,
            y,
            self.fuentes.ancho,
            self.fuentes.alto,
            self.cols,
            self.rows,
        )
    }

    fn cancelar_auto_scroll(&mut self) {
        if self.scroll_sel_source != 0 {
            unsafe { g_source_remove(self.scroll_sel_source) };
            self.scroll_sel_source = 0;
        }
    }

    fn publicar_primaria(&mut self) {
        let Some(sel) = self.seleccion else {
            return;
        };
        let texto = {
            let t = self.sesion.term();
            seleccion::texto_inteligente(&t, sel)
        };
        if let Some(texto) = texto {
            if !texto.is_empty() {
                portapapeles_copiar(&texto, true);
            }
        }
    }

    fn copiar(&mut self) {
        let Some(sel) = self.seleccion else {
            return;
        };
        let texto = {
            let t = self.sesion.term();
            seleccion::texto_inteligente(&t, sel)
        };
        if let Some(texto) = texto {
            if !texto.is_empty() {
                portapapeles_copiar(&texto, false);
            }
        }
        self.redibujar();
    }

    /// Copia el texto literal de la selección, incluidos iconos decorativos, sin la
    /// limpieza inteligente de nombres (opción explícita del menú contextual).
    fn copiar_literal(&mut self) {
        let Some(sel) = self.seleccion else {
            return;
        };
        let texto = {
            let t = self.sesion.term();
            seleccion::texto(&t, sel)
        };
        if let Some(texto) = texto {
            if !texto.is_empty() {
                portapapeles_copiar(&texto, false);
            }
        }
        self.redibujar();
    }

    fn pegar(&mut self, primario: bool) {
        if self.cerrada || self.data.is_null() {
            return;
        }
        // Diferir la petición a un idle de GLib evita reentrar en App si GTK responde
        // de forma síncrona cuando el portapapeles es propiedad de esta misma ventana.
        let solicitud = Box::new(SolicitudPegado {
            data: self.data,
            vivo: self.clipboard_vivo.clone(),
            primario,
        });
        unsafe {
            g_idle_add(Some(idle_pegar_cb), Box::into_raw(solicitud) as *mut c_void);
        }
    }

    fn pegar_texto(&mut self, texto: &str) {
        if texto.is_empty() || self.cerrada {
            return;
        }
        let bracketed = self.sesion.term().bracketed_paste;
        let bytes = seleccion::texto_a_pegar(texto, bracketed);
        self.scroll = 0;
        self.seleccion = None;
        self.seleccion_ancla = None;
        self.seleccionando = false;
        self.cancelar_auto_scroll();
        // Trozos explícitos: la cola protege las teclas/pegado frente a descartes de
        // movimiento/rueda y se drena de forma no bloqueante; no se trunca nada.
        for trozo in bytes.chunks(32 * 1024) {
            self.encolar_pty(TipoSalida::Tecla, trozo.to_vec());
        }
        self.programar_redibujo(self.data);
    }

    fn actualizar_auto_scroll(&mut self) {
        if !self.seleccionando || self.cerrada {
            self.cancelar_auto_scroll();
            return;
        }
        let en_borde = self.ultimo_puntero.is_some_and(|(_, y)| {
            let alto = unsafe { gtk_widget_get_allocated_height(self.area) } as f64;
            y < PAD || y > alto - PAD
        });
        if en_borde && self.scroll_sel_source == 0 {
            self.scroll_sel_source = unsafe { g_timeout_add(40, Some(timeout_sel_scroll_cb), self.data) };
        } else if !en_borde {
            self.cancelar_auto_scroll();
        }
    }

    fn paso_auto_scroll(&mut self) -> bool {
        if !self.seleccionando || self.cerrada {
            return false;
        }
        let Some((x, y)) = self.ultimo_puntero else {
            return false;
        };
        let alto = unsafe { gtk_widget_get_allocated_height(self.area) } as f64;
        let lineas = if y < PAD {
            1
        } else if y > alto - PAD {
            -1
        } else {
            return false;
        };
        self.scroll_by(lineas);
        if let Some(ancla) = self.seleccion_ancla {
            let pos = self.pos_seleccion(x, y);
            let nueva = Some(seleccion::seleccion_de_celdas(ancla, pos));
            if self.seleccion != nueva {
                self.seleccion = nueva;
                self.redibujar();
            }
        }
        true
    }

    fn finalizar_seleccion(&mut self) {
        self.seleccionando = false;
        self.cancelar_auto_scroll();
        if let Some((a, b)) = self.seleccion {
            let (a, b) = seleccion::ordenar(a, b);
            if a == b {
                self.seleccion = None;
            } else {
                self.seleccion = Some((a, b));
                self.publicar_primaria();
            }
        }
        self.redibujar();
    }

    fn programar_redibujo(&mut self, data: *mut c_void) {
        let sync = self.sesion.term().sync;
        if sync {
            if self.redraw_source != 0 {
                unsafe { g_source_remove(self.redraw_source) };
                self.redraw_source = 0;
            }
            if self.sync_source == 0 {
                self.sync_source = unsafe { g_timeout_add(100, Some(timeout_sync_cb), data) };
            }
        } else {
            if self.sync_source != 0 {
                unsafe { g_source_remove(self.sync_source) };
                self.sync_source = 0;
            }
            // Agrupa rachas de salida: como máximo un repintado cada ~16 ms. Mientras el
            // temporizador está pendiente, los avisos del lector solo actualizan el VT.
            if self.redraw_source == 0 {
                self.redraw_source = unsafe { g_timeout_add(16, Some(timeout_redraw_cb), data) };
            }
        }
    }

    fn atender_despertar(&mut self, data: *mut c_void) -> bool {
        if self.cerrada {
            return false;
        }
        self.despertador.drenar();
        if self.sesion.eof() {
            self.io_source = 0;
            return false;
        }
        self.actualizar_desde_term();
        self.programar_redibujo(data);
        true
    }

    fn actualizar_preedit(&mut self) {
        if self.im.is_null() {
            self.preedit.clear();
            return;
        }
        let mut texto: *mut c_char = std::ptr::null_mut();
        let mut atributos: *mut PangoAttrList = std::ptr::null_mut();
        let mut cursor = 0i32;
        unsafe { gtk_im_context_get_preedit_string(self.im, &mut texto, &mut atributos, &mut cursor) };
        let nuevo = if texto.is_null() {
            String::new()
        } else {
            let s = unsafe { CStr::from_ptr(texto) }.to_string_lossy().into_owned();
            unsafe { g_free(texto as *mut c_void) };
            s
        };
        if !atributos.is_null() {
            unsafe { pango_attr_list_unref(atributos) };
        }
        if nuevo != self.preedit {
            self.preedit = nuevo;
            self.redibujar();
        }
    }

    fn procesar_im_pendiente(&mut self) {
        let bytes = PENDIENTE_IM.with(|q| std::mem::take(&mut *q.borrow_mut()));
        if !bytes.is_empty() {
            self.enviar_pty(&bytes);
        }
        let cambio = PREEDIT_CAMBIADO.with(|c| c.replace(false));
        if cambio {
            self.actualizar_preedit();
        }
    }

    fn foco(&mut self, enfocada: bool) {
        if self.cerrada {
            return;
        }
        self.enfocada = enfocada;
        if !self.im.is_null() {
            unsafe {
                if enfocada {
                    gtk_im_context_focus_in(self.im);
                } else {
                    gtk_im_context_focus_out(self.im);
                }
            }
        }
        self.procesar_im_pendiente();
        if !enfocada {
            self.seleccionando = false;
            self.cancelar_auto_scroll();
        }
        if self.sesion.term().focus_events {
            let sec: &[u8] = if enfocada { b"\x1b[I" } else { b"\x1b[O" };
            self.encolar_pty(TipoSalida::Foco, sec.to_vec());
        }
        self.redibujar();
    }

    fn tecla(&mut self, event: *mut GdkEvent) -> bool {
        if event.is_null() || self.cerrada {
            return false;
        }
        let mut keyval = 0u32;
        let mut estado = 0u32;
        if unsafe { gdk_event_get_keyval(event, &mut keyval) } == 0 || keyval == 0 {
            return false;
        }
        unsafe { gdk_event_get_state(event, &mut estado) };
        if estado & GDK_SUPER_MASK != 0 {
            return false;
        }
        let (shift, ctrl, alt) = entrada::modificadores(estado);
        if self.menu_ctx.is_some() {
            if keyval == GDK_KEY_ESCAPE {
                self.menu_ctx = None;
                self.redibujar();
                return true;
            }
            self.menu_ctx = None;
            self.redibujar();
        }
        if ctrl && shift && !alt {
            let letra = char::from_u32(unsafe { gdk_keyval_to_unicode(keyval) }).map(|c| c.to_ascii_lowercase());
            match letra {
                Some('c') => {
                    self.copiar();
                    return true;
                }
                Some('v') => {
                    self.pegar(false);
                    return true;
                }
                _ => {}
            }
        }
        if shift && !ctrl && !alt && matches!(keyval, GDK_KEY_PAGE_UP | GDK_KEY_PAGE_DOWN) {
            let pagina = self.rows.saturating_sub(1) as i64;
            self.scroll_by(if keyval == GDK_KEY_PAGE_UP { pagina } else { -pagina });
            return true;
        }
        let mut manejada = false;
        if !ctrl && !alt {
            manejada = unsafe { gtk_im_context_filter_keypress(self.im, event as *mut GdkEventKey) != 0 };
            self.procesar_im_pendiente();
        }
        if manejada {
            return true;
        }
        let app_cursor = self.sesion.term().app_cursor;
        if let Some(bytes) = entrada::mapear_tecla(keyval, estado, app_cursor) {
            if !bytes.is_empty() {
                self.enviar_pty(&bytes);
                return true;
            }
        }
        false
    }

    fn reportar_raton(&mut self, boton: u8, col: usize, fila: usize, soltar: bool, estado: u32, rueda: bool, tipo: TipoSalida) -> bool {
        let t0 = self.medir_inicio();
        let (modo, sgr, cols, rows) = {
            let t = self.sesion.term();
            (t.mouse, t.mouse_sgr, t.cols, t.rows)
        };
        self.anotar_mutex(t0);
        if modo == 0 || cols == 0 || rows == 0 {
            return false;
        }
        let movimiento = (32..64).contains(&boton);
        if movimiento && modo == 1000 {
            return false;
        }
        if movimiento && modo == 1002 && self.mouse_btn.is_none() {
            return false;
        }
        if self.scroll != 0 && !rueda && boton < 64 {
            return false;
        }
        let bytes = entrada::reporte_raton(
            boton,
            col.min(cols - 1) + 1,
            fila.min(rows - 1) + 1,
            soltar,
            sgr,
            entrada::modificadores_raton(estado),
        );
        self.encolar_pty(tipo, bytes);
        true
    }

    fn boton(&mut self, event: *mut GdkEvent, pulsar: bool) -> bool {
        if event.is_null() || self.cerrada {
            return false;
        }
        if let Some(d) = self.diag.as_mut() {
            d.evento_mouse();
        }
        let mut x = 0.0;
        let mut y = 0.0;
        let mut boton = 0u32;
        let mut estado = 0u32;
        if unsafe { gdk_event_get_coords(event, &mut x, &mut y) } == 0
            || unsafe { gdk_event_get_button(event, &mut boton) } == 0
        {
            return false;
        }
        unsafe { gdk_event_get_state(event, &mut estado) };
        let code = match boton {
            1 => 0,
            2 => 1,
            3 => 2,
            _ => return false,
        };
        if let Some(menu) = self.menu_ctx {
            if pulsar {
                if menu.copiar(x, y) && self.seleccion.is_some() {
                    self.menu_ctx = None;
                    self.copiar();
                    return true;
                }
                if menu.pegar(x, y) {
                    self.menu_ctx = None;
                    self.redibujar();
                    self.pegar(false);
                    return true;
                }
                if menu.copiar_literal(x, y) && self.seleccion.is_some() {
                    self.menu_ctx = None;
                    self.copiar_literal();
                    return true;
                }
                self.menu_ctx = None;
                self.redibujar();
            }
            return true;
        }
        let tipo_evento = unsafe { gdk_event_get_event_type(event) };
        let clicks = match tipo_evento {
            GDK_3BUTTON_PRESS => 3usize,
            GDK_2BUTTON_PRESS => 2,
            _ => 1,
        };
        let (col, fila) = dibujo::celda_desde_pixel(x, y, self.fuentes.ancho, self.fuentes.alto, self.cols, self.rows);
        let shift = estado & GDK_SHIFT_MASK != 0;
        let modo = self.sesion.term().mouse;
        self.ultimo_movimiento = None;
        if pulsar {
            // Si el programa capturó el ratón (modo 1000/1002/1003) y no se mantiene
            // Mayús, el evento es suyo. Con Mayús se selecciona localmente.
            if modo != 0 && !shift {
                // GTK envía GDK_BUTTON_PRESS y luego GDK_2BUTTON_PRESS/3BUTTON_PRESS
                // para el mismo clic; al programa solo se le cuenta una pulsación.
                if self.mouse_btn.is_some() && matches!(tipo_evento, GDK_2BUTTON_PRESS | GDK_3BUTTON_PRESS) {
                    return true;
                }
                if self.reportar_raton(code, col, fila, false, estado, false, TipoSalida::Boton) {
                    self.mouse_btn = Some(code);
                    return true;
                }
            }
            match boton {
                1 => {
                    let pos = self.pos_seleccion(x, y);
                    self.ultimo_puntero = Some((x, y));
                    self.cancelar_auto_scroll();
                    match clicks {
                        2 => {
                            let palabra = {
                                let t = self.sesion.term();
                                seleccion::palabra_en(&t, pos)
                            };
                            self.seleccion = palabra;
                            self.seleccion_ancla = None;
                            self.seleccionando = false;
                            if self.seleccion.is_some() {
                                self.publicar_primaria();
                            }
                            self.redibujar();
                        }
                        3 => {
                            let linea = {
                                let t = self.sesion.term();
                                seleccion::linea_en(&t, pos)
                            };
                            self.seleccion = linea;
                            self.seleccion_ancla = None;
                            self.seleccionando = false;
                            if self.seleccion.is_some() {
                                self.publicar_primaria();
                            }
                            self.redibujar();
                        }
                        _ => {
                            self.seleccion_ancla = Some(pos);
                            self.seleccion = Some((pos, pos));
                            self.seleccionando = true;
                            self.actualizar_auto_scroll();
                            self.redibujar();
                        }
                    }
                    true
                }
                2 => {
                    self.cancelar_auto_scroll();
                    self.pegar(true);
                    true
                }
                3 => {
                    let ancho = unsafe { gtk_widget_get_allocated_width(self.area) } as f64;
                    let alto = unsafe { gtk_widget_get_allocated_height(self.area) } as f64;
                    self.menu_ctx = Some(MenuCtx::nuevo(x, y, ancho, alto));
                    self.redibujar();
                    true
                }
                _ => false,
            }
        } else {
            if self.seleccionando {
                self.finalizar_seleccion();
                return true;
            }
            if let Some(b) = self.mouse_btn.take() {
                let _ = self.reportar_raton(b, col, fila, true, estado, false, TipoSalida::Boton);
                return true;
            }
            true
        }
    }

    fn movimiento(&mut self, event: *mut GdkEvent) -> bool {
        if event.is_null() || self.cerrada {
            return false;
        }
        if let Some(d) = self.diag.as_mut() {
            d.evento_mouse();
        }
        let mut x = 0.0;
        let mut y = 0.0;
        let mut estado = 0u32;
        if unsafe { gdk_event_get_coords(event, &mut x, &mut y) } == 0 {
            return false;
        }
        unsafe { gdk_event_get_state(event, &mut estado) };
        if self.menu_ctx.is_some() {
            return true;
        }
        if self.seleccionando {
            self.ultimo_puntero = Some((x, y));
            if let Some(ancla) = self.seleccion_ancla {
                let pos = self.pos_seleccion(x, y);
                let nueva = Some(seleccion::seleccion_de_celdas(ancla, pos));
                if self.seleccion != nueva {
                    self.seleccion = nueva;
                    self.redibujar();
                }
            }
            self.actualizar_auto_scroll();
            return true;
        }
        let t0 = self.medir_inicio();
        let (modo, cols, rows) = {
            let t = self.sesion.term();
            (t.mouse, t.cols, t.rows)
        };
        self.anotar_mutex(t0);
        if modo == 0 || cols == 0 || rows == 0 {
            return false;
        }
        let Some(boton) = entrada::codigo_movimiento(modo, self.mouse_btn) else {
            return false;
        };
        let (col, fila) = dibujo::celda_desde_pixel(x, y, self.fuentes.ancho, self.fuentes.alto, cols, rows);
        // El protocolo de ratón de terminal identifica celdas; mover el puntero dentro
        // de la misma celda con los mismos modificadores no aporta información nueva.
        let mods = entrada::modificadores_raton(estado);
        let clave = (modo, col, fila, mods, self.mouse_btn);
        if self.ultimo_movimiento == Some(clave) {
            return true;
        }
        self.ultimo_movimiento = Some(clave);
        self.reportar_raton(boton, col, fila, false, estado, false, TipoSalida::Movimiento)
    }

    fn rueda(&mut self, event: *mut GdkEvent) -> bool {
        if event.is_null() || self.cerrada {
            return false;
        }
        if let Some(d) = self.diag.as_mut() {
            d.evento_mouse();
        }
        let mut x = 0.0;
        let mut y = 0.0;
        let mut estado = 0u32;
        let mut direccion = -1i32;
        let mut dx = 0.0;
        let mut dy = 0.0;
        if unsafe { gdk_event_get_coords(event, &mut x, &mut y) } == 0 {
            return false;
        }
        unsafe { gdk_event_get_state(event, &mut estado) };
        let gdk_tipo = unsafe { gdk_event_get_event_type(event) };
        let tiene_direccion = unsafe { gdk_event_get_scroll_direction(event, &mut direccion) } != 0;
        let tiene_deltas = unsafe { gdk_event_get_scroll_deltas(event, &mut dx, &mut dy) } != 0;
        let lineas = entrada::lineas_evento_rueda(
            &mut self.rueda,
            tiene_direccion,
            direccion,
            tiene_deltas,
            dy,
            entrada::UNIDAD_RUEDA_LINEA,
        );
        let t0 = self.medir_inicio();
        let (modo, en_alt, sgr, cols, rows) = {
            let t = self.sesion.term();
            (t.mouse, t.in_alt(), t.mouse_sgr, t.cols, t.rows)
        };
        self.anotar_mutex(t0);
        let antes = self.scroll;
        let mut eventos_pty = 0usize;
        let mut bytes_pty = 0usize;
        let mut movido = false;
        if lineas != 0 {
            let (col, fila) = dibujo::celda_desde_pixel(x, y, self.fuentes.ancho, self.fuentes.alto, cols, rows);
            if modo != 0 {
                let code = entrada::codigo_boton_rueda(lineas);
                let muestra = entrada::reporte_raton(
                    code,
                    col.min(cols.saturating_sub(1)) + 1,
                    fila.min(rows.saturating_sub(1)) + 1,
                    false,
                    sgr,
                    entrada::modificadores_raton(estado),
                );
                for _ in 0..lineas.unsigned_abs() {
                    if self.reportar_raton(code, col, fila, false, estado, true, TipoSalida::Rueda) {
                        eventos_pty += 1;
                        bytes_pty += muestra.len();
                    } else {
                        break;
                    }
                }
                movido = true;
            } else if en_alt {
                let tecla: &[u8] = if lineas > 0 { b"\x1b[A" } else { b"\x1b[B" };
                let datos = tecla.repeat(lineas.unsigned_abs() as usize);
                eventos_pty = lineas.unsigned_abs() as usize;
                bytes_pty = datos.len();
                self.encolar_pty(TipoSalida::Rueda, datos);
                movido = true;
            } else {
                self.scroll_by(lineas as i64);
                movido = true;
            }
        }
        if let Some(d) = self.diag_raton.as_ref() {
            let tipo = if tiene_direccion {
                match direccion {
                    GDK_SCROLL_UP => "UP",
                    GDK_SCROLL_DOWN => "DOWN",
                    GDK_SCROLL_LEFT => "LEFT",
                    GDK_SCROLL_RIGHT => "RIGHT",
                    _ => "desconocida",
                }
            } else if tiene_deltas {
                "SMOOTH"
            } else {
                "desconocida"
            };
            d.log(&format!(
                "evento=scroll gdk_type={} tipo={} ret_dir={} dir={} ret_deltas={} dx={:.6} dy={:.6} unidad_linea={:.3} resto={:.3} lineas={} modo={} alt={} scroll={}->{} eventos_pty={} bytes_pty={}",
                gdk_tipo,
                tipo,
                tiene_direccion as u8,
                direccion,
                tiene_deltas as u8,
                dx,
                dy,
                entrada::UNIDAD_RUEDA_LINEA,
                self.rueda.resto(),
                lineas,
                modo,
                en_alt as u8,
                antes,
                self.scroll,
                eventos_pty,
                bytes_pty,
            ));
        }
        movido
    }

    fn dibujar(&mut self, cr: *mut Cairo) {
        if self.cerrada || cr.is_null() {
            return;
        }
        if let Some(d) = self.diag.as_mut() {
            d.repintado();
        }
        self.ajustar_tamano();
        let t0 = self.medir_inicio();
        let (vista, scroll_ok) = {
            let t = self.sesion.term();
            let s = self.scroll.min(t.scrollback.len());
            (dibujo::capturar_vista_sel(&t, s, self.enfocada, self.preedit.clone(), self.seleccion), s)
        };
        self.anotar_mutex(t0);
        self.scroll = scroll_ok;
        unsafe { dibujo::dibujar(cr, 0, 0, &self.fuentes, &vista, &mut self.iconos) };
        if let Some(menu) = self.menu_ctx.as_ref() {
            unsafe { dibujo::dibujar_menu(cr, &self.fuentes, menu, self.seleccion.is_some()) };
        }
        if !self.im.is_null() && vista.scroll == 0 {
            let cx = vista.cursor_col.min(vista.cols.saturating_sub(1));
            let cy = vista.cursor_row.min(vista.rows.saturating_sub(1));
            let rect = GdkRectangle {
                x: (PAD + cx as f64 * self.fuentes.ancho) as i32,
                y: (PAD + cy as f64 * self.fuentes.alto) as i32,
                width: self.fuentes.ancho.max(1.0) as i32,
                height: self.fuentes.alto.max(1.0) as i32,
            };
            unsafe { gtk_im_context_set_cursor_location(self.im, &rect) };
        }
    }

    fn realizar_cierre(&mut self) {
        if self.cerrada {
            return;
        }
        self.cerrada = true;
        if self.sync_source != 0 {
            unsafe { g_source_remove(self.sync_source) };
            self.sync_source = 0;
        }
        if self.redraw_source != 0 {
            unsafe { g_source_remove(self.redraw_source) };
            self.redraw_source = 0;
        }
        if self.flush_source != 0 {
            unsafe { g_source_remove(self.flush_source) };
            self.flush_source = 0;
        }
        if self.diag_source != 0 {
            unsafe { g_source_remove(self.diag_source) };
            self.diag_source = 0;
        }
        self.cancelar_auto_scroll();
        self.menu_ctx = None;
        self.clipboard_vivo.store(false, Ordering::Release);
        self.cola.vaciar();
        if self.io_source != 0 {
            unsafe { g_source_remove(self.io_source) };
            self.io_source = 0;
        }
        if !self.im.is_null() {
            unsafe {
                if self.im_commit_id != 0 {
                    g_signal_handler_disconnect(self.im as *mut c_void, self.im_commit_id);
                }
                if self.im_preedit_id != 0 {
                    g_signal_handler_disconnect(self.im as *mut c_void, self.im_preedit_id);
                }
                gtk_im_context_set_client_window(self.im, std::ptr::null_mut());
                gtk_im_context_reset(self.im);
            }
        }
        self.im_commit_id = 0;
        self.im_preedit_id = 0;
        let _ = self.sesion.cerrar(Duration::from_millis(300));
    }
}

impl Drop for App {
    fn drop(&mut self) {
        self.realizar_cierre();
        if !self.im.is_null() {
            unsafe { g_object_unref(self.im as *mut c_void) };
            self.im = std::ptr::null_mut();
        }
        if !self.canal.is_null() {
            unsafe { g_io_channel_unref(self.canal) };
            self.canal = std::ptr::null_mut();
        }
    }
}

fn con_app_bool(data: *mut c_void, por_defecto: bool, f: impl FnOnce(&mut App) -> bool) -> c_int {
    let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if data.is_null() {
            return por_defecto;
        }
        let celda = unsafe { &*(data as *const RefCell<App>) };
        match celda.try_borrow_mut() {
            Ok(mut app) => {
                let medir = app.diag.is_some();
                let t0 = if medir { Some(Instant::now()) } else { None };
                let resultado = f(&mut app);
                if let (Some(d), Some(t0)) = (app.diag.as_mut(), t0) {
                    d.tiempo_evento(t0.elapsed());
                }
                resultado
            }
            Err(_) => por_defecto,
        }
    }));
    match res {
        Ok(v) => if v { 1 } else { 0 },
        Err(_) => {
            eprintln!("lucqa-term: error interno controlado en callback GTK");
            if por_defecto { 1 } else { 0 }
        }
    }
}

fn con_app_void(data: *mut c_void, f: impl FnOnce(&mut App)) {
    let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if data.is_null() {
            return;
        }
        let celda = unsafe { &*(data as *const RefCell<App>) };
        if let Ok(mut app) = celda.try_borrow_mut() {
            let medir = app.diag.is_some();
            let t0 = if medir { Some(Instant::now()) } else { None };
            f(&mut app);
            if let (Some(d), Some(t0)) = (app.diag.as_mut(), t0) {
                d.tiempo_evento(t0.elapsed());
            }
        }
    }));
    if res.is_err() {
        eprintln!("lucqa-term: error interno controlado en callback GTK");
    }
}

extern "C" fn draw_cb(_widget: *mut GtkWidget, cr: *mut Cairo, data: *mut c_void) -> c_int {
    let _ = con_app_bool(data, true, |app| {
        app.dibujar(cr);
        true
    });
    1
}

extern "C" fn key_cb(_widget: *mut GtkWidget, event: *mut GdkEvent, data: *mut c_void) -> c_int {
    con_app_bool(data, false, |app| app.tecla(event))
}

extern "C" fn button_press_cb(widget: *mut GtkWidget, event: *mut GdkEvent, data: *mut c_void) -> c_int {
    // Fuera del préstamo de App para que el foco que dispare GTK pueda entrar en focus_cb.
    unsafe { gtk_widget_grab_focus(widget) };
    con_app_bool(data, false, |app| app.boton(event, true))
}

extern "C" fn button_release_cb(_widget: *mut GtkWidget, event: *mut GdkEvent, data: *mut c_void) -> c_int {
    con_app_bool(data, false, |app| app.boton(event, false))
}

extern "C" fn motion_cb(_widget: *mut GtkWidget, event: *mut GdkEvent, data: *mut c_void) -> c_int {
    con_app_bool(data, false, |app| app.movimiento(event))
}

extern "C" fn scroll_cb(_widget: *mut GtkWidget, event: *mut GdkEvent, data: *mut c_void) -> c_int {
    con_app_bool(data, false, |app| app.rueda(event))
}

extern "C" fn focus_in_cb(_widget: *mut GtkWidget, _event: *mut GdkEvent, data: *mut c_void) -> c_int {
    con_app_bool(data, false, |app| {
        app.foco(true);
        true
    })
}

extern "C" fn focus_out_cb(_widget: *mut GtkWidget, _event: *mut GdkEvent, data: *mut c_void) -> c_int {
    con_app_bool(data, false, |app| {
        app.foco(false);
        true
    })
}

extern "C" fn size_allocate_cb(_widget: *mut GtkWidget, _alloc: *mut c_void, data: *mut c_void) {
    con_app_void(data, |app| app.tamano_cambiado());
}

extern "C" fn realize_cb(widget: *mut GtkWidget, data: *mut c_void) {
    let gdk_window = unsafe { gtk_widget_get_window(widget) };
    if gdk_window.is_null() {
        return;
    }
    con_app_void(data, |app| {
        if !app.im.is_null() {
            unsafe { gtk_im_context_set_client_window(app.im, gdk_window) };
        }
    });
}

extern "C" fn destroy_cb(_widget: *mut GtkWidget, data: *mut c_void) {
    con_app_void(data, |app| app.realizar_cierre());
    unsafe { gtk_main_quit() };
}

extern "C" fn timeout_sync_cb(data: *mut c_void) -> c_int {
    let _ = con_app_bool(data, false, |app| {
        app.sync_source = 0;
        if !app.cerrada {
            app.redibujar();
        }
        false // el timeout es de un solo disparo
    });
    0
}

extern "C" fn timeout_redraw_cb(data: *mut c_void) -> c_int {
    let _ = con_app_bool(data, false, |app| {
        app.redraw_source = 0;
        app.repintar_coalescido();
        false // el timeout es de un solo disparo
    });
    0
}

extern "C" fn timeout_flush_cb(data: *mut c_void) -> c_int {
    let _ = con_app_bool(data, false, |app| {
        app.flush_source = 0;
        app.drenar_cola_pty();
        false // un disparo; si sigue habiendo cola se reprograma
    });
    0
}

extern "C" fn timeout_diag_cb(data: *mut c_void) -> c_int {
    con_app_bool(data, false, |app| {
        app.informar_diag();
        !app.cerrada
    })
}

extern "C" fn timeout_sel_scroll_cb(data: *mut c_void) -> c_int {
    let _ = con_app_bool(data, false, |app| {
        app.scroll_sel_source = 0;
        if app.paso_auto_scroll() && !app.cerrada {
            app.scroll_sel_source = unsafe { g_timeout_add(40, Some(timeout_sel_scroll_cb), app.data) };
        }
        false
    });
    0
}

extern "C" fn io_wake_cb(_channel: *mut GIOChannel, _cond: c_int, data: *mut c_void) -> c_int {
    let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if data.is_null() {
            return (false, None);
        }
        let celda = unsafe { &*(data as *const RefCell<App>) };
        let Ok(mut app) = celda.try_borrow_mut() else {
            return (true, None);
        };
        let keep = app.atender_despertar(data);
        let destruir = if !keep && app.sesion.eof() { Some(app.ventana) } else { None };
        (keep, destruir)
    }));
    match res {
        Ok((_keep, Some(ventana))) => {
            unsafe { gtk_widget_destroy(ventana) };
            0
        }
        Ok((keep, None)) => if keep { 1 } else { 0 },
        Err(_) => {
            eprintln!("lucqa-term: error interno controlado en callback GLib");
            0
        }
    }
}

extern "C" fn im_commit_cb(_contexto: *mut GtkIMContext, texto: *mut c_char, data: *mut c_void) {
    let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if texto.is_null() {
            return;
        }
        let bytes = unsafe { CStr::from_ptr(texto) }.to_bytes();
        if bytes.is_empty() {
            return;
        }
        PENDIENTE_IM.with(|q| q.borrow_mut().extend_from_slice(bytes));
        if !data.is_null() {
            let celda = unsafe { &*(data as *const RefCell<App>) };
            if let Ok(mut app) = celda.try_borrow_mut() {
                app.procesar_im_pendiente();
            }
        }
    }));
    if res.is_err() {
        eprintln!("lucqa-term: error interno controlado en callback del IME");
    }
}

extern "C" fn im_preedit_cb(_contexto: *mut GtkIMContext, data: *mut c_void) {
    let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        PREEDIT_CAMBIADO.with(|c| c.set(true));
        if !data.is_null() {
            let celda = unsafe { &*(data as *const RefCell<App>) };
            if let Ok(mut app) = celda.try_borrow_mut() {
                app.procesar_im_pendiente();
            }
        }
    }));
    if res.is_err() {
        eprintln!("lucqa-term: error interno controlado en callback del IME");
    }
}

fn tamano_pt() -> f64 {
    env::var("LUCQA_FONT_SIZE")
        .ok()
        .and_then(|s| s.trim().parse::<f64>().ok())
        .map_or(opts::FONT_PT as f64, |p| p.clamp(6.0, 40.0))
}

pub fn ejecutar(args: &[String]) -> i32 {
    // Opciones y entorno se preparan antes de crear el hilo lector/PTY.
    opts::load();
    let entorno = crate::headless::child_env();
    let argv = crate::headless::shell_argv(args);
    let cwd = env::current_dir()
        .ok()
        .filter(|d| d.as_os_str() != "/")
        .map(|d| d.display().to_string())
        .or_else(|| env::var("HOME").ok());

    let mut argc = 1i32;
    let prog = CString::new("lucqa-term").unwrap();
    let mut argv_gtk = [prog.as_ptr() as *mut c_char, std::ptr::null_mut()];
    let mut argv_ptr = argv_gtk.as_mut_ptr();
    let ok = unsafe { gtk_init_check(&mut argc, &mut argv_ptr) } != 0;
    if !ok || unsafe { gdk_display_get_default() }.is_null() {
        eprintln!("lucqa-term: no se pudo inicializar GTK3 (comprueba Wayland/X11 o usa --test)");
        return 1;
    }
    unsafe {
        g_set_prgname(prog.as_ptr());
        g_set_application_name(prog.as_ptr());
        gdk_set_program_class(prog.as_ptr());
    }

    let ventana = unsafe { gtk_window_new(GTK_WINDOW_TOPLEVEL) };
    if ventana.is_null() {
        eprintln!("lucqa-term: GTK3 no pudo crear la ventana");
        return 254;
    }
    let area = unsafe { gtk_drawing_area_new() };
    if area.is_null() {
        unsafe { gtk_widget_destroy(ventana) };
        eprintln!("lucqa-term: GTK3 no pudo crear el área de dibujo");
        return 254;
    }
    let contexto = unsafe { gtk_widget_get_pango_context(area) };
    let Some(fuentes) = Fuentes::nuevas(contexto, tamano_pt()) else {
        unsafe { gtk_widget_destroy(ventana) };
        eprintln!("lucqa-term: Pango no pudo preparar la fuente");
        return 254;
    };
    let (cols_iniciales, rows_iniciales) = (100usize, 30usize);
    let sesion = match Sesion::nueva(&argv, cols_iniciales as u16, rows_iniciales as u16, cwd.as_deref(), &entorno) {
        Ok(s) => s,
        Err(e) => {
            unsafe { gtk_widget_destroy(ventana) };
            eprintln!("lucqa-term: no se pudo iniciar «{}»: {e}", argv.join(" "));
            return 1;
        }
    };
    let im = unsafe { gtk_im_multicontext_new() };
    if im.is_null() {
        unsafe { gtk_widget_destroy(ventana) };
        drop(sesion);
        eprintln!("lucqa-term: GTK3 no pudo crear el contexto de entrada");
        return 254;
    }
    unsafe {
        gtk_im_context_set_use_preedit(im, 1);
        gtk_window_set_icon_name(ventana, b"utilities-terminal\0".as_ptr() as *const c_char);
        let titulo = CString::new("lucqa").unwrap();
        gtk_window_set_title(ventana, titulo.as_ptr());
        let w = (cols_iniciales as f64 * fuentes.ancho + 2.0 * PAD).round().max(1.33 * MIN_COLS as f64 * fuentes.ancho) as i32;
        let h = (rows_iniciales as f64 * fuentes.alto + 2.0 * PAD).round().max(1.33 * MIN_ROWS as f64 * fuentes.alto) as i32;
        gtk_window_set_default_size(ventana, w, h);
        gtk_window_set_resizable(ventana, 1);
        gtk_container_add(ventana, area);
        gtk_widget_set_can_focus(area, 1);
        gtk_widget_set_direction(area, GTK_TEXT_DIR_LTR);
        gtk_widget_set_size_request(
            area,
            (MIN_COLS as f64 * fuentes.ancho + 2.0 * PAD).round().max(1.0) as i32,
            (MIN_ROWS as f64 * fuentes.alto + 2.0 * PAD).round().max(1.0) as i32,
        );
        gtk_widget_add_events(
            area,
            GDK_KEY_PRESS_MASK
                | GDK_BUTTON_PRESS_MASK
                | GDK_BUTTON_RELEASE_MASK
                | GDK_POINTER_MOTION_MASK
                | GDK_SCROLL_MASK
                | GDK_SMOOTH_SCROLL_MASK
                | GDK_FOCUS_CHANGE_MASK
                | GDK_STRUCTURE_MASK,
        );
    }

    let despertador = sesion.despertador();
    let diag = super::diagnostico::activo_por_entorno();
    let diag_raton = super::diagnostico::DiagRaton::activo_por_entorno();
    let app = Box::new(RefCell::new(App {
        ventana,
        area,
        im,
        fuentes,
        iconos: Iconos::nuevos(),
        sesion,
        despertador,
        data: std::ptr::null_mut(),
        io_source: 512,
        sync_source: 0,
        redraw_source: 0,
        flush_source: 0,
        cola: ColaSalida::nueva(),
        ultimo_movimiento: None,
        rueda: entrada::AcumuladorRueda::nuevo(),
        diag,
        diag_source: 0,
        diag_raton,
        seleccion: None,
        seleccion_ancla: None,
        seleccionando: false,
        ultimo_puntero: None,
        scroll_sel_source: 0,
        menu_ctx: None,
        clipboard_vivo: Arc::new(AtomicBool::new(true)),
        im_commit_id: 61,
        im_preedit_id: 62,
        canal: std::ptr::null_mut(),
        scroll: 0,
        mouse_btn: None,
        enfocada: false,
        preedit: String::new(),
        titulo: "lucqa".into(),
        cols: cols_iniciales,
        rows: rows_iniciales,
        cerrada: false,
        ultimas_filas: Vec::new(),
        ultimo_cursor: None,
        ultimo_scroll: 0,
        ultimo_cols: 0,
        ultimo_rows: 0,
        ultimo_preedit: String::new(),
        ultimo_enfocada: false,
        ultimo_cursor_style: 0,
    }));
    let data = &*app as *const RefCell<App> as *mut c_void;
    {
        let mut a = app.borrow_mut();
        a.data = data;
        if a.diag.is_some() {
            a.diag_source = unsafe { g_timeout_add(1000, Some(timeout_diag_cb), data) };
        }
    }

    // Contexto de entrada: commit/preedit propios del hilo principal.
    let (commit_id, preedit_id) = unsafe {
        (
            conectar(im as *mut c_void, "commit", im_commit_cb as *const c_void, data),
            conectar(im as *mut c_void, "preedit-changed", im_preedit_cb as *const c_void, data),
        )
    };
    {
        let mut a = app.borrow_mut();
        a.im_commit_id = commit_id as usize;
        a.im_preedit_id = preedit_id as usize;
    }

    // Canal GLib para despertar el hilo principal desde el lector.
    let fd = app.borrow().despertador.fd_lectura();
    let canal = unsafe { g_io_channel_unix_new(fd) };
    if canal.is_null() {
        unsafe { gtk_widget_destroy(ventana) };
        eprintln!("lucqa-term: GLib no pudo crear el canal de eventos");
        return 254;
    }
    let io_source = unsafe {
        g_io_add_watch(
            canal,
            G_IO_IN | G_IO_HUP | G_IO_ERR | G_IO_NVAL,
            Some(io_wake_cb),
            data,
        )
    };
    {
        let mut a = app.borrow_mut();
        a.canal = canal;
        a.io_source = io_source;
    }

    unsafe {
        conectar(ventana as *mut c_void, "destroy", destroy_cb as *const c_void, data);
        conectar(area as *mut c_void, "draw", draw_cb as *const c_void, data);
        conectar(area as *mut c_void, "key-press-event", key_cb as *const c_void, data);
        conectar(area as *mut c_void, "button-press-event", button_press_cb as *const c_void, data);
        conectar(area as *mut c_void, "button-release-event", button_release_cb as *const c_void, data);
        conectar(area as *mut c_void, "motion-notify-event", motion_cb as *const c_void, data);
        conectar(area as *mut c_void, "scroll-event", scroll_cb as *const c_void, data);
        conectar(area as *mut c_void, "focus-in-event", focus_in_cb as *const c_void, data);
        conectar(area as *mut c_void, "focus-out-event", focus_out_cb as *const c_void, data);
        conectar(area as *mut c_void, "size-allocate", size_allocate_cb as *const c_void, data);
        conectar(area as *mut c_void, "realize", realize_cb as *const c_void, data);
        gtk_widget_show_all(ventana);
        gtk_widget_grab_focus(area);
        let gdk_window = gtk_widget_get_window(area);
        if !gdk_window.is_null() {
            gtk_im_context_set_client_window(im, gdk_window);
        }
        gtk_main();
    }
    app.borrow_mut().realizar_cierre();
    // App::drop libera el contexto IM y el canal GLib después de que gtk_main terminó.
    drop(app);
    0
}
