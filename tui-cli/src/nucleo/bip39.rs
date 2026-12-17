//! BIP39: entropia ⇄ frase, e frase → seed. Sem dependência externa.
//!
//! As dez listas oficiais estão embutidas (`bip39_tabela.rs`, gerado dos
//! arquivos de `bitcoin/bips`). A busca de palavra usa um índice ordenado por
//! bytes, porque nem todas as listas oficiais estão em ordem de bytes — o
//! francês e o espanhol seguem a ordem da língua, com acento.
//!
//! A normalização é NFKD em tudo o que entra: a frase (inclusive os
//! separadores, então o espaço ideográfico japonês vira espaço comum) e a
//! passphrase. É o que o BIP39 exige e o que faz duas pessoas que digitam a
//! mesma frase com acento chegarem à mesma seed.

use super::bip39_tabela::*;
use super::hash::{pbkdf2_hmac_sha512, sha256};
use super::nfkd::nfkd;
use super::segredo::{sobrescrever, Segredo, Zeravel};

/// As dez listas oficiais do BIP39.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Idioma {
    English,
    Spanish,
    French,
    Italian,
    Czech,
    Portuguese,
    Japanese,
    Korean,
    ChineseSimplified,
    ChineseTraditional,
}

pub const IDIOMAS: [Idioma; 10] = [
    Idioma::English,
    Idioma::Spanish,
    Idioma::French,
    Idioma::Italian,
    Idioma::Czech,
    Idioma::Portuguese,
    Idioma::Japanese,
    Idioma::Korean,
    Idioma::ChineseSimplified,
    Idioma::ChineseTraditional,
];

impl Idioma {
    pub fn nome(self) -> &'static str {
        match self {
            Idioma::English => "english",
            Idioma::Spanish => "spanish",
            Idioma::French => "french",
            Idioma::Italian => "italian",
            Idioma::Czech => "czech",
            Idioma::Portuguese => "portuguese",
            Idioma::Japanese => "japanese",
            Idioma::Korean => "korean",
            Idioma::ChineseSimplified => "chinese-simplified",
            Idioma::ChineseTraditional => "chinese-traditional",
        }
    }

    pub fn de_nome(nome: &str) -> Option<Idioma> {
        let alvo = nome.trim().to_ascii_lowercase().replace('_', "-");
        IDIOMAS
            .into_iter()
            .find(|idioma| idioma.nome() == alvo || formato_antigo(*idioma) == alvo)
    }

    /// As palavras na ordem oficial (é a ordem que define entropia → frase).
    pub fn palavras(self) -> &'static [&'static str; 2048] {
        match self {
            Idioma::English => &PALAVRAS_EN,
            Idioma::Spanish => &PALAVRAS_ES,
            Idioma::French => &PALAVRAS_FR,
            Idioma::Italian => &PALAVRAS_IT,
            Idioma::Czech => &PALAVRAS_CS,
            Idioma::Portuguese => &PALAVRAS_PT,
            Idioma::Japanese => &PALAVRAS_JA,
            Idioma::Korean => &PALAVRAS_KO,
            Idioma::ChineseSimplified => &PALAVRAS_ZH_HANS,
            Idioma::ChineseTraditional => &PALAVRAS_ZH_HANT,
        }
    }

    fn indice(self) -> &'static [u16; 2048] {
        match self {
            Idioma::English => &INDICE_EN,
            Idioma::Spanish => &INDICE_ES,
            Idioma::French => &INDICE_FR,
            Idioma::Italian => &INDICE_IT,
            Idioma::Czech => &INDICE_CS,
            Idioma::Portuguese => &INDICE_PT,
            Idioma::Japanese => &INDICE_JA,
            Idioma::Korean => &INDICE_KO,
            Idioma::ChineseSimplified => &INDICE_ZH_HANS,
            Idioma::ChineseTraditional => &INDICE_ZH_HANT,
        }
    }

    /// Posição da palavra na ordem oficial, por busca binária no índice.
    pub fn posicao(self, palavra: &str) -> Option<u16> {
        let palavras = self.palavras();
        let indice = self.indice();
        let alvo = nfkd(palavra);
        let mut baixo = 0usize;
        let mut alto = 2048usize;
        while baixo < alto {
            let meio = (baixo + alto) / 2;
            let candidata = palavras[indice[meio] as usize];
            match candidata.cmp(alvo.as_str()) {
                std::cmp::Ordering::Less => baixo = meio + 1,
                std::cmp::Ordering::Greater => alto = meio,
                std::cmp::Ordering::Equal => return Some(indice[meio]),
            }
        }
        None
    }

    /// As palavras que começam com o prefixo, em ordem alfabética, para o
    /// autocompletar da tela de restaurar.
    pub fn com_prefixo(self, prefixo: &str, limite: usize) -> Vec<&'static str> {
        let palavras = self.palavras();
        let indice = self.indice();
        let alvo = nfkd(prefixo);
        let mut saida = Vec::new();
        // Acha o começo por busca binária e anda enquanto o prefixo casar.
        let (mut baixo, mut alto) = (0usize, 2048usize);
        while baixo < alto {
            let meio = (baixo + alto) / 2;
            if palavras[indice[meio] as usize].as_bytes() < alvo.as_bytes() {
                baixo = meio + 1;
            } else {
                alto = meio;
            }
        }
        for pos in baixo..2048 {
            let palavra = palavras[indice[pos] as usize];
            if !palavra.starts_with(alvo.as_str()) {
                break;
            }
            saida.push(palavra);
            if saida.len() == limite {
                break;
            }
        }
        saida
    }
}

/// Nome usado pelo crate `bip39` (com sublinhado), aceito na leitura.
fn formato_antigo(idioma: Idioma) -> &'static str {
    match idioma {
        Idioma::ChineseSimplified => "chinese-simplified",
        Idioma::ChineseTraditional => "chinese-traditional",
        _ => idioma.nome(),
    }
}

/// Entropia (128 a 256 bits, múltiplo de 32) → frase de 12 a 24 palavras.
pub fn entropia_para_frase(entropia: &[u8], idioma: Idioma) -> Option<String> {
    let bits = entropia.len() * 8;
    if !(128..=256).contains(&bits) || !bits.is_multiple_of(32) {
        return None;
    }
    let mut resumo = sha256(entropia);

    // Bit a bit: a entropia inteira e, depois, os primeiros ENT/32 bits do
    // SHA-256 da entropia (o checksum). Cada 11 bits viram uma palavra.
    let mut fluxo: Vec<u16> = Vec::with_capacity(bits + bits / 32);
    for byte in entropia {
        for i in (0..8).rev() {
            fluxo.push(((byte >> i) & 1) as u16);
        }
    }
    for i in 0..bits / 32 {
        fluxo.push(((resumo[i / 8] >> (7 - (i % 8))) & 1) as u16);
    }

    let palavras = idioma.palavras();
    let mut saida: Vec<&str> = Vec::with_capacity(fluxo.len() / 11);
    for grupo in fluxo.chunks(11) {
        let mut indice = 0usize;
        for bit in grupo {
            indice = (indice << 1) | *bit as usize;
        }
        saida.push(palavras[indice]);
    }
    let frase = saida.join(" ");
    sobrescrever(fluxo.as_mut_slice());
    resumo.zerar();
    Some(frase)
}

/// Frase → entropia. Recusa palavra fora da lista e checksum errado.
pub fn frase_para_entropia(frase: &str, idioma: Idioma) -> Option<Vec<u8>> {
    let mut normalizada = nfkd(frase);
    let palavras: Vec<&str> = normalizada.split_whitespace().collect();
    if !matches!(palavras.len(), 12 | 15 | 18 | 21 | 24) {
        normalizada.zerar();
        return None;
    }
    let total_bits = palavras.len() * 11;
    let bits_entropia = total_bits * 32 / 33;
    let mut fluxo: Vec<u16> = Vec::with_capacity(total_bits);
    let mut resumo = [0u8; 32];

    let resultado = (|| -> Option<Vec<u8>> {
        for palavra in &palavras {
            let posicao = idioma.posicao(palavra)?;
            for i in (0..11).rev() {
                fluxo.push((posicao >> i) & 1);
            }
        }

        let mut entropia = vec![0u8; bits_entropia / 8];
        for (i, bit) in fluxo[..bits_entropia].iter().enumerate() {
            if *bit == 1 {
                entropia[i / 8] |= 0x80 >> (i % 8);
            }
        }

        resumo = sha256(&entropia);
        for (i, bit) in fluxo[bits_entropia..].iter().enumerate() {
            if *bit != ((resumo[i / 8] >> (7 - (i % 8))) & 1) as u16 {
                entropia.zerar();
                return None;
            }
        }
        Some(entropia)
    })();

    sobrescrever(fluxo.as_mut_slice());
    resumo.zerar();
    normalizada.zerar();
    resultado
}

/// As oito palavras que fecham uma frase de 24 palavras com checksum válido,
/// dadas as 23 primeiras no idioma. Devolve `None` se alguma das 23 não
/// pertence à lista.
pub fn fechamento_24(primeiras: &[&str], idioma: Idioma) -> Option<Vec<&'static str>> {
    if primeiras.len() != 23 {
        return None;
    }
    // 23 palavras = 253 bits: faltam os 3 bits finais da entropia, que saem
    // do topo da 24ª palavra; os 8 bits seguintes são o checksum.
    let mut bits = Vec::with_capacity(23 * 11);
    for palavra in primeiras {
        let posicao = match idioma.posicao(palavra) {
            Some(posicao) => posicao,
            None => {
                bits.zerar();
                return None;
            }
        };
        for i in (0..11).rev() {
            bits.push(((posicao >> i) & 1) as u8);
        }
    }
    /* Os 253 bits das 23 primeiras palavras ocupam a entropia quase toda;
    cada sufixo completa os 3 bits restantes e o SHA-256 fornece o checksum
    de 8 bits. O índice da 24ª palavra é o grupo de 11 bits
    `(sufixo << 8) | checksum`. */
    let mut base = [0u8; 32];
    for (i, bit) in bits.iter().enumerate() {
        if *bit == 1 {
            base[i / 8] |= 0x80 >> (i % 8);
        }
    }
    let mut saida = Vec::with_capacity(8);
    for sufixo in 0u16..8 {
        let mut entropia = base;
        for i in 0..3 {
            let pos = 253 + i;
            let bit = (sufixo >> (2 - i)) & 1;
            if bit == 1 {
                entropia[pos / 8] |= 0x80 >> (pos % 8);
            }
        }
        let checksum = sha256(&entropia)[0];
        entropia.zerar();
        let indice = (sufixo << 8) | u16::from(checksum);
        saida.push(idioma.palavras()[indice as usize]);
    }
    base.zerar();
    bits.zerar();
    Some(saida)
}

/// Valida a frase sem devolver a entropia.
pub fn validar(frase: &str, idioma: Idioma) -> bool {
    frase_para_entropia(frase, idioma).is_some()
}

/// Descobre a lista da frase. Duas listas compartilham palavras (o inglês e o
/// francês têm cem palavras iguais em índices diferentes; o chinês simplificado
/// e o tradicional compartilham 1275), então a primeira palavra sozinha não
/// decide: primeiro vale a lista em que a frase inteira fecha o checksum,
/// depois a lista em que todas as palavras existem (para a mensagem de erro de
/// checksum) e, por fim, a que contém a primeira palavra.
pub fn idioma_da_frase(frase: &str) -> Option<Idioma> {
    let mut normalizada = nfkd(frase);
    let palavras: Vec<&str> = normalizada.split_whitespace().collect();
    let resultado = if palavras.is_empty() {
        None
    } else if let Some(idioma) = IDIOMAS
        .into_iter()
        .find(|idioma| frase_para_entropia(&normalizada, *idioma).is_some())
    {
        Some(idioma)
    } else if let Some(idioma) = IDIOMAS.into_iter().find(|idioma| {
        palavras
            .iter()
            .all(|palavra| idioma.posicao(palavra).is_some())
    }) {
        Some(idioma)
    } else {
        let primeira = palavras[0];
        IDIOMAS
            .into_iter()
            .find(|idioma| idioma.posicao(primeira).is_some())
    };
    normalizada.zerar();
    resultado
}

/// Frase + passphrase → seed de 64 bytes (PBKDF2-HMAC-SHA512, 2048 voltas).
/// A seed fica num `Segredo`, que a apaga ao cair; a senha e o sal passam por
/// `String`/`Vec` e também são zerados antes do retorno.
pub fn frase_para_seed(frase: &str, passphrase: &str) -> Segredo<[u8; 64]> {
    let mut senha = nfkd(frase);
    let mut senha_extra = nfkd(passphrase);
    let mut sal = Vec::with_capacity(8 + senha_extra.len());
    sal.extend_from_slice(b"mnemonic");
    sal.extend_from_slice(senha_extra.as_bytes());
    senha_extra.zerar();
    let mut seed = [0u8; 64];
    pbkdf2_hmac_sha512(senha.as_bytes(), &sal, 2048, &mut seed);
    senha.zerar();
    sal.zerar();
    Segredo::novo(seed)
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn entropia_zero_vira_a_frase_do_bip() {
        let frase = entropia_para_frase(&[0u8; 16], Idioma::English).unwrap();
        assert_eq!(
            frase,
            "abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about"
        );
        assert_eq!(
            frase_para_entropia(&frase, Idioma::English).unwrap(),
            vec![0u8; 16]
        );
    }

    #[test]
    fn ida_e_volta_nos_dez_idiomas() {
        let entropia = [0x7fu8; 32];
        for idioma in IDIOMAS {
            let frase = entropia_para_frase(&entropia, idioma).expect("frase");
            assert_eq!(frase.split_whitespace().count(), 24);
            assert_eq!(
                frase_para_entropia(&frase, idioma).expect("entropia"),
                entropia.to_vec(),
                "{}",
                idioma.nome()
            );
            // Toda palavra gerada está na lista e é NFKD.
            for palavra in frase.split_whitespace() {
                assert_eq!(nfkd(palavra), palavra, "{} não está em NFKD", idioma.nome());
                assert!(idioma.posicao(palavra).is_some());
            }
        }
    }

    #[test]
    fn checksum_errado_e_recusado() {
        let frase = entropia_para_frase(&[0u8; 16], Idioma::English).unwrap();
        // Trocar a última palavra por outra da lista quebra o checksum.
        let trocada = frase.replace("about", "abandon");
        assert!(!validar(&trocada, Idioma::English));
        // Palavra fora da lista também.
        assert!(!validar(&frase.replace("about", "xpto"), Idioma::English));
        // Número de palavras inválido.
        assert!(!validar("abandon abandon abandon", Idioma::English));
    }

    #[test]
    fn todos_os_tamanhos_de_entropia() {
        for bytes in [16usize, 20, 24, 28, 32] {
            let entropia = vec![0xab; bytes];
            let frase = entropia_para_frase(&entropia, Idioma::English).unwrap();
            assert_eq!(frase.split_whitespace().count(), bytes * 3 / 4);
            assert_eq!(
                frase_para_entropia(&frase, Idioma::English).unwrap(),
                entropia
            );
        }
        assert!(entropia_para_frase(&[0u8; 15], Idioma::English).is_none());
        assert!(entropia_para_frase(&[0u8; 33], Idioma::English).is_none());
    }

    #[test]
    fn autocompletar_respeita_o_prefixo() {
        let sugestoes = Idioma::English.com_prefixo("aban", 10);
        assert!(sugestoes.contains(&"abandon"));
        assert!(sugestoes.iter().all(|p| p.starts_with("aban")));
        assert_eq!(Idioma::English.com_prefixo("zzzz", 10).len(), 0);
        assert_eq!(Idioma::English.com_prefixo("a", 5).len(), 5);
    }

    #[test]
    fn fechamento_24_devolve_as_oito_palavras_validas() {
        for idioma in IDIOMAS {
            for entropia in [[0x7fu8; 32], [0x00; 32], [0x5a; 32]] {
                let frase = entropia_para_frase(&entropia, idioma).expect("frase");
                let palavras: Vec<&str> = frase.split_whitespace().collect();
                let validas = fechamento_24(&palavras[..23], idioma).expect("fechamento");
                assert_eq!(validas.len(), 8);
                assert!(validas.contains(&palavras[23]), "{}", idioma.nome());
                let mut distintas = validas.clone();
                distintas.sort_unstable();
                distintas.dedup();
                assert_eq!(distintas.len(), 8, "distintas em {}", idioma.nome());
                for (sufixo, ultima) in validas.iter().enumerate() {
                    let posicao = idioma.posicao(ultima).expect("palavra da lista");
                    assert_eq!(
                        posicao >> 8,
                        sufixo as u16,
                        "ordem dos índices em {}",
                        idioma.nome()
                    );
                    let completa = format!("{} {ultima}", palavras[..23].join(" "));
                    assert!(validar(&completa, idioma), "{}: {ultima}", idioma.nome());
                }
            }
        }
        let mut fora = vec!["abandon"; 23];
        fora[0] = "naoexiste";
        assert!(fechamento_24(&fora, Idioma::English).is_none());
        assert!(fechamento_24(&fora[..22], Idioma::English).is_none());
    }

    #[test]
    fn espaco_ideografico_do_japones_vira_espaco() {
        // U+3000 é compatibilidade NFKD para 0x20; a seed tem de bater.
        let frase = entropia_para_frase(&[0x11u8; 16], Idioma::Japanese).unwrap();
        let com_ideografico = frase.replace(' ', "\u{3000}");
        assert_eq!(
            frase_para_seed(&frase, "TREZOR"),
            frase_para_seed(&com_ideografico, "TREZOR")
        );
    }

    #[test]
    fn frase_valida_nao_e_roubada_por_lista_que_compartilha_a_primeira_palavra() {
        // O francês tem "abandon" no índice 1, o inglês no índice 0. A frase
        // francesa começa por "abandon" e é válida só na lista francesa; o
        // detector não pode escolher o inglês pela primeira palavra.
        let mut entropia = [0u8; 32];
        entropia[0] = 0x00;
        entropia[1] = 0x20;
        let frase = entropia_para_frase(&entropia, Idioma::French).expect("frase francesa");
        assert_eq!(bip39_primeira(frase.as_str()), "abandon");
        assert!(validar(&frase, Idioma::French));
        assert_eq!(idioma_da_frase(&frase), Some(Idioma::French));

        // Chinês tradicional: a primeira palavra ("同") também existe na lista
        // simplificada, mas "無" só existe na tradicional.
        let entropia = {
            let mut e = [0u8; 32];
            e[0] = 0x05;
            e
        };
        let frase =
            entropia_para_frase(&entropia, Idioma::ChineseTraditional).expect("frase tradicional");
        assert!(validar(&frase, Idioma::ChineseTraditional));
        assert_eq!(idioma_da_frase(&frase), Some(Idioma::ChineseTraditional));
    }

    fn bip39_primeira(frase: &str) -> &str {
        frase.split_whitespace().next().unwrap_or("")
    }
}
