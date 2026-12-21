//! Corpo primo `Fp` e corpo dos escalares `Fn` da secp256k1, em aritmética de
//! Montgomery sobre quatro palavras de 64 bits.
//!
//! Regra do módulo: **nenhuma decisão depende do valor secreto**. Toda escolha
//! entre dois resultados é uma seleção aritmética por máscara (`(a & !m) | (b
//! & m)`), e os laços têm limites públicos (índice da palavra, bit do
//! expoente), nunca dependentes do dado. A exponenciação de inversão usa um
//! expoente público fixo, então o padrão de bits do expoente não é segredo.
//!
//! O que o compilador faz com isso não está garantido: a mesma ressalva
//! honesta que o `SECURITY.md` registra para o signer web. A diferença de
//! linguagem é que aqui não há coletor de lixo nem JIT reescrevendo o laço em
//! tempo de execução, e os buffers de segredo podem ser zerados de verdade.

/// Primo do corpo: 2^256 − 2^32 − 977.
pub(crate) const P: [u64; 4] = [
    0xffff_fffe_ffff_fc2f,
    0xffff_ffff_ffff_ffff,
    0xffff_ffff_ffff_ffff,
    0xffff_ffff_ffff_ffff,
];

/// Ordem do grupo gerador.
pub(crate) const N: [u64; 4] = [
    0xbfd2_5e8c_d036_4141,
    0xbaae_dce6_af48_a03b,
    0xffff_ffff_ffff_fffe,
    0xffff_ffff_ffff_ffff,
];

const N0_P: u64 = 0xd838_091d_d225_3531;
const N0_N: u64 = 0x4b0d_ff66_5588_b13f;

const R2_P: [u64; 4] = [0x0000_07a2_000e_90a1, 0x0000_0000_0000_0001, 0, 0];
const R2_N: [u64; 4] = [
    0x896c_f214_67d7_d140,
    0x7414_96c2_0e7c_f878,
    0xe697_f5e4_5bcd_07c6,
    0x9d67_1cd5_81c6_9bc5,
];

/// Expoente de inversão em `Fp` (p − 2) e de raiz quadrada ((p + 1) / 4).
const EXP_P_MENOS_2: [u64; 4] = [
    0xffff_fffe_ffff_fc2d,
    0xffff_ffff_ffff_ffff,
    0xffff_ffff_ffff_ffff,
    0xffff_ffff_ffff_ffff,
];
const EXP_RAIZ: [u64; 4] = [
    0xffff_ffff_bfff_ff0c,
    0xffff_ffff_ffff_ffff,
    0xffff_ffff_ffff_ffff,
    0x3fff_ffff_ffff_ffff,
];
/// Expoente de inversão em `Fn` (n − 2).
const EXP_N_MENOS_2: [u64; 4] = [
    0xbfd2_5e8c_d036_413f,
    0xbaae_dce6_af48_a03b,
    0xffff_ffff_ffff_fffe,
    0xffff_ffff_ffff_ffff,
];
/// (n − 1) / 2, para saber se o escalar é "alto" (metade de cima).
const METADE_N: [u64; 4] = [
    0xdfe9_2f46_681b_20a0,
    0x5d57_6e73_57a4_501d,
    0xffff_ffff_ffff_ffff,
    0x7fff_ffff_ffff_ffff,
];

/* --------------------------------------------------- aritmética de palavras */

fn adc4(a: &[u64; 4], b: &[u64; 4]) -> ([u64; 4], u64) {
    let mut r = [0u64; 4];
    let mut transporte = 0u128;
    for i in 0..4 {
        let soma = (a[i] as u128) + (b[i] as u128) + transporte;
        r[i] = soma as u64;
        transporte = soma >> 64;
    }
    (r, transporte as u64)
}

/// Subtração com empréstimo: devolve `(a − b) mod 2^256` e 1 se `a < b`.
fn sbb4(a: &[u64; 4], b: &[u64; 4]) -> ([u64; 4], u64) {
    let mut r = [0u64; 4];
    let mut emprestimo = 0u64;
    for i in 0..4 {
        let (d, e1) = a[i].overflowing_sub(b[i]);
        let (d, e2) = d.overflowing_sub(emprestimo);
        r[i] = d;
        emprestimo = (e1 as u64) | (e2 as u64);
    }
    (r, emprestimo)
}

/// Máscara `!0` quando a condição é verdadeira, `0` quando é falsa.
///
/// A leitura volátil é o mesmo recurso que a `libsecp256k1` usa em
/// `memczero`/`cmov`: impede o compilador de descobrir que o argumento é
/// booleano e transformar a seleção em ramo dependente do segredo.
pub(crate) fn mascara(condicao: bool) -> u64 {
    let v = unsafe { std::ptr::read_volatile(&condicao as *const bool) };
    0u64.wrapping_sub(v as u64)
}

/// Seleção sem ramo: `seletor == true` devolve `a`, senão `b`.
fn escolher(a: &[u64; 4], b: &[u64; 4], seletor: bool) -> [u64; 4] {
    let m = mascara(seletor);
    [
        (a[0] & m) | (b[0] & !m),
        (a[1] & m) | (b[1] & !m),
        (a[2] & m) | (b[2] & !m),
        (a[3] & m) | (b[3] & !m),
    ]
}

fn e_menor(a: &[u64; 4], b: &[u64; 4]) -> bool {
    sbb4(a, b).1 == 1
}

/// 1 em representação de Montgomery para cada corpo.
fn um_mont(m: &[u64; 4]) -> [u64; 4] {
    if m == &P {
        [0x0000_0001_0000_03d1, 0, 0, 0]
    } else {
        [0x402d_a173_2fc9_bebf, 0x4551_2319_50b7_5fc4, 1, 0]
    }
}

/// Multiplicação de Montgomery (CIOS): devolve `a·b·2^−256 mod m`.
fn mont_mul(a: &[u64; 4], b: &[u64; 4], m: &[u64; 4], n0: u64) -> [u64; 4] {
    // Seis palavras: t[0..4] é o número, t[4] e t[5] carregam a sobra entre
    // as rodadas (o algoritmo intercalado precisa dos dois).
    let mut t = [0u64; 6];
    for palavra in a {
        // t += a[i] · b
        let mut transporte = 0u64;
        for j in 0..4 {
            let soma = (*palavra as u128) * (b[j] as u128) + (t[j] as u128) + (transporte as u128);
            t[j] = soma as u64;
            transporte = (soma >> 64) as u64;
        }
        let soma = (t[4] as u128) + (transporte as u128);
        t[4] = soma as u64;
        t[5] = (soma >> 64) as u64;

        // t = (t + u·m) / 2^64, com u escolhido para zerar a palavra baixa
        let u = t[0].wrapping_mul(n0);
        let soma = (u as u128) * (m[0] as u128) + (t[0] as u128);
        let mut transporte = (soma >> 64) as u64;
        for j in 1..4 {
            let soma = (u as u128) * (m[j] as u128) + (t[j] as u128) + (transporte as u128);
            t[j - 1] = soma as u64;
            transporte = (soma >> 64) as u64;
        }
        let soma = (t[4] as u128) + (transporte as u128);
        t[3] = soma as u64;
        t[4] = t[5] + (soma >> 64) as u64;
        t[5] = 0;
    }

    let baixo = [t[0], t[1], t[2], t[3]];
    let (menos_m, emprestimo) = sbb4(&baixo, m);
    // t < 2m, então basta uma subtração condicional.
    escolher(&menos_m, &baixo, (t[4] != 0) | (emprestimo == 0))
}

/// Quadrado e multiplica pela esquerda, do bit mais alto para o mais baixo.
/// O expoente é público: o ramo lê o expoente, nunca a base.
fn potencia(base: &[u64; 4], expoente: &[u64; 4], m: &[u64; 4], n0: u64) -> [u64; 4] {
    let mut acumulado = um_mont(m);
    for i in (0..256).rev() {
        acumulado = mont_mul(&acumulado, &acumulado, m, n0);
        if (expoente[i / 64] >> (i % 64)) & 1 == 1 {
            acumulado = mont_mul(&acumulado, base, m, n0);
        }
    }
    acumulado
}

/* --------------------------------------------------------------- corpo Fp */

/// Elemento de `Fp`, guardado em forma de Montgomery.
#[derive(Clone, Copy, Debug)]
pub struct Fp([u64; 4]);

impl PartialEq for Fp {
    fn eq(&self, outro: &Self) -> bool {
        // A forma de Montgomery é única para valores reduzidos, então comparar
        // as palavras basta.
        self.0 == outro.0
    }
}
impl Eq for Fp {}

impl Fp {
    pub const ZERO: Fp = Fp([0, 0, 0, 0]);
    pub const UM: Fp = Fp([0x0000_0001_0000_03d1, 0, 0, 0]);

    pub fn de_u64(v: u64) -> Fp {
        let mut bytes = [0u8; 32];
        bytes[24..].copy_from_slice(&v.to_be_bytes());
        Fp::de_bytes(&bytes).expect("u64 cabe em Fp")
    }

    /// Lê 32 bytes big-endian. Recusa valor ≥ p.
    pub fn de_bytes(bytes: &[u8; 32]) -> Option<Fp> {
        let mut limb = [0u64; 4];
        for i in 0..4 {
            let mut pedaco = [0u8; 8];
            pedaco.copy_from_slice(&bytes[(3 - i) * 8..(4 - i) * 8]);
            limb[i] = u64::from_be_bytes(pedaco);
        }
        if !e_menor(&limb, &P) {
            crate::nucleo::segredo::sobrescrever(&mut limb);
            return None;
        }
        let valor = Fp(mont_mul(&limb, &R2_P, &P, N0_P));
        crate::nucleo::segredo::sobrescrever(&mut limb);
        Some(valor)
    }

    /// 32 bytes big-endian do valor canônico (fora de Montgomery).
    pub fn bytes(&self) -> [u8; 32] {
        let mut canonico = mont_mul(&self.0, &[1, 0, 0, 0], &P, N0_P);
        let mut saida = [0u8; 32];
        for i in 0..4 {
            saida[(3 - i) * 8..(4 - i) * 8].copy_from_slice(&canonico[i].to_be_bytes());
        }
        crate::nucleo::segredo::sobrescrever(&mut canonico);
        saida
    }

    pub fn somar(&self, outro: &Fp) -> Fp {
        let (soma, transporte) = adc4(&self.0, &outro.0);
        let (menos_p, emprestimo) = sbb4(&soma, &P);
        Fp(escolher(
            &menos_p,
            &soma,
            (transporte != 0) | (emprestimo == 0),
        ))
    }

    pub fn subtrair(&self, outro: &Fp) -> Fp {
        let (diferenca, emprestimo) = sbb4(&self.0, &outro.0);
        let (mais_p, _) = adc4(&diferenca, &P);
        Fp(escolher(&mais_p, &diferenca, emprestimo == 1))
    }

    pub fn multiplicar(&self, outro: &Fp) -> Fp {
        Fp(mont_mul(&self.0, &outro.0, &P, N0_P))
    }

    pub fn quadrado(&self) -> Fp {
        self.multiplicar(self)
    }

    pub fn negar(&self) -> Fp {
        Fp::ZERO.subtrair(self)
    }

    pub fn inverter(&self) -> Option<Fp> {
        if self == &Fp::ZERO {
            return None;
        }
        Some(Fp(potencia(&self.0, &EXP_P_MENOS_2, &P, N0_P)))
    }

    /// Raiz quadrada (expoente (p+1)/4). Devolve `None` quando não existe.
    pub fn raiz(&self) -> Option<Fp> {
        let candidata = Fp(potencia(&self.0, &EXP_RAIZ, &P, N0_P));
        if candidata.quadrado() == *self {
            Some(candidata)
        } else {
            None
        }
    }

    pub fn e_zero(&self) -> bool {
        self.0 == [0, 0, 0, 0]
    }

    /// Máscara `!0` quando o valor é zero, `0` caso contrário.
    pub fn e_zero_mascara(&self) -> u64 {
        let mut x = 0u64;
        for limbo in self.0 {
            x |= limbo;
        }
        let nao_zero = (x | x.wrapping_neg()) >> 63;
        nao_zero.wrapping_sub(1)
    }

    /// Palavras internas (forma de Montgomery), para seleção sem ramo.
    pub fn limbos(&self) -> [u64; 4] {
        self.0
    }

    pub fn limbos_mut(&mut self) -> &mut [u64; 4] {
        &mut self.0
    }

    pub fn e_impar(&self) -> bool {
        self.bytes()[31] & 1 == 1
    }

    /// Apaga o elemento da memória com escrita volátil (melhor esforço, como
    /// `fe_clear` na `libsecp256k1`).
    pub fn zerar(&mut self) {
        crate::nucleo::segredo::sobrescrever(&mut self.0);
    }
}

/* --------------------------------------------------------------- corpo Fn */

/// Escalar módulo n, em forma de Montgomery.
#[derive(Clone, Copy)]
pub struct Fn([u64; 4]);

/// Nunca imprime o valor do escalar: um segredo não vaza por `{:?}`.
impl std::fmt::Debug for Fn {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("<escalar>")
    }
}

impl PartialEq for Fn {
    fn eq(&self, outro: &Self) -> bool {
        self.0 == outro.0
    }
}
impl Eq for Fn {}

impl Fn {
    pub const ZERO: Fn = Fn([0, 0, 0, 0]);
    pub const UM: Fn = Fn([0x402d_a173_2fc9_bebf, 0x4551_2319_50b7_5fc4, 1, 0]);

    pub fn de_u64(v: u64) -> Fn {
        let mut bytes = [0u8; 32];
        bytes[24..].copy_from_slice(&v.to_be_bytes());
        Fn::de_bytes(&bytes).expect("u64 cabe em Fn")
    }

    /// Lê 32 bytes big-endian. Recusa valor ≥ n (é o que a RFC 6979 chama de
    /// "overflow": quem chama decide entre reduzir ou descartar).
    pub fn de_bytes(bytes: &[u8; 32]) -> Option<Fn> {
        let mut limb = [0u64; 4];
        for i in 0..4 {
            let mut pedaco = [0u8; 8];
            pedaco.copy_from_slice(&bytes[(3 - i) * 8..(4 - i) * 8]);
            limb[i] = u64::from_be_bytes(pedaco);
        }
        if !e_menor(&limb, &N) {
            crate::nucleo::segredo::sobrescrever(&mut limb);
            return None;
        }
        let valor = Fn(mont_mul(&limb, &R2_N, &N, N0_N));
        crate::nucleo::segredo::sobrescrever(&mut limb);
        Some(valor)
    }

    /// Reduz um valor de 256 bits módulo n sem ramo dependente do valor:
    /// valor < 2^256 < 2n, então uma subtração condicional basta — a mesma
    /// forma de `scalar_set_b32`/`scalar_reduce` da `libsecp256k1`.
    pub fn de_bytes_reduzindo(bytes: &[u8; 32]) -> Fn {
        let mut limb = [0u64; 4];
        for i in 0..4 {
            let mut pedaco = [0u8; 8];
            pedaco.copy_from_slice(&bytes[(3 - i) * 8..(4 - i) * 8]);
            limb[i] = u64::from_be_bytes(pedaco);
        }
        let (mut resto, emprestimo) = sbb4(&limb, &N);
        // emprestimo == 1 significa valor < n: fica o próprio valor; senão,
        // fica valor − n.
        let mut reduzido = escolher(&limb, &resto, emprestimo == 1);
        let valor = Fn(mont_mul(&reduzido, &R2_N, &N, N0_N));
        crate::nucleo::segredo::sobrescrever(&mut limb);
        crate::nucleo::segredo::sobrescrever(&mut resto);
        crate::nucleo::segredo::sobrescrever(&mut reduzido);
        valor
    }

    pub fn bytes(&self) -> [u8; 32] {
        let mut canonico = mont_mul(&self.0, &[1, 0, 0, 0], &N, N0_N);
        let mut saida = [0u8; 32];
        for i in 0..4 {
            saida[(3 - i) * 8..(4 - i) * 8].copy_from_slice(&canonico[i].to_be_bytes());
        }
        crate::nucleo::segredo::sobrescrever(&mut canonico);
        saida
    }

    /// Apaga o escalar da memória com escrita volátil.
    pub fn zerar(&mut self) {
        for limb in self.0.iter_mut() {
            // SAFETY: escrever em `&mut u64` válido; volátil para o otimizador
            // não remover a escrita.
            unsafe { std::ptr::write_volatile(limb, 0) };
        }
        std::sync::atomic::compiler_fence(std::sync::atomic::Ordering::SeqCst);
    }

    pub fn somar(&self, outro: &Fn) -> Fn {
        let (soma, transporte) = adc4(&self.0, &outro.0);
        let (menos_n, emprestimo) = sbb4(&soma, &N);
        Fn(escolher(
            &menos_n,
            &soma,
            (transporte != 0) | (emprestimo == 0),
        ))
    }

    pub fn subtrair(&self, outro: &Fn) -> Fn {
        let (diferenca, emprestimo) = sbb4(&self.0, &outro.0);
        let (mais_n, _) = adc4(&diferenca, &N);
        Fn(escolher(&mais_n, &diferenca, emprestimo == 1))
    }

    pub fn multiplicar(&self, outro: &Fn) -> Fn {
        Fn(mont_mul(&self.0, &outro.0, &N, N0_N))
    }

    pub fn negar(&self) -> Fn {
        Fn::ZERO.subtrair(self)
    }

    /// Negação condicional sem ramo (`scalar_cond_negate` da libsecp256k1):
    /// devolve `−self` quando `flag` é verdadeiro, senão `self`.
    pub fn negar_condicional(&self, flag: bool) -> Fn {
        let mut negativo = self.negar();
        let m = mascara(flag);
        let escolhido = Fn([
            (negativo.0[0] & m) | (self.0[0] & !m),
            (negativo.0[1] & m) | (self.0[1] & !m),
            (negativo.0[2] & m) | (self.0[2] & !m),
            (negativo.0[3] & m) | (self.0[3] & !m),
        ]);
        negativo.zerar();
        escolhido
    }

    /// Movimento condicional sem ramo (`scalar_cmov`): copia `outro` para
    /// `self` quando `flag` é verdadeiro.
    pub fn cmov(&mut self, outro: &Fn, flag: bool) {
        let m = mascara(flag);
        for i in 0..4 {
            self.0[i] = (outro.0[i] & m) | (self.0[i] & !m);
        }
    }

    pub fn inverter(&self) -> Option<Fn> {
        if self == &Fn::ZERO {
            return None;
        }
        Some(self.inverter_nao_zero())
    }

    /// Inversão sem o teste de zero, para quem já confirmou que o escalar é
    /// não nulo (o nonce do ECDSA, por exemplo). Evita um ramo sobre o
    /// segredo no caminho quente, como `scalar_inverse` da libsecp256k1.
    pub fn inverter_nao_zero(&self) -> Fn {
        Fn(potencia(&self.0, &EXP_N_MENOS_2, &N, N0_N))
    }

    pub fn e_zero(&self) -> bool {
        self.0 == [0, 0, 0, 0]
    }

    /// Devolve o representante baixo (s ≤ (n−1)/2), por seleção sem ramo: a
    /// assinatura ECDSA do Bitcoin sempre entrega o `s` baixo.
    pub fn normalizar_baixo(&self) -> Fn {
        let mut negativo = self.negar();
        let m = mascara(self.e_alto());
        let escolhido = Fn([
            (negativo.0[0] & m) | (self.0[0] & !m),
            (negativo.0[1] & m) | (self.0[1] & !m),
            (negativo.0[2] & m) | (self.0[2] & !m),
            (negativo.0[3] & m) | (self.0[3] & !m),
        ]);
        negativo.zerar();
        escolhido
    }

    /// `true` se o valor canônico está na metade de cima: s > (n − 1)/2.
    pub fn e_alto(&self) -> bool {
        let canonico = mont_mul(&self.0, &[1, 0, 0, 0], &N, N0_N);
        e_menor(&METADE_N, &canonico)
    }

    /// Bit de um escalar canônico (para a janela fixa da multiplicação).
    pub fn bit(&self, indice: usize) -> bool {
        let canonico = mont_mul(&self.0, &[1, 0, 0, 0], &N, N0_N);
        (canonico[indice / 64] >> (indice % 64)) & 1 == 1
    }

    /// As quatro palavras do valor canônico, de uma vez.
    pub fn limbos_canonicos(&self) -> [u64; 4] {
        mont_mul(&self.0, &[1, 0, 0, 0], &N, N0_N)
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn fp(bytes: &[u8; 32]) -> Fp {
        Fp::de_bytes(bytes).expect("Fp válido")
    }

    #[test]
    fn identidade_e_ordem() {
        let a = Fp::de_u64(7);
        assert_eq!(a.somar(&Fp::ZERO), a);
        assert_eq!(a.multiplicar(&Fp::UM), a);
        assert_eq!(a.subtrair(&a), Fp::ZERO);
        assert_eq!(a.inverter().unwrap().multiplicar(&a), Fp::UM);
    }

    fn somar_mod(a: [u64; 4], b: [u64; 4], modulo: &[u64; 4]) -> [u64; 4] {
        let (soma, transporte) = adc4(&a, &b);
        if transporte == 0 {
            let (reduzido, emprestimo) = sbb4(&soma, modulo);
            if emprestimo == 0 {
                reduzido
            } else {
                soma
            }
        } else {
            // 2^256 − modulo; a soma seguinte não transborda porque a + b < 2·modulo.
            let (complemento, _) = sbb4(&[0; 4], modulo);
            adc4(&soma, &complemento).0
        }
    }

    fn potencia_de_dois_modulo(expoente: usize, modulo: &[u64; 4]) -> [u64; 4] {
        let mut valor = [1, 0, 0, 0];
        for _ in 0..expoente {
            valor = somar_mod(valor, valor, modulo);
        }
        valor
    }

    /// As constantes de Montgomery não são valores mágicos: saem de P e de N.
    #[test]
    fn constantes_de_montgomery_saem_de_p_e_n() {
        assert_eq!(R2_P, potencia_de_dois_modulo(512, &P));
        assert_eq!(R2_N, potencia_de_dois_modulo(512, &N));

        fn inverso_mod_2_64(a: u64) -> u64 {
            let mut x = a;
            for _ in 0..6 {
                x = x.wrapping_mul(2u64.wrapping_sub(a.wrapping_mul(x)));
            }
            x
        }
        assert_eq!(N0_P, 0u64.wrapping_sub(inverso_mod_2_64(P[0])));
        assert_eq!(N0_N, 0u64.wrapping_sub(inverso_mod_2_64(N[0])));
    }

    #[test]
    fn p_vira_zero_e_p_menos_1_vira_menos_um() {
        // p recusado como valor de Fp.
        let mut bytes = [0u8; 32];
        for i in 0..4 {
            bytes[(3 - i) * 8..(4 - i) * 8].copy_from_slice(&P[i].to_be_bytes());
        }
        assert!(Fp::de_bytes(&bytes).is_none(), "p não é elemento do corpo");

        // p − 1 = −1
        let mut um = [0u8; 32];
        um[31] = 1;
        let menos_um = fp(&um).negar();
        assert_eq!(menos_um.somar(&Fp::UM), Fp::ZERO);
    }

    #[test]
    fn distributiva_e_comutativa() {
        let a = fp(&[0x11; 32]).multiplicar(&Fp::de_u64(3));
        let b = fp(&[0x22; 32]).multiplicar(&Fp::de_u64(5));
        let c = fp(&[0x33; 32]);
        assert_eq!(a.multiplicar(&b), b.multiplicar(&a));
        assert_eq!(
            a.multiplicar(&b.somar(&c)),
            a.multiplicar(&b).somar(&a.multiplicar(&c))
        );
        assert_eq!(a.somar(&b).subtrair(&b), a);
    }

    #[test]
    fn raiz_quadrada_casa_com_o_quadrado() {
        for v in 1..20u64 {
            let x = Fp::de_u64(v);
            let y = x.quadrado();
            let r = y
                .raiz()
                .expect("todo quadrado tem raiz em corpo primo p≡3 mod 4");
            assert_eq!(r.quadrado(), y);
        }
        // Um não-resíduo quadrático conhecido em secp256k1: p ≡ 7 (mod 12),
        // então 3 não tem raiz (2 tem, porque p ≡ 7 (mod 8)).
        assert!(Fp::de_u64(3).raiz().is_none());
    }

    #[test]
    fn escalar_reduz_e_ordem_fecha() {
        let mut n_bytes = [0u8; 32];
        for i in 0..4 {
            n_bytes[(3 - i) * 8..(4 - i) * 8].copy_from_slice(&N[i].to_be_bytes());
        }
        // n reduz a zero.
        assert!(Fn::de_bytes(&n_bytes).is_none());
        let zero = Fn::de_bytes_reduzindo(&n_bytes);
        assert!(zero.e_zero());

        // n + 1 reduz a 1.
        let mut n_mais_1 = n_bytes;
        n_mais_1[31] += 1;
        assert_eq!(Fn::de_bytes_reduzindo(&n_mais_1), Fn::UM);

        // n − 1 fica n − 1; 2^256 − 1 reduz a 2^256 − 1 − n.
        let mut n_menos_1 = n_bytes;
        n_menos_1[31] -= 1;
        let esperado = Fn::de_bytes(&n_menos_1).unwrap();
        assert_eq!(Fn::de_bytes_reduzindo(&n_menos_1), esperado);
        // (2^256 − 1) − n = 0x14551231950b75fc4402da1732fc9bebe.
        let mut esperado_ff = [0u8; 32];
        esperado_ff[15] = 1;
        esperado_ff[16..]
            .copy_from_slice(&0x4551_2319_50b7_5fc4_402d_a173_2fc9_bebe_u128.to_be_bytes());
        assert_eq!(
            Fn::de_bytes_reduzindo(&[0xff; 32]),
            Fn::de_bytes(&esperado_ff).unwrap()
        );

        let a = Fn::de_u64(12345);
        assert_eq!(a.inverter().unwrap().multiplicar(&a), Fn::UM);
        assert_eq!(a.somar(&a.negar()), Fn::ZERO);
    }

    /// (n − 1) / 2 derivado de `N`, e não copiado da constante sob teste.
    fn metade_de_n() -> [u64; 4] {
        // n é ímpar, então (n − 1) / 2 == n >> 1.
        let mut metade = [0u64; 4];
        for i in 0..4 {
            let proximo = if i + 1 < 4 { N[i + 1] & 1 } else { 0 };
            metade[i] = (N[i] >> 1) | (proximo << 63);
        }
        metade
    }

    fn fn_de_limbos(limbos: [u64; 4]) -> Fn {
        let mut b = [0u8; 32];
        for i in 0..4 {
            b[(3 - i) * 8..(4 - i) * 8].copy_from_slice(&limbos[i].to_be_bytes());
        }
        Fn::de_bytes(&b).expect("escalar canônico")
    }

    #[test]
    fn metade_de_n_marca_alto_e_baixo() {
        let derivada = metade_de_n();
        assert_eq!(METADE_N, derivada, "METADE_N tem de ser (n − 1) / 2");
        assert!(!Fn::de_u64(1).e_alto());
        assert!(!Fn::de_u64(0).e_alto());
        let metade = fn_de_limbos(derivada);
        assert!(!metade.e_alto());
        assert_eq!(metade.normalizar_baixo(), metade);
        let acima = metade.somar(&Fn::UM);
        assert!(acima.e_alto());
        assert_eq!(acima.normalizar_baixo(), metade);
    }

    #[test]
    fn negacao_condicional_e_cmov() {
        let mut f = Fp::de_u64(7);
        f.zerar();
        assert!(f.e_zero());
        let a = Fn::de_u64(7);
        assert_eq!(a.negar_condicional(false), a);
        assert_eq!(a.negar_condicional(true), a.negar());
        assert_eq!(Fn::ZERO.negar_condicional(true), Fn::ZERO);
        let mut b = Fn::de_u64(9);
        b.cmov(&a, false);
        assert_eq!(b, Fn::de_u64(9));
        b.cmov(&a, true);
        assert_eq!(b, a);
        let mut z = a;
        z.zerar();
        assert!(z.e_zero());
    }
}
