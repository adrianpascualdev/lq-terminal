//! Sesión: al cerrar la ventana se guardan sus pestañas (carpeta, nombre y la orden que
//! vuelve a abrir su agente en su conversación) en ~/.lucqa_sesion, y al abrirla vuelven.
//! Igual en Windows, macOS y Linux.

use crate::status::Proc;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::SystemTime;
use std::{env, fs};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Saved {
    pub cwd: String,
    pub name: Option<String>,
    pub run: Option<String>, // orden que vuelve a abrir su agente
}

/// La carpeta del usuario (en Windows %USERPROFILE%, en Unix $HOME).
fn home() -> PathBuf {
    let (var, fallback) = if cfg!(windows) { ("USERPROFILE", "C:\\") } else { ("HOME", "/") };
    PathBuf::from(env::var(var).unwrap_or_else(|_| fallback.into()))
}

fn session_path() -> PathBuf {
    home().join(".lucqa_sesion")
}

fn encode(tabs: &[Saved], active: usize) -> String {
    let clean = |s: &str| s.replace(['\t', '\r', '\n'], " ");
    let mut out = String::from("# Pestañas de lucqa-term al cerrar la ventana; se vuelven a abrir al arrancar.\n");
    out += &format!("activa={active}\n");
    for t in tabs {
        out += &format!("pestaña={}\t{}\t{}\n", clean(&t.cwd), clean(t.name.as_deref().unwrap_or("")), clean(t.run.as_deref().unwrap_or("")));
    }
    out
}

fn decode(text: &str) -> Option<(Vec<Saved>, usize)> {
    let (mut tabs, mut active) = (Vec::new(), 0usize);
    for line in text.lines() {
        if let Some(n) = line.strip_prefix("activa=") {
            active = n.trim().parse().unwrap_or(0);
        } else if let Some(t) = line.strip_prefix("pestaña=") {
            let mut it = t.split('\t');
            let opt = |s: Option<&str>| s.map(str::trim).filter(|s| !s.is_empty()).map(String::from);
            let cwd = it.next().unwrap_or("").trim().to_string();
            tabs.push(Saved { cwd, name: opt(it.next()), run: opt(it.next()) });
        }
    }
    if tabs.is_empty() {
        return None;
    }
    if active >= tabs.len() {
        active = tabs.len() - 1;
    }
    Some((tabs, active))
}

fn temp_path(path: &Path) -> PathBuf {
    static SEQ: AtomicU64 = AtomicU64::new(0);
    let n = SEQ.fetch_add(1, Ordering::Relaxed);
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    path.with_file_name(format!(".{name}.{}.{n}.tmp", std::process::id()))
}

/// Guarda en `path` de forma atómica: archivo temporal en la misma carpeta, `sync_all`
/// y renombrado. Si `tabs` está vacío, elimina el archivo.
pub(crate) fn save_to(path: &Path, tabs: &[Saved], active: usize) -> std::io::Result<()> {
    if tabs.is_empty() {
        return match fs::remove_file(path) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e),
        };
    }
    let out = encode(tabs, active);
    let tmp = temp_path(path);
    let result: std::io::Result<()> = (|| {
        use std::io::Write;
        let mut f = fs::File::create(&tmp)?;
        f.write_all(out.as_bytes())?;
        f.sync_all()?;
        fs::rename(&tmp, path)?;
        // En Unix el renombrado vive en la carpeta: también se fuerza al disco.
        #[cfg(unix)]
        if let Some(dir) = path.parent().and_then(|d| fs::File::open(d).ok()) {
            let _ = dir.sync_all();
        }
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}

pub(crate) fn load_from(path: &Path) -> Option<(Vec<Saved>, usize)> {
    let text = fs::read_to_string(path).ok()?;
    decode(&text)
}

pub fn save(tabs: &[Saved], active: usize) {
    let _ = save_to(&session_path(), tabs, active);
}

/// Cada cuánto se mira si la sesión cambió (para guardarla sin esperar a cerrar: si se va la
/// luz o el sistema se cuelga, al volver se recupera la última).
pub const AUTOSAVE_EVERY: std::time::Duration = std::time::Duration::from_secs(10);

/// Huella barata de las pestañas (sin lanzar nada): carpeta, título sin el símbolo animado,
/// nombre y si hay agente. Solo cuando cambia se hace el guardado completo, que es el que
/// busca la conversación de cada Claude Code.
pub fn signature<'a>(tabs: impl Iterator<Item = (Option<&'a str>, &'a str, Option<&'a str>, bool)>, active: usize) -> String {
    let mut s = format!("{active}");
    for (cwd, title, name, agent) in tabs {
        s += &format!("\n{}\t{}\t{}\t{agent}", cwd.unwrap_or(""), crate::status::strip_status(crate::status::tab_label(title)), name.unwrap_or(""));
    }
    s
}

pub fn load() -> Option<(Vec<Saved>, usize)> {
    load_from(&session_path())
}

/// Qué agente corre en una pestaña, por el nombre de sus procesos.
#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Claude,
    OpenCode,
}

pub fn agent_kind(procs: &[Proc]) -> Option<Kind> {
    let has = |f: &dyn Fn(&str) -> bool| procs.iter().any(|p| f(&p.name.to_lowercase()));
    // En Windows claude.exe; en macOS y Linux el ejecutable nativo se llama claude.
    if has(&|n| n == "claude.exe" || n == "claude") {
        Some(Kind::Claude)
    } else if has(&|n| n.starts_with("opencode")) {
        Some(Kind::OpenCode)
    } else {
        None
    }
}

/// Claude Code guarda sus conversaciones por carpeta: lo que no es letra ni número se
/// cambia por '-'. En Linux, `/home/u/proyecto` → `-home-u-proyecto`.
fn claude_slug(cwd: &str) -> String {
    cwd.trim_end_matches(['\\', '/']).chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect()
}

/// Conversaciones de Claude Code de una carpeta, de la más reciente a la más antigua.
/// `projects`: la carpeta `~/.claude/projects` (se pasa explícita para pruebas aisladas).
fn claude_sessions_in(projects: &Path, cwd: &str) -> Vec<(String, PathBuf)> {
    let slug = claude_slug(cwd);
    let Ok(dirs) = fs::read_dir(projects) else { return Vec::new() };
    let Some(dir) = dirs.flatten().find(|d| d.file_name().to_string_lossy().eq_ignore_ascii_case(&slug)) else { return Vec::new() };
    let mut v: Vec<(SystemTime, String, PathBuf)> = fs::read_dir(dir.path())
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let p = e.path();
            let id = p.file_name()?.to_str()?.strip_suffix(".jsonl")?.to_string();
            Some((e.metadata().ok()?.modified().ok()?, id, p))
        })
        .collect();
    v.sort_by(|a, b| b.0.cmp(&a.0));
    v.into_iter().take(40).map(|(_, id, p)| (id, p)).collect()
}

/// ¿El título que Claude Code puso a esta conversación es `title`? Mira solo el final del
/// archivo (el título se repite a lo largo de la conversación).
fn has_title(path: &Path, title: &str) -> bool {
    use std::io::{Read, Seek, SeekFrom};
    let Ok(mut f) = fs::File::open(path) else { return false };
    let len = f.metadata().map_or(0, |m| m.len());
    let _ = f.seek(SeekFrom::Start(len.saturating_sub(512 * 1024)));
    let mut buf = Vec::new();
    let _ = f.read_to_end(&mut buf);
    let needle = format!("\"aiTitle\":\"{}\"", title.replace('\\', "\\\\").replace('"', "\\\""));
    String::from_utf8_lossy(&buf).contains(&needle)
}

/// La orden que vuelve a abrir el agente de cada pestaña en su conversación:
/// (carpeta, título que puso el agente, agente) → orden. Las de Claude Code se buscan por
/// el título; las que no se encuentran se reparten las conversaciones más recientes de su
/// carpeta. `projects` es `~/.claude/projects` (explícito para pruebas aisladas).
fn resume_commands_in(projects: &Path, tabs: &[(String, String, Option<Kind>)]) -> Vec<Option<String>> {
    let mut out: Vec<Option<String>> = vec![None; tabs.len()];
    let mut taken: Vec<String> = Vec::new();
    let mut pending = Vec::new();
    for (i, (cwd, title, kind)) in tabs.iter().enumerate() {
        match kind {
            Some(Kind::OpenCode) => out[i] = Some("opencode -c".into()),
            Some(Kind::Claude) => {
                let found = (!title.is_empty())
                    .then(|| claude_sessions_in(projects, cwd).into_iter().find(|(id, p)| !taken.contains(id) && has_title(p, title)))
                    .flatten();
                match found {
                    Some((id, _)) => {
                        out[i] = Some(format!("claude --resume {id}"));
                        taken.push(id);
                    }
                    None => pending.push(i),
                }
            }
            None => {}
        }
    }
    for i in pending {
        let free = claude_sessions_in(projects, &tabs[i].0).into_iter().find(|(id, _)| !taken.contains(id));
        out[i] = Some(match free {
            Some((id, _)) => {
                taken.push(id.clone());
                format!("claude --resume {id}")
            }
            None => "claude -c".into(),
        });
    }
    out
}

/// Igual que `resume_commands`, usando `~/.claude/projects` del usuario actual.
pub fn resume_commands(tabs: &[(String, String, Option<Kind>)]) -> Vec<Option<String>> {
    let projects = home().join(".claude").join("projects");
    resume_commands_in(&projects, tabs)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, SystemTime, UNIX_EPOCH};

    struct TempDir(PathBuf);
    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn temp_dir(tag: &str) -> TempDir {
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos();
        let p = env::temp_dir().join(format!("lucqa-sesion-{tag}-{}-{nanos}", std::process::id()));
        fs::create_dir_all(&p).unwrap();
        TempDir(p)
    }

    fn tabs() -> Vec<Saved> {
        vec![
            Saved { cwd: "/tmp/carpeta con espacios".into(), name: Some("Backend".into()), run: Some("opencode -c".into()) },
            Saved { cwd: "/home/u/proyecto".into(), name: None, run: None },
        ]
    }

    #[test]
    fn guarda_y_recupera_sesion() {
        let dir = temp_dir("guardar");
        let path = dir.0.join(".lucqa_sesion");
        let t = tabs();
        save_to(&path, &t, 1).unwrap();
        let (loaded, active) = load_from(&path).unwrap();
        assert_eq!(loaded, t);
        assert_eq!(active, 1);
    }

    #[test]
    fn escritura_atomica_y_sin_temporales() {
        let dir = temp_dir("atomica");
        let path = dir.0.join(".lucqa_sesion");
        let mut t = tabs();
        save_to(&path, &t, 0).unwrap();
        t[0].name = Some("Nuevo".into());
        save_to(&path, &t, 1).unwrap();
        let (loaded, active) = load_from(&path).unwrap();
        assert_eq!(loaded[0].name.as_deref(), Some("Nuevo"));
        assert_eq!(active, 1);
        // No queda ningún temporal en la carpeta.
        let tmp: Vec<_> = fs::read_dir(&dir.0).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().ends_with(".tmp")).collect();
        assert!(tmp.is_empty(), "temporales sin borrar: {tmp:?}");
        // Guardar una lista vacía elimina el archivo.
        save_to(&path, &[], 0).unwrap();
        assert!(!path.exists());
    }

    #[test]
    fn archivo_inexistente_y_corrupto() {
        let dir = temp_dir("corrupto");
        let path = dir.0.join(".lucqa_sesion");
        assert!(load_from(&path).is_none());
        fs::write(&path, b"\xff\xfe\x00no utf8").unwrap();
        assert!(load_from(&path).is_none());
        fs::write(&path, "basura\nsin formato\nactiva=abc\n").unwrap();
        assert!(load_from(&path).is_none());
        fs::write(&path, "activa=99\npestaña=/tmp/a\t\t\nlinea rota\n").unwrap();
        let (loaded, active) = load_from(&path).unwrap();
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].cwd, "/tmp/a");
        assert_eq!(active, 0);
        assert!(decode("pestaña=\t\t\n").is_some());
    }

    #[test]
    fn directorios_con_espacios_y_saneado() {
        let base = temp_dir("con espacios");
        let sub = base.0.join("carpeta destino con espacios");
        fs::create_dir_all(&sub).unwrap();
        let path = base.0.join(".lucqa_sesion");
        let t = vec![Saved {
            cwd: sub.display().to_string(),
            name: Some("nombre\tcon\tsaltos\n".into()),
            run: Some("echo hola\r".into()),
        }];
        save_to(&path, &t, 0).unwrap();
        let (loaded, _) = load_from(&path).unwrap();
        assert_eq!(loaded[0].cwd, sub.display().to_string());
        assert_eq!(loaded[0].name.as_deref(), Some("nombre con saltos"));
        assert_eq!(loaded[0].run.as_deref(), Some("echo hola"));
    }

    #[test]
    fn independencia_entre_sesiones() {
        let a = temp_dir("sesion-a");
        let b = temp_dir("sesion-b");
        let (pa, pb) = (a.0.join(".lucqa_sesion"), b.0.join(".lucqa_sesion"));
        let ta = vec![Saved { cwd: "/tmp/a".into(), name: Some("A".into()), run: None }];
        let tb = vec![Saved { cwd: "/tmp/b".into(), name: Some("B".into()), run: None }];
        save_to(&pa, &ta, 0).unwrap();
        save_to(&pb, &tb, 0).unwrap();
        assert_eq!(load_from(&pa).unwrap().0[0].cwd, "/tmp/a");
        assert_eq!(load_from(&pb).unwrap().0[0].cwd, "/tmp/b");
        save_to(&pa, &[], 0).unwrap();
        assert!(!pa.exists());
        assert_eq!(load_from(&pb).unwrap().0[0].cwd, "/tmp/b");
    }

    #[test]
    fn claude_y_opencode_con_fixtures_aislados() {
        let dir = temp_dir("agentes");
        let projects = dir.0.join("projects");
        let cwd = "/tmp/proyecto de prueba";
        let slug = claude_slug(cwd);
        let conv = projects.join(&slug);
        fs::create_dir_all(&conv).unwrap();
        fs::write(conv.join("sesion-123.jsonl"), b"{\"aiTitle\":\"Arreglar PTY\"}\n").unwrap();
        let list = claude_sessions_in(&projects, cwd);
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].0, "sesion-123");
        assert!(has_title(&list[0].1, "Arreglar PTY"));
        assert!(!has_title(&list[0].1, "Otro título"));

        let tabs = vec![
            (cwd.to_string(), "Arreglar PTY".to_string(), Some(Kind::Claude)),
            (cwd.to_string(), String::new(), Some(Kind::OpenCode)),
            ("/tmp/sin-conversaciones".to_string(), String::new(), Some(Kind::Claude)),
        ];
        let runs = resume_commands_in(&projects, &tabs);
        assert_eq!(runs[0].as_deref(), Some("claude --resume sesion-123"));
        assert_eq!(runs[1].as_deref(), Some("opencode -c"));
        assert_eq!(runs[2].as_deref(), Some("claude -c"));

        // La búsqueda por título reciente no depende de conversaciones reales del usuario.
        fs::write(conv.join("sesion-vieja.jsonl"), b"{\"aiTitle\":\"Vieja\"}\n").unwrap();
        std::thread::sleep(Duration::from_millis(15));
        fs::write(conv.join("sesion-nueva.jsonl"), b"{\"aiTitle\":\"Nueva\"}\n").unwrap();
        let tabs = vec![(cwd.to_string(), "Nueva".to_string(), Some(Kind::Claude))];
        let runs = resume_commands_in(&projects, &tabs);
        assert_eq!(runs[0].as_deref(), Some("claude --resume sesion-nueva"));
    }
}
