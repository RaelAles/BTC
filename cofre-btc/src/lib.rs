//! Núcleo do assinador em TUI. `main.rs` é só o laço do terminal; a derivação
//! e a entropia ficam aqui para os testes de integração usarem.

pub mod app;
pub mod entropia;
pub mod i18n;
pub mod nucleo;
pub mod psbt;
pub mod qr;
pub mod tela;
pub mod tema;
pub mod term;
pub mod ui;

/// As quatro contas e a derivação, do núcleo.
pub use crate::nucleo::contas;
