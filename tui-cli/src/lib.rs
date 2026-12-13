//! Núcleo do assinador em TUI. `main.rs` é só a linha de comando; a derivação
//! e a entropia ficam aqui para os testes de integração (e a fase 3) usarem.

pub mod app;
pub mod entropia;
pub mod nucleo;
pub mod psbt;
pub mod tela;
pub mod tema;
pub mod term;
pub mod ui;

/// As quatro contas e a derivação, do núcleo.
pub use crate::nucleo::contas;
