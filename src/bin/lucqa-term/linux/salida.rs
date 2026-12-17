//! Cola acotada de bytes pendientes hacia el PTY, propiedad del hilo gráfico.
//!
//! El hilo principal nunca llama a una escritura bloqueante: intenta `try_write` y, si
//! el buffer del PTY está lleno, guarda aquí lo pendiente y un temporizador de GLib
//! reintenta. Los movimientos de ratón consecutivos se coalescen y son los primeros
//! candidatos a descartarse si hay sobrecarga; pulsaciones, liberaciones, teclas y
//! foco se conservan dentro del límite.

use std::collections::VecDeque;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TipoSalida {
    Tecla,
    Boton,
    Rueda,
    Movimiento,
    Foco,
}

#[derive(Clone, Debug)]
pub struct EventoSalida {
    pub tipo: TipoSalida,
    pub datos: Vec<u8>,
    /// Ya se escribió una parte al PTY: no se puede sustituir por un evento posterior
    /// sin corromper la secuencia de escape que quedó a medias.
    parcial: bool,
}

pub const MAX_BYTES: usize = 256 * 1024;
pub const MAX_EVENTOS: usize = 4096;

pub struct ColaSalida {
    eventos: VecDeque<EventoSalida>,
    bytes: usize,
    max_bytes: usize,
    max_eventos: usize,
    pub descartados: u64,
}

impl ColaSalida {
    pub fn nueva() -> Self {
        Self { eventos: VecDeque::new(), bytes: 0, max_bytes: MAX_BYTES, max_eventos: MAX_EVENTOS, descartados: 0 }
    }

    pub fn encolar(&mut self, tipo: TipoSalida, datos: Vec<u8>) {
        if datos.is_empty() {
            return;
        }
        if tipo == TipoSalida::Movimiento {
            if let Some(ultimo) = self.eventos.back_mut() {
                if ultimo.tipo == TipoSalida::Movimiento && !ultimo.parcial {
                    self.bytes -= ultimo.datos.len();
                    self.bytes += datos.len();
                    ultimo.datos = datos;
                    self.acotar();
                    return;
                }
            }
        }
        self.bytes += datos.len();
        self.eventos.push_back(EventoSalida { tipo, datos, parcial: false });
        self.acotar();
    }

    fn acotar(&mut self) {
        while self.bytes > self.max_bytes || self.eventos.len() > self.max_eventos {
            // Se descartan primero los eventos de movimiento/rueda más antiguos; así el
            // último movimiento y las pulsaciones/liberaciones/teclas/foco sobreviven.
            // Si solo quedan eventos protegidos (p. ej. un pegado grande), no se
            // descartan silenciosamente: se drenarán en cuanto el PTY los acepte.
            let Some(victima) = self
                .eventos
                .iter()
                .position(|e| e.tipo == TipoSalida::Movimiento || e.tipo == TipoSalida::Rueda)
            else {
                break;
            };
            if let Some(ev) = self.eventos.remove(victima) {
                self.bytes -= ev.datos.len();
                self.descartados += 1;
            }
        }
    }

    pub fn pop_frente(&mut self) -> Option<EventoSalida> {
        let ev = self.eventos.pop_front()?;
        self.bytes -= ev.datos.len();
        Some(ev)
    }

    /// Devuelve al frente un evento cuya escritura quedó incompleta o no pudo empezar.
    /// Si `parcial` es cierto ya salieron bytes al PTY y no debe coalescerse.
    pub fn devolver_frente(&mut self, mut ev: EventoSalida, parcial: bool) {
        if ev.datos.is_empty() {
            return;
        }
        ev.parcial = parcial;
        self.bytes += ev.datos.len();
        self.eventos.push_front(ev);
        self.acotar();
    }

    pub fn vaciar(&mut self) {
        self.eventos.clear();
        self.bytes = 0;
    }

    pub fn esta_vacia(&self) -> bool {
        self.eventos.is_empty()
    }

    pub fn longitud(&self) -> usize {
        self.eventos.len()
    }

    pub fn bytes(&self) -> usize {
        self.bytes
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn coalesce_movimientos_consecutivos() {
        let mut c = ColaSalida::nueva();
        c.encolar(TipoSalida::Movimiento, b"m1".to_vec());
        c.encolar(TipoSalida::Movimiento, b"m2".to_vec());
        c.encolar(TipoSalida::Movimiento, b"m3".to_vec());
        assert_eq!(c.longitud(), 1);
        assert_eq!(c.bytes(), 2);
        let ev = c.pop_frente().unwrap();
        assert_eq!(ev.datos, b"m3");
        assert!(c.esta_vacia());
    }

    #[test]
    fn conserva_botones_entre_movimientos() {
        let mut c = ColaSalida::nueva();
        c.encolar(TipoSalida::Movimiento, b"m1".to_vec());
        c.encolar(TipoSalida::Boton, b"p".to_vec());
        c.encolar(TipoSalida::Movimiento, b"m2".to_vec());
        c.encolar(TipoSalida::Boton, b"r".to_vec());
        let tipos: Vec<_> = (0..4).filter_map(|_| c.pop_frente()).map(|e| e.tipo).collect();
        assert_eq!(tipos, vec![TipoSalida::Movimiento, TipoSalida::Boton, TipoSalida::Movimiento, TipoSalida::Boton]);
    }

    #[test]
    fn limite_acotado_no_pierde_pulsaciones() {
        let mut c = ColaSalida::nueva();
        for i in 0..5000u32 {
            c.encolar(TipoSalida::Rueda, format!("w{i}").into_bytes());
            c.encolar(TipoSalida::Movimiento, format!("m{i}").into_bytes());
        }
        c.encolar(TipoSalida::Boton, b"press".to_vec());
        c.encolar(TipoSalida::Boton, b"release".to_vec());
        assert!(c.bytes() <= MAX_BYTES);
        assert!(c.longitud() <= MAX_EVENTOS);
        let mut vistos = Vec::new();
        while let Some(ev) = c.pop_frente() {
            vistos.push((ev.tipo, ev.datos));
        }
        assert!(vistos.iter().any(|(t, d)| *t == TipoSalida::Boton && d == b"press"));
        assert!(vistos.iter().any(|(t, d)| *t == TipoSalida::Boton && d == b"release"));
        let ultimo_mov = vistos.iter().rev().find(|(t, _)| *t == TipoSalida::Movimiento).map(|(_, d)| d);
        assert_eq!(ultimo_mov.map(Vec::as_slice), Some(b"m4999".as_slice()));
    }

    #[test]
    fn escritura_parcial_devuelve_resto_al_frente() {
        let mut c = ColaSalida::nueva();
        c.encolar(TipoSalida::Tecla, b"abcdef".to_vec());
        c.encolar(TipoSalida::Tecla, b"gh".to_vec());
        let mut ev = c.pop_frente().unwrap();
        ev.datos.drain(..2);
        c.devolver_frente(ev, true);
        let e1 = c.pop_frente().unwrap();
        let e2 = c.pop_frente().unwrap();
        assert_eq!(e1.datos, b"cdef");
        assert_eq!(e2.datos, b"gh");
    }

    #[test]
    fn movimiento_parcial_no_se_coalesce_ni_corrompe() {
        let mut c = ColaSalida::nueva();
        c.encolar(TipoSalida::Movimiento, b"\x1b[<35;10".to_vec());
        let mut ev = c.pop_frente().unwrap();
        ev.datos.drain(..3);
        c.devolver_frente(ev, true);
        // Llega otro movimiento mientras el primero quedó a medias: debe conservarse
        // primero el resto de la secuencia antigua y luego la nueva.
        c.encolar(TipoSalida::Movimiento, b"\x1b[<35;20;30M".to_vec());
        assert_eq!(c.longitud(), 2);
        let primero = c.pop_frente().unwrap();
        let segundo = c.pop_frente().unwrap();
        assert_eq!(primero.datos, b"35;10".to_vec());
        assert_eq!(segundo.datos, b"\x1b[<35;20;30M");
    }

    #[test]
    fn movimiento_sin_enviar_puede_coalescerse() {
        let mut c = ColaSalida::nueva();
        c.encolar(TipoSalida::Movimiento, b"m1".to_vec());
        let ev = c.pop_frente().unwrap();
        // No salió ningún byte (buffer lleno al primer intento).
        c.devolver_frente(ev, false);
        c.encolar(TipoSalida::Movimiento, b"m2".to_vec());
        assert_eq!(c.longitud(), 1);
        assert_eq!(c.pop_frente().unwrap().datos, b"m2");
    }

    #[test]
    fn rueda_bajo_saturacion_conserva_teclas() {
        let mut c = ColaSalida::nueva();
        for _ in 0..5000 {
            c.encolar(TipoSalida::Rueda, b"\x1b[<65;10;5M".to_vec());
        }
        c.encolar(TipoSalida::Tecla, b"abc".to_vec());
        for _ in 0..500 {
            c.encolar(TipoSalida::Rueda, b"\x1b[<64;10;5M".to_vec());
        }
        assert!(c.bytes() <= MAX_BYTES);
        assert!(c.longitud() <= MAX_EVENTOS);
        let mut teclas = Vec::new();
        let mut arriba = 0usize;
        let mut abajo = 0usize;
        while let Some(ev) = c.pop_frente() {
            match ev.tipo {
                TipoSalida::Tecla => teclas.extend_from_slice(&ev.datos),
                TipoSalida::Rueda if ev.datos == b"\x1b[<64;10;5M" => arriba += 1,
                TipoSalida::Rueda if ev.datos == b"\x1b[<65;10;5M" => abajo += 1,
                _ => {}
            }
        }
        assert_eq!(teclas, b"abc");
        assert!(arriba > 0 && abajo > 0, "deben sobrevivir rueda arriba y abajo recientes");
    }

    #[test]
    fn pegado_grande_no_se_trunca_ni_se_descarta() {
        let mut c = ColaSalida::nueva();
        let grande: Vec<u8> = (0..(MAX_BYTES + 4096)).map(|i| (i % 251) as u8).collect();
        c.encolar(TipoSalida::Tecla, grande.clone());
        // Aunque supere el límite de la cola de control, una tecla/pegado protegido
        // no se recorta ni se descarta.
        assert_eq!(c.bytes(), grande.len());
        assert_eq!(c.longitud(), 1);
        let ev = c.pop_frente().unwrap();
        assert_eq!(ev.tipo, TipoSalida::Tecla);
        assert_eq!(ev.datos, grande);
        assert!(c.esta_vacia());
    }
}
