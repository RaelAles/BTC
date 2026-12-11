//! Entropia do keygen.
//!
//! Duas fontes, e a diferença importa: o dado físico não depende de nenhum
//! gerador; `/dev/urandom` (via `getrandom`) é o CSPRNG do sistema. O Cofre
//! sugere o dado justamente porque 256 bits lançados à mão não têm a confiança
//! depositada num PRNG. Aqui as duas entram no mesmo lugar.

use zeroize::Zeroizing;

/// 256 bits vindos do CSPRNG do sistema. Falha alto em vez de degradar.
pub fn do_sistema() -> Zeroizing<[u8; 32]> {
    let mut bits = Zeroizing::new([0u8; 32]);
    getrandom::fill(bits.as_mut()).expect("CSPRNG do sistema indisponível");
    bits
}

/// 256 bits vindos de um texto de 0/1 (o que o operador anotou do dado, ou de
/// qualquer outra fonte física). Aceita só `0` e `1`, exige exatamente 256.
pub fn de_bits(texto: &str) -> Result<Zeroizing<[u8; 32]>, String> {
    let limpo: Vec<char> = texto.chars().filter(|c| !c.is_whitespace()).collect();
    if limpo.len() != 256 {
        return Err(format!(
            "são necessários exatamente 256 bits; vieram {}",
            limpo.len()
        ));
    }
    let mut bits = Zeroizing::new([0u8; 32]);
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
pub fn de_hex(texto: &str) -> Result<Zeroizing<[u8; 32]>, String> {
    let limpo = texto.trim();
    if limpo.len() != 64 || !limpo.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err("esperado hexadecimal de 64 dígitos (256 bits)".into());
    }
    let mut bits = Zeroizing::new([0u8; 32]);
    for i in 0..32 {
        bits[i] = u8::from_str_radix(&limpo[i * 2..i * 2 + 2], 16)
            .map_err(|e| format!("hex inválido: {e}"))?;
    }
    Ok(bits)
}
