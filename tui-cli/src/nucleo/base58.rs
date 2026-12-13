//! Base58 e Base58Check (o alfabeto do Bitcoin), escritos aqui.
//!
//! Usado nas chaves estendidas (`xprv`/`xpub`, `zpub`/`vpub`…) e nos endereços
//! legados `1…` e `3…`. O Base58Check é o Base58 com 4 bytes de SHA-256
//! duplo no fim: é o que transforma 21 bytes num endereço que se confere ao
//! digitar.

use super::hash::sha256;

const ALFABETO: &[u8; 58] = b"123456789ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz";

fn valor_de(c: u8) -> Option<u8> {
    ALFABETO.iter().position(|&a| a == c).map(|p| p as u8)
}

/// Base58 de um vetor de bytes, sem checksum.
pub fn codificar(bytes: &[u8]) -> String {
    let zeros = bytes.iter().take_while(|b| **b == 0).count();
    // Aritmética em base 256 → base 58, do fim para o começo.
    let mut digitos: Vec<u8> = Vec::with_capacity(bytes.len() * 138 / 100 + 1);
    for &byte in bytes {
        let mut transporte = byte as u32;
        for digito in digitos.iter_mut() {
            let soma = (*digito as u32) * 256 + transporte;
            *digito = (soma % 58) as u8;
            transporte = soma / 58;
        }
        while transporte > 0 {
            digitos.push((transporte % 58) as u8);
            transporte /= 58;
        }
    }
    let mut saida = String::with_capacity(zeros + digitos.len());
    for _ in 0..zeros {
        saida.push('1');
    }
    for digito in digitos.iter().rev() {
        saida.push(ALFABETO[*digito as usize] as char);
    }
    saida
}

/// Decodifica Base58 sem checksum. Recusa caractere fora do alfabeto.
pub fn decodificar(texto: &str) -> Option<Vec<u8>> {
    if texto.is_empty() {
        return Some(Vec::new());
    }
    let zeros = texto.bytes().take_while(|b| *b == b'1').count();
    let mut bytes: Vec<u8> = Vec::with_capacity(texto.len());
    for c in texto.bytes() {
        let mut transporte = valor_de(c)? as u32;
        for byte in bytes.iter_mut() {
            let soma = (*byte as u32) * 58 + transporte;
            *byte = (soma & 0xff) as u8;
            transporte = soma >> 8;
        }
        while transporte > 0 {
            bytes.push((transporte & 0xff) as u8);
            transporte >>= 8;
        }
    }
    let mut saida = vec![0u8; zeros];
    saida.extend(bytes.iter().rev());
    Some(saida)
}

fn checksum(payload: &[u8]) -> [u8; 4] {
    let primeiro = sha256(payload);
    let segundo = sha256(&primeiro);
    [segundo[0], segundo[1], segundo[2], segundo[3]]
}

/// Base58Check de um payload (versão + dados).
pub fn codificar_check(payload: &[u8]) -> String {
    let mut com_checksum = payload.to_vec();
    com_checksum.extend_from_slice(&checksum(payload));
    codificar(&com_checksum)
}

/// Decodifica Base58Check e devolve o payload sem os 4 bytes de checksum.
pub fn decodificar_check(texto: &str) -> Option<Vec<u8>> {
    let bytes = decodificar(texto)?;
    if bytes.len() < 4 {
        return None;
    }
    let (payload, marca) = bytes.split_at(bytes.len() - 4);
    if checksum(payload) != marca {
        return None;
    }
    Some(payload.to_vec())
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn base58_sem_checksum() {
        // "Hello World!" em Base58, do conjunto de teste do Bitcoin.
        assert_eq!(codificar(b"Hello World!"), "2NEpo7TZRRrLZSi2U");
        assert_eq!(decodificar("2NEpo7TZRRrLZSi2U").unwrap(), b"Hello World!");

        // "The quick brown fox..."
        assert_eq!(
            codificar(b"The quick brown fox jumps over the lazy dog."),
            "USm3fpXnKG5EUBx2ndxBDMPVciP5hGey2Jh4NDv6gmeo1LkMeiKrLJUUBk6Z"
        );

        // Zeros à esquerda viram '1' e voltam.
        assert_eq!(codificar(&[0, 0, 1]), "112");
        assert_eq!(decodificar("112").unwrap(), vec![0, 0, 1]);
        assert_eq!(decodificar("0").is_none(), true);
        assert_eq!(decodificar("l").is_none(), true);
    }

    #[test]
    fn base58check_de_enderecos_conhecidos() {
        // Vetores da página do Bitcoin Wiki sobre Base58Check.
        let casos: &[(&str, &str)] = &[
            (
                "1AGNa15ZQXAZUgFiqJ2i7Z2DPU2J6hW62i",
                "0065a16059864a2fdbc7c99a4723a8395bc6f188eb",
            ),
            (
                "3CMNFxN1oHBc4R1EpboAL5yzHGgE611Xou",
                "0574f209f6ea907e2ea48f74fae05782ae8a665257",
            ),
            (
                "111111111111111111117K4nzc",
                "0000000000000000000000000000000000000000",
            ),
        ];
        for (endereco, payload_hex) in casos {
            let payload: Vec<u8> = (0..payload_hex.len() / 2)
                .map(|i| u8::from_str_radix(&payload_hex[i * 2..i * 2 + 2], 16).unwrap())
                .collect();
            assert_eq!(codificar_check(&payload), *endereco);
            assert_eq!(decodificar_check(endereco).unwrap(), payload);
        }
    }

    #[test]
    fn checksum_errado_e_recusado() {
        let bom = codificar_check(&[0x00; 21]);
        for (i, c) in bom.chars().enumerate() {
            let trocado: String = bom
                .chars()
                .enumerate()
                .map(|(j, d)| if i == j && c != '1' { '1' } else { d })
                .collect();
            if trocado == bom {
                continue;
            }
            assert!(
                decodificar_check(&trocado).is_none(),
                "aceitou {trocado} (posição {i})"
            );
        }
    }
}
