//! Base64 e hexadecimal, escritos aqui.
//!
//! Base64 é o texto do PSBT (`cHNidP8…`); hexadecimal é a forma alternativa
//! que os editores de PSBT também usam. A leitura é estrita: caractere fora do
//! alfabeto, tamanho que não fecha ou preenchimento errado são recusados, não
//! "consertados".

const ALFABETO: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

pub fn codificar_base64(bytes: &[u8]) -> String {
    let mut saida = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for pedaco in bytes.chunks(3) {
        let b0 = pedaco[0] as u32;
        let b1 = *pedaco.get(1).unwrap_or(&0) as u32;
        let b2 = *pedaco.get(2).unwrap_or(&0) as u32;
        let trio = (b0 << 16) | (b1 << 8) | b2;
        saida.push(ALFABETO[(trio >> 18) as usize & 63] as char);
        saida.push(ALFABETO[(trio >> 12) as usize & 63] as char);
        if pedaco.len() > 1 {
            saida.push(ALFABETO[(trio >> 6) as usize & 63] as char);
        } else {
            saida.push('=');
        }
        if pedaco.len() > 2 {
            saida.push(ALFABETO[trio as usize & 63] as char);
        } else {
            saida.push('=');
        }
    }
    saida
}

fn valor_de(c: u8) -> Option<u32> {
    match c {
        b'A'..=b'Z' => Some((c - b'A') as u32),
        b'a'..=b'z' => Some((c - b'a') as u32 + 26),
        b'0'..=b'9' => Some((c - b'0') as u32 + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    }
}

pub fn decodificar_base64(texto: &str) -> Option<Vec<u8>> {
    let mut bytes: Vec<u8> = texto.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    if bytes.is_empty() {
        return Some(Vec::new());
    }
    // O Monitor aceita base64 sem o `=` final: completamos o preenchimento em
    // vez de recusar. Um resto de 1 caractere não é base64 válido.
    if bytes.len() % 4 == 1 {
        return None;
    }
    while !bytes.len().is_multiple_of(4) {
        bytes.push(b'=');
    }
    let mut saida = Vec::with_capacity(bytes.len() / 4 * 3);
    for (i, grupo) in bytes.chunks(4).enumerate() {
        let ultimo = i + 1 == bytes.len() / 4;
        let mut valores = [0u32; 4];
        let mut uteis = 4usize;
        for j in 0..4 {
            if grupo[j] == b'=' {
                // Preenchimento só no último grupo e só depois de dois dados.
                if !ultimo || j < 2 {
                    return None;
                }
                uteis = j;
                break;
            }
            valores[j] = valor_de(grupo[j])?;
        }
        if grupo[uteis..].iter().any(|b| *b != b'=') {
            return None;
        }
        let trio = (valores[0] << 18) | (valores[1] << 12) | (valores[2] << 6) | valores[3];
        saida.push((trio >> 16) as u8);
        if uteis > 2 {
            saida.push((trio >> 8) as u8);
        }
        if uteis > 3 {
            saida.push(trio as u8);
        }
        // Os bits que sobram no último caractere têm de ser zero.
        if uteis == 2 && valores[1] & 0x0f != 0 {
            return None;
        }
        if uteis == 3 && valores[2] & 0x03 != 0 {
            return None;
        }
    }
    Some(saida)
}

pub fn codificar_hex(bytes: &[u8]) -> String {
    const DIGITOS: &[u8; 16] = b"0123456789abcdef";
    let mut saida = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        saida.push(DIGITOS[(b >> 4) as usize] as char);
        saida.push(DIGITOS[(b & 0x0f) as usize] as char);
    }
    saida
}

pub fn decodificar_hex(texto: &str) -> Option<Vec<u8>> {
    let texto: String = texto.chars().filter(|c| !c.is_whitespace()).collect();
    if !texto.len().is_multiple_of(2) || !texto.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    (0..texto.len() / 2)
        .map(|i| u8::from_str_radix(&texto[i * 2..i * 2 + 2], 16).ok())
        .collect()
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn base64_de_vetores_conhecidos() {
        let casos: &[(&[u8], &str)] = &[
            (b"", ""),
            (b"f", "Zg=="),
            (b"fo", "Zm8="),
            (b"foo", "Zm9v"),
            (b"foob", "Zm9vYg=="),
            (b"fooba", "Zm9vYmE="),
            (b"foobar", "Zm9vYmFy"),
            (b"\x00\xff", "AP8="),
        ];
        for (dados, esperado) in casos {
            assert_eq!(codificar_base64(dados), *esperado);
            assert_eq!(decodificar_base64(esperado).as_deref(), Some(*dados));
        }
    }

    #[test]
    fn base64_estrito_recusa_lixo() {
        // O `=` final é opcional (paridade com o Monitor).
        assert_eq!(decodificar_base64("Zg=").as_deref(), Some(&b"f"[..]));
        assert_eq!(decodificar_base64("Zg").as_deref(), Some(&b"f"[..]));
        assert_eq!(decodificar_base64("Zm8").as_deref(), Some(&b"fo"[..]));
        assert!(decodificar_base64("Z===").is_none());
        assert!(decodificar_base64("Z").is_none(), "resto de 1 não é base64");
        assert!(decodificar_base64("Zg==Zg==").is_none());
        assert!(decodificar_base64("Z!==").is_none());
        assert_eq!(decodificar_base64("").as_deref(), Some(&[][..]));
        // Bits sobrando não podem estar ligados.
        assert!(decodificar_base64("Zh==").is_none());
    }

    #[test]
    fn hex_ida_e_volta() {
        let dados = [0x00u8, 0x0f, 0xff, 0xab];
        assert_eq!(codificar_hex(&dados), "000fffab");
        assert_eq!(
            decodificar_hex("00 0F FF AB").as_deref(),
            Some(dados.as_slice())
        );
        assert!(decodificar_hex("abc").is_none());
        assert!(decodificar_hex("zz").is_none());
    }
}
