//! Diferencial do Base64 contra o crate de referência.
//!
//! O teste mora fora de `src/nucleo` de propósito: o invariante
//! `tests/nucleo_sem_dependencias.rs` exige que o núcleo não importe crate de
//! terceiro **nem nos testes que ficam lá dentro**.

use cofre_btc_tui::nucleo::base64::{codificar_base64, decodificar_base64};

#[test]
fn base64_igual_ao_crate_em_todos_os_tamanhos() {
    use bitcoin::base64::engine::general_purpose::STANDARD as DRE;
    use bitcoin::base64::Engine as _;

    let mut estado = 0x1234_5678_9abc_def0u64;
    for tamanho in 0..=64usize {
        let dados: Vec<u8> = (0..tamanho)
            .map(|_| {
                estado ^= estado << 13;
                estado ^= estado >> 7;
                estado ^= estado << 17;
                estado as u8
            })
            .collect();
        let nosso = codificar_base64(&dados);
        assert_eq!(nosso, DRE.encode(&dados), "tamanho {tamanho}");
        assert_eq!(
            decodificar_base64(&nosso).as_deref(),
            Some(dados.as_slice())
        );
    }
}
