//! Bech32 e Bech32m (BIP173/BIP350), escritos aqui.
//!
//! É o formato dos endereços `bc1q…` (witness v0) e `bc1p…` (Taproot, com
//! Bech32m). A diferença entre as duas variantes é uma constante no polinômio
//! de checksum — trocar uma pela outra é o erro que a BIP350 existe para
//! impedir, e o decodificador devolve qual das duas fechou.
//!
//! Conferência: os vetores oficiais dos dois BIPs, em
//! `tests/data/bech32-vectors.json`, transcritos verbatim.

const ALFABETO: &[u8; 32] = b"qpzry9x8gf2tvdw0s3jn54khce6mua7l";

/// Constante final do polinômio de checksum de cada variante.
const CONST_BECH32: u32 = 1;
const CONST_BECH32M: u32 = 0x2bc8_30a3;

const TAMANHO_MAXIMO: usize = 90;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Variante {
    Bech32,
    Bech32m,
}

impl Variante {
    fn constante(self) -> u32 {
        match self {
            Variante::Bech32 => CONST_BECH32,
            Variante::Bech32m => CONST_BECH32M,
        }
    }

    /// A variante que o script witness exige: v0 usa Bech32, v1+ usa Bech32m.
    pub fn da_versao(versao: u8) -> Self {
        if versao == 0 {
            Variante::Bech32
        } else {
            Variante::Bech32m
        }
    }
}

fn polimod(valores: &[u8]) -> u32 {
    const GERADOR: [u32; 5] = [
        0x3b6a_57b2,
        0x2650_8e6d,
        0x1ea1_19fa,
        0x3d42_33dd,
        0x2a14_62b3,
    ];
    let mut chk: u32 = 1;
    for valor in valores {
        let topo = chk >> 25;
        chk = ((chk & 0x1ff_ffff) << 5) ^ (*valor as u32);
        for (i, gerador) in GERADOR.iter().enumerate() {
            if (topo >> i) & 1 == 1 {
                chk ^= gerador;
            }
        }
    }
    chk
}

fn hrp_expandido(hrp: &str) -> Vec<u8> {
    let mut saida = Vec::with_capacity(hrp.len() * 2 + 1);
    saida.extend(hrp.bytes().map(|b| b >> 5));
    saida.push(0);
    saida.extend(hrp.bytes().map(|b| b & 31));
    saida
}

fn valor_de(c: u8) -> Option<u8> {
    ALFABETO.iter().position(|&a| a == c).map(|p| p as u8)
}

/// Codifica HRP + dados de 5 bits. Devolve `None` se o HRP ou o tamanho não
/// couberem na especificação (HRP de 1 a 83 caracteres ASCII imprimíveis,
/// total até 90).
pub fn codificar(hrp: &str, dados: &[u8], variante: Variante) -> Option<String> {
    if hrp.is_empty() || hrp.len() > 83 {
        return None;
    }
    if !hrp.bytes().all(|b| (33..=126).contains(&b)) || hrp.bytes().any(|b| b.is_ascii_uppercase())
    {
        return None;
    }
    if dados.iter().any(|d| *d > 31) {
        return None;
    }
    let total = hrp.len() + 1 + dados.len() + 6;
    if total > TAMANHO_MAXIMO {
        return None;
    }
    let mut valores = hrp_expandido(hrp);
    valores.extend_from_slice(dados);
    valores.extend_from_slice(&[0; 6]);
    let resto = polimod(&valores) ^ variante.constante();

    let mut saida = String::with_capacity(total);
    saida.push_str(hrp);
    saida.push('1');
    for d in dados {
        saida.push(ALFABETO[*d as usize] as char);
    }
    for i in 0..6 {
        saida.push(ALFABETO[((resto >> (5 * (5 - i))) & 31) as usize] as char);
    }
    Some(saida)
}

/// Decodifica e devolve `(hrp, dados sem checksum, variante)`.
///
/// Regras da especificação: nada de caso misto, comprimento total de até 90,
/// último `1` separa o HRP, HRP não vazio, dados com pelo menos 6 caracteres
/// (o checksum), caracteres só do alfabeto, checksum fechando em Bech32 ou
/// Bech32m.
pub fn decodificar(texto: &str) -> Option<(String, Vec<u8>, Variante)> {
    if texto.len() > TAMANHO_MAXIMO || texto.len() < 8 {
        return None;
    }
    if !texto.is_ascii() || texto.bytes().any(|b| !(33..=126).contains(&b)) {
        return None;
    }
    let tem_minuscula = texto.bytes().any(|b| b.is_ascii_lowercase());
    let tem_maiuscula = texto.bytes().any(|b| b.is_ascii_uppercase());
    if tem_minuscula && tem_maiuscula {
        return None;
    }
    let minusculo = texto.to_ascii_lowercase();
    let separador = minusculo.rfind('1')?;
    let (hrp, resto) = minusculo.split_at(separador);
    let dados_texto = &resto[1..];
    if hrp.is_empty() || dados_texto.len() < 6 {
        return None;
    }
    let mut dados = Vec::with_capacity(dados_texto.len());
    for c in dados_texto.bytes() {
        dados.push(valor_de(c)?);
    }

    let mut valores = hrp_expandido(hrp);
    valores.extend_from_slice(&dados);
    let variante = match polimod(&valores) {
        CONST_BECH32 => Variante::Bech32,
        CONST_BECH32M => Variante::Bech32m,
        _ => return None,
    };
    dados.truncate(dados.len() - 6);
    Some((hrp.to_owned(), dados, variante))
}

/// Converte grupos de bits (8→5 para codificar endereço, 5→8 para ler).
/// `pad=true` completa o último grupo com zeros (codificação); `pad=false`
/// exige que o preenchimento tenha no máximo 4 bits e que sejam zeros.
pub fn converter_bits(dados: &[u8], de: u32, para: u32, pad: bool) -> Option<Vec<u8>> {
    let mut acumulado: u32 = 0;
    let mut bits: u32 = 0;
    let mut saida = Vec::with_capacity(dados.len() * de as usize / para as usize + 1);
    let maximo = (1u32 << para) - 1;
    for valor in dados {
        if (*valor as u32) >> de != 0 {
            return None;
        }
        acumulado = (acumulado << de) | *valor as u32;
        bits += de;
        while bits >= para {
            bits -= para;
            saida.push(((acumulado >> bits) & maximo) as u8);
        }
    }
    if pad {
        if bits > 0 {
            saida.push(((acumulado << (para - bits)) & maximo) as u8);
        }
    } else if bits >= de || ((acumulado << (para - bits)) & maximo) != 0 {
        return None;
    }
    Some(saida)
}

/// Endereço segwit (`bc1…`) de versão + programa de testemunha.
pub fn endereco(hrp: &str, versao: u8, programa: &[u8]) -> Option<String> {
    if versao > 16 {
        return None;
    }
    match versao {
        0 if !(programa.len() == 20 || programa.len() == 32) => return None,
        _ if !(2..=40).contains(&programa.len()) => return None,
        _ => {}
    }
    let mut dados = vec![versao];
    dados.extend(converter_bits(programa, 8, 5, true)?);
    codificar(hrp, &dados, Variante::da_versao(versao))
}

/// Lê um endereço segwit e devolve `(hrp, versão, programa)`.
pub fn ler_endereco(texto: &str) -> Option<(String, u8, Vec<u8>)> {
    let (hrp, dados, variante) = decodificar(texto)?;
    let (versao, resto) = dados.split_first()?;
    if *versao > 16 {
        return None;
    }
    if variante != Variante::da_versao(*versao) {
        return None;
    }
    let programa = converter_bits(resto, 5, 8, false)?;
    if *versao == 0 && !(programa.len() == 20 || programa.len() == 32) {
        return None;
    }
    if programa.len() < 2 || programa.len() > 40 {
        return None;
    }
    Some((hrp, *versao, programa))
}

/// Script `OP_n <programa>` de um endereço segwit, para conferir contra o
/// scriptPubKey publicado nos vetores.
pub fn script_pubkey(versao: u8, programa: &[u8]) -> Vec<u8> {
    let mut script = Vec::with_capacity(programa.len() + 2);
    script.push(if versao == 0 { 0x00 } else { 0x50 + versao });
    script.push(programa.len() as u8);
    script.extend_from_slice(programa);
    script
}
