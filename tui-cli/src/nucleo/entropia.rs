//! Entropia do keygen, sem dependência.
//!
//! Duas fontes, e a diferença importa: o dado físico não depende de nenhum
//! gerador; o CSPRNG do kernel é a fonte automática. O Monitor sugere o dado
//! justamente porque 256 bits lançados à mão não têm a confiança depositada
//! num PRNG. Aqui as duas entram no mesmo lugar.
//!
//! A fonte automática é `getrandom(2)`: é o CSPRNG do kernel e espera o pool
//! de entropia estar inicializado (o `/dev/urandom` pode devolver bytes antes
//! disso em kernels antigos). Se o kernel não tiver a chamada (ENOSYS) ou a
//! recusar, a leitura direta de `/dev/urandom` fica como reserva. Em qualquer
//! dos casos a falha derruba o programa em vez de degradar: se não vierem os
//! 32 bytes, não há chave.

use super::hash::sha256;
use super::segredo::Segredo;
use std::io::Read;

#[cfg(target_os = "linux")]
extern "C" {
    fn getrandom(buf: *mut std::ffi::c_void, buflen: usize, flags: u32) -> isize;
}

#[cfg(target_os = "linux")]
enum ErroGetrandom {
    /// Kernel sem a chamada ou recusando `getrandom`: resta `/dev/urandom`.
    Indisponivel,
    /// Resposta inválida da chamada: não há chave.
    Falha(String),
}

/// 32 bytes do CSPRNG do sistema.
///
/// O `Segredo` garante o apagamento do buffer quando ele cair. Chamadas a
/// `getrandom(2)` podem ser canceladas por sinal; por isso a leitura é feita
/// de novo em caso de interrupção, mas qualquer outra recusa cai na reserva
/// de `/dev/urandom`, e só a falha de ambas derruba o programa com mensagem,
/// e não com uma chave pela metade.
pub fn do_sistema() -> Segredo<[u8; 32]> {
    let mut bits: Segredo<[u8; 32]> = Segredo::novo([0u8; 32]);
    #[cfg(target_os = "linux")]
    {
        match preencher_getrandom(&mut bits[..]) {
            Ok(()) => return bits,
            Err(ErroGetrandom::Indisponivel) => {}
            Err(ErroGetrandom::Falha(msg)) => panic!("CSPRNG do sistema falhou: {msg}"),
        }
    }
    preencher_urandom(&mut bits[..]);
    bits
}

/// Preenche o buffer com `getrandom(2)`, repetindo em EINTR.
#[cfg(target_os = "linux")]
fn preencher_getrandom(destino: &mut [u8]) -> Result<(), ErroGetrandom> {
    let mut lidos = 0usize;
    while lidos < destino.len() {
        // SAFETY: `destino[lidos..]` é um buffer válido para escrita do
        // tamanho informado; `getrandom` escreve no máximo esse tanto.
        let r = unsafe {
            getrandom(
                destino[lidos..].as_mut_ptr().cast(),
                destino.len() - lidos,
                0,
            )
        };
        if r > 0 {
            lidos += r as usize;
            continue;
        }
        if r == 0 {
            return Err(ErroGetrandom::Falha(
                "getrandom(2) devolveu zero bytes".to_string(),
            ));
        }
        let erro = std::io::Error::last_os_error();
        if erro.kind() == std::io::ErrorKind::Interrupted {
            continue;
        }
        /* Sem errno preso a uma arquitetura: ENOSYS tem números diferentes em
        MIPS/PA-RISC, e qualquer recusa que não seja interrupção cai na
        reserva de `/dev/urandom`. Se ela também falhar, o pânico diz o erro. */
        return Err(ErroGetrandom::Indisponivel);
    }
    Ok(())
}

/// Reserva para kernels sem `getrandom(2)`: lê `/dev/urandom` direto, com
/// `read` em laço, e falha alto se não vierem todos os bytes.
fn preencher_urandom(destino: &mut [u8]) {
    let mut arquivo = std::fs::File::open("/dev/urandom")
        .expect("CSPRNG do sistema indisponível: /dev/urandom não abriu");
    let mut lidos = 0usize;
    while lidos < destino.len() {
        match arquivo.read(&mut destino[lidos..]) {
            Ok(0) => panic!("CSPRNG do sistema devolveu zero bytes"),
            Ok(n) => lidos += n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => panic!("CSPRNG do sistema falhou: {e}"),
        }
    }
}

/// 256 bits vindos de um texto de 0/1 (a moeda do TUI ou uma chamada direta).
/// Aceita só `0` e `1`, exige exatamente 256. Não há cópia intermediária do
/// texto: os bits vão direto para o `Segredo`.
pub fn de_bits(texto: &str) -> Result<Segredo<[u8; 32]>, String> {
    let total = texto.chars().filter(|c| !c.is_whitespace()).count();
    if total != 256 {
        return Err(format!(
            "são necessários exatamente 256 bits; vieram {total}"
        ));
    }
    let mut bits: Segredo<[u8; 32]> = Segredo::novo([0u8; 32]);
    for (i, c) in texto.chars().filter(|c| !c.is_whitespace()).enumerate() {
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

/// Piso de entropia do dado: `ceil(256 / log2(6)) = 100` faces, o mínimo para
/// 256 bits de entropia real antes do SHA-256. O TUI continua pedindo 256
/// lançamentos; o piso mora aqui para a função não virar chave fraca por
/// chamada direta.
pub const MINIMO_ROLAGENS: usize = 100;

/// 256 bits do método do artigo: SHA-256 da sequência ASCII das faces do
/// dado (`1` a `6`), sem separadores. Recusa menos de [`MINIMO_ROLAGENS`]
/// faces e qualquer byte fora de `1` a `6`.
pub fn de_rolagens(rolagens: &[u8]) -> Result<Segredo<[u8; 32]>, String> {
    if rolagens.len() < MINIMO_ROLAGENS {
        return Err(format!(
            "são necessárias pelo menos {MINIMO_ROLAGENS} rolagens; vieram {}",
            rolagens.len()
        ));
    }
    if let Some(invalida) = rolagens.iter().find(|b| !(b'1'..=b'6').contains(b)) {
        return Err(format!(
            "rolagem inválida: {:?} (só as faces 1 a 6)",
            *invalida as char
        ));
    }
    Ok(Segredo::novo(sha256(rolagens)))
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
        assert!(*a != [0u8; 32], "tudo zero seria um problema");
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
    fn rolagens_usam_sha256_da_sequencia_ascii() {
        let mut rolagens = b"123456".repeat(17);
        rolagens.truncate(MINIMO_ROLAGENS);
        let hash = de_rolagens(&rolagens).unwrap();
        let hex: String = hash.iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(
            hex,
            "e56403e8522ddeae1b44a1e8148b1ba4d3b4c626ccf20980056eedcc7e0c0f35"
        );

        // 256 faces iguais ainda são uma string de 256 bytes, não 256 bits.
        let muitas = vec![b'6'; 256];
        assert_eq!(&*de_rolagens(&muitas).unwrap(), &sha256(&muitas));
    }

    #[test]
    fn rolagens_recusam_curtas_e_face_invalida() {
        assert!(de_rolagens(b"").is_err());
        assert!(de_rolagens(b"123456").is_err());
        let curtas = vec![b'1'; MINIMO_ROLAGENS - 1];
        assert!(de_rolagens(&curtas).is_err());
        let minimas = vec![b'1'; MINIMO_ROLAGENS];
        assert!(de_rolagens(&minimas).is_ok());

        let mut com_espaco = vec![b'1'; MINIMO_ROLAGENS];
        com_espaco[50] = b' ';
        assert!(de_rolagens(&com_espaco).is_err());
        let mut com_zero = vec![b'1'; MINIMO_ROLAGENS];
        com_zero[50] = b'0';
        assert!(de_rolagens(&com_zero).is_err());
        let mut com_sete = vec![b'1'; MINIMO_ROLAGENS];
        com_sete[99] = b'7';
        assert!(de_rolagens(&com_sete).is_err());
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
            let hex = format!("{valor:02x}").repeat(32).to_string();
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
