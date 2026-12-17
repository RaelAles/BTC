//! Vetores oficiais de Bech32/Bech32m (BIP173 e BIP350).
//!
//! O JSON em `tests/data/bech32-vectors.json` é transcrição verbatim dos
//! apêndices de teste dos dois BIPs, com o sha256 do texto de origem. Nenhum
//! valor foi calculado por este projeto.

use cofre_btc_tui::nucleo::bech32::{self, Variante};
use serde_json::Value;

fn vetores() -> Value {
    let caminho =
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/data/bech32-vectors.json");
    let texto = std::fs::read_to_string(caminho).expect("bech32-vectors.json ausente");
    serde_json::from_str(&texto).expect("JSON inválido")
}

/// Cada item é uma string (lista de válidas) ou um objeto {texto, motivo}.
fn texto(v: &Value, secao: &str) -> Vec<(String, String)> {
    v[secao]
        .as_array()
        .unwrap_or_else(|| panic!("seção {secao} ausente"))
        .iter()
        .map(|x| match x {
            Value::String(s) => (s.clone(), String::new()),
            outro => (
                outro["texto"].as_str().expect("texto").to_owned(),
                outro["motivo"].as_str().unwrap_or("").to_owned(),
            ),
        })
        .collect()
}

/// Falhas que só existem na camada de endereço: a string é Bech32 correta, o
/// que ela não é é endereço segwit válido.
fn e_nivel_de_endereco(motivo: &str) -> bool {
    motivo.contains("witness version")
        || motivo.contains("program length")
        || motivo.contains("Empty data section")
        || motivo.contains("padding")
        || motivo.contains("human-readable part")
}

/// Endereço com HRP fixo, para os vetores cuja falha é justamente o HRP.
fn com_hrp(hrp: &str, endereco: &str) -> Option<(u8, Vec<u8>)> {
    let (achado, versao, programa) = bech32::ler_endereco(endereco)?;
    if achado != hrp {
        return None;
    }
    Some((versao, programa))
}

#[test]
fn bech32_validas_decodificam_e_recodificam() {
    let v = vetores();
    for (caso, _) in texto(&v, "bech32_validas") {
        let (hrp, dados, variante) =
            bech32::decodificar(&caso).unwrap_or_else(|| panic!("recusou {caso}"));
        assert_eq!(variante, Variante::Bech32, "variante de {caso}");
        assert_eq!(
            bech32::codificar(&hrp, &dados, Variante::Bech32).unwrap(),
            caso.to_ascii_lowercase(),
            "recodificação de {caso}"
        );
    }
}

#[test]
fn bech32_invalidas_sao_recusadas() {
    let v = vetores();
    for (caso, motivo) in texto(&v, "bech32_invalidas") {
        if e_nivel_de_endereco(&motivo) {
            let hrp = if caso.to_ascii_lowercase().starts_with("tb1") {
                "tb"
            } else {
                "bc"
            };
            assert!(
                com_hrp(hrp, &caso).is_none(),
                "aceitou endereço {caso:?} ({motivo})"
            );
            continue;
        }
        match bech32::decodificar(&caso) {
            None => {}
            Some((_, _, variante)) => assert_ne!(
                variante,
                Variante::Bech32,
                "{caso:?} deveria ser inválida em Bech32"
            ),
        }
    }
}

#[test]
fn bech32m_validas_decodificam_e_recodificam() {
    let v = vetores();
    for (caso, _) in texto(&v, "bech32m_validas") {
        let (hrp, dados, variante) =
            bech32::decodificar(&caso).unwrap_or_else(|| panic!("recusou {caso}"));
        assert_eq!(variante, Variante::Bech32m, "variante de {caso}");
        assert_eq!(
            bech32::codificar(&hrp, &dados, Variante::Bech32m).unwrap(),
            caso.to_ascii_lowercase(),
            "recodificação de {caso}"
        );
    }
}

#[test]
fn bech32m_invalidas_sao_recusadas() {
    let v = vetores();
    for (caso, motivo) in texto(&v, "bech32m_invalidas") {
        if e_nivel_de_endereco(&motivo) {
            let hrp = if caso.to_ascii_lowercase().starts_with("tb1") {
                "tb"
            } else {
                "bc"
            };
            assert!(
                com_hrp(hrp, &caso).is_none(),
                "aceitou endereço {caso:?} ({motivo})"
            );
            continue;
        }
        match bech32::decodificar(&caso) {
            None => {}
            Some((_, _, variante)) => assert_ne!(
                variante,
                Variante::Bech32m,
                "{caso:?} deveria ser inválida em Bech32m"
            ),
        }
    }
}

#[test]
fn enderecos_segwit_batem_com_o_scriptpubkey_oficial() {
    let v = vetores();
    let casos = v["enderecos"].as_array().expect("lista de endereços");
    assert!(casos.len() >= 8, "esperava os 8 endereços da BIP350");
    for caso in casos {
        let endereco = caso["endereco"].as_str().expect("endereco");
        let esperado = caso["script"].as_str().expect("script");
        let (hrp, versao, programa) =
            bech32::ler_endereco(endereco).unwrap_or_else(|| panic!("recusou {endereco}"));
        assert!(hrp == "bc" || hrp == "tb", "HRP inesperado em {endereco}");
        let script = bech32::script_pubkey(versao, &programa);
        let obtido: String = script.iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(obtido, esperado, "script de {endereco}");

        // O caminho de volta: do script para o endereço.
        assert_eq!(
            bech32::endereco(&hrp, versao, &programa).unwrap(),
            endereco.to_ascii_lowercase(),
            "recodificação de {endereco}"
        );
    }
}

#[test]
fn enderecos_segwit_invalidos_sao_recusados() {
    let v = vetores();
    for (caso, motivo) in texto(&v, "enderecos_invalidos") {
        let aceito = if motivo.contains("human-readable part") {
            com_hrp("bc", &caso).is_some()
        } else {
            bech32::ler_endereco(&caso).is_some()
        };
        assert!(!aceito, "aceitou endereço inválido {caso:?} ({motivo})");
    }
}

#[test]
fn variante_errada_para_a_versao_e_recusada() {
    // Mesmo programa, Bech32 onde a BIP350 exige Bech32m (v1) e vice-versa.
    let programa = [0x75u8; 32];
    let certo = bech32::endereco("bc", 1, &programa).unwrap();
    let mut dados = vec![1u8];
    dados.extend(bech32::converter_bits(&programa, 8, 5, true).unwrap());
    let errado = bech32::codificar("bc", &dados, Variante::Bech32).unwrap();
    assert!(bech32::ler_endereco(&certo).is_some());
    assert!(bech32::ler_endereco(&errado).is_none(), "{errado}");

    // v0 com Bech32m também é recusado.
    let dados = {
        let mut d = vec![0u8];
        d.extend(bech32::converter_bits(&[0u8; 20], 8, 5, true).unwrap());
        d
    };
    let errado = bech32::codificar("bc", &dados, Variante::Bech32m).unwrap();
    assert!(bech32::ler_endereco(&errado).is_none(), "{errado}");
}

#[test]
fn limite_de_comprimento_e_caso() {
    // 83 + 1 + 0 + 6 = 90: o limite exato da BIP173 cabe.
    let hrp83 = "a".repeat(83);
    assert!(bech32::codificar(&hrp83, &[], Variante::Bech32).is_some());
    // Um byte a mais estoura.
    let hrp84 = "a".repeat(84);
    assert!(bech32::codificar(&hrp84, &[], Variante::Bech32).is_none());
    assert!(bech32::codificar(&hrp83, &[0], Variante::Bech32).is_none());
    // Caso misto é recusado.
    assert!(bech32::decodificar("A12UEL5l").is_none());
    // HRP com maiúscula não é codificável.
    assert!(bech32::codificar("BC", &[], Variante::Bech32).is_none());
}
