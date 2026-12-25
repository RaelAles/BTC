//! ECDSA (RFC 6979) e Schnorr (BIP340) sobre a curva deste diretório.
//!
//! O ECDSA é determinístico: o número temporário sai de HMAC-SHA256 sobre a
//! chave e a mensagem, nunca de um sorteio, então assinar duas vezes a mesma
//! transação dá exatamente a mesma assinatura — o que torna a comparação com
//! `libsecp256k1` byte a byte possível. A assinatura é sempre normalizada para
//! o `s` baixo, como o Bitcoin exige.
//!
//! O Schnorr do Taproot (BIP340) soma um `aux` sorteado; com o mesmo `aux`, a
//! saída é determinística e igual à da implementação de referência.

use super::campos::{mascara, Fn, Fp};
use super::curva::Ponto;
use crate::nucleo::hash::hmac_sha256;
use crate::nucleo::segredo::{sobrescrever, Zeravel};

/// Assinatura ECDSA: dois escalares.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Assinatura {
    pub r: Fn,
    pub s: Fn,
}

/* --------------------------------------------------------------- RFC 6979 */

/// Gerador determinístico da RFC 6979 §3.2 com HMAC-SHA256, na mesma forma que
/// o `libsecp256k1` usa: a mensagem entra crua (sem reduzir módulo n) e, a
/// cada novo pedido, o DRBG avança como a especificação manda.
struct Drbg {
    k: [u8; 32],
    v: [u8; 32],
    ja_pediu: bool,
}

impl Drbg {
    fn novo(chave: &[u8; 32], msg: &[u8; 32]) -> Drbg {
        let mut v = [0x01u8; 32];
        let mut k = [0u8; 32];

        let mut dados = Vec::with_capacity(97);
        dados.extend_from_slice(&v);
        dados.push(0x00);
        dados.extend_from_slice(chave);
        dados.extend_from_slice(msg);
        k = hmac_sha256(&k, &dados);
        v = hmac_sha256(&k, &v);
        dados.zerar();

        let mut dados = Vec::with_capacity(97);
        dados.extend_from_slice(&v);
        dados.push(0x01);
        dados.extend_from_slice(chave);
        dados.extend_from_slice(msg);
        k = hmac_sha256(&k, &dados);
        v = hmac_sha256(&k, &v);
        dados.zerar();

        Drbg {
            k,
            v,
            ja_pediu: false,
        }
    }

    fn proximo(&mut self) -> [u8; 32] {
        if self.ja_pediu {
            let mut dados = self.v.to_vec();
            dados.push(0x00);
            self.k = hmac_sha256(&self.k, &dados);
            self.v = hmac_sha256(&self.k, &self.v);
            dados.zerar();
        }
        self.ja_pediu = true;
        self.v = hmac_sha256(&self.k, &self.v);
        self.v
    }
}

/// O estado do DRBG (o nonce determinístico) não fica na memória ao cair.
impl Drop for Drbg {
    fn drop(&mut self) {
        self.k.zerar();
        self.v.zerar();
    }
}

/* ------------------------------------------------------------------ ECDSA */

/// Assina um hash de 32 bytes. Devolve `None` só nos casos que a especificação
/// manda repetir e que não se repetem na prática.
pub fn assinar(msg: &[u8; 32], segredo: &Fn) -> Option<Assinatura> {
    let e = Fn::de_bytes_reduzindo(msg);
    /* RFC 6979 §3.2 usa bits2octets(h1) = int2octets(bits2int(h1) mod n) no
    HMAC; o libsecp256k1 também reduz a mensagem antes do nonce. Sem isso, um
    digest >= n (improvável num sighash real, mas possível) daria uma
    assinatura diferente da referência. */
    let msg_reduzida = e.bytes();
    let mut segredo_bytes = segredo.bytes();
    let mut drbg = Drbg::novo(&segredo_bytes, &msg_reduzida);
    segredo_bytes.zerar();

    for _ in 0..100 {
        let mut pedaco = drbg.proximo();
        // k >= n não é reduzido: a RFC manda pedir outro (é o que o
        // libsecp256k1 faz com o "overflow").
        let k_opt = Fn::de_bytes(&pedaco);
        pedaco.zerar();
        let Some(mut k) = k_opt else {
            continue;
        };
        if k.e_zero() {
            k.zerar();
            continue;
        }
        let mut ponto = Ponto::multiplicar_gerador(&k);
        let Some((x, _)) = ponto.afim() else {
            ponto.zerar();
            k.zerar();
            continue;
        };
        // R.x é público na assinatura, mas o ponto intermediário veio do
        // nonce secreto: limpa a cópia local como `gej_clear` da libsecp256k1.
        ponto.zerar();
        let Some(r) = Fn::de_bytes(&x.bytes()) else {
            k.zerar();
            continue;
        };
        if r.e_zero() {
            k.zerar();
            continue;
        }
        // `k` já foi confirmado diferente de zero no teste acima; a inversão
        // aqui não precisa repetir o ramo de zero (como no scalar_inverse da
        // libsecp256k1).
        let mut k_inv = k.inverter_nao_zero();
        k.zerar();
        let mut r_segredo = r.multiplicar(segredo);
        let mut soma = e.somar(&r_segredo);
        let mut s = k_inv.multiplicar(&soma);
        r_segredo.zerar();
        soma.zerar();
        k_inv.zerar();
        if s.e_zero() {
            // A cópia não normalizada cai da pilha; apaga antes de repetir.
            s.zerar();
            continue;
        }
        let s_norm = s.normalizar_baixo();
        // A cópia não normalizada também cai no retorno; apaga-a antes.
        s.zerar();
        return Some(Assinatura { r, s: s_norm });
    }
    None
}

/// Verifica uma assinatura ECDSA.
pub fn verificar(msg: &[u8; 32], chave: &Ponto, assinatura: &Assinatura) -> bool {
    if assinatura.r.e_zero() || assinatura.s.e_zero() {
        return false;
    }
    let Some(s_inv) = assinatura.s.inverter() else {
        return false;
    };
    let e = Fn::de_bytes_reduzindo(msg);
    let u1 = e.multiplicar(&s_inv);
    let u2 = assinatura.r.multiplicar(&s_inv);

    let ponto = Ponto::multiplicar_gerador(&u1).somar(&chave.multiplicar(&u2));
    let Some((x, _)) = ponto.afim() else {
        return false;
    };
    // x mod n: como x < p < 2n, uma subtração condicional basta.
    let x_reduzido = match Fn::de_bytes(&x.bytes()) {
        Some(v) => v,
        None => Fn::de_bytes_reduzindo(&x.bytes()),
    };
    x_reduzido == assinatura.r
}

/* --------------------------------------------------------------- DER */

fn inteiro_der(valor: &Fn) -> Vec<u8> {
    let bytes = valor.bytes();
    let inicio = bytes
        .iter()
        .position(|b| *b != 0)
        .unwrap_or(bytes.len() - 1);
    let mut corpo = bytes[inicio..].to_vec();
    if corpo[0] & 0x80 != 0 {
        corpo.insert(0, 0x00);
    }
    let mut saida = vec![0x02, corpo.len() as u8];
    saida.extend_from_slice(&corpo);
    saida
}

/// Codificação DER da assinatura: `30 len 02 len r 02 len s`.
pub fn der_codificar(assinatura: &Assinatura) -> Vec<u8> {
    let r = inteiro_der(&assinatura.r);
    let s = inteiro_der(&assinatura.s);
    let mut saida = Vec::with_capacity(6 + r.len() + s.len());
    saida.push(0x30);
    saida.push((r.len() + s.len()) as u8);
    saida.extend_from_slice(&r);
    saida.extend_from_slice(&s);
    saida
}

/// Lê DER estrito: comprimento curto, dois inteiros, sem enchimento extra.
pub fn der_decodificar(bytes: &[u8]) -> Option<Assinatura> {
    let mut i = 0;
    if bytes.first()? != &0x30 {
        return None;
    }
    let total = *bytes.get(1)? as usize;
    if total != bytes.len() - 2 {
        return None;
    }
    i += 2;

    let ler_inteiro = |i: &mut usize| -> Option<Fn> {
        if bytes.get(*i)? != &0x02 {
            return None;
        }
        let n = *bytes.get(*i + 1)? as usize;
        if n == 0 {
            return None;
        }
        let corpo = bytes.get(*i + 2..*i + 2 + n)?;
        // Sem zero à esquerda supérfluo e sem valor negativo: `02 02 00 7f`
        // não é DER mínimo e o BIP66 o recusa.
        if corpo[0] & 0x80 != 0 {
            return None;
        }
        if corpo[0] == 0 && n > 1 && corpo[1] & 0x80 == 0 {
            return None;
        }
        let comeco = if corpo[0] == 0 && n > 1 { 1 } else { 0 };
        if corpo[0] == 0 && n == 1 {
            return None;
        }
        let corpo = &corpo[comeco..];
        if corpo.len() > 32 {
            return None;
        }
        let mut cheio = [0u8; 32];
        cheio[32 - corpo.len()..].copy_from_slice(corpo);
        *i += 2 + n;
        Fn::de_bytes(&cheio)
    };

    let r = ler_inteiro(&mut i)?;
    let s = ler_inteiro(&mut i)?;
    if i != bytes.len() {
        return None;
    }
    Some(Assinatura { r, s })
}

/* --------------------------------------------------------------- Schnorr */

/// Hash com tag do BIP340 sobre várias partes.
fn tagged(tag: &str, partes: &[&[u8]]) -> [u8; 32] {
    let mut dados = Vec::new();
    for parte in partes {
        dados.extend_from_slice(parte);
    }
    crate::nucleo::hash::tagged_hash(tag, &dados)
}

/// Assina no formato BIP340 (64 bytes: R.x || s). `aux` é o sorteio que o
/// Taproot acrescenta; pode ser público, mas nunca repetido entre assinaturas.
///
/// O caminho segue a `libsecp256k1`: nonce sintético, negação condicional sem
/// ramo, `cmov` para o caso raro de nonce zero, `memczero` da saída inválida e
/// limpeza volátil dos escalares e pontos intermediários antes de retornar.
pub fn schnorr_assinar(msg: &[u8], segredo: &Fn, aux: &[u8; 32]) -> Option<[u8; 64]> {
    let mut ponto = Ponto::multiplicar_gerador(segredo);
    let (x, y) = match ponto.afim() {
        Some(v) => v,
        None => {
            ponto.zerar();
            return None;
        }
    };
    let mut x_bytes = x.bytes();
    // d é o escalar cuja chave pública tem y par; a escolha é sem ramo.
    let mut d = segredo.negar_condicional(y.e_impar());

    let mut mascara_aux = tagged("BIP0340/aux", &[aux]);
    let mut t = d.bytes();
    for (alvo, valor) in t.iter_mut().zip(mascara_aux.iter()) {
        *alvo ^= valor;
    }
    let mut sorteio = tagged("BIP0340/nonce", &[&t, &x_bytes, msg]);
    let mut k0 = Fn::de_bytes_reduzindo(&sorteio);
    // Como na libsecp256k1: nonce zero é substituído por 1 sem ramo e a
    // validade viaja até o fim, onde a saída é zerada por máscara.
    let valido = !k0.e_zero();
    k0.cmov(&Fn::UM, !valido);

    let mut r_ponto = Ponto::multiplicar_gerador(&k0);
    let (r_x, r_y) = match r_ponto.afim() {
        Some(v) => v,
        None => {
            ponto.zerar();
            d.zerar();
            k0.zerar();
            r_ponto.zerar();
            sobrescrever(&mut x_bytes);
            sobrescrever(&mut mascara_aux);
            sobrescrever(&mut t);
            sobrescrever(&mut sorteio);
            return None;
        }
    };
    // k é o k0 com o sinal escolhido pela paridade de R.y, também sem ramo.
    let mut k = k0.negar_condicional(r_y.e_impar());
    let mut r_bytes = r_x.bytes();
    let mut desafio = tagged("BIP0340/challenge", &[&r_bytes, &x_bytes, msg]);
    let mut e = Fn::de_bytes_reduzindo(&desafio);
    let mut s = k.somar(&e.multiplicar(&d));

    let mut saida = [0u8; 64];
    saida[..32].copy_from_slice(&r_bytes);
    saida[32..].copy_from_slice(&s.bytes());
    // memczero(sig, !ret): se o nonce era zero, a saída não pode sair.
    let m = mascara(!valido) as u8;
    for byte in saida.iter_mut() {
        *byte &= !m;
    }

    ponto.zerar();
    d.zerar();
    k0.zerar();
    k.zerar();
    e.zerar();
    s.zerar();
    r_ponto.zerar();
    sobrescrever(&mut x_bytes);
    sobrescrever(&mut mascara_aux);
    sobrescrever(&mut t);
    sobrescrever(&mut sorteio);
    sobrescrever(&mut desafio);
    sobrescrever(&mut r_bytes);

    if valido {
        Some(saida)
    } else {
        None
    }
}

/// Verifica uma assinatura BIP340 contra uma chave x-only.
pub fn schnorr_verificar(msg: &[u8], chave_x: &[u8; 32], assinatura: &[u8; 64]) -> bool {
    let Some(ponto) = Ponto::de_x_apenas(chave_x) else {
        return false;
    };
    let mut r_bytes = [0u8; 32];
    let mut s_bytes = [0u8; 32];
    r_bytes.copy_from_slice(&assinatura[..32]);
    s_bytes.copy_from_slice(&assinatura[32..]);
    // BIP340: r tem de ser elemento do corpo (r < p), não escalar (r < n);
    // s tem de ser escalar válido (s < n). A libsecp256k1 faz a mesma
    // distinção com `fe_set_b32_limit` para r e `scalar_set_b32` para s.
    let Some(r_field) = Fp::de_bytes(&r_bytes) else {
        return false;
    };
    let Some(s) = Fn::de_bytes(&s_bytes) else {
        return false;
    };
    let e = Fn::de_bytes_reduzindo(&tagged("BIP0340/challenge", &[&r_bytes, chave_x, msg]));
    let r_calculado = Ponto::multiplicar_gerador(&s).somar(&ponto.multiplicar(&e.negar()));
    let Some((x, y)) = r_calculado.afim() else {
        return false;
    };
    if y.e_impar() {
        return false;
    }
    x == r_field
}

#[cfg(test)]
mod testes {
    use super::*;

    fn escalar(v: u64) -> Fn {
        Fn::de_u64(v)
    }

    #[test]
    fn ecdsa_assina_e_verifica() {
        let d = escalar(0x1234_5678);
        let chave = Ponto::multiplicar_gerador(&d);
        let msg = [0x42u8; 32];
        let sig = assinar(&msg, &d).expect("assinatura");
        assert!(verificar(&msg, &chave, &sig));
        assert!(!verificar(&[0x43u8; 32], &chave, &sig));
        assert!(!sig.s.e_alto(), "s sempre baixo");
    }

    #[test]
    fn ecdsa_e_deterministico() {
        let d = escalar(99);
        let msg = crate::nucleo::hash::sha256(b"mensagem");
        assert_eq!(assinar(&msg, &d), assinar(&msg, &d));
    }

    #[test]
    fn der_ida_e_volta() {
        let d = escalar(7);
        let sig = assinar(&crate::nucleo::hash::sha256(b"x"), &d).unwrap();
        let der = der_codificar(&sig);
        assert_eq!(der[0], 0x30);
        assert_eq!(der_decodificar(&der), Some(sig));
        // Lixo é recusado, não entra em pânico.
        assert!(der_decodificar(&[]).is_none());
        assert!(der_decodificar(&[0x30, 0x00]).is_none());
        assert!(der_decodificar(&der[..der.len() - 1]).is_none());
        // Zero à esquerda supérfluo: DER não mínimo, recusado pelo BIP66.
        assert!(der_decodificar(&[0x30, 0x07, 0x02, 0x02, 0x00, 0x7f, 0x02, 0x01, 0x01]).is_none());
    }

    #[test]
    fn schnorr_assina_e_verifica() {
        let d = escalar(0xabcdef);
        let chave = Ponto::multiplicar_gerador(&d).com_y_par().unwrap();
        let x = chave.x_apenas().unwrap();
        let msg = crate::nucleo::hash::sha256(b"taproot");
        let aux = [0x07u8; 32];
        let sig = schnorr_assinar(&msg, &d, &aux).expect("assinatura");
        assert!(schnorr_verificar(&msg, &x, &sig));
        // Outro aux não muda a validade, só o valor.
        let outro = schnorr_assinar(&msg, &d, &[0x08u8; 32]).unwrap();
        assert_ne!(sig, outro);
        assert!(schnorr_verificar(&msg, &x, &outro));
        // Mensagem trocada não verifica.
        assert!(!schnorr_verificar(
            &crate::nucleo::hash::sha256(b"outra"),
            &x,
            &sig
        ));
        // Assinatura adulterada não verifica.
        let mut ruim = sig;
        ruim[63] ^= 1;
        assert!(!schnorr_verificar(&msg, &x, &ruim));
    }

    #[test]
    fn schnorr_e_deterministico_com_o_mesmo_aux() {
        let d = escalar(1234);
        let msg = crate::nucleo::hash::sha256(b"mesma");
        let aux = [0u8; 32];
        assert_eq!(
            schnorr_assinar(&msg, &d, &aux),
            schnorr_assinar(&msg, &d, &aux)
        );
    }
}
