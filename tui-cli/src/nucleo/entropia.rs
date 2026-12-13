//! Entropia do keygen, sem dependência.
//!
//! Duas fontes, e a diferença importa: o dado físico não depende de nenhum
//! gerador; `/dev/urandom` é o CSPRNG do sistema. O Cofre sugere o dado
//! justamente porque 256 bits lançados à mão não têm a confiança depositada
//! num PRNG. Aqui as duas entram no mesmo lugar.
//!
//! O `getrandom` lê `/dev/urandom`; aqui a leitura é direta, com
//! `read_exact`, e falha alto em vez de degradar: se o sistema não entregar
//! os 32 bytes, não há chave.

use super::segredo::Segredo;
use std::io::Read;

/// 32 bytes do CSPRNG do sistema.
///
/// O `Segredo` garante o apagamento do buffer quando ele cair. Chamadas
/// simultâneas de `getrandom(2)` podem ser canceladas por sinal; por isso a
/// leitura é feita de novo em caso de interrupção, mas qualquer outro erro
/// derruba o programa com mensagem, e não com uma chave pela metade.
pub fn do_sistema() -> Segredo<[u8; 32]> {
    let mut bits: Segredo<[u8; 32]> = Segredo::novo([0u8; 32]);
    let mut arquivo = std::fs::File::open("/dev/urandom")
        .expect("CSPRNG do sistema indisponível: /dev/urandom não abriu");
    let mut lidos = 0usize;
    while lidos < 32 {
        match arquivo.read(&mut bits[lidos..]) {
            Ok(0) => panic!("CSPRNG do sistema devolveu zero bytes"),
            Ok(n) => lidos += n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => panic!("CSPRNG do sistema falhou: {e}"),
        }
    }
    bits
}

/// 256 bits vindos de um texto de 0/1 (o que o operador anotou do dado, ou de
/// qualquer outra fonte física). Aceita só `0` e `1`, exige exatamente 256.
pub fn de_bits(texto: &str) -> Result<Segredo<[u8; 32]>, String> {
    let limpo: Vec<char> = texto.chars().filter(|c| !c.is_whitespace()).collect();
    if limpo.len() != 256 {
        return Err(format!(
            "são necessários exatamente 256 bits; vieram {}",
            limpo.len()
        ));
    }
    let mut bits: Segredo<[u8; 32]> = Segredo::novo([0u8; 32]);
    for (i, c) in limpo.iter().enumerate() {
        let valor = match c {
            '0' => 0u8,
            '1' => 1u8,
            outro => return Err(format!("bit inválido: {outro:?} (só 0 e 1)")),
        };
        if valor == 1 {
            bits[i / 8] |= 0x80 >> (i % 8);
        }
    }
    Ok(bits)
}

/// 256 bits de um hexadecimal de 64 dígitos, para conferência e teste.
pub fn de_hex(texto: &str) -> Result<Segredo<[u8; 32]>, String> {
    let limpo = texto.trim();
    if limpo.len() != 64 || !limpo.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err("esperado hexadecimal de 64 dígitos (256 bits)".into());
    }
    let mut bits: Segredo<[u8; 32]> = Segredo::novo([0u8; 32]);
    for i in 0..32 {
        bits[i] = u8::from_str_radix(&limpo[i * 2..i * 2 + 2], 16)
            .map_err(|e| format!("hex inválido: {e}"))?;
    }
    Ok(bits)
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn sistema_entrega_32_bytes_diferentes() {
        let a = do_sistema();
        let b = do_sistema();
        assert_eq!(a.len(), 32);
        assert_ne!(&*a, &*b, "duas leituras iguais seriam um problema");
        assert!(&*a != &[0u8; 32], "tudo zero seria um problema");
    }

    #[test]
    fn bits_viram_bytes_na_ordem_do_texto() {
        // Dezesseis bits por byte, do mais significativo para o menos.
        let texto = format!("{}{}", "1".repeat(8), "0".repeat(248));
        let bits = de_bits(&texto).unwrap();
        assert_eq!(bits[0], 0xff);
        assert!(bits[1..].iter().all(|b| *b == 0));

        let texto = format!("{}{}", "10000000", "0".repeat(248));
        assert_eq!(de_bits(&texto).unwrap()[0], 0x80);
    }

    #[test]
    fn bits_recusam_tamanho_e_caractere() {
        assert!(de_bits("0101").is_err());
        let errado = format!("2{}", "0".repeat(255));
        assert!(de_bits(&errado).is_err());
    }

    #[test]
    fn hex_de_64_digitos() {
        let texto = "00".repeat(31) + "ff";
        let bits = de_hex(&texto).unwrap();
        assert_eq!(bits[31], 0xff);
        assert!(de_hex("00").is_err());
        assert!(de_hex(&"zz".repeat(32)).is_err());
        // Espaços nas pontas são tolerados; no meio, não.
        assert!(de_hex(&format!(" {} ", "11".repeat(32))).is_ok());
    }

    #[test]
    fn bits_e_hex_concordam() {
        for valor in [0u8, 1, 0x7f, 0x80, 0xff] {
            let hex = format!("{}", format!("{valor:02x}").repeat(32));
            let binario: String = (0..256)
                .map(|i| {
                    let byte = u8::from_str_radix(&hex[i / 8 * 2..i / 8 * 2 + 2], 16).unwrap();
                    if (byte >> (7 - (i % 8))) & 1 == 1 {
                        '1'
                    } else {
                        '0'
                    }
                })
                .collect();
            assert_eq!(&*de_hex(&hex).unwrap(), &*de_bits(&binario).unwrap());
        }
    }
}
