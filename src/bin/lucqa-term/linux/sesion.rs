//! Puente entre el PTY y el emulador VT para el backend gráfico Linux.
//!
//! El hilo lector procesa la salida con `vt.rs` y avisa al hilo gráfico mediante un
//! pipe no bloqueante (`Despertador`). No toca GTK desde el hilo lector. El cierre
//! termina la sesión de forma acotada, recoge el hijo, detiene y une el lector, y solo
//! entonces suelta el último `Arc<Pty>` (que cierra el descriptor maestro).

use crate::pty::Pty;
use crate::vt::Term;
use std::ffi::c_void;
use std::io;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::{self, JoinHandle};
use std::time::Duration;

const O_CLOEXEC: i32 = 0o2000000;
const O_NONBLOCK: i32 = 0o4000;

extern "C" {
    fn pipe2(fds: *mut i32, flags: i32) -> i32;
    fn read(fd: i32, buf: *mut c_void, n: usize) -> isize;
    #[link_name = "write"]
    fn write_fd(fd: i32, buf: *const c_void, n: usize) -> isize;
    fn close(fd: i32) -> i32;
}

/// Pipe de aviso hilo lector → bucle principal. `notificar` solo escribe un byte no
/// bloqueante; `drenar` vacía lo pendiente en el hilo gráfico.
pub struct Despertador {
    lectura: i32,
    escritura: i32,
}

impl Despertador {
    pub fn nuevo() -> io::Result<Self> {
        let mut fds = [-1i32; 2];
        if unsafe { pipe2(fds.as_mut_ptr(), O_CLOEXEC | O_NONBLOCK) } != 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(Despertador { lectura: fds[0], escritura: fds[1] })
    }

    pub fn fd_lectura(&self) -> i32 {
        self.lectura
    }

    pub fn notificar(&self) {
        let byte = 1u8;
        loop {
            let n = unsafe { write_fd(self.escritura, (&byte as *const u8).cast::<c_void>(), 1) };
            if n < 0 && io::Error::last_os_error().kind() == io::ErrorKind::Interrupted {
                continue;
            }
            break; // Éxito o EAGAIN: si el pipe está lleno, ya habrá un aviso pendiente.
        }
    }

    pub fn drenar(&self) {
        let mut buf = [0u8; 512];
        loop {
            let n = unsafe { read(self.lectura, buf.as_mut_ptr().cast::<c_void>(), buf.len()) };
            if n > 0 {
                continue;
            }
            if n < 0 && io::Error::last_os_error().kind() == io::ErrorKind::Interrupted {
                continue;
            }
            break;
        }
    }
}

impl Drop for Despertador {
    fn drop(&mut self) {
        unsafe {
            if self.lectura >= 0 {
                close(self.lectura);
            }
            if self.escritura >= 0 {
                close(self.escritura);
            }
        }
    }
}

pub struct Sesion {
    term: Arc<Mutex<Term>>,
    pty: Arc<Pty>,
    despertador: Arc<Despertador>,
    stop: Arc<AtomicBool>,
    eof: Arc<AtomicBool>,
    hilo: Option<JoinHandle<()>>,
    codigo_salida: Option<i32>,
    cerrada: bool,
}

fn lector(pty: Arc<Pty>, term: Arc<Mutex<Term>>, despertador: Arc<Despertador>, stop: Arc<AtomicBool>, eof: Arc<AtomicBool>) {
    let mut buf = vec![0u8; 1 << 16];
    loop {
        if stop.load(Ordering::Relaxed) {
            break;
        }
        match pty.wait_readable(Some(Duration::from_millis(50))) {
            Ok(false) => continue,
            Ok(true) => match pty.read_chunk(&mut buf) {
                Ok(0) => break,
                Ok(n) => {
                    let replies = {
                        let mut t = term.lock().unwrap_or_else(|e| e.into_inner());
                        t.feed(&buf[..n]);
                        std::mem::take(&mut t.replies)
                    };
                    if !replies.is_empty() {
                        let _ = pty.write_all(&replies);
                    }
                    despertador.notificar();
                }
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(_) => break,
            },
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(_) => break,
        }
    }
    eof.store(true, Ordering::Release);
    despertador.notificar();
}

impl Sesion {
    pub fn nueva(argv: &[String], cols: u16, rows: u16, cwd: Option<&str>, env: &[(String, String)]) -> io::Result<Sesion> {
        let despertador = Arc::new(Despertador::nuevo()?);
        let pty = Arc::new(Pty::spawn_with_env(argv, cols, rows, cwd, env)?);
        let term = Arc::new(Mutex::new(Term::new(cols as usize, rows as usize)));
        let stop = Arc::new(AtomicBool::new(false));
        let eof = Arc::new(AtomicBool::new(false));
        let hilo = {
            let (pty, term, despertador, stop, eof) = (pty.clone(), term.clone(), despertador.clone(), stop.clone(), eof.clone());
            thread::Builder::new()
                .name("lucqa-term-lector".into())
                .spawn(move || lector(pty, term, despertador, stop, eof))?
        };
        Ok(Sesion { term, pty, despertador, stop, eof, hilo: Some(hilo), codigo_salida: None, cerrada: false })
    }

    pub fn term(&self) -> MutexGuard<'_, Term> {
        self.term.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn despertador(&self) -> Arc<Despertador> {
        self.despertador.clone()
    }

    pub fn escribir(&self, datos: &[u8]) -> io::Result<()> {
        self.pty.write_all(datos)
    }

    /// Escritura no bloqueante para el hilo gráfico: `Ok(0)` si el PTY no admite más
    /// bytes ahora mismo (la cola de la ventana reintentará más tarde).
    pub fn try_escribir(&self, datos: &[u8]) -> io::Result<usize> {
        self.pty.try_write(datos)
    }

    pub fn redimensionar(&self, cols: usize, rows: usize) -> io::Result<()> {
        let (c, r) = {
            let mut t = self.term();
            let cols = cols.max(2);
            let rows = rows.max(1);
            if t.cols == cols && t.rows == rows {
                return Ok(());
            }
            t.resize(cols, rows);
            (t.cols as u16, t.rows as u16)
        };
        self.pty.resize_result(c, r)
    }

    pub fn eof(&self) -> bool {
        self.eof.load(Ordering::Acquire)
    }

    pub fn pid(&self) -> i32 {
        self.pty.pid
    }

    /// Cierre idempotente y acotado: termina la sesión, recoge el hijo, detiene y une
    /// el hilo lector. Devuelve el código de salida si se pudo recoger.
    pub fn cerrar(&mut self, gracia: Duration) -> Option<i32> {
        if self.cerrada {
            return self.codigo_salida;
        }
        self.cerrada = true;
        let _ = self.pty.terminate(gracia);
        let code = self.pty.wait_exit_timeout(Duration::from_secs(2)).ok().flatten();
        self.stop.store(true, Ordering::SeqCst);
        if let Some(h) = self.hilo.take() {
            let _ = h.join();
        }
        self.codigo_salida = code;
        code
    }
}

impl Drop for Sesion {
    fn drop(&mut self) {
        let _ = self.cerrar(Duration::from_millis(200));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    fn texto(sesion: &Sesion) -> String {
        let t = sesion.term();
        let sb = t.scrollback.len();
        t.text_range((0, 0), (sb + t.rows.saturating_sub(1), t.cols))
    }

    fn esperar_texto(sesion: &Sesion, aguja: &str, timeout: Duration) -> bool {
        let deadline = Instant::now() + timeout;
        while Instant::now() < deadline {
            if texto(sesion).contains(aguja) {
                return true;
            }
            thread::sleep(Duration::from_millis(10));
        }
        false
    }

    fn esperar_eof(sesion: &Sesion, timeout: Duration) -> bool {
        let deadline = Instant::now() + timeout;
        while Instant::now() < deadline {
            if sesion.eof() {
                return true;
            }
            thread::sleep(Duration::from_millis(10));
        }
        false
    }

    #[test]
    fn despertador_no_bloquea_y_libera_fds() {
        extern "C" {
            fn fcntl(fd: i32, cmd: i32, ...) -> i32;
        }
        const F_GETFD: i32 = 1;
        let d = Despertador::nuevo().unwrap();
        let fd = d.fd_lectura();
        let t0 = Instant::now();
        for _ in 0..50_000 {
            d.notificar();
        }
        d.drenar();
        d.drenar();
        assert!(t0.elapsed() < Duration::from_secs(2), "notificar/drenar se bloqueó");
        assert_eq!(unsafe { fcntl(fd, F_GETFD) }, 1); // FD_CLOEXEC
        drop(d);
        assert_eq!(unsafe { fcntl(fd, F_GETFD) }, -1);
    }

    #[test]
    fn sesion_lee_vt_y_cierra() {
        let env = crate::headless::child_env();
        let argv = ["/bin/sh", "-c", "printf 'hola-sesion\\n'; exit 3"].map(String::from).to_vec();
        let mut s = Sesion::nueva(&argv, 80, 24, None, &env).unwrap();
        assert!(esperar_eof(&s, Duration::from_secs(3)));
        assert!(esperar_texto(&s, "hola-sesion", Duration::from_secs(1)));
        assert_eq!(s.cerrar(Duration::from_millis(200)), Some(3));
        assert_eq!(s.cerrar(Duration::from_millis(200)), Some(3));
        assert!(s.pid() > 0);
    }

    #[test]
    fn sesion_redimensiona_pty_y_vt() {
        let env = crate::headless::child_env();
        let argv = ["/bin/sh", "-c", "stty size; IFS= read -r _; stty size"].map(String::from).to_vec();
        let mut s = Sesion::nueva(&argv, 80, 24, None, &env).unwrap();
        assert!(esperar_texto(&s, "24 80", Duration::from_secs(3)));
        s.redimensionar(100, 30).unwrap();
        let (cols, rows) = {
            let t = s.term();
            (t.cols, t.rows)
        };
        assert_eq!((cols, rows), (100, 30));
        s.escribir(b"\n").unwrap();
        assert!(esperar_texto(&s, "30 100", Duration::from_secs(3)));
        assert!(esperar_eof(&s, Duration::from_secs(3)));
        assert_eq!(s.cerrar(Duration::from_millis(200)), Some(0));
    }

    #[test]
    fn sesion_con_mucha_salida_no_se_bloquea() {
        let env = crate::headless::child_env();
        let guion = "i=0; while [ \"$i\" -lt 200 ]; do echo L$i; i=$((i+1)); done; exit 0";
        let argv = vec!["/bin/sh".into(), "-c".into(), guion.into()];
        let mut s = Sesion::nueva(&argv, 100, 30, None, &env).unwrap();
        assert!(esperar_eof(&s, Duration::from_secs(5)));
        assert!(esperar_texto(&s, "L199", Duration::from_secs(1)));
        assert_eq!(s.cerrar(Duration::from_millis(200)), Some(0));
    }
}
