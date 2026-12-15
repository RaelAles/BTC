//! Entropia do keygen — ponte para `crate::nucleo::entropia`.
//!
//! A implementação (leitura de `/dev/urandom`, bits, rolagens e hex) está no
//! núcleo, sem dependência. Este módulo existe para manter o caminho
//! `crate::entropia` que o aplicativo e os testes já usam.

pub use crate::nucleo::entropia::{de_bits, de_hex, de_rolagens, do_sistema};
