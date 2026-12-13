//! NFKD (Unicode Normalization Form KD), sem dependência externa.
//!
//! O BIP39 exige NFKD na frase secreta e nas palavras do mnemônico: duas
//! pessoas que digitam a mesma frase com acento precisam chegar à mesma seed,
//! doa a decomposição que o teclado/editor entrega. O `str::normalize` do
//! JavaScript do Cofre faz isso; aqui a conta é escrita à mão sobre a tabela
//! gerada do `UnicodeData.txt` oficial (`unicode_nfkd_tabela.rs`).
//!
//! Três passos, na ordem da especificação (UAX #15):
//!
//! 1. decomposição de compatibilidade, recursiva, com Hangul algorítmico;
//! 2. ordenação canônica: as marcas combinantes de cada trecho são ordenadas
//!    por classe (estável, sem cruzar um caractere de classe 0);
//! 3. nada de composição — é NFKD, não NFC.
//!
//! A conformidade é conferida contra o `NormalizationTest.txt` oficial da
//! mesma versão do Unicode, em `tests/nfkd_conformance.rs`: o arquivo é a
//! autoridade, não uma biblioteca de terceiro.

use super::unicode_nfkd_tabela::{CCC, CHARS, TABELA};

const SBASE: u32 = 0xAC00;
const LBASE: u32 = 0x1100;
const VBASE: u32 = 0x1161;
const TBASE: u32 = 0x11A7;
const LCOUNT: u32 = 19;
const VCOUNT: u32 = 21;
const TCOUNT: u32 = 28;
const NCOUNT: u32 = VCOUNT * TCOUNT;
const SCOUNT: u32 = LCOUNT * VCOUNT * TCOUNT;

/// Classe de combinação canônica (0 = caractere de base).
pub(crate) fn classe(c: char) -> u8 {
    let cp = c as u32;
    match CCC.binary_search_by(|faixa| {
        if cp < faixa.0 {
            std::cmp::Ordering::Greater
        } else if cp > faixa.1 {
            std::cmp::Ordering::Less
        } else {
            std::cmp::Ordering::Equal
        }
    }) {
        Ok(i) => CCC[i].2,
        Err(_) => 0,
    }
}

fn empurrar_decomposto(c: char, saida: &mut Vec<char>) {
    let cp = c as u32;
    if (SBASE..SBASE + SCOUNT).contains(&cp) {
        let s = cp - SBASE;
        saida.push(char::from_u32(LBASE + s / NCOUNT).expect("jamo inicial"));
        saida.push(char::from_u32(VBASE + (s % NCOUNT) / TCOUNT).expect("jamo medial"));
        let t = s % TCOUNT;
        if t != 0 {
            saida.push(char::from_u32(TBASE + t).expect("jamo final"));
        }
        return;
    }
    let achado = TABELA.binary_search_by(|linha| linha.0.cmp(&cp));
    match achado {
        Ok(i) => {
            let (_, inicio, n) = TABELA[i];
            saida.extend_from_slice(&CHARS[inicio as usize..(inicio + n as u32) as usize]);
        }
        Err(_) => saida.push(c),
    }
}

/// Ordenação canônica: bolha estável sobre a classe de combinação, parando em
/// qualquer caractere de base. Igual ao algoritmo da UAX #15 (D109).
fn ordenar_canonico(buf: &mut [char]) {
    for i in 1..buf.len() {
        let mut j = i;
        if classe(buf[j]) == 0 {
            continue;
        }
        while j > 0 {
            let antes = classe(buf[j - 1]);
            if antes == 0 || antes <= classe(buf[j]) {
                break;
            }
            buf.swap(j - 1, j);
            j -= 1;
        }
    }
}

/// Forma NFKD da string. Texto só-ASCII sai idêntico (nenhum caractere ASCII
/// tem decomposição de compatibilidade), então o caminho comum não aloca
/// duas vezes.
pub fn nfkd(texto: &str) -> String {
    if texto.is_ascii() {
        return texto.to_owned();
    }
    let mut buf = Vec::with_capacity(texto.len());
    for c in texto.chars() {
        empurrar_decomposto(c, &mut buf);
    }
    ordenar_canonico(&mut buf);
    buf.into_iter().collect()
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn ascii_passa_intacto() {
        assert_eq!(nfkd("TREZOR"), "TREZOR");
        assert_eq!(nfkd("senha com espacos 123"), "senha com espacos 123");
        assert_eq!(nfkd(""), "");
    }

    #[test]
    fn acento_composto_vira_base_mais_marca() {
        assert_eq!(nfkd("ação"), "ac\u{327}a\u{303}o");
        assert_eq!(nfkd("é"), "e\u{301}");
        assert_eq!(nfkd("ç"), "c\u{327}");
    }

    #[test]
    fn composto_e_decomposto_chegam_ao_mesmo_lugar() {
        assert_eq!(nfkd("é"), nfkd("e\u{301}"));
        assert_eq!(nfkd("não"), nfkd("na\u{303}o"));
    }

    #[test]
    fn compatibilidade_mapeia_ligaduras_e_formas() {
        assert_eq!(nfkd("\u{FB01}"), "fi");
        assert_eq!(nfkd("\u{2460}"), "1");
        assert_eq!(nfkd("\u{3000}"), " ");
        assert_eq!(nfkd("\u{2126}"), "\u{3A9}");
    }

    #[test]
    fn hangul_e_algoritmico() {
        // U+D55C (한) = U+1112 U+1161 U+11AB
        assert_eq!(nfkd("\u{D55C}"), "\u{1112}\u{1161}\u{11AB}");
        // Sílaba sem jamo final.
        assert_eq!(nfkd("\u{AC00}"), "\u{1100}\u{1161}");
    }

    #[test]
    fn marcas_sao_reordenadas_por_classe() {
        // U+0315 (ccc 232) depois de U+0300 (ccc 230) troca de lugar.
        assert_eq!(nfkd("a\u{315}\u{300}"), "a\u{300}\u{315}");
        // Marcas de mesma classe preservam a ordem de entrada (estável).
        assert_eq!(nfkd("a\u{300}\u{301}"), "a\u{300}\u{301}");
    }

    #[test]
    fn ja_normalizado_nao_muda() {
        let uma_vez = nfkd("ç\u{303}ão");
        assert_eq!(nfkd(&uma_vez), uma_vez);
    }
}
