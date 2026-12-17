//! lucqa-term: terminal ligera con ventana propia, sin crates.
//!
//! Windows: Win32 + GDI + ConPTY (`app.rs`). macOS: AppKit + CoreText por el runtime de
//! Objective-C y un pty de Unix (`mac/`). Linux: ventana GTK3 + Cairo + Pango por FFI
//! (`linux/`) sobre el núcleo PTY de Unix; Wayland nativo prioritario y compatibilidad X11.
//! El emulador (`vt.rs`) es el mismo en las tres plataformas.
//!
//! Pestañas (Ctrl+Mayús+T), modo Quake (`--quake`: baja desde arriba con Win+º),
//! Ctrl+clic en rutas y URLs, búsqueda en el historial (Ctrl+Mayús+F) y progreso en la
//! barra de tareas para las órdenes largas.
#![cfg_attr(windows, windows_subsystem = "windows")]

#[path = "../../glyphs.rs"]
mod glyphs;
// En Linux los módulos compartidos se exponen y los consume el backend gráfico
// `linux/`; siguen compilándose y probándose en Linux. En Windows/macOS los usan
// `app` y `mac` y permanecen privados.
#[cfg(target_os = "linux")]
pub mod headless;
#[cfg(target_os = "linux")]
pub mod linux;
#[cfg(target_os = "linux")]
pub mod links;
#[cfg(not(target_os = "linux"))]
mod links;
#[cfg(target_os = "linux")]
pub mod opts;
#[cfg(not(target_os = "linux"))]
mod opts;
#[cfg(target_os = "linux")]
pub mod procfs;
#[cfg(target_os = "linux")]
pub mod pty;
#[cfg(not(target_os = "linux"))]
mod pty;
#[cfg(target_os = "linux")]
pub mod session;
#[cfg(not(target_os = "linux"))]
mod session;
#[cfg(target_os = "linux")]
pub mod status;
#[cfg(not(target_os = "linux"))]
mod status;
#[cfg(target_os = "linux")]
pub mod vt;
#[cfg(not(target_os = "linux"))]
mod vt;
#[path = "../../width.rs"]
mod width;

#[cfg(windows)]
mod agents;
#[cfg(windows)]
mod app;
#[cfg(windows)]
mod gdip;
#[cfg(windows)]
mod menu;
#[path = "../../ssh.rs"]
#[allow(dead_code)] // la terminal solo usa los servidores de config
mod ssh;
#[cfg(windows)]
mod taskbar;
#[cfg(windows)]
mod win;

#[cfg(target_os = "macos")]
mod mac;

#[cfg(windows)]
fn main() {
    app::main();
}

#[cfg(target_os = "macos")]
fn main() {
    mac::main();
}

#[cfg(target_os = "linux")]
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("--test") {
        std::process::exit(headless::run(&args[1..]));
    }
    std::process::exit(linux::main(&args));
}
