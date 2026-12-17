//! Unix: pseudoterminal con forkpty. La shell es líder de su propia sesión (setsid lo hace
//! forkpty): al cerrarse el pty (salir de la app) el sistema le manda SIGHUP a ella y a lo suyo.
//!
//! En Linux la sesión se gestiona además con `/proc`: se limpian las señales heredadas en el
//! hijo, se pasan variables de entorno explícitas antes del `exec` y la terminación acotada
//! busca a los procesos de la sesión (no solo al grupo de la shell) verificando su tiempo de
//! inicio para no señalar a un PID reutilizado.

use std::ffi::{c_char, c_void, CString};
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

#[cfg(target_os = "linux")]
use crate::procfs;

#[repr(C)]
struct Winsize {
    rows: u16,
    cols: u16,
    x: u16,
    y: u16,
}

#[cfg(target_os = "linux")]
#[repr(C)]
struct PollFd {
    fd: i32,
    events: i16,
    revents: i16,
}

#[cfg(target_os = "macos")]
const TIOCSWINSZ: u64 = 0x8008_7467;
#[cfg(not(target_os = "macos"))]
const TIOCSWINSZ: u64 = 0x5414;
const SIGKILL: i32 = 9;
#[cfg(target_os = "linux")]
const SIGTERM: i32 = 15;
const EIO: i32 = 5;
const ECHILD: i32 = 10;
const F_SETFD: i32 = 2;
const FD_CLOEXEC: i32 = 1;
const WNOHANG: i32 = 1;
#[cfg(target_os = "linux")]
const F_GETFL: i32 = 3;
#[cfg(target_os = "linux")]
const F_SETFL: i32 = 4;
#[cfg(target_os = "linux")]
const O_NONBLOCK: i32 = 0o4000;
#[cfg(target_os = "linux")]
const POLLIN: i16 = 0x001;
#[cfg(target_os = "linux")]
const POLLOUT: i16 = 0x004;
#[cfg(target_os = "linux")]
const POLLERR: i16 = 0x008;
#[cfg(target_os = "linux")]
const POLLHUP: i16 = 0x010;

/// Bloquea la creación de PTYs mientras se activa FD_CLOEXEC en el maestro: así
/// otro hilo que haga fork no hereda el descriptor antes de marcarlo.
static SPAWN_LOCK: Mutex<()> = Mutex::new(());

#[cfg(target_os = "linux")]
#[repr(C)]
struct SigSet {
    _bits: [u64; 16],
}

#[cfg_attr(not(target_os = "macos"), link(name = "util"))]
extern "C" {
    fn forkpty(master: *mut i32, name: *mut c_char, termp: *const c_void, winp: *const Winsize) -> i32;
}

extern "C" {
    fn read(fd: i32, buf: *mut c_void, n: usize) -> isize;
    #[link_name = "write"]
    fn write_fd(fd: i32, buf: *const c_void, n: usize) -> isize;
    fn close(fd: i32) -> i32;
    fn ioctl(fd: i32, req: u64, ...) -> i32;
    fn waitpid(pid: i32, status: *mut i32, opts: i32) -> i32;
    fn kill(pid: i32, sig: i32) -> i32;
    fn chdir(path: *const c_char) -> i32;
    fn execvp(file: *const c_char, argv: *const *const c_char) -> i32;
    fn execve(file: *const c_char, argv: *const *const c_char, envp: *const *const c_char) -> i32;
    fn _exit(code: i32) -> !;
    fn fcntl(fd: i32, cmd: i32, ...) -> i32;
    fn tcgetpgrp(fd: i32) -> i32;
    #[cfg(target_os = "linux")]
    fn poll(fds: *mut PollFd, n: u64, ms: i32) -> i32;
    #[cfg(target_os = "linux")]
    fn signal(sig: i32, handler: usize) -> usize;
    #[cfg(target_os = "linux")]
    fn sigemptyset(set: *mut SigSet) -> i32;
    #[cfg(target_os = "linux")]
    fn sigprocmask(how: i32, set: *const SigSet, old: *mut SigSet) -> i32;
}

/// En el hijo se restauran las señales que el runtime de Rust o el proceso padre
/// pudieran haber ignorado/cambiado (SIGPIPE es la más importante) y se vacía la
/// máscara de bloqueo. Solo usa llamadas seguras tras `fork`.
#[cfg(target_os = "linux")]
unsafe fn reset_child_signals() {
    // SIGHUP, SIGINT, SIGQUIT, SIGPIPE, SIGALRM, SIGTERM, SIGCHLD, SIGCONT,
    // SIGTSTP, SIGTTIN, SIGTTOU: valores comunes de Linux x86_64/ARM64.
    for sig in [1, 2, 3, 13, 14, 15, 17, 18, 20, 21, 22] {
        signal(sig, 0 /* SIG_DFL */);
    }
    let mut set: SigSet = std::mem::zeroed();
    sigemptyset(&mut set);
    sigprocmask(2 /* SIG_SETMASK */, &set, std::ptr::null_mut());
}

fn invalid_input() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, "argumento con byte nulo")
}

fn executable_file(path: &Path) -> bool {
    std::fs::metadata(path).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

/// Busca `program` en el PATH del entorno explícito del hijo. Si no aparece, devuelve
/// el nombre tal cual para que `execve` falle igual que `execvp` (el hijo sale con 127).
fn resolve_program(program: &str, env: &[(String, String)]) -> io::Result<CString> {
    if program.contains('/') {
        return CString::new(program).map_err(|_| invalid_input());
    }
    let path = env.iter().find(|(k, _)| k == "PATH").map_or("/usr/bin:/bin", |(_, v)| v.as_str());
    for dir in path.split(':') {
        let dir = if dir.is_empty() { "." } else { dir };
        let cand = Path::new(dir).join(program);
        if executable_file(&cand) {
            return CString::new(cand.as_os_str().as_bytes()).map_err(|_| invalid_input());
        }
    }
    CString::new(program).map_err(|_| invalid_input())
}

#[cfg(target_os = "linux")]
fn start_time_of(pid: i32) -> Option<u64> {
    u32::try_from(pid).ok().and_then(procfs::read_proc).map(|p| p.start_time)
}

pub struct Pty {
    pub pid: i32,
    fd: i32,
    /// Código de salida de la shell, cuando ya se recogió (-1: sigue viva).
    status: AtomicI32,
    /// Serializa `waitpid` para que dos hilos no recojan el mismo hijo.
    wait_lock: Mutex<()>,
    /// Tiempo de inicio en `/proc` para detectar reutilización de PID (Linux).
    #[cfg(target_os = "linux")]
    start_time: Option<u64>,
}

fn decode_status(st: i32) -> i32 {
    if st & 0x7f == 0 { (st >> 8) & 0xff } else { 128 + (st & 0x7f) }
}

impl Pty {
    /// Lanza `argv` en un pseudoterminal nuevo; `cwd`: carpeta inicial (None = la nuestra).
    /// El entorno (TERM, LUCQA_TERM…) lo hereda del proceso actual.
    pub fn spawn(argv: &[String], cols: u16, rows: u16, cwd: Option<&str>) -> io::Result<Pty> {
        Self::spawn_impl(argv, cols, rows, cwd, None)
    }

    /// Como `spawn`, pero con un entorno explícito para el hijo (no toca el entorno global).
    #[cfg(target_os = "linux")]
    pub fn spawn_with_env(
        argv: &[String],
        cols: u16,
        rows: u16,
        cwd: Option<&str>,
        env: &[(String, String)],
    ) -> io::Result<Pty> {
        Self::spawn_impl(argv, cols, rows, cwd, Some(env))
    }

    fn spawn_impl(argv: &[String], cols: u16, rows: u16, cwd: Option<&str>, env: Option<&[(String, String)]>) -> io::Result<Pty> {
        if argv.is_empty() {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "falta el programa a ejecutar"));
        }
        // Todo lo que el hijo necesita se prepara antes del fork: entre fork y exec solo
        // se puede llamar a funciones seguras (nada de reservar memoria).
        let args: Vec<CString> = argv.iter().map(|a| CString::new(a.as_str()).map_err(|_| invalid_input())).collect::<io::Result<_>>()?;
        let mut ptrs: Vec<*const c_char> = args.iter().map(|a| a.as_ptr()).collect();
        ptrs.push(std::ptr::null());
        let env_c: Option<Vec<CString>> = match env {
            Some(vars) => Some(
                vars.iter()
                    .map(|(k, v)| CString::new(format!("{k}={v}")).map_err(|_| invalid_input()))
                    .collect::<io::Result<_>>()?,
            ),
            None => None,
        };
        let env_ptrs: Option<Vec<*const c_char>> = env_c.as_ref().map(|v| {
            let mut p: Vec<*const c_char> = v.iter().map(|s| s.as_ptr()).collect();
            p.push(std::ptr::null());
            p
        });
        let exec_path = match env {
            Some(vars) => Some(resolve_program(&argv[0], vars)?),
            None => None,
        };
        let dir = cwd.filter(|d| Path::new(d).is_dir()).and_then(|d| CString::new(d).ok());
        let ws = Winsize { rows, cols, x: 0, y: 0 };
        let _spawn_lock = SPAWN_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let mut fd = -1;
        let pid = unsafe { forkpty(&mut fd, std::ptr::null_mut(), std::ptr::null(), &ws) };
        if pid < 0 {
            return Err(io::Error::last_os_error());
        }
        if pid == 0 {
            unsafe {
                #[cfg(target_os = "linux")]
                reset_child_signals();
                if let Some(d) = &dir {
                    if chdir(d.as_ptr()) != 0 {
                        _exit(126);
                    }
                }
                if let (Some(path), Some(envp)) = (&exec_path, &env_ptrs) {
                    execve(path.as_ptr(), ptrs.as_ptr(), envp.as_ptr());
                } else {
                    execvp(args[0].as_ptr(), ptrs.as_ptr());
                }
                _exit(127);
            }
        }
        // Que las shells de las pestañas siguientes (y lo que lancen) no hereden esta terminal:
        // al cerrar la pestaña, nadie más la tendría abierta y lo suyo recibe SIGHUP.
        if unsafe { fcntl(fd, F_SETFD, FD_CLOEXEC) } != 0 {
            let e = io::Error::last_os_error();
            unsafe {
                kill(pid, SIGKILL);
                let mut st = 0;
                waitpid(pid, &mut st, 0);
                close(fd);
            }
            return Err(e);
        }
        // En Linux el maestro es no bloqueante: el hilo gráfico nunca puede quedarse
        // esperando en write si el programa no consume la entrada; `write_all` conserva
        // la semántica bloqueante esperando con poll(POLLOUT) para el lector y pruebas.
        #[cfg(target_os = "linux")]
        {
            let flags = unsafe { fcntl(fd, F_GETFL) };
            if flags < 0 || unsafe { fcntl(fd, F_SETFL, flags | O_NONBLOCK) } != 0 {
                let e = io::Error::last_os_error();
                unsafe {
                    kill(pid, SIGKILL);
                    let mut st = 0;
                    waitpid(pid, &mut st, 0);
                    close(fd);
                }
                return Err(e);
            }
        }
        #[cfg(target_os = "linux")]
        let start_time = start_time_of(pid);
        #[cfg(target_os = "linux")]
        let pty = Pty { pid, fd, status: AtomicI32::new(-1), wait_lock: Mutex::new(()), start_time };
        #[cfg(not(target_os = "linux"))]
        let pty = Pty { pid, fd, status: AtomicI32::new(-1), wait_lock: Mutex::new(()) };
        Ok(pty)
    }

    pub fn write(&self, data: &[u8]) {
        let _ = self.write_all(data);
    }

    /// Escribe todos los bytes; reintenta EINTR y propaga errores reales (EIO, EPIPE…).
    pub fn write_all(&self, data: &[u8]) -> io::Result<()> {
        let mut off = 0;
        while off < data.len() {
            let n = unsafe { write_fd(self.fd, data[off..].as_ptr().cast::<c_void>(), data.len() - off) };
            if n < 0 {
                let e = io::Error::last_os_error();
                if e.kind() == io::ErrorKind::Interrupted {
                    continue;
                }
                #[cfg(target_os = "linux")]
                if e.kind() == io::ErrorKind::WouldBlock {
                    self.wait_writable(None)?;
                    continue;
                }
                return Err(e);
            }
            if n == 0 {
                return Err(io::Error::new(io::ErrorKind::WriteZero, "no se pudo escribir en el PTY"));
            }
            off += n as usize;
        }
        Ok(())
    }

    /// Intento de escritura no bloqueante (Linux). `Ok(0)` significa que el buffer de
    /// entrada del PTY está lleno y habrá que reintentar más tarde.
    #[cfg(target_os = "linux")]
    pub fn try_write(&self, data: &[u8]) -> io::Result<usize> {
        if data.is_empty() {
            return Ok(0);
        }
        loop {
            let n = unsafe { write_fd(self.fd, data.as_ptr().cast::<c_void>(), data.len()) };
            if n > 0 {
                return Ok(n as usize);
            }
            if n == 0 {
                return Err(io::Error::new(io::ErrorKind::WriteZero, "no se pudo escribir en el PTY"));
            }
            let e = io::Error::last_os_error();
            if e.kind() == io::ErrorKind::Interrupted {
                continue;
            }
            if e.kind() == io::ErrorKind::WouldBlock {
                return Ok(0);
            }
            return Err(e);
        }
    }

    /// Lee la salida de la shell; devuelve 0 cuando ya no hay nadie al otro lado (EIO).
    pub fn read(&self, buf: &mut [u8]) -> usize {
        self.read_chunk(buf).unwrap_or(0)
    }

    /// Lectura con errores explícitos: EOF y EIO se traducen a 0; EINTR se reintenta.
    pub fn read_chunk(&self, buf: &mut [u8]) -> io::Result<usize> {
        loop {
            let n = unsafe { read(self.fd, buf.as_mut_ptr().cast::<c_void>(), buf.len()) };
            if n > 0 {
                return Ok(n as usize);
            }
            if n == 0 {
                return Ok(0);
            }
            let e = io::Error::last_os_error();
            if e.kind() == io::ErrorKind::Interrupted {
                continue;
            }
            #[cfg(target_os = "linux")]
            if e.kind() == io::ErrorKind::WouldBlock {
                let _ = self.wait_readable(None)?;
                continue;
            }
            if e.raw_os_error() == Some(EIO) {
                return Ok(0);
            }
            return Err(e);
        }
    }

    #[cfg(target_os = "linux")]
    fn esperar_evento(&self, evento: i16, timeout: Option<Duration>) -> io::Result<bool> {
        let ms = match timeout {
            Some(d) => d.as_millis().min(i32::MAX as u128) as i32,
            None => -1,
        };
        loop {
            let mut p = PollFd { fd: self.fd, events: evento, revents: 0 };
            let r = unsafe { poll(&mut p, 1, ms) };
            if r < 0 {
                let e = io::Error::last_os_error();
                if e.kind() == io::ErrorKind::Interrupted {
                    continue;
                }
                return Err(e);
            }
            if r == 0 {
                return Ok(false);
            }
            return Ok(p.revents & (evento | POLLHUP | POLLERR) != 0);
        }
    }

    /// ¿Hay datos (o EOF) que leer en el maestro dentro de `timeout`?
    #[cfg(target_os = "linux")]
    pub fn wait_readable(&self, timeout: Option<Duration>) -> io::Result<bool> {
        self.esperar_evento(POLLIN, timeout)
    }

    #[cfg(target_os = "linux")]
    fn wait_writable(&self, timeout: Option<Duration>) -> io::Result<bool> {
        self.esperar_evento(POLLOUT, timeout)
    }

    pub fn resize(&self, cols: u16, rows: u16) {
        let _ = self.resize_result(cols, rows);
    }

    pub fn resize_result(&self, cols: u16, rows: u16) -> io::Result<()> {
        let ws = Winsize { rows, cols, x: 0, y: 0 };
        let r = unsafe { ioctl(self.fd, TIOCSWINSZ, &ws as *const Winsize) };
        if r == 0 {
            Ok(())
        } else {
            Err(io::Error::last_os_error())
        }
    }

    /// Espera a que termine la shell y devuelve su código.
    pub fn wait_exit(&self) -> i32 {
        let _g = self.wait_lock.lock().unwrap_or_else(|e| e.into_inner());
        let cur = self.status.load(Ordering::Relaxed);
        if cur >= 0 {
            return cur;
        }
        let mut st = 0;
        loop {
            let r = unsafe { waitpid(self.pid, &mut st, 0) };
            if r == self.pid {
                let code = decode_status(st);
                self.status.store(code, Ordering::Relaxed);
                return code;
            }
            if r < 0 {
                let e = io::Error::last_os_error();
                if e.kind() == io::ErrorKind::Interrupted {
                    continue;
                }
                if e.raw_os_error() == Some(ECHILD) {
                    return -1;
                }
                return -1;
            }
        }
    }

    /// Intenta recoger la shell sin bloquear (`WNOHANG`).
    #[cfg(target_os = "linux")]
    pub fn try_wait_exit(&self) -> io::Result<Option<i32>> {
        let _g = self.wait_lock.lock().unwrap_or_else(|e| e.into_inner());
        let cur = self.status.load(Ordering::Relaxed);
        if cur >= 0 {
            return Ok(Some(cur));
        }
        let mut st = 0;
        loop {
            let r = unsafe { waitpid(self.pid, &mut st, WNOHANG) };
            if r == 0 {
                return Ok(None);
            }
            if r == self.pid {
                let code = decode_status(st);
                self.status.store(code, Ordering::Relaxed);
                return Ok(Some(code));
            }
            let e = io::Error::last_os_error();
            if e.kind() == io::ErrorKind::Interrupted {
                continue;
            }
            return Err(e);
        }
    }

    /// Espera acotada a que termine la shell; `None` si se agota el tiempo.
    #[cfg(target_os = "linux")]
    pub fn wait_exit_timeout(&self, timeout: Duration) -> io::Result<Option<i32>> {
        let deadline = Instant::now() + timeout;
        loop {
            if let Some(code) = self.try_wait_exit()? {
                return Ok(Some(code));
            }
            let now = Instant::now();
            if now >= deadline {
                return Ok(None);
            }
            std::thread::sleep((deadline - now).min(Duration::from_millis(10)));
        }
    }

    /// ¿Tiene la terminal la propia shell (su grupo de procesos está en primer plano)? Con
    /// control de trabajos (zsh, bash), una orden en marcha tiene su propio grupo.
    pub fn shell_in_foreground(&self) -> bool {
        unsafe { tcgetpgrp(self.fd) == self.pid }
    }

    pub fn alive(&self) -> bool {
        if self.status.load(Ordering::Relaxed) >= 0 {
            return false;
        }
        #[cfg(target_os = "linux")]
        {
            let Some(pid) = u32::try_from(self.pid).ok() else { return false };
            match procfs::read_proc(pid) {
                Some(p) => !matches!(p.state, 'Z' | 'X') && self.start_time.is_none_or(|s| s == p.start_time),
                None => false,
            }
        }
        #[cfg(not(target_os = "linux"))]
        {
            unsafe { kill(self.pid, 0) == 0 }
        }
    }

    #[cfg(target_os = "linux")]
    fn session_targets(&self) -> Vec<(u32, u64)> {
        if self.status.load(Ordering::Relaxed) >= 0 {
            return Vec::new();
        }
        let Ok(shell_pid) = u32::try_from(self.pid) else {
            return Vec::new();
        };
        let snap = procfs::sample(None);
        let Some(shell) = snap.find(shell_pid) else {
            return Vec::new();
        };
        if let Some(expected) = self.start_time {
            if shell.start_time != expected {
                return Vec::new();
            }
        }
        if shell.sid != shell_pid {
            return Vec::new();
        }
        snap.session_members(shell_pid)
            .into_iter()
            .filter(|p| !matches!(p.state, 'Z' | 'X'))
            .map(|p| (p.pid, p.start_time))
            .collect()
    }

    #[cfg(target_os = "linux")]
    fn signal_targets(targets: &[(u32, u64)], sig: i32) -> io::Result<usize> {
        let mut done = 0;
        let mut first_err = None;
        for &(pid, start) in targets {
            match procfs::signal_process(pid, start, sig) {
                Ok(true) => done += 1,
                Ok(false) => {}
                Err(e) => {
                    if first_err.is_none() {
                        first_err = Some(e);
                    }
                }
            }
        }
        if let Some(e) = first_err { Err(e) } else { Ok(done) }
    }

    #[cfg(target_os = "linux")]
    fn live_targets(targets: &[(u32, u64)]) -> Vec<(u32, u64)> {
        targets
            .iter()
            .copied()
            .filter(|&(pid, start)| {
                procfs::read_proc(pid).is_some_and(|p| p.start_time == start && !matches!(p.state, 'Z' | 'X'))
            })
            .collect()
    }

    /// Termina de forma acotada la shell y los procesos vivos de su sesión: primero
    /// SIGTERM durante `grace`, después SIGKILL a los que queden. Verifica `start_time`
    /// antes de cada señal y no persigue procesos que hayan creado otra sesión.
    #[cfg(target_os = "linux")]
    pub fn terminate(&self, grace: Duration) -> io::Result<()> {
        let mut targets = self.session_targets();
        if targets.is_empty() {
            return Ok(());
        }
        let _ = Self::signal_targets(&targets, SIGTERM);
        let deadline = Instant::now() + grace;
        loop {
            targets = Self::live_targets(&targets);
            if targets.is_empty() {
                return Ok(());
            }
            let now = Instant::now();
            if now >= deadline {
                break;
            }
            std::thread::sleep((deadline - now).min(Duration::from_millis(10)));
        }
        // Puede haber aparecido algún proceso nuevo de la misma sesión durante la espera.
        for t in self.session_targets() {
            if !targets.contains(&t) {
                targets.push(t);
            }
        }
        let _ = Self::signal_targets(&targets, SIGKILL);
        let kill_deadline = Instant::now() + Duration::from_millis(500);
        while Instant::now() < kill_deadline {
            targets = Self::live_targets(&targets);
            if targets.is_empty() {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        Ok(())
    }

    #[cfg(target_os = "linux")]
    pub fn kill(&self) {
        let targets = self.session_targets();
        let _ = Self::signal_targets(&targets, SIGKILL);
    }

    #[cfg(not(target_os = "linux"))]
    pub fn kill(&self) {
        unsafe { kill(-self.pid, SIGKILL) };
    }
}

impl Drop for Pty {
    fn drop(&mut self) {
        // Solo se cierra cuando ya no queda ninguna referencia (incluido el hilo lector).
        unsafe { close(self.fd) };
    }
}

#[cfg(test)]
mod tests {
    use crate::pty::Pty;
    use super::*;

    /// La terminal de una pestaña no se hereda en lo que lancen las demás (FD_CLOEXEC).
    #[test]
    fn master_closes_on_exec() {
        const F_GETFD: i32 = 1;
        let p = Pty::spawn(&["/bin/sh".into(), "-c".into(), "sleep 1".into()], 80, 24, None).unwrap();
        assert_eq!(unsafe { fcntl(p.fd, F_GETFD) } & FD_CLOEXEC, FD_CLOEXEC);
        p.kill();
        p.wait_exit();
    }
}

#[cfg(all(test, target_os = "linux"))]
mod linux_tests {
    use super::*;
    use crate::procfs;
    use crate::pty::Pty;
    use std::path::PathBuf;
    use std::process::Command;
    use std::sync::atomic::AtomicBool;
    use std::sync::Arc;
    use std::thread;
    use std::time::{SystemTime, UNIX_EPOCH};

    struct TempDir(PathBuf);
    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn temp_dir(tag: &str) -> TempDir {
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos();
        let p = std::env::temp_dir().join(format!("lqt-pty-{tag}-{}-{nanos}", std::process::id()));
        std::fs::create_dir(&p).unwrap();
        TempDir(p)
    }

    fn test_env(extra: &[(&str, &str)]) -> Vec<(String, String)> {
        let mut env: Vec<(String, String)> = std::env::vars().collect();
        let set = |env: &mut Vec<(String, String)>, k: &str, v: &str| {
            if let Some((_, old)) = env.iter_mut().find(|(x, _)| x == k) {
                *old = v.to_string();
            } else {
                env.push((k.to_string(), v.to_string()));
            }
        };
        set(&mut env, "TERM", "xterm-256color");
        if !env.iter().any(|(k, _)| k == "PATH") {
            set(&mut env, "PATH", "/usr/bin:/bin");
        }
        for &(k, v) in extra {
            set(&mut env, k, v);
        }
        env
    }

    struct Guard<'a>(&'a Pty);
    impl Drop for Guard<'_> {
        fn drop(&mut self) {
            let _ = self.0.terminate(Duration::from_millis(150));
            let _ = self.0.wait_exit_timeout(Duration::from_secs(2));
        }
    }

    fn contains(hay: &[u8], needle: &[u8]) -> bool {
        hay.windows(needle.len()).any(|w| w == needle)
    }

    fn read_until_with(pty: &Pty, pred: impl Fn(&[u8]) -> bool, timeout: Duration) -> Vec<u8> {
        let deadline = Instant::now() + timeout;
        let mut out = Vec::new();
        let mut buf = [0u8; 4096];
        while Instant::now() < deadline {
            let left = (deadline - Instant::now()).min(Duration::from_millis(50));
            match pty.wait_readable(Some(left)) {
                Ok(false) => continue,
                Ok(true) => match pty.read_chunk(&mut buf) {
                    Ok(0) => break,
                    Ok(n) => {
                        out.extend_from_slice(&buf[..n]);
                        if pred(&out) {
                            return out;
                        }
                    }
                    Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                    Err(e) => panic!("error leyendo PTY: {e}"),
                },
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(e) => panic!("error esperando PTY: {e}"),
            }
        }
        panic!("tiempo agotado esperando salida; recibido: {:?}", String::from_utf8_lossy(&out));
    }

    fn read_until(pty: &Pty, needles: &[&[u8]], timeout: Duration) -> Vec<u8> {
        read_until_with(pty, |out| needles.iter().all(|n| contains(out, n)), timeout)
    }

    fn read_all_eof(pty: &Pty, timeout: Duration) -> Vec<u8> {
        let deadline = Instant::now() + timeout;
        let mut out = Vec::new();
        let mut buf = [0u8; 4096];
        loop {
            let now = Instant::now();
            if now >= deadline {
                panic!("tiempo agotado esperando EOF; recibido: {:?}", String::from_utf8_lossy(&out));
            }
            let left = (deadline - now).min(Duration::from_millis(50));
            match pty.wait_readable(Some(left)) {
                Ok(false) => continue,
                Ok(true) => match pty.read_chunk(&mut buf) {
                    Ok(0) => return out,
                    Ok(n) => out.extend_from_slice(&buf[..n]),
                    Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                    Err(e) => panic!("error leyendo PTY: {e}"),
                },
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(e) => panic!("error esperando PTY: {e}"),
            }
        }
    }

    fn pid_extraido_salida(out: &[u8], etiqueta: &[u8]) -> u32 {
        let mut at = 0;
        while let Some(i) = out[at..].windows(etiqueta.len()).position(|w| w == etiqueta) {
            let start = at + i + etiqueta.len();
            let digits: String = out[start..].iter().take_while(|b| b.is_ascii_digit()).map(|&b| b as char).collect();
            if !digits.is_empty() {
                return digits.parse().unwrap();
            }
            at = start;
        }
        panic!("no se encontró un PID tras {:?} en {:?}", String::from_utf8_lossy(etiqueta), String::from_utf8_lossy(out));
    }

    fn esperar_sin_procesos_vivos(pid: u32, start: u64, timeout: Duration) {
        let deadline = Instant::now() + timeout;
        loop {
            let vivo = procfs::read_proc(pid).is_some_and(|p| p.start_time == start && !matches!(p.state, 'Z' | 'X'));
            if !vivo {
                return;
            }
            if Instant::now() >= deadline {
                panic!("el proceso {pid} sigue vivo tras terminar la sesión");
            }
            thread::sleep(Duration::from_millis(10));
        }
    }

    #[test]
    fn lectura_escritura_y_comando() {
        let env = test_env(&[]);
        let argv = ["/bin/sh", "-c", "printf 'listo\\n'; IFS= read -r linea; printf 'eco:%s\\n' \"$linea\""].map(String::from).to_vec();
        let p = Pty::spawn_with_env(&argv, 80, 24, None, &env).unwrap();
        let _g = Guard(&p);
        let out = read_until(&p, &[b"listo"], Duration::from_secs(3));
        assert!(contains(&out, b"listo"));
        p.write_all(b"mundo\n").unwrap();
        let out = read_until(&p, &[b"eco:mundo"], Duration::from_secs(3));
        assert!(contains(&out, b"eco:mundo"));
        assert_eq!(p.wait_exit_timeout(Duration::from_secs(3)).unwrap(), Some(0));
    }

    #[test]
    fn codigos_salida_y_sigpipe_por_defecto() {
        let env = test_env(&[]);
        for code in [0, 42] {
            let argv = vec!["/bin/sh".to_string(), "-c".to_string(), format!("exit {code}")];
            let p = Pty::spawn_with_env(&argv, 80, 24, None, &env).unwrap();
            let _g = Guard(&p);
            let _ = read_all_eof(&p, Duration::from_secs(3));
            assert_eq!(p.wait_exit_timeout(Duration::from_secs(3)).unwrap(), Some(code));
        }
        // El hijo debe tener SIGPIPE por defecto aunque el runtime de Rust lo ignore.
        let argv = vec!["/bin/sh".to_string(), "-c".to_string(), "kill -PIPE $$".to_string()];
        let p = Pty::spawn_with_env(&argv, 80, 24, None, &env).unwrap();
        let _g = Guard(&p);
        let _ = read_all_eof(&p, Duration::from_secs(3));
        assert_eq!(p.wait_exit_timeout(Duration::from_secs(3)).unwrap(), Some(128 + 13));
    }

    #[test]
    fn escritura_no_bloqueante_con_buffer_lleno() {
        let env = test_env(&[]);
        let argv = ["/bin/sh", "-c", "sleep 2"].map(String::from).to_vec();
        let p = Pty::spawn_with_env(&argv, 80, 24, None, &env).unwrap();
        let _g = Guard(&p);
        let payload = vec![b'x'; 4096];
        let t0 = Instant::now();
        let mut total = 0usize;
        let mut lleno = false;
        for _ in 0..200 {
            match p.try_write(&payload).unwrap() {
                0 => {
                    lleno = true;
                    break;
                }
                n => total += n,
            }
        }
        assert!(total > 0);
        assert!(lleno, "el buffer de entrada del PTY debería llenarse sin lector");
        assert!(t0.elapsed() < Duration::from_secs(1), "try_write no debe bloquear");
    }

    #[test]
    fn entorno_directorio_y_argumentos() {
        let dir = temp_dir("cwd");
        let sub = dir.0.join("carpeta con espacios");
        std::fs::create_dir(&sub).unwrap();
        let mut env = test_env(&[]);
        env.retain(|(k, _)| k != "LUCQA_TEST_ENV" && k != "LUCQA_NO_DEFINIDA");
        env.push(("LUCQA_TEST_ENV".into(), "valor unico".into()));
        let cwd = sub.display().to_string();
        let argv = [
            "/bin/sh".to_string(),
            "-c".to_string(),
            "printf '%s|%s|%s|%s\\n' \"$LUCQA_TEST_ENV\" \"$LUCQA_NO_DEFINIDA\" \"$PWD\" \"$1\"".to_string(),
            "sh".to_string(),
            "arg con espacios".to_string(),
        ];
        let p = Pty::spawn_with_env(&argv, 80, 24, Some(&cwd), &env).unwrap();
        let _g = Guard(&p);
        let expected = format!("valor unico||{cwd}|arg con espacios");
        let out = read_until(&p, &[expected.as_bytes()], Duration::from_secs(3));
        assert!(contains(&out, expected.as_bytes()));
        assert_eq!(p.wait_exit_timeout(Duration::from_secs(3)).unwrap(), Some(0));
    }

    #[test]
    fn redimensionado_ioctl() {
        let env = test_env(&[]);
        let argv = ["/bin/sh", "-c", "stty size; IFS= read -r _; stty size"].map(String::from).to_vec();
        let p = Pty::spawn_with_env(&argv, 80, 24, None, &env).unwrap();
        let _g = Guard(&p);
        read_until(&p, &[b"24 80"], Duration::from_secs(3));
        p.resize_result(100, 30).unwrap();
        p.write_all(b"\n").unwrap();
        let out = read_until(&p, &[b"30 100"], Duration::from_secs(3));
        assert!(contains(&out, b"30 100"));
        assert_eq!(p.wait_exit_timeout(Duration::from_secs(3)).unwrap(), Some(0));
    }

    #[test]
    fn redimensionado_propaga_sigwinch() {
        let env = test_env(&[]);
        let argv = ["/bin/sh", "-c", "trap 'printf WINCH_RECIBIDO\\n' WINCH; printf LISTO\\n; while :; do :; done"].map(String::from).to_vec();
        let p = Pty::spawn_with_env(&argv, 80, 24, None, &env).unwrap();
        let _g = Guard(&p);
        read_until(&p, &[b"LISTO"], Duration::from_secs(3));
        p.resize_result(90, 25).unwrap();
        let out = read_until(&p, &[b"WINCH_RECIBIDO"], Duration::from_secs(3));
        assert!(contains(&out, b"WINCH_RECIBIDO"));
    }

    #[test]
    fn control_de_trabajos_y_terminacion_de_sesion() {
        if !Path::new("/bin/bash").is_file() {
            return;
        }
        let env = test_env(&[("PS1", "")]);
        let argv = vec!["/bin/bash".into(), "--norc".into(), "--noprofile".into(), "-i".into()];
        let p = Pty::spawn_with_env(&argv, 80, 24, None, &env).unwrap();
        let _g = Guard(&p);
        p.write_all(b"sleep 30 & echo BG=$!; printf 'FIN_%s\\n' BG\r").unwrap();
        let out = read_until(&p, &[b"FIN_BG"], Duration::from_secs(4));
        let bg = pid_extraido_salida(&out, b"BG=");
        let shell_pid = p.pid as u32;
        let snap = procfs::sample(None);
        let sh = snap.find(shell_pid).expect("shell en /proc");
        let job = snap.find(bg).expect("trabajo en /proc");
        assert_eq!(sh.sid, shell_pid);
        assert_eq!(sh.pgid, shell_pid);
        assert_eq!(job.sid, shell_pid, "el trabajo debe seguir en la sesión");
        assert_ne!(job.pgid, sh.pgid, "el control de trabajos le da su propio grupo");
        assert!(p.shell_in_foreground());
        p.terminate(Duration::from_millis(500)).unwrap();
        assert!(p.wait_exit_timeout(Duration::from_secs(3)).unwrap().is_some());
        esperar_sin_procesos_vivos(bg, job.start_time, Duration::from_secs(3));
        assert!(!p.alive());
    }

    #[test]
    fn cierre_de_hijos_en_shell_sin_control_de_trabajos() {
        let env = test_env(&[]);
        let argv = ["/bin/sh", "-c", "sleep 30 & echo CH=$!; printf 'FIN_%s\\n' CH; wait"].map(String::from).to_vec();
        let p = Pty::spawn_with_env(&argv, 80, 24, None, &env).unwrap();
        let _g = Guard(&p);
        let out = read_until(&p, &[b"FIN_CH"], Duration::from_secs(4));
        let child = pid_extraido_salida(&out, b"CH=");
        let info = procfs::read_proc(child).expect("hijo en /proc");
        p.terminate(Duration::from_millis(300)).unwrap();
        assert!(p.wait_exit_timeout(Duration::from_secs(3)).unwrap().is_some());
        esperar_sin_procesos_vivos(child, info.start_time, Duration::from_secs(3));
    }

    #[test]
    fn terminacion_acotada_con_term_ignorado() {
        let env = test_env(&[]);
        let argv = ["/bin/sh", "-c", "trap '' TERM; printf LISTO\\n; while :; do :; done"].map(String::from).to_vec();
        let p = Pty::spawn_with_env(&argv, 80, 24, None, &env).unwrap();
        let _g = Guard(&p);
        read_until(&p, &[b"LISTO"], Duration::from_secs(3));
        let t0 = Instant::now();
        p.terminate(Duration::from_millis(120)).unwrap();
        let elapsed = t0.elapsed();
        assert!(elapsed >= Duration::from_millis(100), "no respetó la espera: {elapsed:?}");
        assert!(elapsed < Duration::from_secs(2), "terminación demasiado lenta: {elapsed:?}");
        let code = p.wait_exit_timeout(Duration::from_secs(2)).unwrap();
        assert_eq!(code, Some(128 + SIGKILL));
        assert!(!p.alive());
    }

    #[test]
    fn eof_eio_y_errores_de_lectura_escritura() {
        let env = test_env(&[]);
        let argv = ["/bin/sh", "-c", "exit 0"].map(String::from).to_vec();
        let p = Pty::spawn_with_env(&argv, 80, 24, None, &env).unwrap();
        let _g = Guard(&p);
        assert_eq!(read_all_eof(&p, Duration::from_secs(3)).len(), 0);
        assert_eq!(p.wait_exit_timeout(Duration::from_secs(3)).unwrap(), Some(0));
        // Un descriptor inválido debe propagar el error en write_all/read_chunk y
        // conservar el 0 histórico del wrapper read().
        let bad = Pty { pid: -1, fd: -1, status: AtomicI32::new(0), wait_lock: Mutex::new(()), start_time: None };
        assert!(bad.write_all(b"x").is_err());
        let mut buf = [0u8; 1];
        assert!(bad.read_chunk(&mut buf).is_err());
        assert_eq!(bad.read(&mut buf), 0);
    }

    #[test]
    fn multiples_sesiones_concurrentes_y_aislamiento() {
        let base = temp_dir("concurrentes");
        let env_base = test_env(&[]);
        let ids: Vec<String> = (0..6).map(|i| format!("sesion_{i}")).collect();
        let results: Vec<Result<(), String>> = thread::scope(|s| {
            let handles: Vec<_> = ids
                .iter()
                .enumerate()
                .map(|(i, id)| {
                    let base = base.0.clone();
                    let env_base = env_base.clone();
                    let id = id.clone();
                    let other_ids = ids.clone();
                    s.spawn(move || -> Result<(), String> {
                        let cwd = base.join(format!("dir {i}"));
                        std::fs::create_dir(&cwd).map_err(|e| e.to_string())?;
                        let mut env = env_base;
                        env.retain(|(k, _)| k != "LUCQA_SESSION_ID" && k != "LUCQA_EXIT");
                        env.push(("LUCQA_SESSION_ID".into(), id.clone()));
                        env.push(("LUCQA_EXIT".into(), (10 + i as i32).to_string()));
                        let argv = ["/bin/sh", "-c", "printf '%s|%s\\n' \"$LUCQA_SESSION_ID\" \"$PWD\"; sleep 0.02; exit \"$LUCQA_EXIT\""].map(String::from).to_vec();
                        let p = Pty::spawn_with_env(&argv, 80, 24, Some(&cwd.display().to_string()), &env).map_err(|e| e.to_string())?;
                        let _g = Guard(&p);
                        let out = read_all_eof(&p, Duration::from_secs(5));
                        let text = String::from_utf8_lossy(&out);
                        let expected = format!("{id}|{}", cwd.display());
                        if !text.contains(&expected) {
                            return Err(format!("sesión {id}: salida inesperada: {text:?}"));
                        }
                        for other in other_ids.iter().filter(|o| *o != &id) {
                            if text.contains(other.as_str()) {
                                return Err(format!("sesión {id}: vio la sesión ajena {other}"));
                            }
                        }
                        let code = p.wait_exit_timeout(Duration::from_secs(3)).map_err(|e| e.to_string())?;
                        if code != Some(10 + i as i32) {
                            return Err(format!("sesión {id}: código {code:?}"));
                        }
                        Ok(())
                    })
                })
                .collect();
            handles.into_iter().map(|h| h.join().unwrap_or_else(|_| Err("hilo en pánico".into()))).collect()
        });
        for r in results {
            r.unwrap();
        }
    }

    #[test]
    fn estres_apertura_cierre_y_fugas_fd() {
        // Se ejecuta en un proceso hijo aislado para que el recuento global de
        // descriptores no se mezcle con otras pruebas que abren PTYs en paralelo.
        if std::env::var_os("LUCQA_FD_CHILD").is_none() {
            let exe = std::env::current_exe().unwrap();
            let out = Command::new(exe)
                .args(["--exact", "pty::unix::linux_tests::estres_apertura_cierre_y_fugas_fd", "--nocapture"])
                .env("LUCQA_FD_CHILD", "1")
                .output()
                .unwrap();
            assert!(
                out.status.success(),
                "falló la comprobación de fugas de descriptores\nstdout: {}\nstderr: {}",
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            );
            return;
        }
        let fd_count = || std::fs::read_dir("/proc/self/fd").unwrap().count();
        let env = test_env(&[]);
        let argv = ["/bin/sh", "-c", "printf ok; exit 0"].map(String::from).to_vec();
        let before = fd_count();
        for i in 0..40 {
            let p = Pty::spawn_with_env(&argv, 80, 24, None, &env).unwrap();
            let _g = Guard(&p);
            let out = read_all_eof(&p, Duration::from_secs(3));
            assert!(contains(&out, b"ok"), "vuelta {i}");
            assert_eq!(p.wait_exit_timeout(Duration::from_secs(3)).unwrap(), Some(0), "vuelta {i}");
        }
        let after = fd_count();
        assert_eq!(after, before, "fuga de descriptores: antes {before}, después {after}");
    }

    #[test]
    fn estres_sesiones_concurrentes_muchas_lineas() {
        let env = test_env(&[]);
        let results: Vec<Result<(), String>> = thread::scope(|s| {
            let handles: Vec<_> = (0..4)
                .map(|i| {
                    let env = env.clone();
                    s.spawn(move || -> Result<(), String> {
                        let script = r#"i=0; while [ "$i" -lt 40 ]; do printf 'L%s_%s\n' "$0" "$i"; i=$((i+1)); done; exit 0"#;
                        let argv = vec!["/bin/sh".to_string(), "-c".to_string(), script.to_string(), format!("{i}")];
                        let p = Pty::spawn_with_env(&argv, 100, 30, None, &env).map_err(|e| e.to_string())?;
                        let _g = Guard(&p);
                        let out = read_all_eof(&p, Duration::from_secs(8));
                        let text = String::from_utf8_lossy(&out);
                        if !text.contains(&format!("L{i}_39")) {
                            return Err(format!("sesión {i}: falta la última línea"));
                        }
                        let code = p.wait_exit_timeout(Duration::from_secs(3)).map_err(|e| e.to_string())?;
                        if code != Some(0) {
                            return Err(format!("sesión {i}: código {code:?}"));
                        }
                        Ok(())
                    })
                })
                .collect();
            handles.into_iter().map(|h| h.join().unwrap_or_else(|_| Err("hilo en pánico".into()))).collect()
        });
        for r in results {
            r.unwrap();
        }
    }

    #[test]
    fn cierre_sin_bloqueo_con_hilo_lector() {
        let env = test_env(&[]);
        let argv = ["/bin/sh", "-c", "sleep 30"].map(String::from).to_vec();
        let p = Arc::new(Pty::spawn_with_env(&argv, 80, 24, None, &env).unwrap());
        let _g = Guard(p.as_ref());
        let stop = Arc::new(AtomicBool::new(false));
        let (stop2, p2) = (stop.clone(), p.clone());
        let reader = thread::spawn(move || {
            let mut buf = [0u8; 1024];
            while !stop2.load(Ordering::Relaxed) {
                match p2.wait_readable(Some(Duration::from_millis(50))) {
                    Ok(true) => {
                        if p2.read_chunk(&mut buf).unwrap_or(0) == 0 {
                            break;
                        }
                    }
                    Ok(false) => {}
                    Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                    Err(_) => break,
                }
            }
        });
        thread::sleep(Duration::from_millis(100));
        let t0 = Instant::now();
        p.terminate(Duration::from_millis(200)).unwrap();
        assert!(p.wait_exit_timeout(Duration::from_secs(2)).unwrap().is_some());
        stop.store(true, Ordering::SeqCst);
        reader.join().unwrap();
        assert!(t0.elapsed() < Duration::from_secs(3), "cierre bloqueado: {:?}", t0.elapsed());
    }

}
