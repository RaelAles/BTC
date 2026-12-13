//! Núcleo escrito sem dependência externa: primitivas, derivação e formato.
//!
//! Regra do diretório: nada aqui pode importar crate de terceiro. Tudo é
//! conferido contra as fontes oficiais (vetores dos BIPs, NIST, UCD) e contra
//! as bibliotecas de referência em `[dev-dependencies]`, que não entram no
//! binário.

pub mod base58;
pub mod base64;
pub mod bip32;
pub mod bip39;
pub mod bech32;
pub mod contas;
pub mod endereco;
pub mod entropia;
pub mod hash;
pub mod nfkd;
pub mod psbt;
pub mod secp;
pub mod segredo;
pub mod sighash;
pub mod tx;

mod bip39_tabela;
mod unicode_nfkd_tabela;
