//! Procesos Linux a partir de `/proc`, sin `ps` ni comandos externos.
//!
//! El módulo es reutilizable por el futuro backend gráfico: una `Snapshot` contiene
//! la foto de todos los procesos legibles y, si se pasa la anterior, el porcentaje de
//! CPU de cada uno entre las dos muestras. La memoria agregada es la suma de RSS:
//! puede contar varias veces las páginas compartidas entre procesos.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::io;
use std::sync::OnceLock;
use std::time::Instant;

const SC_CLK_TCK: i32 = 2;
const SC_PAGESIZE: i32 = 30;
const ESRCH: i32 = 3;
pub const SIGTERM: i32 = 15;
pub const SIGKILL: i32 = 9;

extern "C" {
    fn sysconf(name: i32) -> i64;
    #[link_name = "kill"]
    fn kill_pid(pid: i32, sig: i32) -> i32;
}

/// Tamaño de página del sistema (`sysconf(_SC_PAGESIZE)`).
pub fn page_size() -> u64 {
    static PAGE: OnceLock<u64> = OnceLock::new();
    *PAGE.get_or_init(|| {
        let n = unsafe { sysconf(SC_PAGESIZE) };
        if n > 0 { n as u64 } else { 4096 }
    })
}

/// Ticks de CPU por segundo del sistema (`sysconf(_SC_CLK_TCK)`).
pub fn clock_ticks_per_sec() -> u64 {
    static CLK: OnceLock<u64> = OnceLock::new();
    *CLK.get_or_init(|| {
        let n = unsafe { sysconf(SC_CLK_TCK) };
        if n > 0 { n as u64 } else { 100 }
    })
}

#[derive(Clone, Debug)]
pub struct ProcInfo {
    pub pid: u32,
    pub ppid: u32,
    pub pgid: u32,
    pub sid: u32,
    pub name: String,
    pub state: char,
    /// Tiempo de inicio en ticks desde el arranque; identifica al proceso frente a
    /// la reutilización de su PID.
    pub start_time: u64,
    /// Memoria residente en bytes (`rss * page_size`).
    pub rss_bytes: u64,
    /// Tiempo de CPU propio acumulado en ticks (`utime + stime`).
    pub cpu_ticks: u64,
    /// Porcentaje de CPU entre esta muestra y la anterior (puede superar 100 % si
    /// el proceso usa varios hilos). `None` si no hay muestra anterior válida.
    pub cpu_percent: Option<f32>,
}

#[derive(Clone, Debug)]
pub struct Snapshot {
    pub at: Instant,
    pub clk_tck: u64,
    pub page_size: u64,
    pub procs: Vec<ProcInfo>,
}

/// Lee `/proc/<pid>/stat`; devuelve `None` si el proceso desapareció o no se puede leer.
pub fn read_proc(pid: u32) -> Option<ProcInfo> {
    let text = fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    parse_stat(pid, &text, page_size())
}

/// Analiza el formato de `/proc/<pid>/stat`. El nombre puede contener espacios,
/// paréntesis y otros caracteres: se toma todo lo que hay entre el primer `(` y el
/// último `)`, y los campos restantes se leen desde el final de esa cadena.
fn parse_stat(pid: u32, text: &str, page_size: u64) -> Option<ProcInfo> {
    let open = text.find('(')?;
    let close = text.rfind(')')?;
    if close <= open {
        return None;
    }
    let name = text[open + 1..close].to_string();
    let rest = text.get(close + 1..)?.trim_start();
    let fields: Vec<&str> = rest.split_whitespace().collect();
    if fields.len() < 22 {
        return None;
    }
    let state = fields[0].chars().next()?;
    let ppid = fields[1].parse::<u32>().ok()?;
    let pgid = fields[2].parse::<u32>().ok()?;
    let sid = fields[3].parse::<u32>().ok()?;
    let utime = fields[11].parse::<u64>().ok()?;
    let stime = fields[12].parse::<u64>().ok()?;
    let start_time = fields[19].parse::<u64>().ok()?;
    let rss_pages = fields[21].parse::<u64>().ok()?;
    Some(ProcInfo {
        pid,
        ppid,
        pgid,
        sid,
        name,
        state,
        start_time,
        rss_bytes: rss_pages.saturating_mul(page_size),
        cpu_ticks: utime.saturating_add(stime),
        cpu_percent: None,
    })
}

/// Toma una foto de `/proc`. Si se pasa la anterior, calcula CPU% para los procesos
/// con el mismo PID y el mismo `start_time` (evita confundir un PID reutilizado).
pub fn sample(prev: Option<&Snapshot>) -> Snapshot {
    let at = Instant::now();
    let clk = clock_ticks_per_sec();
    let page = page_size();
    let old: HashMap<(u32, u64), u64> = prev
        .map(|p| p.procs.iter().map(|x| ((x.pid, x.start_time), x.cpu_ticks)).collect())
        .unwrap_or_default();
    let dt = prev.map(|p| at.saturating_duration_since(p.at).as_secs_f64()).unwrap_or(0.0);
    let prev_clk = prev.map_or(clk, |p| p.clk_tck).max(1);

    let mut procs = Vec::new();
    let Ok(rd) = fs::read_dir("/proc") else {
        return Snapshot { at, clk_tck: clk, page_size: page, procs };
    };
    for entry in rd.flatten() {
        let Some(pid) = entry.file_name().to_str().and_then(|s| s.parse::<u32>().ok()) else {
            continue;
        };
        let Some(mut info) = read_proc_with(pid, page) else {
            continue; // desapareció o no tenemos permiso
        };
        if let Some(&old_ticks) = old.get(&(info.pid, info.start_time)) {
            if dt > 0.0 {
                let delta = info.cpu_ticks.saturating_sub(old_ticks) as f64 / prev_clk as f64;
                info.cpu_percent = Some((delta / dt * 100.0) as f32);
            }
        }
        procs.push(info);
    }
    procs.sort_by_key(|p| p.pid);
    Snapshot { at, clk_tck: clk, page_size: page, procs }
}

fn read_proc_with(pid: u32, page_size: u64) -> Option<ProcInfo> {
    let text = fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    parse_stat(pid, &text, page_size)
}

impl Snapshot {
    pub fn find(&self, pid: u32) -> Option<&ProcInfo> {
        self.procs.iter().find(|p| p.pid == pid)
    }

    /// Árbol de `root_pid` y todos sus descendientes, ordenado por PID.
    pub fn subtree(&self, root_pid: u32) -> Vec<&ProcInfo> {
        let Some(root) = self.find(root_pid) else {
            return Vec::new();
        };
        let mut children: HashMap<u32, Vec<&ProcInfo>> = HashMap::new();
        for p in &self.procs {
            children.entry(p.ppid).or_default().push(p);
        }
        let mut out = Vec::new();
        let mut seen = HashSet::new();
        let mut stack = vec![root];
        while let Some(p) = stack.pop() {
            if !seen.insert(p.pid) {
                continue;
            }
            out.push(p);
            if let Some(kids) = children.get(&p.pid) {
                for &k in kids {
                    if !seen.contains(&k.pid) {
                        stack.push(k);
                    }
                }
            }
        }
        out.sort_by_key(|p| p.pid);
        out
    }

    /// Procesos de la sesión `sid`, ordenados por PID.
    pub fn session_members(&self, sid: u32) -> Vec<&ProcInfo> {
        let mut v: Vec<&ProcInfo> = self.procs.iter().filter(|p| p.sid == sid).collect();
        v.sort_by_key(|p| p.pid);
        v
    }
}

/// Suma de RSS de una lista de procesos, en bytes. Puede duplicar páginas compartidas.
pub fn total_rss(procs: &[&ProcInfo]) -> u64 {
    procs.iter().fold(0u64, |acc, p| acc.saturating_add(p.rss_bytes))
}

/// Suma de tiempo de CPU acumulado (ticks) de una lista de procesos.
pub fn total_cpu_ticks(procs: &[&ProcInfo]) -> u64 {
    procs.iter().fold(0u64, |acc, p| acc.saturating_add(p.cpu_ticks))
}

/// Suma de CPU% entre muestras de una lista de procesos; `None` si ninguna lo tiene.
pub fn total_cpu_percent(procs: &[&ProcInfo]) -> Option<f32> {
    let mut any = false;
    let mut sum = 0.0f32;
    for p in procs {
        if let Some(c) = p.cpu_percent {
            any = true;
            sum += c;
        }
    }
    any.then_some(sum)
}

/// Envía una señal a `pid` solo si sigue siendo el proceso identificado por
/// `expected_start` (mismo `start_time` en `/proc`). Devuelve `false` si ya no existe
/// o el PID fue reutilizado; así no se mata un proceso ajeno.
pub fn signal_process(pid: u32, expected_start: u64, sig: i32) -> io::Result<bool> {
    let Some(cur) = read_proc(pid) else {
        return Ok(false);
    };
    if cur.start_time != expected_start || matches!(cur.state, 'Z' | 'X') {
        return Ok(false);
    }
    let r = unsafe { kill_pid(pid as i32, sig) };
    if r == 0 {
        Ok(true)
    } else {
        let e = io::Error::last_os_error();
        if e.raw_os_error() == Some(ESRCH) {
            Ok(false)
        } else {
            Err(e)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::{Command, Stdio};
    use std::thread;
    use std::time::Duration;

    fn fixture_stat(pid: u32, name: &str, state: char, ppid: u32, pgid: u32, sid: u32, utime: u64, stime: u64, start: u64, rss: u64) -> String {
        // Campos 1..24 de /proc/pid/stat, con huecos válidos en los intermedios.
        let mut f: Vec<String> = vec!["0".into(); 22];
        f[0] = state.to_string();
        f[1] = ppid.to_string();
        f[2] = pgid.to_string();
        f[3] = sid.to_string();
        f[11] = utime.to_string();
        f[12] = stime.to_string();
        f[19] = start.to_string();
        f[21] = rss.to_string();
        format!("{pid} ({name}) {}", f.join(" "))
    }

    #[test]
    fn parse_stat_nombres_con_espacios_y_parentesis() {
        let text = fixture_stat(123, "a b (c)) d", 'S', 45, 123, 123, 10, 5, 999, 7);
        let p = parse_stat(123, &text, 4096).unwrap();
        assert_eq!(p.pid, 123);
        assert_eq!(p.name, "a b (c)) d");
        assert_eq!(p.state, 'S');
        assert_eq!(p.ppid, 45);
        assert_eq!(p.pgid, 123);
        assert_eq!(p.sid, 123);
        assert_eq!(p.cpu_ticks, 15);
        assert_eq!(p.start_time, 999);
        assert_eq!(p.rss_bytes, 7 * 4096);
    }

    #[test]
    fn parse_stat_rechaza_basura_y_truncados() {
        assert!(parse_stat(1, "", 4096).is_none());
        assert!(parse_stat(1, "1 (sin)cierre S 0", 4096).is_none());
        assert!(parse_stat(1, "1 (roto", 4096).is_none());
        assert!(parse_stat(1, "1 (x) S 1 2", 4096).is_none());
        assert!(parse_stat(1, "1 (x) S a b", 4096).is_none());
    }

    #[test]
    fn valores_del_sistema() {
        assert!(page_size() >= 4096);
        assert!(clock_ticks_per_sec() > 0);
    }

    #[test]
    fn procesos_mismo_pid_y_arbol() {
        let snap = Snapshot {
            at: Instant::now(),
            clk_tck: 100,
            page_size: 4096,
            procs: vec![
                ProcInfo { pid: 10, ppid: 1, pgid: 10, sid: 10, name: "raiz".into(), state: 'S', start_time: 1, rss_bytes: 100, cpu_ticks: 2, cpu_percent: None },
                ProcInfo { pid: 11, ppid: 10, pgid: 11, sid: 10, name: "hijo".into(), state: 'R', start_time: 2, rss_bytes: 200, cpu_ticks: 3, cpu_percent: Some(50.0) },
                ProcInfo { pid: 12, ppid: 11, pgid: 11, sid: 10, name: "nieto".into(), state: 'S', start_time: 3, rss_bytes: 300, cpu_ticks: 4, cpu_percent: Some(10.0) },
                ProcInfo { pid: 13, ppid: 1, pgid: 13, sid: 13, name: "ajeno".into(), state: 'S', start_time: 4, rss_bytes: 400, cpu_ticks: 5, cpu_percent: None },
            ],
        };
        let tree: Vec<u32> = snap.subtree(10).iter().map(|p| p.pid).collect();
        assert_eq!(tree, vec![10, 11, 12]);
        let ses: Vec<u32> = snap.session_members(10).iter().map(|p| p.pid).collect();
        assert_eq!(ses, vec![10, 11, 12]);
        assert_eq!(total_rss(&snap.subtree(10)), 600);
        assert_eq!(total_cpu_ticks(&snap.subtree(10)), 9);
        assert_eq!(total_cpu_percent(&snap.subtree(10)), Some(60.0));
        assert!(snap.find(13).is_some());
        assert!(snap.subtree(999).is_empty());
    }

    #[test]
    fn proceso_actual_legible() {
        let pid = std::process::id();
        let p = read_proc(pid).expect("debería leer /proc/self/stat");
        assert_eq!(p.pid, pid);
        assert!(!p.name.is_empty());
        assert!(p.ppid > 0);
        assert!(p.sid > 0);
        assert!(p.rss_bytes > 0);
    }

    #[test]
    fn proceso_que_desaparece_no_provoca_panico() {
        let mut child = Command::new("/bin/sh").args(["-c", "exit 0"]).stdout(Stdio::null()).spawn().unwrap();
        let pid = child.id();
        // Muestrear mientras el hijo desaparece: puede leerlo, verlo zombi o no verlo.
        for _ in 0..20 {
            let _ = sample(None).find(pid);
            let _ = read_proc(pid);
            thread::sleep(Duration::from_millis(2));
        }
        let _ = child.wait();
        assert!(read_proc(pid).is_none());
        assert!(read_proc(u32::MAX).is_none());
    }

    #[test]
    fn memoria_y_cpu_entre_muestras() {
        let mut child = Command::new("/bin/sh").args(["-c", "while :; do :; done"]).stdout(Stdio::null()).spawn().unwrap();
        let pid = child.id();
        let first = sample(None);
        let p1 = first.find(pid).expect("hijo en la primera muestra");
        assert!(p1.rss_bytes > 0);
        thread::sleep(Duration::from_millis(250));
        let second = sample(Some(&first));
        let p2 = second.find(pid).expect("hijo en la segunda muestra");
        assert_eq!(p1.start_time, p2.start_time);
        assert!(p2.cpu_ticks > p1.cpu_ticks || p2.cpu_percent.unwrap_or(0.0) > 0.0);
        assert!(p2.cpu_percent.unwrap_or(0.0) > 0.0, "CPU%={:?}", p2.cpu_percent);
        let _ = child.kill();
        let _ = child.wait();
    }

    #[test]
    fn signal_process_respeta_start_time() {
        let mut child = Command::new("/bin/sleep").arg("5").stdout(Stdio::null()).spawn().unwrap();
        let pid = child.id();
        let info = read_proc(pid).unwrap();
        // Un start_time incorrecto no debe matar al proceso.
        assert!(!signal_process(pid, info.start_time + 1, SIGTERM).unwrap());
        assert!(read_proc(pid).is_some());
        // El correcto sí lo termina; tras desaparecer devuelve false sin matar a nadie.
        assert!(signal_process(pid, info.start_time, SIGTERM).unwrap());
        let _ = child.wait();
        assert!(!signal_process(pid, info.start_time, SIGTERM).unwrap());
    }
}
