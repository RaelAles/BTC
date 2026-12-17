//! Diferencial do Base58 contra o crate de referência.
//!
//! Fora de `src/nucleo` porque o invariante exige que o núcleo não importe
//! crate de terceiro nem nos testes que ficam lá dentro.

use cofre_btc_tui::nucleo::base58::{codificar, codificar_check, decodificar, decodificar_check};

#[test]
fn base58_e_base58check_iguais_ao_crate() {
    let mut estado = 0xfeed_face_dead_beefu64;
    let mut proximo = || {
        estado ^= estado << 13;
        estado ^= estado >> 7;
        estado ^= estado << 17;
        estado
    };
    for tamanho in 0..=80usize {
        let bytes: Vec<u8> = (0..tamanho).map(|_| (proximo() & 0xff) as u8).collect();
        let nosso = codificar(&bytes);
        assert_eq!(
            nosso,
            bitcoin::base58::encode(&bytes),
            "base58, {tamanho} bytes"
        );
        assert_eq!(decodificar(&nosso).unwrap(), bytes);

        let nosso = codificar_check(&bytes);
        assert_eq!(
            nosso,
            bitcoin::base58::encode_check(&bytes),
            "base58check, {tamanho} bytes"
        );
        assert_eq!(decodificar_check(&nosso).unwrap(), bytes);
    }
}
