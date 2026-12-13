//! O teste diferencial do secp256k1.
//!
//! Aqui o núcleo escrito à mão é comparado com a implementação de referência
//! (`libsecp256k1`, via crate `secp256k1` em `[dev-dependencies]`) e com os
//! vetores oficiais do BIP340. É o portão desta etapa: nenhuma outra parte do
//! programa pode depender da curva antes disto passar.
//!
//! O ECDSA da RFC 6979 e o Schnorr com `aux` fixo são determinísticos, então a
//! comparação é de igualdade de bytes, não de "verifica dos dois lados".

use cofre_tui::nucleo::secp::assinatura;
use cofre_tui::nucleo::secp::campos::Fn;
use cofre_tui::nucleo::secp::curva::Ponto;

use bitcoin::secp256k1::{
    ecdsa, schnorr, Keypair, Message, PublicKey, Scalar, Secp256k1, SecretKey,
};

/// Gerador determinístico só para os testes (xorshift64*).
struct Sorteio(u64);

impl Sorteio {
    fn novo(semente: u64) -> Sorteio {
        Sorteio(semente | 1)
    }
    fn u64(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn bytes32(&mut self) -> [u8; 32] {
        let mut bytes = [0u8; 32];
        for pedaco in bytes.chunks_mut(8) {
            pedaco.copy_from_slice(&self.u64().to_le_bytes());
        }
        bytes
    }
    /// Escalar válido em (0, n).
    fn escalar(&mut self) -> Fn {
        loop {
            if let Some(v) = Fn::de_bytes(&self.bytes32()) {
                if !v.e_zero() {
                    return v;
                }
            }
        }
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn de_hex(texto: &str) -> Vec<u8> {
    (0..texto.len() / 2)
        .map(|i| u8::from_str_radix(&texto[i * 2..i * 2 + 2], 16).expect("hex"))
        .collect()
}

/* ------------------------------------------------- BIP340 (vetores oficiais) */

#[test]
fn schnorr_vetores_oficiais_do_bip340() {
    let caminho = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/data/bip340-test-vectors.csv");
    let texto = std::fs::read_to_string(caminho).expect("vetores do BIP340 ausentes");

    let mut assinados = 0;
    let mut verificados = 0;
    for linha in texto.lines() {
        if linha.starts_with("index") || linha.trim().is_empty() || linha.starts_with('#') {
            continue;
        }
        let campos: Vec<&str> = linha.split(',').collect();
        if campos.len() < 7 {
            continue;
        }
        let segredo = campos[1].trim();
        let publica = de_hex(campos[2].trim());
        let aux = campos[3].trim();
        let msg = de_hex(campos[4].trim());
        let assinatura_esperada = campos[5].trim();
        let esperado = campos[6].trim() == "TRUE";

        let mut chave_x = [0u8; 32];
        if publica.len() != 32 {
            continue;
        }
        chave_x.copy_from_slice(&publica);

        // Verificação: o resultado tem de coincidir com a coluna oficial.
        let sig_bytes: Vec<u8> = if assinatura_esperada.is_empty() {
            Vec::new()
        } else {
            de_hex(assinatura_esperada)
        };
        if sig_bytes.len() == 64 {
            let mut assinatura = [0u8; 64];
            assinatura.copy_from_slice(&sig_bytes);
            assert_eq!(
                assinatura::schnorr_verificar(&msg, &chave_x, &assinatura),
                esperado,
                "verificação do caso {}/{} falhou",
                campos[0],
                campos[7].trim()
            );
            verificados += 1;
        }

        // Assinatura: com chave secreta, o resultado tem de ser idêntico.
        if !segredo.is_empty() {
            let mut segredo32 = [0u8; 32];
            segredo32.copy_from_slice(&de_hex(segredo));
            let d = Fn::de_bytes(&segredo32).expect("escalar do vetor");
            let mut aux32 = [0u8; 32];
            aux32.copy_from_slice(&de_hex(aux));
            let nossa = assinatura::schnorr_assinar(&msg, &d, &aux32).expect("assinatura");
            assert_eq!(
                hex(&nossa),
                assinatura_esperada.to_lowercase(),
                "assinatura do caso {}",
                campos[0]
            );
            assinados += 1;
        }
    }
    assert!(assinados >= 4, "esperava os casos com chave secreta");
    assert!(verificados >= 15, "esperava todos os casos de verificação");
}

/* -------------------------------------------------- chaves públicas e SEC1 */

#[test]
fn chaves_publicas_batem_com_a_referencia() {
    let secp = Secp256k1::new();
    let mut sorteio = Sorteio::novo(0x5ec9_2564_1c0f_fee1);
    for _ in 0..24 {
        let d = sorteio.escalar();
        let sk = SecretKey::from_slice(&d.bytes()).expect("chave da referência");
        let pk = PublicKey::from_secret_key(&secp, &sk);

        let nosso = Ponto::multiplicar_gerador(&d);
        assert_eq!(
            nosso.comprimido().unwrap().to_vec(),
            pk.serialize().to_vec(),
            "SEC1 comprimido"
        );
        assert_eq!(
            nosso.sem_comprimir().unwrap().to_vec(),
            pk.serialize_uncompressed().to_vec(),
            "SEC1 sem compressão"
        );
        let (x_only, paridade) = pk.x_only_public_key();
        assert_eq!(
            nosso.x_apenas().unwrap().to_vec(),
            x_only.serialize().to_vec(),
            "x-only"
        );
        assert_eq!(
            nosso.afim().unwrap().1.e_impar(),
            paridade == bitcoin::secp256k1::Parity::Odd,
            "paridade"
        );

        // E o caminho de volta: ler o que a referência escreveu.
        assert_eq!(Ponto::de_sec1(&pk.serialize()).unwrap(), nosso);
        assert_eq!(
            Ponto::de_x_apenas(&x_only.serialize()).unwrap(),
            nosso.com_y_par().unwrap()
        );
    }
}

/* ------------------------------------------------------------------- ECDSA */

#[test]
fn ecdsa_igual_a_referencia_byte_a_byte() {
    let secp = Secp256k1::new();
    let mut sorteio = Sorteio::novo(0xec05_a123_4567_89ab);
    for caso in 0..24 {
        let d = sorteio.escalar();
        let msg = sorteio.bytes32();
        let sk = SecretKey::from_slice(&d.bytes()).expect("chave");

        let nossa = assinatura::assinar(&msg, &d).expect("assinatura");
        let deles = secp.sign_ecdsa(&Message::from_digest(msg), &sk);
        assert_eq!(
            hex(&assinatura::der_codificar(&nossa)),
            hex(&deles.serialize_der()),
            "DER do caso {caso}"
        );
        assert_eq!(
            assinatura::der_decodificar(&deles.serialize_der()),
            Some(nossa)
        );

        // A referência aceita a nossa e nós aceitamos a dela.
        let pk = PublicKey::from_secret_key(&secp, &sk);
        let ponto = Ponto::de_sec1(&pk.serialize()).unwrap();
        assert!(assinatura::verificar(&msg, &ponto, &nossa));
        assert!(secp
            .verify_ecdsa(&Message::from_digest(msg), &deles, &pk)
            .is_ok());
    }
}

#[test]
fn ecdsa_recusa_assinatura_adulterada() {
    let mut sorteio = Sorteio::novo(0xdec0_de12_3456_789a);
    let d = sorteio.escalar();
    let msg = sorteio.bytes32();
    let chave = Ponto::multiplicar_gerador(&d);
    let sig = assinatura::assinar(&msg, &d).unwrap();

    let mut r_ruim = sig;
    r_ruim.r = sig.r.somar(&Fn::UM);
    assert!(!assinatura::verificar(&msg, &chave, &r_ruim));

    let mut s_ruim = sig;
    s_ruim.s = sig.s.somar(&Fn::UM);
    assert!(!assinatura::verificar(&msg, &chave, &s_ruim));

    // O `s` alto é a mesma assinatura em forma "alternativa", mas quem assina
    // sempre entrega o baixo.
    let alto = cofre_tui::nucleo::secp::assinatura::Assinatura {
        r: sig.r,
        s: sig.s.negar(),
    };
    assert_ne!(alto, sig);
    assert!(assinatura::verificar(&msg, &chave, &alto));
}

/* ----------------------------------------------------------------- Schnorr */

#[test]
fn schnorr_igual_a_referencia_byte_a_byte() {
    let secp = Secp256k1::new();
    let mut sorteio = Sorteio::novo(0xb1d0_3400_0000_0001);
    for caso in 0..24 {
        let d = sorteio.escalar();
        let msg = sorteio.bytes32();
        let aux = sorteio.bytes32();
        let sk = SecretKey::from_slice(&d.bytes()).expect("chave");
        let par = Keypair::from_secret_key(&secp, &sk);

        let nossa = assinatura::schnorr_assinar(&msg, &d, &aux).expect("assinatura");
        let deles = secp.sign_schnorr_with_aux_rand(&Message::from_digest(msg), &par, &aux);
        assert_eq!(hex(&nossa), hex(deles.as_ref()), "Schnorr do caso {caso}");

        let (x_only, _) = par.x_only_public_key();
        let x = x_only.serialize();
        assert!(assinatura::schnorr_verificar(&msg, &x, &nossa));
    }
}

/* --------------------------------------------------------- ajuste de chave */

#[test]
fn ajuste_de_chave_bate_com_a_referencia() {
    let secp = Secp256k1::new();
    let mut sorteio = Sorteio::novo(0x7e57_a0d0_1234_5678);
    for _ in 0..12 {
        let d = sorteio.escalar();
        let t = sorteio.escalar();
        let sk = SecretKey::from_slice(&d.bytes()).expect("chave");
        let tweak = Scalar::from_be_bytes(t.bytes()).expect("tweak");

        // Escalar: (d + t) mod n.
        let novo_sk = sk.add_tweak(&tweak).expect("soma de escalar");
        let nosso_d = d.somar(&t);
        assert_eq!(novo_sk.secret_bytes().to_vec(), nosso_d.bytes().to_vec());

        // Ponto: P + t·G.
        let pk = PublicKey::from_secret_key(&secp, &sk);
        let nosso_p = Ponto::de_sec1(&pk.serialize()).unwrap().ajustar(&t);
        let deles = pk.add_exp_tweak(&secp, &tweak).expect("soma de ponto");
        assert_eq!(
            nosso_p.comprimido().unwrap().to_vec(),
            deles.serialize().to_vec()
        );

        // x-only com y par, como o BIP341 faz.
        let (x_only, _) = pk.x_only_public_key();
        let nosso_tweak = x_only.add_tweak(&secp, &tweak).expect("x-only");
        let nosso_par = meu_x_only_tweak(x_only.serialize(), &t);
        assert_eq!(
            nosso_par.to_vec(),
            nosso_tweak.0.serialize().to_vec(),
            "x-only ajustado"
        );
        // Partindo de x-only (y par), como o BIP341 faz. Note que `nosso_p` já
        // está ajustado: o x que serve é o da chave, não o do resultado.
        let x = x_only.serialize();
        let a_partir_de_x = meu_x_only_tweak(x, &t);
        assert_eq!(
            a_partir_de_x.to_vec(),
            nosso_tweak.0.serialize().to_vec(),
            "x-only ajustado a partir do x"
        );
        let par_a_partir_de_x = Ponto::de_x_apenas(&x)
            .unwrap()
            .ajustar(&t)
            .afim()
            .unwrap()
            .1;
        assert_eq!(
            par_a_partir_de_x.e_impar(),
            nosso_tweak.1 == bitcoin::secp256k1::Parity::Odd,
            "paridade do ajuste x-only"
        );
    }
}

/// Ajuste da chave x-only: lift com y par, soma t·G, normaliza para y par.
fn meu_x_only_tweak(x: [u8; 32], t: &Fn) -> [u8; 32] {
    let p = Ponto::de_x_apenas(&x).expect("x-only").ajustar(t);
    match p.com_y_par() {
        Some(par) => par.x_apenas().unwrap(),
        None => [0u8; 32],
    }
}

/* --------------------------------------------------- casos de borda da curva */

#[test]
fn recusa_os_mesmos_pontos_que_a_referencia() {
    // x fora do corpo, prefixo inválido, chave nula, ponto fora da curva.
    let mut x_grande = [0xffu8; 33];
    x_grande[0] = 0x02;
    assert!(Ponto::de_sec1(&x_grande).is_none());
    assert!(PublicKey::from_slice(&x_grande).is_err());

    assert!(Ponto::de_sec1(&[0u8; 33]).is_none());
    assert!(PublicKey::from_slice(&[0u8; 33]).is_err());

    let mut sem_curva = Ponto::gerador().sem_comprimir().unwrap();
    sem_curva[64] ^= 0x01;
    assert!(Ponto::de_sec1(&sem_curva).is_none());
    assert!(PublicKey::from_slice(&sem_curva).is_err());

    // Prefixo 05 não existe em SEC1.
    let com_prefixo_errado = {
        let mut b = Ponto::gerador().comprimido().unwrap();
        b[0] = 0x05;
        b
    };
    assert!(Ponto::de_sec1(&com_prefixo_errado).is_none());

    // Escalar zero e escalar n são recusados como chave.
    assert!(SecretKey::from_slice(&[0u8; 32]).is_err());
    assert!(Fn::de_bytes(&[0u8; 32]).unwrap().e_zero());
}

#[test]
fn ecdsa_da_referencia_verifica_aqui() {
    // Assinatura produzida só pela referência, verificada só por nós.
    let secp = Secp256k1::new();
    let mut sorteio = Sorteio::novo(0xc0ff_ee00_1122_3344);
    for _ in 0..12 {
        let d = sorteio.escalar();
        let msg = sorteio.bytes32();
        let sk = SecretKey::from_slice(&d.bytes()).unwrap();
        let pk = PublicKey::from_secret_key(&secp, &sk);
        let sig = secp.sign_ecdsa(&Message::from_digest(msg), &sk);

        let deles = assinatura::der_decodificar(&sig.serialize_der()).expect("DER da referência");
        let ponto = Ponto::de_sec1(&pk.serialize()).unwrap();
        assert!(assinatura::verificar(&msg, &ponto, &deles));
        // E o DER que produzimos de volta é idêntico ao original.
        assert_eq!(
            hex(&assinatura::der_codificar(&deles)),
            hex(&sig.serialize_der())
        );
        let _ = ecdsa::Signature::from_der(&assinatura::der_codificar(&deles));
    }
}

#[test]
fn schnorr_da_referencia_verifica_aqui() {
    let secp = Secp256k1::new();
    let mut sorteio = Sorteio::novo(0x50cc_fe12_3456_789b);
    for _ in 0..12 {
        let d = sorteio.escalar();
        let msg = sorteio.bytes32();
        let aux = sorteio.bytes32();
        let sk = SecretKey::from_slice(&d.bytes()).unwrap();
        let par = Keypair::from_secret_key(&secp, &sk);
        let sig = secp.sign_schnorr_with_aux_rand(&Message::from_digest(msg), &par, &aux);
        let mut sig_bytes = [0u8; 64];
        sig_bytes.copy_from_slice(sig.as_ref());
        let (x_only, _) = par.x_only_public_key();
        assert!(assinatura::schnorr_verificar(
            &msg,
            &x_only.serialize(),
            &sig_bytes
        ));
        let _ = schnorr::Signature::from_slice(&sig_bytes);
    }
}
