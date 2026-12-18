//! Confronto do núcleo do TUI contra o oráculo externo já versionado em
//! `tests/data/oracle-core.json` (a mesma cópia de `test/vectors/oracle-core.json`).
//!
//! Esse JSON é gerado por `scripts/gen-oracle-vectors.mjs` com bibliotecas de
//! terceiro (`@noble/curves`, `@scure/bip32`, `bitcoinjs-lib`) e vetores
//! oficiais dos BIPs. Nada aqui usa essas bibliotecas: o teste lê os valores
//! esperados e confere o núcleo Rust contra eles, sem CLI. Se o arquivo não
//! existir (cópia isolada de `cofre-btc/`), os testes avisam e são pulados.

use cofre_btc::nucleo::base64::{codificar_hex, decodificar_hex};
use cofre_btc::nucleo::bip32::{self, Xpriv, XPRV, XPUB};
use cofre_btc::nucleo::bip39;
use cofre_btc::nucleo::endereco::{self, Rede, Tipo};
use cofre_btc::nucleo::hash::tagged_hash;
use cofre_btc::nucleo::psbt::Psbt;
use cofre_btc::nucleo::secp::assinatura;
use cofre_btc::nucleo::secp::campos::Fn;
use cofre_btc::nucleo::secp::curva::Ponto;
use cofre_btc::nucleo::sighash;
use cofre_btc::nucleo::tx::Transacao;
use serde_json::Value;
use std::path::PathBuf;

fn oracle() -> Option<Value> {
    let caminho = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/data/oracle-core.json");
    let texto = match std::fs::read_to_string(&caminho) {
        Ok(texto) => texto,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            eprintln!(
                "aviso: {} ausente; teste do oráculo externo pulado",
                caminho.display()
            );
            return None;
        }
        Err(e) => panic!("não foi possível ler {}: {e}", caminho.display()),
    };
    Some(serde_json::from_str(&texto).expect("JSON do oráculo"))
}

fn hex(bytes: &[u8]) -> String {
    codificar_hex(bytes)
}

fn bytes32(valor: &Value) -> [u8; 32] {
    let texto = valor.as_str().expect("hex");
    let bytes = decodificar_hex(texto).expect("hex válido");
    let mut saida = [0u8; 32];
    saida.copy_from_slice(&bytes);
    saida
}

fn bytes(valor: &Value) -> Vec<u8> {
    decodificar_hex(valor.as_str().expect("hex")).expect("hex válido")
}

fn escalar(valor: &Value) -> Fn {
    Fn::de_bytes(&bytes32(valor)).expect("escalar no intervalo")
}

#[test]
fn bip39_e_bip32_batem_com_o_oraculo_externo() {
    let Some(v) = oracle() else {
        return;
    };
    for caso in v["bip39"].as_array().expect("bip39") {
        let seed = bip39::frase_para_seed(
            caso["mnemonic"].as_str().expect("mnemonic"),
            caso["passphrase"].as_str().expect("passphrase"),
        );
        assert_eq!(hex(&seed[..]), caso["seed"].as_str().expect("seed"));
    }
    for caso in v["bip32"].as_array().expect("bip32") {
        let seed = bytes(&caso["seed"]);
        let mestre = Xpriv::mestre(&seed, XPRV).expect("mestra");
        let no = mestre
            .derivar_caminho(caso["path"].as_str().expect("path"))
            .expect("caminho");
        assert_eq!(no.codificar(), caso["xprv"].as_str().expect("xprv"));
        assert_eq!(
            no.publica(XPUB).codificar(),
            caso["xpub"].as_str().expect("xpub")
        );
        let publica = no.publica(XPUB).ponto.comprimido().expect("pública");
        let fp = cofre_btc::nucleo::hash::hash160(&publica);
        assert_eq!(hex(&fp[..4]), caso["fingerprint"].as_str().expect("fp"));
    }
}

#[test]
fn ecdsa_e_schnorr_batem_com_o_oraculo_externo() {
    let Some(v) = oracle() else {
        return;
    };
    for caso in v["ecdsa"].as_array().expect("ecdsa") {
        let d = escalar(&caso["d"]);
        let digest = bytes32(&caso["digest"]);
        let ponto = Ponto::multiplicar_gerador(&d);
        assert_eq!(hex(&ponto.comprimido().unwrap()), caso["pub"]);
        assert_eq!(
            hex(&ponto.sem_comprimir().unwrap()),
            caso["pubUncompressed"]
        );
        let sig = assinatura::assinar(&digest, &d).expect("assinatura");
        assert_eq!(hex(&sig.r.bytes()), caso["r"]);
        assert_eq!(hex(&sig.s.bytes()), caso["s"]);
        assert_eq!(
            hex(&assinatura::der_codificar(&sig)),
            caso["der"].as_str().expect("der")
        );
        assert!(assinatura::verificar(&digest, &ponto, &sig));
    }
    for caso in v["schnorr"].as_array().expect("schnorr") {
        let d = escalar(&caso["d"]);
        let msg = bytes(&caso["msg"]);
        let aux = bytes32(&caso["aux"]);
        let ponto = Ponto::multiplicar_gerador(&d);
        assert_eq!(
            hex(&ponto.x_apenas().unwrap()),
            caso["px"].as_str().expect("px")
        );
        let sig = assinatura::schnorr_assinar(&msg, &d, &aux).expect("schnorr");
        assert_eq!(hex(&sig), caso["sig"]);
        assert!(assinatura::schnorr_verificar(
            &msg,
            &bytes32(&caso["px"]),
            &sig
        ));
    }
}

#[test]
fn taproot_tweak_enderecos_transacao_sighash_e_psbt_batem_com_o_oraculo() {
    let Some(v) = oracle() else {
        return;
    };
    for caso in v["taproot"].as_array().expect("taproot") {
        let x = bytes32(&caso["xonly"]);
        let tweak = Fn::de_bytes(&tagged_hash("TapTweak", &x)).expect("tweak");
        let saida = Ponto::de_x_apenas(&x).expect("x-only").ajustar(&tweak);
        assert_eq!(
            hex(&saida.x_apenas().unwrap()),
            caso["out"].as_str().expect("out")
        );
    }
    for caso in v["tweak"].as_array().expect("tweak") {
        let d = escalar(&caso["d"]);
        let ponto = Ponto::multiplicar_gerador(&d);
        let x = ponto.x_apenas().unwrap();
        let root = bytes(&caso["merkleRoot"]);
        let mut dados = x.to_vec();
        dados.extend_from_slice(&root);
        let tweak = Fn::de_bytes(&tagged_hash("TapTweak", &dados)).expect("tweak");
        let base = if ponto.afim().unwrap().1.e_impar() {
            d.negar()
        } else {
            d
        };
        let out_d = base.somar(&tweak);
        assert_eq!(hex(&out_d.bytes()), caso["outD"]);
        assert_eq!(
            hex(&Ponto::multiplicar_gerador(&out_d).x_apenas().unwrap()),
            caso["outX"]
        );
    }
    for caso in v["address"].as_array().expect("address") {
        let ponto = Ponto::multiplicar_gerador(&escalar(&caso["d"]));
        for (tipo, campo_end, campo_script) in [
            (Tipo::P2pkh, "p2pkh", "p2pkhScript"),
            (Tipo::P2shP2wpkh, "p2sh", "p2shScript"),
            (Tipo::P2wpkh, "p2wpkh", "p2wpkhScript"),
            (Tipo::P2tr, "p2tr", "p2trScript"),
        ] {
            let end = endereco::de_chave(tipo, &ponto, Rede::Principal).expect("endereço");
            assert_eq!(end.texto, caso[campo_end]);
            assert_eq!(hex(&end.script), caso[campo_script]);
        }
    }
    for caso in v["tx"].as_array().expect("tx") {
        let raw = bytes(&caso["hex"]);
        let (tx, consumido) = Transacao::ler(&raw).expect("tx");
        assert_eq!(consumido, raw.len());
        assert_eq!(tx.entradas.len() as u64, caso["inputs"].as_u64().unwrap());
        assert_eq!(tx.saidas.len() as u64, caso["outputs"].as_u64().unwrap());
        assert_eq!(tx.txid_hex(), caso["txid"]);
        assert_eq!(tx.serializar(), raw);
    }
    for caso in v["sighash"].as_array().expect("sighash") {
        let raw = bytes(&caso["tx"]);
        let (tx, _) = Transacao::ler(&raw).expect("tx do sighash");
        let indice = caso["index"].as_u64().unwrap() as usize;
        let hash_type = caso["hashType"].as_u64().unwrap() as u32;
        let obtido = match caso["tipo"].as_str().unwrap() {
            "legacy" => sighash::legado(&tx, indice, &bytes(&caso["scriptCode"]), hash_type),
            "v0" => sighash::segwit_v0(
                &tx,
                indice,
                &bytes(&caso["scriptCode"]),
                caso["amount"].as_u64().expect("amount"),
                hash_type,
            )
            .expect("v0"),
            "taproot" => {
                let prevouts: Vec<(u64, Vec<u8>)> = caso["prevouts"]
                    .as_array()
                    .expect("prevouts")
                    .iter()
                    .map(|p| (p["value"].as_u64().unwrap(), bytes(&p["script"])))
                    .collect();
                sighash::taproot(&tx, indice, &prevouts, hash_type as u8).expect("taproot")
            }
            outro => panic!("tipo de sighash inesperado: {outro}"),
        };
        assert_eq!(hex(&obtido), caso["out"]);
    }
    for caso in v["psbt"].as_array().expect("psbt") {
        let base64 = caso["base64"].as_str().expect("base64");
        let psbt = Psbt::de_texto(base64).expect("PSBT do oráculo");
        assert_eq!(psbt.tx.txid_hex(), caso["txid"]);
        assert_eq!(psbt.entradas.len() as u64, caso["inputs"].as_u64().unwrap());
        assert_eq!(psbt.saidas.len() as u64, caso["outputs"].as_u64().unwrap());
        assert_eq!(psbt.base64(), base64);
    }
    let _ = bip32::decodificar;
}
