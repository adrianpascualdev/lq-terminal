//! Declaraciones FFI manuales para GTK3, GDK, Cairo, Pango, GLib y GObject.
//!
//! Los objetos nativos son tipos opacos: solo se usan punteros y se comprueban los
//! retornos nulos antes de llamar. Los wrappers RAII liberan lo que poseemos nosotros
//! (descripciones de fuente, layouts, métricas y superficies Cairo).

use std::ffi::{c_char, c_int, c_uint, c_void, CString};


#[repr(C)]
pub struct GtkWidget {
    _private: [u8; 0],
}
#[repr(C)]
pub struct GtkIMContext {
    _private: [u8; 0],
}
#[repr(C)]
pub struct GdkWindow {
    _private: [u8; 0],
}
#[repr(C)]
pub struct GdkEvent {
    _private: [u8; 0],
}
#[repr(C)]
pub struct GdkEventKey {
    _private: [u8; 0],
}
#[repr(C)]
pub struct GdkDisplay {
    _private: [u8; 0],
}
#[repr(C)]
pub struct GtkClipboard {
    _private: [u8; 0],
}
#[repr(C)]
pub struct GIOChannel {
    _private: [u8; 0],
}
#[repr(C)]
pub struct PangoContext {
    _private: [u8; 0],
}
#[repr(C)]
pub struct PangoLayout {
    _private: [u8; 0],
}
#[repr(C)]
pub struct PangoFontDescription {
    _private: [u8; 0],
}
#[repr(C)]
pub struct PangoFontMetrics {
    _private: [u8; 0],
}
#[repr(C)]
pub struct PangoAttrList {
    _private: [u8; 0],
}
#[repr(C)]
pub struct Cairo {
    _private: [u8; 0],
}
#[repr(C)]
pub struct CairoSurface {
    _private: [u8; 0],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct GdkRectangle {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

/// GCallback de GLib: `void (*)(void)`. Los callbacks concretos se convierten con
/// cuidado en `conectar`; nunca se invoca este tipo directamente.
pub type GCallback = Option<unsafe extern "C" fn()>;
pub type GSourceFunc = Option<unsafe extern "C" fn(*mut c_void) -> i32>;
pub type GIOFunc = Option<unsafe extern "C" fn(*mut GIOChannel, c_int, *mut c_void) -> i32>;
pub type GClosureNotify = Option<unsafe extern "C" fn(*mut c_void, *mut c_void)>;
pub type GtkClipboardTextReceivedFunc =
    Option<unsafe extern "C" fn(*mut GtkClipboard, *const c_char, *mut c_void)>;

pub const GTK_WINDOW_TOPLEVEL: c_int = 0;
pub const GTK_TEXT_DIR_LTR: c_int = 0;
pub const PANGO_SCALE: c_int = 1024;
pub const PANGO_WEIGHT_BOLD: c_int = 700;
pub const PANGO_STYLE_ITALIC: c_int = 2;
pub const PANGO_WRAP_CHAR: c_int = 2;
pub const PANGO_ALIGN_LEFT: c_int = 0;
pub const CAIRO_FORMAT_ARGB32: c_int = 0;
pub const CAIRO_STATUS_SUCCESS: c_int = 0;
pub const CAIRO_STATUS_READ_ERROR: c_int = 9;

pub const GDK_SHIFT_MASK: u32 = 1 << 0;
pub const GDK_LOCK_MASK: u32 = 1 << 1;
pub const GDK_CONTROL_MASK: u32 = 1 << 2;
pub const GDK_MOD1_MASK: u32 = 1 << 3;
pub const GDK_SUPER_MASK: u32 = 1 << 26;

pub const GDK_POINTER_MOTION_MASK: c_int = 1 << 2;
pub const GDK_BUTTON_PRESS_MASK: c_int = 1 << 8;
pub const GDK_BUTTON_RELEASE_MASK: c_int = 1 << 9;
pub const GDK_KEY_PRESS_MASK: c_int = 1 << 10;
pub const GDK_FOCUS_CHANGE_MASK: c_int = 1 << 14;
pub const GDK_STRUCTURE_MASK: c_int = 1 << 15;
pub const GDK_SCROLL_MASK: c_int = 1 << 21;
pub const GDK_SMOOTH_SCROLL_MASK: c_int = 1 << 23;

pub const GDK_SCROLL_UP: c_int = 0;
pub const GDK_SCROLL_DOWN: c_int = 1;
pub const GDK_SCROLL_LEFT: c_int = 2;
pub const GDK_SCROLL_RIGHT: c_int = 3;
pub const GDK_SCROLL_SMOOTH: c_int = 4;

pub const GDK_BUTTON_PRESS: c_int = 4;
pub const GDK_2BUTTON_PRESS: c_int = 5;
pub const GDK_3BUTTON_PRESS: c_int = 6;
pub const GDK_BUTTON_RELEASE: c_int = 7;
pub const GDK_SCROLL: c_int = 31;

pub const G_IO_IN: c_int = 1;
pub const G_IO_ERR: c_int = 8;
pub const G_IO_HUP: c_int = 16;
pub const G_IO_NVAL: c_int = 32;

pub const GDK_KEY_BACKSPACE: u32 = 0xff08;
pub const GDK_KEY_TAB: u32 = 0xff09;
pub const GDK_KEY_RETURN: u32 = 0xff0d;
pub const GDK_KEY_ESCAPE: u32 = 0xff1b;
pub const GDK_KEY_DELETE: u32 = 0xffff;
pub const GDK_KEY_INSERT: u32 = 0xff63;
pub const GDK_KEY_HOME: u32 = 0xff50;
pub const GDK_KEY_LEFT: u32 = 0xff51;
pub const GDK_KEY_UP: u32 = 0xff52;
pub const GDK_KEY_RIGHT: u32 = 0xff53;
pub const GDK_KEY_DOWN: u32 = 0xff54;
pub const GDK_KEY_PAGE_UP: u32 = 0xff55;
pub const GDK_KEY_PAGE_DOWN: u32 = 0xff56;
pub const GDK_KEY_END: u32 = 0xff57;
pub const GDK_KEY_KP_TAB: u32 = 0xff89;
pub const GDK_KEY_KP_ENTER: u32 = 0xff8d;
pub const GDK_KEY_KP_HOME: u32 = 0xff95;
pub const GDK_KEY_KP_LEFT: u32 = 0xff96;
pub const GDK_KEY_KP_UP: u32 = 0xff97;
pub const GDK_KEY_KP_RIGHT: u32 = 0xff98;
pub const GDK_KEY_KP_DOWN: u32 = 0xff99;
pub const GDK_KEY_KP_PAGE_UP: u32 = 0xff9a;
pub const GDK_KEY_KP_PAGE_DOWN: u32 = 0xff9b;
pub const GDK_KEY_KP_END: u32 = 0xff9c;
pub const GDK_KEY_KP_INSERT: u32 = 0xff9e;
pub const GDK_KEY_KP_DELETE: u32 = 0xff9f;
pub const GDK_KEY_F1: u32 = 0xffbe;
pub const GDK_KEY_F4: u32 = 0xffc1;
pub const GDK_KEY_F5: u32 = 0xffc2;
pub const GDK_KEY_F12: u32 = 0xffc9;
pub const GDK_KEY_ISO_LEFT_TAB: u32 = 0xfe20;
pub const GDK_KEY_ISO_ENTER: u32 = 0xfe34;

#[link(name = "gtk-3")]
extern "C" {
    pub fn gtk_init_check(argc: *mut c_int, argv: *mut *mut *mut c_char) -> i32;
    pub fn gtk_main();
    pub fn gtk_main_quit();
    pub fn gtk_window_new(tipo: c_int) -> *mut GtkWidget;
    pub fn gtk_window_set_title(ventana: *mut GtkWidget, titulo: *const c_char);
    pub fn gtk_window_set_default_size(ventana: *mut GtkWidget, ancho: c_int, alto: c_int);
    pub fn gtk_window_set_resizable(ventana: *mut GtkWidget, redimensionable: i32);
    pub fn gtk_window_set_icon_name(ventana: *mut GtkWidget, nombre: *const c_char);
    pub fn gtk_container_add(contenedor: *mut GtkWidget, hijo: *mut GtkWidget);
    pub fn gtk_drawing_area_new() -> *mut GtkWidget;
    pub fn gtk_widget_show_all(widget: *mut GtkWidget);
    pub fn gtk_widget_destroy(widget: *mut GtkWidget);
    pub fn gtk_widget_grab_focus(widget: *mut GtkWidget);
    pub fn gtk_widget_set_can_focus(widget: *mut GtkWidget, puede: i32);
    pub fn gtk_widget_add_events(widget: *mut GtkWidget, eventos: c_int);
    pub fn gtk_widget_get_allocated_width(widget: *mut GtkWidget) -> c_int;
    pub fn gtk_widget_get_allocated_height(widget: *mut GtkWidget) -> c_int;
    pub fn gtk_widget_get_window(widget: *mut GtkWidget) -> *mut GdkWindow;
    pub fn gtk_widget_queue_draw(widget: *mut GtkWidget);
    pub fn gtk_widget_queue_draw_area(widget: *mut GtkWidget, x: c_int, y: c_int, ancho: c_int, alto: c_int);
    pub fn gtk_widget_set_size_request(widget: *mut GtkWidget, ancho: c_int, alto: c_int);
    pub fn gtk_widget_get_pango_context(widget: *mut GtkWidget) -> *mut PangoContext;
    pub fn gtk_widget_get_scale_factor(widget: *mut GtkWidget) -> i32;
    pub fn gtk_widget_set_direction(widget: *mut GtkWidget, direccion: c_int);
    pub fn gtk_im_multicontext_new() -> *mut GtkIMContext;
    pub fn gtk_im_context_set_use_preedit(contexto: *mut GtkIMContext, usar: i32);
    pub fn gtk_im_context_filter_keypress(contexto: *mut GtkIMContext, evento: *mut GdkEventKey) -> i32;
    pub fn gtk_im_context_focus_in(contexto: *mut GtkIMContext);
    pub fn gtk_im_context_focus_out(contexto: *mut GtkIMContext);
    pub fn gtk_im_context_reset(contexto: *mut GtkIMContext);
    pub fn gtk_im_context_set_client_window(contexto: *mut GtkIMContext, ventana: *mut GdkWindow);
    pub fn gtk_im_context_set_cursor_location(contexto: *mut GtkIMContext, area: *const GdkRectangle);
    pub fn gtk_im_context_get_preedit_string(
        contexto: *mut GtkIMContext,
        texto: *mut *mut c_char,
        atributos: *mut *mut PangoAttrList,
        cursor: *mut c_int,
    );
    pub fn gtk_clipboard_get(seleccion: *mut c_void) -> *mut GtkClipboard;
    pub fn gtk_clipboard_set_text(clipboard: *mut GtkClipboard, texto: *const c_char, longitud: c_int);
    pub fn gtk_clipboard_request_text(
        clipboard: *mut GtkClipboard,
        funcion: GtkClipboardTextReceivedFunc,
        dato: *mut c_void,
    );
    pub fn gtk_clipboard_clear(clipboard: *mut GtkClipboard);
}

#[link(name = "gdk-3")]
extern "C" {
    pub fn gdk_display_get_default() -> *mut GdkDisplay;
    pub fn gdk_display_get_name(display: *mut GdkDisplay) -> *const c_char;
    pub fn gdk_set_program_class(clase: *const c_char);
    pub fn gdk_event_get_event_type(evento: *mut GdkEvent) -> c_int;
    pub fn gdk_event_get_keyval(evento: *mut GdkEvent, keyval: *mut c_uint) -> i32;
    pub fn gdk_event_get_state(evento: *mut GdkEvent, estado: *mut u32) -> i32;
    pub fn gdk_event_get_coords(evento: *mut GdkEvent, x: *mut f64, y: *mut f64) -> i32;
    pub fn gdk_event_get_button(evento: *mut GdkEvent, boton: *mut c_uint) -> i32;
    pub fn gdk_event_get_scroll_direction(evento: *mut GdkEvent, direccion: *mut c_int) -> i32;
    pub fn gdk_event_get_scroll_deltas(evento: *mut GdkEvent, dx: *mut f64, dy: *mut f64) -> i32;
    pub fn gdk_keyval_to_unicode(keyval: c_uint) -> u32;
    pub fn gdk_atom_intern_static_string(nombre: *const c_char) -> *mut c_void;
}

#[link(name = "glib-2.0")]
extern "C" {
    pub fn g_set_prgname(nombre: *const c_char);
    pub fn g_set_application_name(nombre: *const c_char);
    pub fn g_free(memoria: *mut c_void);
    pub fn g_io_channel_unix_new(fd: c_int) -> *mut GIOChannel;
    pub fn g_io_channel_unref(canal: *mut GIOChannel);
    pub fn g_io_add_watch(canal: *mut GIOChannel, condicion: c_int, funcion: GIOFunc, dato: *mut c_void) -> c_uint;
    pub fn g_source_remove(etiqueta: c_uint) -> i32;
    pub fn g_timeout_add(intervalo: c_uint, funcion: GSourceFunc, dato: *mut c_void) -> c_uint;
    pub fn g_idle_add(funcion: GSourceFunc, dato: *mut c_void) -> c_uint;
}

#[link(name = "gobject-2.0")]
extern "C" {
    pub fn g_signal_connect_data(
        instancia: *mut c_void,
        senal: *const c_char,
        callback: GCallback,
        dato: *mut c_void,
        destroy: GClosureNotify,
        flags: c_int,
    ) -> usize;
    pub fn g_signal_handler_disconnect(instancia: *mut c_void, id: usize);
    pub fn g_object_unref(objeto: *mut c_void);
}

#[link(name = "pangocairo-1.0")]
extern "C" {
    pub fn pango_cairo_create_layout(cr: *mut Cairo) -> *mut PangoLayout;
    pub fn pango_cairo_create_context(cr: *mut Cairo) -> *mut PangoContext;
    pub fn pango_cairo_show_layout(cr: *mut Cairo, layout: *mut PangoLayout);
}

#[link(name = "pango-1.0")]
extern "C" {
    pub fn pango_font_description_new() -> *mut PangoFontDescription;
    pub fn pango_font_description_free(desc: *mut PangoFontDescription);
    pub fn pango_font_description_set_family(desc: *mut PangoFontDescription, familia: *const c_char);
    pub fn pango_font_description_set_size(desc: *mut PangoFontDescription, tamano: c_int);
    pub fn pango_font_description_set_weight(desc: *mut PangoFontDescription, peso: c_int);
    pub fn pango_font_description_set_style(desc: *mut PangoFontDescription, estilo: c_int);
    pub fn pango_context_get_metrics(contexto: *mut PangoContext, desc: *const PangoFontDescription, idioma: *const c_void) -> *mut PangoFontMetrics;
    pub fn pango_font_metrics_get_ascent(metricas: *mut PangoFontMetrics) -> c_int;
    pub fn pango_font_metrics_get_descent(metricas: *mut PangoFontMetrics) -> c_int;
    pub fn pango_font_metrics_get_height(metricas: *mut PangoFontMetrics) -> c_int;
    pub fn pango_font_metrics_unref(metricas: *mut PangoFontMetrics);
    pub fn pango_layout_new(contexto: *mut PangoContext) -> *mut PangoLayout;
    pub fn pango_layout_set_font_description(layout: *mut PangoLayout, desc: *const PangoFontDescription);
    pub fn pango_layout_set_text(layout: *mut PangoLayout, texto: *const c_char, longitud: c_int);
    pub fn pango_layout_set_single_paragraph_mode(layout: *mut PangoLayout, activo: i32);
    pub fn pango_layout_set_auto_dir(layout: *mut PangoLayout, activo: i32);
    pub fn pango_layout_set_width(layout: *mut PangoLayout, ancho: c_int);
    pub fn pango_layout_set_wrap(layout: *mut PangoLayout, modo: c_int);
    pub fn pango_layout_get_size(layout: *mut PangoLayout, ancho: *mut c_int, alto: *mut c_int);
    pub fn pango_layout_get_baseline(layout: *mut PangoLayout) -> c_int;
    pub fn pango_attr_list_unref(lista: *mut PangoAttrList);
}

#[link(name = "cairo")]
extern "C" {
    pub fn cairo_set_source_rgb(cr: *mut Cairo, r: f64, g: f64, b: f64);
    pub fn cairo_set_source_surface(cr: *mut Cairo, superficie: *mut CairoSurface, x: f64, y: f64);
    pub fn cairo_rectangle(cr: *mut Cairo, x: f64, y: f64, ancho: f64, alto: f64);
    pub fn cairo_fill(cr: *mut Cairo);
    pub fn cairo_fill_preserve(cr: *mut Cairo);
    pub fn cairo_stroke(cr: *mut Cairo);
    pub fn cairo_move_to(cr: *mut Cairo, x: f64, y: f64);
    pub fn cairo_line_to(cr: *mut Cairo, x: f64, y: f64);
    pub fn cairo_arc(cr: *mut Cairo, xc: f64, yc: f64, radio: f64, ang1: f64, ang2: f64);
    pub fn cairo_close_path(cr: *mut Cairo);
    pub fn cairo_new_path(cr: *mut Cairo);
    pub fn cairo_set_line_width(cr: *mut Cairo, ancho: f64);
    pub fn cairo_save(cr: *mut Cairo);
    pub fn cairo_restore(cr: *mut Cairo);
    pub fn cairo_paint(cr: *mut Cairo);
    pub fn cairo_clip_extents(cr: *mut Cairo, x1: *mut f64, y1: *mut f64, x2: *mut f64, y2: *mut f64);
    pub fn cairo_translate(cr: *mut Cairo, tx: f64, ty: f64);
    pub fn cairo_scale(cr: *mut Cairo, sx: f64, sy: f64);
    pub fn cairo_image_surface_create_from_png_stream(
        leer: unsafe extern "C" fn(*mut c_void, *mut u8, c_uint) -> c_int,
        cierre: *mut c_void,
    ) -> *mut CairoSurface;
    pub fn cairo_image_surface_create(formato: c_int, ancho: c_int, alto: c_int) -> *mut CairoSurface;
    pub fn cairo_image_surface_get_width(superficie: *mut CairoSurface) -> c_int;
    pub fn cairo_image_surface_get_height(superficie: *mut CairoSurface) -> c_int;
    pub fn cairo_image_surface_get_data(superficie: *mut CairoSurface) -> *mut u8;
    pub fn cairo_image_surface_get_stride(superficie: *mut CairoSurface) -> c_int;
    pub fn cairo_surface_status(superficie: *mut CairoSurface) -> c_int;
    pub fn cairo_surface_flush(superficie: *mut CairoSurface);
    pub fn cairo_surface_destroy(superficie: *mut CairoSurface);
    pub fn cairo_create(superficie: *mut CairoSurface) -> *mut Cairo;
    pub fn cairo_destroy(cr: *mut Cairo);
}

/// Conecta una señal GObject con un callback C concreto. El `transmute` convierte
/// el puntero de función al tipo genérico GCallback de GLib; ambas representaciones
/// son punteros del mismo tamaño en la ABI C.
pub unsafe fn conectar(objeto: *mut c_void, senal: &str, callback: *const c_void, dato: *mut c_void) -> usize {
    let Ok(nombre) = CString::new(senal) else {
        return 0;
    };
    // SAFETY: `callback` es una función `unsafe extern "C"` con la firma exacta que
    // espera la señal de GTK/GLib a la que se conecta; solo se usa como GCallback.
    let cb: GCallback = std::mem::transmute(callback);
    g_signal_connect_data(objeto, nombre.as_ptr(), cb, dato, None, 0)
}

/// Descripción Pango poseída por Rust (`pango_font_description_free` al soltar).
pub struct DescripcionPango {
    ptr: *mut PangoFontDescription,
}

impl DescripcionPango {
    pub fn nueva() -> Option<Self> {
        let ptr = unsafe { pango_font_description_new() };
        (!ptr.is_null()).then_some(Self { ptr })
    }

    pub fn as_ptr(&self) -> *mut PangoFontDescription {
        self.ptr
    }
}

impl Drop for DescripcionPango {
    fn drop(&mut self) {
        unsafe { pango_font_description_free(self.ptr) };
    }
}

/// Métricas Pango poseídas por Rust (`pango_font_metrics_unref` al soltar).
pub struct MetricasPango {
    ptr: *mut PangoFontMetrics,
}

impl MetricasPango {
    pub fn desde_contexto(contexto: *mut PangoContext, desc: *const PangoFontDescription) -> Option<Self> {
        if contexto.is_null() || desc.is_null() {
            return None;
        }
        let ptr = unsafe { pango_context_get_metrics(contexto, desc, std::ptr::null()) };
        (!ptr.is_null()).then_some(Self { ptr })
    }

    pub fn ascenso(&self) -> i32 {
        unsafe { pango_font_metrics_get_ascent(self.ptr) }
    }

    pub fn descenso(&self) -> i32 {
        unsafe { pango_font_metrics_get_descent(self.ptr) }
    }

    pub fn altura(&self) -> i32 {
        unsafe { pango_font_metrics_get_height(self.ptr) }
    }
}

impl Drop for MetricasPango {
    fn drop(&mut self) {
        unsafe { pango_font_metrics_unref(self.ptr) };
    }
}

/// Layout Pango poseído por Rust (`g_object_unref` al soltar).
pub struct LayoutPango {
    ptr: *mut PangoLayout,
}

impl LayoutPango {
    pub fn nuevo(contexto: *mut PangoContext) -> Option<Self> {
        if contexto.is_null() {
            return None;
        }
        let ptr = unsafe { pango_layout_new(contexto) };
        (!ptr.is_null()).then_some(Self { ptr })
    }

    pub fn desde_cairo(cr: *mut Cairo) -> Option<Self> {
        if cr.is_null() {
            return None;
        }
        let ptr = unsafe { pango_cairo_create_layout(cr) };
        (!ptr.is_null()).then_some(Self { ptr })
    }

    pub fn as_ptr(&self) -> *mut PangoLayout {
        self.ptr
    }
}

impl Drop for LayoutPango {
    fn drop(&mut self) {
        if !self.ptr.is_null() {
            unsafe { g_object_unref(self.ptr as *mut c_void) };
        }
    }
}

/// Superficie PNG de Cairo poseída por Rust (`cairo_surface_destroy` al soltar).
pub struct SuperficieCairo {
    ptr: *mut CairoSurface,
}

struct LectorPng<'a> {
    datos: &'a [u8],
    pos: usize,
}

unsafe extern "C" fn leer_png(cierre: *mut c_void, salida: *mut u8, longitud: c_uint) -> c_int {
    // No debe ningún panic cruzar hacia Cairo: la lectura de bytes no falla, pero se
    // protege igualmente la frontera FFI.
    let resultado = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if cierre.is_null() || salida.is_null() {
            return CAIRO_STATUS_READ_ERROR;
        }
        let lector = &mut *(cierre as *mut LectorPng);
        let pedidos = longitud as usize;
        let restantes = lector.datos.len().saturating_sub(lector.pos);
        if restantes < pedidos {
            return CAIRO_STATUS_READ_ERROR;
        }
        if pedidos > 0 {
            std::ptr::copy_nonoverlapping(lector.datos.as_ptr().add(lector.pos), salida, pedidos);
            lector.pos += pedidos;
        }
        CAIRO_STATUS_SUCCESS
    }));
    resultado.unwrap_or(CAIRO_STATUS_READ_ERROR)
}

impl SuperficieCairo {
    pub fn desde_png(datos: &[u8]) -> Option<Self> {
        if datos.is_empty() {
            return None;
        }
        let mut lector = LectorPng { datos, pos: 0 };
        let ptr = unsafe {
            cairo_image_surface_create_from_png_stream(leer_png, &mut lector as *mut LectorPng as *mut c_void)
        };
        if ptr.is_null() {
            return None;
        }
        if unsafe { cairo_surface_status(ptr) } != CAIRO_STATUS_SUCCESS {
            unsafe { cairo_surface_destroy(ptr) };
            return None;
        }
        Some(Self { ptr })
    }

    pub fn ancho(&self) -> i32 {
        unsafe { cairo_image_surface_get_width(self.ptr) }
    }

    pub fn alto(&self) -> i32 {
        unsafe { cairo_image_surface_get_height(self.ptr) }
    }

    pub fn as_ptr(&self) -> *mut CairoSurface {
        self.ptr
    }
}

impl Drop for SuperficieCairo {
    fn drop(&mut self) {
        if !self.ptr.is_null() {
            unsafe { cairo_surface_destroy(self.ptr) };
        }
    }
}
