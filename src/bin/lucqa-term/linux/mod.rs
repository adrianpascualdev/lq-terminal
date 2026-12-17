//! Backend gráfico nativo Linux: GTK3, GDK, Cairo y Pango mediante FFI manual.
//!
//! `ventana` contiene el bucle de eventos y el ciclo de vida; `dibujo`/`fuentes` pintan
//! la rejilla de `vt.rs`; `entrada` mapea teclado/ratón; `sesion` conecta el PTY con
//! `vt.rs` y el hilo gráfico; `ffi` declara las bibliotecas del sistema. El modo
//! `--test` sigue viviendo en `headless.rs` y no pasa por GTK.

pub mod diagnostico;
pub mod dibujo;
pub mod entrada;
pub mod ffi;
pub mod fuentes;
pub mod salida;
pub mod seleccion;
pub mod sesion;
pub mod ventana;

pub fn main(args: &[String]) -> i32 {
    ventana::ejecutar(args)
}
