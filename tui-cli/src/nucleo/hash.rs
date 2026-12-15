//! Hash e KDF escritos aqui, sem dependência: SHA-256, SHA-512, RIPEMD-160,
//! HMAC-SHA256/512 e PBKDF2-HMAC-SHA512.
//!
//! São as primitivas que o BIP32 (HMAC-SHA512), o BIP39 (PBKDF2), o endereço
//! (SHA-256 + RIPEMD-160), o ECDSA determinístico (HMAC-SHA256) e o Schnorr
//! (hashes com tag) precisam. Nenhuma delas tem estado secreto persistente,
//! mas a mensagem e a chave passam por buffers internos (as palavras do
//! scheduling, o padding, a chave do HMAC e o sal do PBKDF2); esses buffers
//! são sobrescritos com escrita volátil antes de cair, para a entropia e a
//! passphrase não ficarem na pilha.
//!
//! Conferência: vetores oficiais em `tests/hash_vectors.rs` (FIPS 180-4,
//! RFC 4231, RFC 7914, paper do RIPEMD-160) e diferencial contra o
//! `bitcoin_hashes` em `[dev-dependencies]`.

use std::sync::atomic::{compiler_fence, Ordering};

/// Sobrescreve bytes com escrita volátil (o otimizador não elimina a limpeza).
fn apagar(bytes: &mut [u8]) {
    for b in bytes.iter_mut() {
        // SAFETY: `b` é `&mut u8` válido; volátil evita otimização.
        unsafe { std::ptr::write_volatile(b, 0) };
    }
    compiler_fence(Ordering::SeqCst);
}

fn apagar_u32(palavras: &mut [u32]) {
    for p in palavras.iter_mut() {
        // SAFETY: `p` é `&mut u32` válido; volátil evita otimização.
        unsafe { std::ptr::write_volatile(p, 0) };
    }
    compiler_fence(Ordering::SeqCst);
}

fn apagar_u64(palavras: &mut [u64]) {
    for p in palavras.iter_mut() {
        // SAFETY: `p` é `&mut u64` válido; volátil evita otimização.
        unsafe { std::ptr::write_volatile(p, 0) };
    }
    compiler_fence(Ordering::SeqCst);
}

/* ------------------------------------------------------------- SHA-256 */

const K256: [u32; 64] = [
    0x428a_2f98,
    0x7137_4491,
    0xb5c0_fbcf,
    0xe9b5_dba5,
    0x3956_c25b,
    0x59f1_11f1,
    0x923f_82a4,
    0xab1c_5ed5,
    0xd807_aa98,
    0x1283_5b01,
    0x2431_85be,
    0x550c_7dc3,
    0x72be_5d74,
    0x80de_b1fe,
    0x9bdc_06a7,
    0xc19b_f174,
    0xe49b_69c1,
    0xefbe_4786,
    0x0fc1_9dc6,
    0x240c_a1cc,
    0x2de9_2c6f,
    0x4a74_84aa,
    0x5cb0_a9dc,
    0x76f9_88da,
    0x983e_5152,
    0xa831_c66d,
    0xb003_27c8,
    0xbf59_7fc7,
    0xc6e0_0bf3,
    0xd5a7_9147,
    0x06ca_6351,
    0x1429_2967,
    0x27b7_0a85,
    0x2e1b_2138,
    0x4d2c_6dfc,
    0x5338_0d13,
    0x650a_7354,
    0x766a_0abb,
    0x81c2_c92e,
    0x9272_2c85,
    0xa2bf_e8a1,
    0xa81a_664b,
    0xc24b_8b70,
    0xc76c_51a3,
    0xd192_e819,
    0xd699_0624,
    0xf40e_3585,
    0x106a_a070,
    0x19a4_c116,
    0x1e37_6c08,
    0x2748_774c,
    0x34b0_bcb5,
    0x391c_0cb3,
    0x4ed8_aa4a,
    0x5b9c_ca4f,
    0x682e_6ff3,
    0x748f_82ee,
    0x78a5_636f,
    0x84c8_7814,
    0x8cc7_0208,
    0x90be_fffa,
    0xa450_6ceb,
    0xbef9_a3f7,
    0xc671_78f2,
];

const H256: [u32; 8] = [
    0x6a09_e667,
    0xbb67_ae85,
    0x3c6e_f372,
    0xa54f_f53a,
    0x510e_527f,
    0x9b05_688c,
    0x1f83_d9ab,
    0x5be0_cd19,
];

/// Núcleo do SHA-256 sobre um bloco já completo (64 bytes), sem padding.
fn sha256_bloco(estado: &mut [u32; 8], bloco: &[u8]) {
    let mut w = [0u32; 64];
    for i in 0..16 {
        w[i] = u32::from_be_bytes([
            bloco[i * 4],
            bloco[i * 4 + 1],
            bloco[i * 4 + 2],
            bloco[i * 4 + 3],
        ]);
    }
    for i in 16..64 {
        let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
        let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
        w[i] = w[i - 16]
            .wrapping_add(s0)
            .wrapping_add(w[i - 7])
            .wrapping_add(s1);
    }
    let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = *estado;
    for i in 0..64 {
        let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
        let ch = (e & f) ^ (!e & g);
        let t1 = h
            .wrapping_add(s1)
            .wrapping_add(ch)
            .wrapping_add(K256[i])
            .wrapping_add(w[i]);
        let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
        let maj = (a & b) ^ (a & c) ^ (b & c);
        let t2 = s0.wrapping_add(maj);
        h = g;
        g = f;
        f = e;
        e = d.wrapping_add(t1);
        d = c;
        c = b;
        b = a;
        a = t1.wrapping_add(t2);
    }
    for (alvo, valor) in estado.iter_mut().zip([a, b, c, d, e, f, g, h]) {
        *alvo = alvo.wrapping_add(valor);
    }
    apagar_u32(&mut w);
}

/// SHA-256 de uma mensagem qualquer (padding e finalização corretos).
pub fn sha256(msg: &[u8]) -> [u8; 32] {
    let mut estado = H256;
    let (blocos, resto) = msg.as_chunks::<64>();
    for bloco in blocos {
        sha256_bloco(&mut estado, bloco);
    }
    let mut final_ = [0u8; 128];
    final_[..resto.len()].copy_from_slice(resto);
    final_[resto.len()] = 0x80;
    let usado = if resto.len() < 56 { 64 } else { 128 };
    let bits = (msg.len() as u64).wrapping_mul(8);
    final_[usado - 8..usado].copy_from_slice(&bits.to_be_bytes());
    for bloco in final_[..usado].as_chunks::<64>().0 {
        sha256_bloco(&mut estado, bloco);
    }
    let mut saida = [0u8; 32];
    for (i, palavra) in estado.iter().enumerate() {
        saida[i * 4..i * 4 + 4].copy_from_slice(&palavra.to_be_bytes());
    }
    apagar(&mut final_);
    apagar_u32(&mut estado);
    saida
}

/* ------------------------------------------------------------- SHA-512 */

const K512: [u64; 80] = [
    0x428a_2f98_d728_ae22,
    0x7137_4491_23ef_65cd,
    0xb5c0_fbcf_ec4d_3b2f,
    0xe9b5_dba5_8189_dbbc,
    0x3956_c25b_f348_b538,
    0x59f1_11f1_b605_d019,
    0x923f_82a4_af19_4f9b,
    0xab1c_5ed5_da6d_8118,
    0xd807_aa98_a303_0242,
    0x1283_5b01_4570_6fbe,
    0x2431_85be_4ee4_b28c,
    0x550c_7dc3_d5ff_b4e2,
    0x72be_5d74_f27b_896f,
    0x80de_b1fe_3b16_96b1,
    0x9bdc_06a7_25c7_1235,
    0xc19b_f174_cf69_2694,
    0xe49b_69c1_9ef1_4ad2,
    0xefbe_4786_384f_25e3,
    0x0fc1_9dc6_8b8c_d5b5,
    0x240c_a1cc_77ac_9c65,
    0x2de9_2c6f_592b_0275,
    0x4a74_84aa_6ea6_e483,
    0x5cb0_a9dc_bd41_fbd4,
    0x76f9_88da_8311_53b5,
    0x983e_5152_ee66_dfab,
    0xa831_c66d_2db4_3210,
    0xb003_27c8_98fb_213f,
    0xbf59_7fc7_beef_0ee4,
    0xc6e0_0bf3_3da8_8fc2,
    0xd5a7_9147_930a_a725,
    0x06ca_6351_e003_826f,
    0x1429_2967_0a0e_6e70,
    0x27b7_0a85_46d2_2ffc,
    0x2e1b_2138_5c26_c926,
    0x4d2c_6dfc_5ac4_2aed,
    0x5338_0d13_9d95_b3df,
    0x650a_7354_8baf_63de,
    0x766a_0abb_3c77_b2a8,
    0x81c2_c92e_47ed_aee6,
    0x9272_2c85_1482_353b,
    0xa2bf_e8a1_4cf1_0364,
    0xa81a_664b_bc42_3001,
    0xc24b_8b70_d0f8_9791,
    0xc76c_51a3_0654_be30,
    0xd192_e819_d6ef_5218,
    0xd699_0624_5565_a910,
    0xf40e_3585_5771_202a,
    0x106a_a070_32bb_d1b8,
    0x19a4_c116_b8d2_d0c8,
    0x1e37_6c08_5141_ab53,
    0x2748_774c_df8e_eb99,
    0x34b0_bcb5_e19b_48a8,
    0x391c_0cb3_c5c9_5a63,
    0x4ed8_aa4a_e341_8acb,
    0x5b9c_ca4f_7763_e373,
    0x682e_6ff3_d6b2_b8a3,
    0x748f_82ee_5def_b2fc,
    0x78a5_636f_4317_2f60,
    0x84c8_7814_a1f0_ab72,
    0x8cc7_0208_1a64_39ec,
    0x90be_fffa_2363_1e28,
    0xa450_6ceb_de82_bde9,
    0xbef9_a3f7_b2c6_7915,
    0xc671_78f2_e372_532b,
    0xca27_3ece_ea26_619c,
    0xd186_b8c7_21c0_c207,
    0xeada_7dd6_cde0_eb1e,
    0xf57d_4f7f_ee6e_d178,
    0x06f0_67aa_7217_6fba,
    0x0a63_7dc5_a2c8_98a6,
    0x113f_9804_bef9_0dae,
    0x1b71_0b35_131c_471b,
    0x28db_77f5_2304_7d84,
    0x32ca_ab7b_40c7_2493,
    0x3c9e_be0a_15c9_bebc,
    0x431d_67c4_9c10_0d4c,
    0x4cc5_d4be_cb3e_42b6,
    0x597f_299c_fc65_7e2a,
    0x5fcb_6fab_3ad6_faec,
    0x6c44_198c_4a47_5817,
];

const H512: [u64; 8] = [
    0x6a09_e667_f3bc_c908,
    0xbb67_ae85_84ca_a73b,
    0x3c6e_f372_fe94_f82b,
    0xa54f_f53a_5f1d_36f1,
    0x510e_527f_ade6_82d1,
    0x9b05_688c_2b3e_6c1f,
    0x1f83_d9ab_fb41_bd6b,
    0x5be0_cd19_137e_2179,
];

fn sha512_bloco(estado: &mut [u64; 8], bloco: &[u8]) {
    let mut w = [0u64; 80];
    for i in 0..16 {
        let mut byte = [0u8; 8];
        byte.copy_from_slice(&bloco[i * 8..i * 8 + 8]);
        w[i] = u64::from_be_bytes(byte);
    }
    for i in 16..80 {
        let s0 = w[i - 15].rotate_right(1) ^ w[i - 15].rotate_right(8) ^ (w[i - 15] >> 7);
        let s1 = w[i - 2].rotate_right(19) ^ w[i - 2].rotate_right(61) ^ (w[i - 2] >> 6);
        w[i] = w[i - 16]
            .wrapping_add(s0)
            .wrapping_add(w[i - 7])
            .wrapping_add(s1);
    }
    let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = *estado;
    for i in 0..80 {
        let s1 = e.rotate_right(14) ^ e.rotate_right(18) ^ e.rotate_right(41);
        let ch = (e & f) ^ (!e & g);
        let t1 = h
            .wrapping_add(s1)
            .wrapping_add(ch)
            .wrapping_add(K512[i])
            .wrapping_add(w[i]);
        let s0 = a.rotate_right(28) ^ a.rotate_right(34) ^ a.rotate_right(39);
        let maj = (a & b) ^ (a & c) ^ (b & c);
        let t2 = s0.wrapping_add(maj);
        h = g;
        g = f;
        f = e;
        e = d.wrapping_add(t1);
        d = c;
        c = b;
        b = a;
        a = t1.wrapping_add(t2);
    }
    for (alvo, valor) in estado.iter_mut().zip([a, b, c, d, e, f, g, h]) {
        *alvo = alvo.wrapping_add(valor);
    }
    apagar_u64(&mut w);
}

/// SHA-512 de uma mensagem qualquer.
pub fn sha512(msg: &[u8]) -> [u8; 64] {
    let mut estado = H512;
    let (blocos, resto) = msg.as_chunks::<128>();
    for bloco in blocos {
        sha512_bloco(&mut estado, bloco);
    }
    let mut final_ = [0u8; 256];
    final_[..resto.len()].copy_from_slice(resto);
    final_[resto.len()] = 0x80;
    let usado = if resto.len() < 112 { 128 } else { 256 };
    let bits = (msg.len() as u128) * 8;
    final_[usado - 16..usado].copy_from_slice(&bits.to_be_bytes());
    for bloco in final_[..usado].as_chunks::<128>().0 {
        sha512_bloco(&mut estado, bloco);
    }
    let mut saida = [0u8; 64];
    for (i, palavra) in estado.iter().enumerate() {
        saida[i * 8..i * 8 + 8].copy_from_slice(&palavra.to_be_bytes());
    }
    apagar(&mut final_);
    apagar_u64(&mut estado);
    saida
}

/* --------------------------------------------------------- RIPEMD-160 */

const R160: [usize; 80] = [
    0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 7, 4, 13, 1, 10, 6, 15, 3, 12, 0, 9, 5,
    2, 14, 11, 8, 3, 10, 14, 4, 9, 15, 8, 1, 2, 7, 0, 6, 13, 11, 5, 12, 1, 9, 11, 10, 0, 8, 12, 4,
    13, 3, 7, 15, 14, 5, 6, 2, 4, 0, 5, 9, 7, 12, 2, 10, 14, 1, 3, 8, 11, 6, 15, 13,
];

const RP160: [usize; 80] = [
    5, 14, 7, 0, 9, 2, 11, 4, 13, 6, 15, 8, 1, 10, 3, 12, 6, 11, 3, 7, 0, 13, 5, 10, 14, 15, 8, 12,
    4, 9, 1, 2, 15, 5, 1, 3, 7, 14, 6, 9, 11, 8, 12, 2, 10, 0, 4, 13, 8, 6, 4, 1, 3, 11, 15, 0, 5,
    12, 2, 13, 9, 7, 10, 14, 12, 15, 10, 4, 1, 5, 8, 7, 6, 2, 13, 14, 0, 3, 9, 11,
];

const S160: [u32; 80] = [
    11, 14, 15, 12, 5, 8, 7, 9, 11, 13, 14, 15, 6, 7, 9, 8, 7, 6, 8, 13, 11, 9, 7, 15, 7, 12, 15,
    9, 11, 7, 13, 12, 11, 13, 6, 7, 14, 9, 13, 15, 14, 8, 13, 6, 5, 12, 7, 5, 11, 12, 14, 15, 14,
    15, 9, 8, 9, 14, 5, 6, 8, 6, 5, 12, 9, 15, 5, 11, 6, 8, 13, 12, 5, 12, 13, 14, 11, 8, 5, 6,
];

const SP160: [u32; 80] = [
    8, 9, 9, 11, 13, 15, 15, 5, 7, 7, 8, 11, 14, 14, 12, 6, 9, 13, 15, 7, 12, 8, 9, 11, 7, 7, 12,
    7, 6, 15, 13, 11, 9, 7, 15, 11, 8, 6, 6, 14, 12, 13, 5, 14, 13, 13, 7, 5, 15, 5, 8, 11, 14, 14,
    6, 14, 6, 9, 12, 9, 12, 5, 15, 8, 8, 5, 12, 9, 12, 5, 14, 6, 8, 13, 6, 5, 15, 13, 11, 11,
];

const K160: [u32; 5] = [
    0x0000_0000,
    0x5a82_7999,
    0x6ed9_eba1,
    0x8f1b_bcdc,
    0xa953_fd4e,
];
const KP160: [u32; 5] = [
    0x50a2_8be6,
    0x5c4d_d124,
    0x6d70_3ef3,
    0x7a6d_76e9,
    0x0000_0000,
];

const H160: [u32; 5] = [
    0x6745_2301,
    0xefcd_ab89,
    0x98ba_dcfe,
    0x1032_5476,
    0xc3d2_e1f0,
];

fn f160(j: usize, x: u32, y: u32, z: u32) -> u32 {
    match j / 16 {
        0 => x ^ y ^ z,
        1 => (x & y) | (!x & z),
        2 => (x | !y) ^ z,
        3 => (x & z) | (y & !z),
        _ => x ^ (y | !z),
    }
}

fn ripemd160_bloco(estado: &mut [u32; 5], bloco: &[u8]) {
    let mut x = [0u32; 16];
    for i in 0..16 {
        x[i] = u32::from_le_bytes([
            bloco[i * 4],
            bloco[i * 4 + 1],
            bloco[i * 4 + 2],
            bloco[i * 4 + 3],
        ]);
    }
    let (mut al, mut bl, mut cl, mut dl, mut el) =
        (estado[0], estado[1], estado[2], estado[3], estado[4]);
    let (mut ar, mut br, mut cr, mut dr, mut er) =
        (estado[0], estado[1], estado[2], estado[3], estado[4]);
    for j in 0..80 {
        let t = al
            .wrapping_add(f160(j, bl, cl, dl))
            .wrapping_add(x[R160[j]])
            .wrapping_add(K160[j / 16])
            .rotate_left(S160[j])
            .wrapping_add(el);
        al = el;
        el = dl;
        dl = cl.rotate_left(10);
        cl = bl;
        bl = t;

        let t = ar
            .wrapping_add(f160(79 - j, br, cr, dr))
            .wrapping_add(x[RP160[j]])
            .wrapping_add(KP160[j / 16])
            .rotate_left(SP160[j])
            .wrapping_add(er);
        ar = er;
        er = dr;
        dr = cr.rotate_left(10);
        cr = br;
        br = t;
    }
    let t = estado[1].wrapping_add(cl).wrapping_add(dr);
    estado[1] = estado[2].wrapping_add(dl).wrapping_add(er);
    estado[2] = estado[3].wrapping_add(el).wrapping_add(ar);
    estado[3] = estado[4].wrapping_add(al).wrapping_add(br);
    estado[4] = estado[0].wrapping_add(bl).wrapping_add(cr);
    estado[0] = t;
    apagar_u32(&mut x);
}

/// RIPEMD-160 de uma mensagem qualquer.
pub fn ripemd160(msg: &[u8]) -> [u8; 20] {
    let mut estado = H160;
    let (blocos, resto) = msg.as_chunks::<64>();
    for bloco in blocos {
        ripemd160_bloco(&mut estado, bloco);
    }
    let mut final_ = [0u8; 128];
    final_[..resto.len()].copy_from_slice(resto);
    final_[resto.len()] = 0x80;
    let usado = if resto.len() < 56 { 64 } else { 128 };
    let bits = (msg.len() as u64).wrapping_mul(8);
    final_[usado - 8..usado].copy_from_slice(&bits.to_le_bytes());
    for bloco in final_[..usado].as_chunks::<64>().0 {
        ripemd160_bloco(&mut estado, bloco);
    }
    let mut saida = [0u8; 20];
    for (i, palavra) in estado.iter().enumerate() {
        saida[i * 4..i * 4 + 4].copy_from_slice(&palavra.to_le_bytes());
    }
    apagar(&mut final_);
    apagar_u32(&mut estado);
    saida
}

/// Hash com tag (BIP340): SHA-256(SHA-256(tag) || SHA-256(tag) || msg).
pub fn tagged_hash(tag: &str, msg: &[u8]) -> [u8; 32] {
    let mut marca = sha256(tag.as_bytes());
    let mut dados = Vec::with_capacity(64 + msg.len());
    dados.extend_from_slice(&marca);
    dados.extend_from_slice(&marca);
    dados.extend_from_slice(msg);
    let saida = sha256(&dados);
    apagar(&mut dados);
    apagar(&mut marca);
    saida
}

/// HASH160 = RIPEMD-160(SHA-256(x)), o identificador de chave do Bitcoin.
pub fn hash160(msg: &[u8]) -> [u8; 20] {
    let mut primeiro = sha256(msg);
    let saida = ripemd160(&primeiro);
    apagar(&mut primeiro);
    saida
}

/* ---------------------------------------------------------------- HMAC */

/// HMAC genérico sobre um hash de bloco `B` e saída `L`.
fn hmac<const B: usize, const L: usize>(
    chave: &[u8],
    msg: &[u8],
    hash: fn(&[u8]) -> [u8; L],
) -> [u8; L] {
    let mut k = [0u8; 128];
    let bloco = &mut k[..B];
    if chave.len() > B {
        let mut resumo = hash(chave);
        bloco[..L].copy_from_slice(&resumo);
        apagar(&mut resumo);
    } else {
        bloco[..chave.len()].copy_from_slice(chave);
    }
    let mut interno = Vec::with_capacity(B + msg.len());
    let mut externo = Vec::with_capacity(B + L);
    interno.extend(bloco.iter().map(|b| b ^ 0x36));
    interno.extend_from_slice(msg);
    let mut digerido = hash(&interno);
    externo.extend(bloco.iter().map(|b| b ^ 0x5c));
    externo.extend_from_slice(&digerido);
    let saida = hash(&externo);
    apagar(&mut k);
    apagar(&mut interno);
    apagar(&mut externo);
    apagar(&mut digerido);
    saida
}

/// HMAC-SHA256 (bloco de 64, saída de 32).
pub fn hmac_sha256(chave: &[u8], msg: &[u8]) -> [u8; 32] {
    hmac::<64, 32>(chave, msg, sha256)
}

/// HMAC-SHA512 (bloco de 128, saída de 64) — o que o BIP32 usa.
pub fn hmac_sha512(chave: &[u8], msg: &[u8]) -> [u8; 64] {
    hmac::<128, 64>(chave, msg, sha512)
}

/* -------------------------------------------------------------- PBKDF2 */

/// PBKDF2-HMAC-SHA512 (RFC 8018), saída de tamanho arbitrário — o KDF do
/// BIP39, com 2 048 iterações e sal "mnemonic" + passphrase.
pub fn pbkdf2_hmac_sha512(senha: &[u8], sal: &[u8], iteracoes: u32, saida: &mut [u8]) {
    let mut bloco_sal = sal.to_vec();
    bloco_sal.extend_from_slice(&[0u8; 4]);
    for (indice, pedaco) in saida.chunks_mut(64).enumerate() {
        let indice = indice as u32 + 1;
        let fim = bloco_sal.len();
        bloco_sal[fim - 4..].copy_from_slice(&indice.to_be_bytes());
        let mut u = hmac_sha512(senha, &bloco_sal);
        let mut acumulado = u;
        for _ in 1..iteracoes {
            u = hmac_sha512(senha, &u);
            for (a, b) in acumulado.iter_mut().zip(u.iter()) {
                *a ^= b;
            }
        }
        pedaco.copy_from_slice(&acumulado[..pedaco.len()]);
        apagar(&mut u);
        apagar(&mut acumulado);
    }
    apagar(&mut bloco_sal);
}
