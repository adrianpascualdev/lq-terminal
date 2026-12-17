//! Modo headless de `lucqa-term` en Linux: funciona sin DISPLAY ni WAYLAND_DISPLAY.
//!
//! `lucqa-term --test` ejecuta una autoverificación acotada del núcleo (PTY, entorno,
//! directorio, vt, redimensionado, código de salida y cierre). Con archivos de entrada
//! y salida mantiene el mismo formato que el modo de prueba de macOS/Windows:
//! `lucqa-term --test teclas.txt salida.txt [orden...]`.

use crate::pty::Pty;
use crate::vt::Term;
use std::env;
use std::fs;
use std::io;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// Qué ejecutar: los argumentos, o `lucqa` junto a este ejecutable, o la shell del usuario.
pub(crate) fn shell_argv(args: &[String]) -> Vec<String> {
    if !args.is_empty() {
        return args.to_vec();
    }
    let lucqa = env::current_exe().ok().and_then(|p| p.parent().map(|d| d.join("lucqa")));
    match lucqa {
        Some(p) if p.is_file() => vec![p.display().to_string()],
        _ => {
            let shell = env::var("SHELL").ok().filter(|s| !s.trim().is_empty()).unwrap_or_else(|| "/bin/sh".into());
            vec![shell, "-l".into()]
        }
    }
}

fn set_env(env: &mut Vec<(String, String)>, key: &str, value: &str) {
    if let Some((_, v)) = env.iter_mut().find(|(k, _)| k == key) {
        *v = value.to_string();
    } else {
        env.push((key.to_string(), value.to_string()));
    }
}

/// Entorno del hijo preparado sin modificar el entorno global del proceso.
pub(crate) fn child_env() -> Vec<(String, String)> {
    let mut env: Vec<(String, String)> = env::vars().collect();
    set_env(&mut env, "TERM", "xterm-256color");
    set_env(&mut env, "COLORTERM", "truecolor");
    set_env(&mut env, "TERM_PROGRAM", "lucqa-term");
    set_env(&mut env, "LUCQA_TERM", env!("CARGO_PKG_VERSION"));
    let has_locale = env.iter().any(|(k, _)| matches!(k.as_str(), "LANG" | "LC_ALL" | "LC_CTYPE"));
    if !has_locale {
        set_env(&mut env, "LC_CTYPE", "UTF-8");
    }
    env
}

struct ReaderFlags {
    stop: Arc<AtomicBool>,
    eof: Arc<AtomicBool>,
}

struct Harness {
    pty: Arc<Pty>,
    term: Arc<Mutex<Term>>,
    flags: ReaderFlags,
    reader: Option<JoinHandle<()>>,
}

fn reader_loop(pty: Arc<Pty>, term: Arc<Mutex<Term>>, stop: Arc<AtomicBool>, eof: Arc<AtomicBool>) {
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
                }
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(_) => break,
            },
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(_) => break,
        }
    }
    eof.store(true, Ordering::Release);
}

impl Harness {
    fn spawn(argv: &[String], cols: u16, rows: u16, cwd: Option<&str>, env: &[(String, String)]) -> io::Result<Harness> {
        let pty = Arc::new(Pty::spawn_with_env(argv, cols, rows, cwd, env)?);
        let term = Arc::new(Mutex::new(Term::new(cols as usize, rows as usize)));
        let flags = ReaderFlags { stop: Arc::new(AtomicBool::new(false)), eof: Arc::new(AtomicBool::new(false)) };
        let reader = {
            let (pty, term, stop, eof) = (pty.clone(), term.clone(), flags.stop.clone(), flags.eof.clone());
            thread::spawn(move || reader_loop(pty, term, stop, eof))
        };
        Ok(Harness { pty, term, flags, reader: Some(reader) })
    }

    fn term(&self) -> MutexGuard<'_, Term> {
        self.term.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn write(&self, data: &[u8]) -> io::Result<()> {
        self.pty.write_all(data)
    }

    fn resize(&self, cols: u16, rows: u16) -> io::Result<()> {
        self.pty.resize_result(cols, rows)?;
        self.term().resize(cols as usize, rows as usize);
        Ok(())
    }

    fn all_text(&self) -> String {
        let t = self.term();
        let sb = t.scrollback.len();
        t.text_range((0, 0), (sb + t.rows.saturating_sub(1), t.cols))
    }

    fn wait_text(&self, needles: &[&str], timeout: Duration) -> Result<String, String> {
        let deadline = Instant::now() + timeout;
        loop {
            let text = self.all_text();
            if needles.iter().all(|n| text.contains(n)) {
                return Ok(text);
            }
            if Instant::now() >= deadline {
                return Err(format!("tiempo agotado esperando {needles:?}; pantalla: {text:?}"));
            }
            thread::sleep(Duration::from_millis(20));
        }
    }

    fn wait_eof(&self, timeout: Duration) -> bool {
        let deadline = Instant::now() + timeout;
        while Instant::now() < deadline {
            if self.flags.eof.load(Ordering::Acquire) {
                return true;
            }
            thread::sleep(Duration::from_millis(10));
        }
        self.flags.eof.load(Ordering::Acquire)
    }

    fn stop_reader(&mut self) {
        self.flags.stop.store(true, Ordering::SeqCst);
        if let Some(h) = self.reader.take() {
            let _ = h.join();
        }
    }

    /// Termina la sesión de forma acotada, recoge el código y une el hilo lector.
    fn shutdown(&mut self, grace: Duration) -> io::Result<Option<i32>> {
        let _ = self.pty.terminate(grace);
        let code = self.pty.wait_exit_timeout(Duration::from_secs(2))?;
        self.stop_reader();
        Ok(code)
    }
}

impl Drop for Harness {
    fn drop(&mut self) {
        let _ = self.pty.terminate(Duration::from_millis(200));
        let _ = self.pty.wait_exit_timeout(Duration::from_secs(2));
        self.stop_reader();
    }
}

struct TempDir(PathBuf);

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn temp_dir(tag: &str) -> io::Result<TempDir> {
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos();
    let p = env::temp_dir().join(format!("{tag}-{}-{nanos}", std::process::id()));
    fs::create_dir(&p)?;
    Ok(TempDir(p))
}

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

/// Autoverificación sin ventana de `lucqa-term --test` (sin argumentos).
fn self_test() -> Result<String, String> {
    let dir = temp_dir("lqt").map_err(err)?;
    let sub = dir.0.join("dir con espacios");
    fs::create_dir(&sub).map_err(err)?;
    let cwd = sub.display().to_string();
    let mut env = child_env();
    set_env(&mut env, "LUCQA_TEST_VAR", "fase1");
    let argv = vec!["/bin/sh".to_string()];
    let mut h = Harness::spawn(&argv, 80, 24, Some(&cwd), &env).map_err(err)?;

    h.write(b"printf 'LUCQA_READY:%s:%s\\n' \"$LUCQA_TEST_VAR\" \"$PWD\"\r").map_err(err)?;
    h.wait_text(&["LUCQA_READY:fase1:", &cwd], Duration::from_secs(5))?;

    h.resize(100, 30).map_err(err)?;
    {
        let t = h.term();
        if (t.cols, t.rows) != (100, 30) {
            return Err(format!("vt no se redimensionó a 100x30: {}x{}", t.cols, t.rows));
        }
    }
    h.write(b"stty size\r").map_err(err)?;
    h.wait_text(&["30 100"], Duration::from_secs(5))?;

    h.write(b"exit 7\r").map_err(err)?;
    let code = h.pty.wait_exit_timeout(Duration::from_secs(5)).map_err(err)?;
    if code != Some(7) {
        return Err(format!("código de salida esperado 7, obtenido {code:?}"));
    }
    if !h.wait_eof(Duration::from_secs(3)) {
        return Err("el hilo lector no terminó tras cerrar la sesión".into());
    }
    let _ = h.shutdown(Duration::from_millis(100)).map_err(err)?;
    Ok("lucqa-term --test: OK (PTY, entorno, cwd, vt, 80x24→100x30, salida 7, cierre limpio)".into())
}

/// Modo de prueba con archivos, equivalente al de macOS/Windows.
fn scripted_test(args: &[String]) -> Result<String, String> {
    let (keys_path, out_path) = (&args[0], &args[1]);
    let keys = fs::read_to_string(keys_path).unwrap_or_default();
    let argv = shell_argv(&args[2..]);
    let env = child_env();
    let mut h = match Harness::spawn(&argv, 80, 24, None, &env) {
        Ok(h) => h,
        Err(e) => {
            let _ = fs::write(out_path, format!("ERROR: {e}"));
            return Err(format!("no se pudo iniciar la sesión: {e}"));
        }
    };
    thread::sleep(Duration::from_millis(1200));
    let mut events = Vec::new();
    let mut collect = |h: &Harness| {
        let mut t = h.term();
        if let Some(p) = t.progress.take() {
            events.push(format!("progreso={}:{}", p.0, p.1));
        }
        if std::mem::take(&mut t.bell) {
            events.push("bell".into());
        }
        if let Some(n) = t.notify.take() {
            events.push(format!("aviso={n}"));
        }
    };
    for line in keys.lines() {
        if line.trim() == "<WAIT>" {
            thread::sleep(Duration::from_millis(1500));
            continue;
        }
        if let Some(p) = line.strip_prefix("<PASTE>") {
            let _ = h.write(p.replace("<P>", "\r").as_bytes());
            thread::sleep(Duration::from_millis(500));
            collect(&h);
            continue;
        }
        let mut parts: Vec<String> = Vec::new();
        let mut rest = line;
        while let Some(i) = rest.find('<') {
            match rest[i..].find('>') {
                Some(j) if !rest[i + 1..i + j].contains(' ') && j > 1 => {
                    if i > 0 {
                        parts.push(rest[..i].to_string());
                    }
                    parts.push(rest[i..=i + j].to_string());
                    rest = &rest[i + j + 1..];
                }
                _ => {
                    parts.push(rest[..=i].to_string());
                    rest = &rest[i + 1..];
                }
            }
        }
        if !rest.is_empty() {
            parts.push(rest.to_string());
        }
        for part in parts {
            let mut s = part;
            for (k, v) in [
                ("<ALT-E>", "\x1be"), ("<ALT-.>", "\x1b."), ("<S-LEFT>", "\x1b[1;2D"), ("<S-RIGHT>", "\x1b[1;2C"),
                ("<S-HOME>", "\x1b[1;2H"), ("<CS-LEFT>", "\x1b[1;6D"), ("<CTRL-A>", "\x01"), ("<CTRL-X>", "\x18"),
                ("<CTRL-Z>", "\x1a"), ("<P>", "\r"), ("<TAB>", "\t"), ("<ENTER>", "\r"), ("<UP>", "\x1b[A"),
                ("<DOWN>", "\x1b[B"), ("<LEFT>", "\x1b[D"), ("<RIGHT>", "\x1b[C"), ("<HOME>", "\x1b[H"), ("<END>", "\x1b[F"),
                ("<DEL>", "\x1b[3~"), ("<CTRL-LEFT>", "\x1b[1;5D"), ("<CTRL-RIGHT>", "\x1b[1;5C"), ("<CTRL-R>", "\x12"),
                ("<CTRL-W>", "\x17"), ("<CTRL-U>", "\x15"), ("<ESC>", "\x1b"), ("<BS>", "\x7f"), ("<CTRL-C>", "\x03"),
                ("<CTRL-L>", "\x0c"), ("<CTRL-D>", "\x04"),
            ] {
                s = s.replace(k, v);
            }
            let _ = h.write(s.as_bytes());
            thread::sleep(Duration::from_millis(60));
        }
        thread::sleep(Duration::from_millis(450));
        collect(&h);
    }
    thread::sleep(Duration::from_millis(800));
    collect(&h);

    let existing = h.pty.try_wait_exit().map_err(err)?;
    let alive = existing.is_none() && h.pty.alive();
    let code = match existing {
        Some(c) => Some(c),
        None => h.shutdown(Duration::from_millis(300)).map_err(err)?,
    };
    let code_text = code.map_or_else(|| "ninguno".to_string(), |c| c.to_string());
    let dump = {
        let t = h.term();
        let sb = t.scrollback.len();
        let history = if sb > 0 { t.text_range((0, 0), (sb - 1, t.cols)) + "\r\n" } else { String::new() };
        let screen = t.text_range((sb, 0), (sb + t.rows - 1, t.cols));
        format!(
            "{history}=== pantalla ===\r\n{}\r\n--- shell_viva={alive} codigo_salida={code_text} cursor=({},{}) visible={} titulo={:?} cwd={:?} edicion={:?} eventos={:?}\r\n",
            screen.trim_end(),
            t.cx,
            t.cy,
            t.cursor_visible,
            t.title,
            t.cwd,
            t.edit,
            events
        )
    };
    fs::write(out_path, dump).map_err(err)?;
    Ok(format!("lucqa-term --test: modo de prueba completado ({out_path})"))
}

/// Punto de entrada de `lucqa-term --test` en Linux. Devuelve el código de salida.
pub fn run(args: &[String]) -> i32 {
    let result = if args.is_empty() {
        self_test()
    } else if args.len() < 2 {
        Err("uso: lucqa-term --test [teclas.txt salida.txt [orden...]]".into())
    } else {
        scripted_test(args)
    };
    match result {
        Ok(msg) => {
            println!("{msg}");
            0
        }
        Err(e) => {
            eprintln!("lucqa-term --test: {e}");
            1
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn autoverificacion_headless() {
        self_test().unwrap();
    }

    #[test]
    fn modo_script_archivos() {
        let dir = temp_dir("lqt-script").unwrap();
        let keys = dir.0.join("teclas.txt");
        let out = dir.0.join("salida.txt");
        fs::write(&keys, "echo SCRIPT_OK<ENTER>\nexit 3<ENTER>\n").unwrap();
        let args = vec![keys.display().to_string(), out.display().to_string(), "/bin/sh".to_string()];
        scripted_test(&args).unwrap();
        let dump = fs::read_to_string(&out).unwrap();
        assert!(dump.contains("SCRIPT_OK"), "salida: {dump}");
        assert!(dump.contains("shell_viva=false"), "salida: {dump}");
        assert!(dump.contains("codigo_salida=3"), "salida: {dump}");
    }

    fn smoke_shell(name: &str, program: &str, args: &[&str], extra_env: &[(&str, &str)]) {
        if !Path::new(program).is_file() {
            return; // shell no instalada en este entorno
        }
        let mut env = child_env();
        for &(k, v) in extra_env {
            set_env(&mut env, k, v);
        }
        let argv: Vec<String> = std::iter::once(program.to_string()).chain(args.iter().map(|s| s.to_string())).collect();
        let mut h = Harness::spawn(&argv, 80, 24, None, &env).unwrap();
        let cmd = format!("printf 'LUCQA_%s_OK\\n' {name}; exit 4\r");
        h.write(cmd.as_bytes()).unwrap();
        let needle = format!("LUCQA_{name}_OK");
        h.wait_text(&[&needle], Duration::from_secs(5)).unwrap();
        let code = h.pty.wait_exit_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!(code, Some(4), "shell {program} ({name})");
        assert!(h.wait_eof(Duration::from_secs(2)), "shell {program}: el lector no terminó");
        let _ = h.shutdown(Duration::from_millis(100)).unwrap();
    }

    #[test]
    fn shells_linux_disponibles() {
        smoke_shell("SH", "/bin/sh", &["-i"], &[("ENV", "/dev/null")]);
        smoke_shell("BASH", "/bin/bash", &["--norc", "--noprofile", "-i"], &[]);
        smoke_shell("ZSH", "/usr/bin/zsh", &["-f", "-i"], &[]);
        smoke_shell("FISH", "/usr/bin/fish", &["--no-config", "-i"], &[]);
    }
}
