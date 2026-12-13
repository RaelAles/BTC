//! secp256k1 sem dependência: corpos, curva, ECDSA e Schnorr.
//!
//! Cada arquivo tem sua responsabilidade e seu teste. A conferência contra a
//! implementação de referência (`libsecp256k1`, via crate `secp256k1` em
//! `[dev-dependencies]`) fica em `tests/secp_diferencial.rs` e nos vetores
//! oficiais do BIP340.

pub mod assinatura;
pub mod campos;
pub mod curva;
