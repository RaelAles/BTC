//! Conformidade NFKD contra o `NormalizationTest.txt` oficial.
//!
//! O arquivo é a transcrição verbatim do teste de conformidade da UAX #15
//! (https://www.unicode.org/Public/15.1.0/ucd/NormalizationTest.txt), com o
//! sha256 fixado abaixo. Para cada linha, a especificação exige que NFKD de
//! c1..c5 seja igual a c5 — nos dois sentidos: o valor esperado vem da
//! especificação e a implementação só pode concordar ou falhar.

use cofre_btc_tui::nucleo::nfkd::nfkd;
use std::collections::BTreeMap;
use std::path::PathBuf;

const SHA256_ESPERADO: &str = "871238e37e3be0696ec2bd0891119a041b052da1a84485eda05a5438724b223e";

fn arquivo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/data/NormalizationTest-15.1.0.txt")
}

fn campo(campos: &[&str], i: usize) -> Option<String> {
    let texto = campos.get(i)?.trim();
    if texto.is_empty() {
        return None;
    }
    let mut saida = String::new();
    for pedaco in texto.split_whitespace() {
        let cp = u32::from_str_radix(pedaco, 16).expect("code point em hexadecimal");
        saida.push(char::from_u32(cp).expect("code point válido"));
    }
    Some(saida)
}

#[test]
fn o_arquivo_do_unicode_esta_intacto() {
    use bitcoin::hashes::{sha256, Hash as _};
    let bytes = std::fs::read(arquivo()).expect("NormalizationTest.txt ausente");
    let hash = sha256::Hash::hash(&bytes).to_string();
    assert_eq!(hash, SHA256_ESPERADO, "o arquivo do teste mudou");
}

#[test]
fn nfkd_concorda_com_o_teste_oficial() {
    let bytes = std::fs::read(arquivo()).expect("NormalizationTest.txt ausente");
    let texto = String::from_utf8(bytes).expect("o arquivo é UTF-8");
    let mut casos = 0usize;
    let mut falhas: BTreeMap<String, Vec<String>> = BTreeMap::new();

    for linha in texto.lines() {
        let linha = linha.trim();
        if linha.is_empty() || linha.starts_with('#') || linha.starts_with('@') {
            continue;
        }
        let campos: Vec<&str> = linha.split(';').collect();
        let c5 = match campo(&campos, 4) {
            Some(c) => c,
            None => continue,
        };
        casos += 1;
        for i in 0..5 {
            let Some(entrada) = campo(&campos, i) else {
                continue;
            };
            let obtido = nfkd(&entrada);
            if obtido != c5 {
                let chave = format!(
                    "c{}: entrada {:?}",
                    i + 1,
                    entrada
                        .chars()
                        .map(|c| format!("{:04X}", c as u32))
                        .collect::<Vec<_>>()
                );
                falhas.entry(chave).or_default().push(format!(
                    "esperado {:?}, obtido {:?}",
                    c5.chars()
                        .map(|c| format!("{:04X}", c as u32))
                        .collect::<Vec<_>>(),
                    obtido
                        .chars()
                        .map(|c| format!("{:04X}", c as u32))
                        .collect::<Vec<_>>()
                ));
            }
        }
    }

    assert!(casos > 18_000, "esperava ~19 000 casos, li {casos}");
    assert!(
        falhas.is_empty(),
        "NFKD divergiu em {} casos; primeiros 5: {:#?}",
        falhas.len(),
        falhas.iter().take(5).collect::<Vec<_>>()
    );
}
