//! Diagnóstico opcional activado con `LUCQA_GUI_DIAG=1` (desactivado por defecto).
//!
//! No interviene en el camino caliente salvo una comprobación de `Option`: resume una
//! vez por segundo eventos de ratón, eventos/bytes enviados al PTY, repintados, cola,
//! tiempo de callbacks y espera de mutex, además de CPU/RSS/PSS/hilos/fds de
//! `/proc/self`. Sirve para reproducir y comparar estrés sin instrumentar con strace.

use std::fs;
use std::time::{Duration, Instant};

pub struct Diagnostico {
    ultimo: Instant,
    mouse: u64,
    pty_eventos: u64,
    pty_bytes: u64,
    repintados: u64,
    cola_max: usize,
    cola_descartados_prev: u64,
    eventos_ns: u64,
    eventos_n: u64,
    mutex_espera_ns: u64,
    ticks_previos: Option<u64>,
    hz: f64,
}

fn leer_ticks_cpu() -> Option<u64> {
    let texto = fs::read_to_string("/proc/self/stat").ok()?;
    let cierre = texto.rfind(')')?;
    let campos: Vec<&str> = texto.get(cierre + 2..)?.split_whitespace().collect();
    let utime = campos.get(11)?.parse::<u64>().ok()?;
    let stime = campos.get(12)?.parse::<u64>().ok()?;
    Some(utime.saturating_add(stime))
}

fn leer_memoria() -> (u64, u64) {
    let Ok(texto) = fs::read_to_string("/proc/self/smaps_rollup") else {
        return (0, 0);
    };
    let mut rss = 0u64;
    let mut pss = 0u64;
    for linea in texto.lines() {
        if let Some(v) = linea.strip_prefix("Rss:") {
            rss = v.split_whitespace().next().and_then(|n| n.parse().ok()).unwrap_or(0);
        } else if let Some(v) = linea.strip_prefix("Pss:") {
            pss = v.split_whitespace().next().and_then(|n| n.parse().ok()).unwrap_or(0);
        }
    }
    (rss, pss)
}

fn contar_dir(ruta: &str) -> usize {
    fs::read_dir(ruta).map(|rd| rd.count()).unwrap_or(0)
}

/// Devuelve un diagnóstico de rueda/ratón solo si `LUCQA_MOUSE_DIAG` está activo.
/// Registra únicamente datos de eventos GDK y estado de scroll/PTY, nunca teclas ni
/// contenido del terminal.
pub struct DiagRaton {
    pub backend: String,
}

impl DiagRaton {
    pub fn activo_por_entorno() -> Option<Self> {
        let valor = std::env::var("LUCQA_MOUSE_DIAG").ok()?;
        if matches!(valor.trim().to_ascii_lowercase().as_str(), "" | "0" | "no" | "false" | "off") {
            return None;
        }
        let backend = match std::env::var("GDK_BACKEND").ok().map(|s| s.to_ascii_lowercase()) {
            Some(b) if b.contains("wayland") => "wayland".to_string(),
            Some(b) if b.contains("x11") => "x11".to_string(),
            _ => {
                let display = unsafe {
                    let d = super::ffi::gdk_display_get_default();
                    if d.is_null() {
                        String::new()
                    } else {
                        let p = super::ffi::gdk_display_get_name(d);
                        if p.is_null() {
                            String::new()
                        } else {
                            std::ffi::CStr::from_ptr(p).to_string_lossy().into_owned()
                        }
                    }
                };
                if display.starts_with(':') { "x11".to_string() } else { "wayland".to_string() }
            }
        };
        Some(Self { backend })
    }

    pub fn log(&self, detalle: &str) {
        eprintln!("lucqa-term mouse-diag: backend={} {detalle}", self.backend);
    }
}

/// Devuelve un diagnóstico solo si `LUCQA_GUI_DIAG` está activo.
pub fn activo_por_entorno() -> Option<Diagnostico> {
    let valor = std::env::var("LUCQA_GUI_DIAG").ok()?;
    if matches!(valor.trim().to_ascii_lowercase().as_str(), "" | "0" | "no" | "false" | "off") {
        return None;
    }
    Some(Diagnostico::nuevo())
}

impl Diagnostico {
    pub fn nuevo() -> Self {
        let ahora = Instant::now();
        let ticks = leer_ticks_cpu();
        let hz = crate::procfs::clock_ticks_per_sec().max(1) as f64;
        Self {
            ultimo: ahora,
            mouse: 0,
            pty_eventos: 0,
            pty_bytes: 0,
            repintados: 0,
            cola_max: 0,
            cola_descartados_prev: 0,
            eventos_ns: 0,
            eventos_n: 0,
            mutex_espera_ns: 0,
            ticks_previos: ticks,
            hz,
        }
    }

    pub fn evento_mouse(&mut self) {
        self.mouse += 1;
    }

    pub fn evento_pty(&mut self, bytes: usize) {
        self.pty_eventos += 1;
        self.pty_bytes = self.pty_bytes.saturating_add(bytes as u64);
    }

    pub fn repintado(&mut self) {
        self.repintados += 1;
    }

    pub fn observar_cola(&mut self, longitud: usize) {
        self.cola_max = self.cola_max.max(longitud);
    }

    pub fn tiempo_evento(&mut self, duracion: Duration) {
        self.eventos_ns = self.eventos_ns.saturating_add(duracion.as_nanos() as u64);
        self.eventos_n += 1;
    }

    pub fn tiempo_mutex(&mut self, duracion: Duration) {
        self.mutex_espera_ns = self.mutex_espera_ns.saturating_add(duracion.as_nanos() as u64);
    }

    pub fn informe(&mut self, cola_actual: usize, descartados: u64) -> String {
        let ahora = Instant::now();
        let dt = ahora.duration_since(self.ultimo).as_secs_f64().max(1e-6);
        let cpu = match (self.ticks_previos, leer_ticks_cpu()) {
            (Some(prev), Some(act)) => {
                self.ticks_previos = Some(act);
                act.saturating_sub(prev) as f64 / self.hz / dt * 100.0
            }
            (None, Some(act)) => {
                self.ticks_previos = Some(act);
                0.0
            }
            _ => 0.0,
        };
        let (rss, pss) = leer_memoria();
        let linea = format!(
            "lucqa-term diag: mouse_recibidos/s={:.0} eventos_pty/s={:.0} bytes_pty/s={:.0} repintados/s={:.0} cola={} cola_max={} descartados={} evento_medio_us={:.1} mutex_espera_ms={:.3} cpu%={:.2} rss_kb={} pss_kb={} hilos={} fds={}",
            self.mouse as f64 / dt,
            self.pty_eventos as f64 / dt,
            self.pty_bytes as f64 / dt,
            self.repintados as f64 / dt,
            cola_actual,
            self.cola_max,
            descartados.saturating_sub(self.cola_descartados_prev),
            if self.eventos_n > 0 { self.eventos_ns as f64 / self.eventos_n as f64 / 1000.0 } else { 0.0 },
            self.mutex_espera_ns as f64 / 1_000_000.0,
            cpu,
            rss,
            pss,
            contar_dir("/proc/self/task"),
            contar_dir("/proc/self/fd"),
        );
        self.ultimo = ahora;
        self.mouse = 0;
        self.pty_eventos = 0;
        self.pty_bytes = 0;
        self.repintados = 0;
        self.cola_max = cola_actual;
        self.cola_descartados_prev = descartados;
        self.eventos_ns = 0;
        self.eventos_n = 0;
        self.mutex_espera_ns = 0;
        linea
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn informe_incluye_metricas_y_se_reinicia() {
        let mut d = Diagnostico::nuevo();
        // Fijamos un intervalo de ~1 s para que las tasas sean deterministas.
        d.ultimo = Instant::now() - Duration::from_secs(1);
        d.evento_mouse();
        d.evento_pty(15);
        d.repintado();
        d.observar_cola(7);
        d.tiempo_evento(Duration::from_micros(40));
        d.tiempo_mutex(Duration::from_micros(5));
        let linea = d.informe(0, 3);
        assert!(linea.starts_with("lucqa-term diag:"));
        assert!(linea.contains("mouse_recibidos/s=1 "));
        assert!(linea.contains("eventos_pty/s=1 "));
        assert!(linea.contains("bytes_pty/s=15 "));
        assert!(linea.contains("repintados/s=1 "));
        assert!(linea.contains("cola=0 cola_max=7"));
        assert!(linea.contains("descartados=3"));
        assert!(linea.contains("evento_medio_us=40.0"));
        assert!(linea.contains("mutex_espera_ms=0.005"));
        assert!(linea.contains("cpu%="));
        assert!(linea.contains("rss_kb="));
        assert!(linea.contains("pss_kb="));
        assert!(linea.contains("hilos="));
        assert!(linea.contains("fds="));
        // Contadores de intervalo reiniciados.
        let siguiente = d.informe(0, 3);
        assert!(siguiente.contains("mouse_recibidos/s=0 "));
        assert!(siguiente.contains("eventos_pty/s=0 "));
        assert!(siguiente.contains("bytes_pty/s=0 "));
        assert!(siguiente.contains("repintados/s=0 "));
        assert!(siguiente.contains("descartados=0"));
    }
}
