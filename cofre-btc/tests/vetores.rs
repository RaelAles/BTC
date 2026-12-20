/* Vetores oficiais dos BIPs contra o núcleo do TUI.

Lê a cópia versionada em `tests/data/official-bip.json` (a mesma de
`test/vectors/official-bip.json`, usada pelo `test/official-bip.test.mjs`):
uma fonte de verdade, dois códigos independentes conferidos contra ela.
Nenhum valor aqui foi calculado por este projeto nem por biblioteca — são os
números publicados nos BIPs 39, 49, 84 e 86. */

use bip39::{Language, Mnemonic};
use bitcoin::base58;
use bitcoin::bip32::{ChildNumber, Xpriv, Xpub};
use bitcoin::hashes::hash160::Hash as Hash160;
use bitcoin::hashes::Hash as _;
use bitcoin::key::{CompressedPublicKey, TapTweak};
use bitcoin::secp256k1::Secp256k1;
use bitcoin::NetworkKind;
use cofre_btc::contas;
use cofre_btc::i18n::IdiomaUi;
use serde_json::Value;
use std::path::PathBuf;

/// Base58Check com o byte de versão trocado (o `contas::com_versao` de antes,
/// agora local para o `src/` ficar sem o `bitcoin`).
fn com_versao(mut bytes: [u8; 78], versao: u32) -> String {
    bytes[0..4].copy_from_slice(&versao.to_be_bytes());
    bitcoin::base58::encode_check(&bytes)
}

/// Endereço da referência, para comparar com o núcleo.
fn endereco(
    kind: &str,
    secp: &Secp256k1<bitcoin::secp256k1::All>,
    pk: &bitcoin::key::CompressedPublicKey,
) -> bitcoin::Address {
    match kind {
        "p2pkh" => bitcoin::Address::p2pkh(pk, bitcoin::NetworkKind::Main),
        "p2wpkh" => bitcoin::Address::p2wpkh(pk, bitcoin::KnownHrp::Mainnet),
        "p2sh-p2wpkh" => bitcoin::Address::p2shwpkh(pk, bitcoin::NetworkKind::Main),
        "p2tr" => bitcoin::Address::p2tr(
            secp,
            pk.0.x_only_public_key().0,
            None,
            bitcoin::KnownHrp::Mainnet,
        ),
        outro => panic!("tipo de endereço desconhecido: {outro}"),
    }
}

fn vetores() -> Value {
    let caminho = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/data/official-bip.json");
    let texto = std::fs::read_to_string(&caminho)
        .unwrap_or_else(|e| panic!("não consegui ler {}: {e}", caminho.display()));
    serde_json::from_str(&texto).expect("official-bip.json inválido")
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn versao(v: &Value, campo: &str) -> u32 {
    u32::from_str_radix(v[campo].as_str().expect("campo de versão"), 16).expect("hex de versão")
}

fn texto<'a>(v: &'a Value, campo: &str) -> &'a str {
    v[campo]
        .as_str()
        .unwrap_or_else(|| panic!("campo {campo} ausente"))
}

fn idioma(nome: &str) -> Language {
    match nome {
        "english" => Language::English,
        "spanish" => Language::Spanish,
        "portuguese" => Language::Portuguese,
        outro => panic!("idioma sem mapeamento no teste: {outro}"),
    }
}

/* "m/84'/0'/0'/0/0" → [84h, 0h, 0h, 0, 0] */
fn caminho(s: &str) -> Vec<ChildNumber> {
    s.trim_start_matches("m/")
        .split('/')
        .filter(|p| !p.is_empty())
        .map(|p| match p.strip_suffix('\'') {
            Some(x) => ChildNumber::from_hardened_idx(x.parse().expect("índice"))
                .expect("índice endurecido"),
            None => ChildNumber::from_normal_idx(p.parse().expect("índice")).expect("índice"),
        })
        .collect()
}

fn secp() -> Secp256k1<bitcoin::secp256k1::All> {
    Secp256k1::new()
}

fn mestre(mnemonic: &Mnemonic, passphrase: &str) -> Xpriv {
    let seed = mnemonic.to_seed(passphrase);
    Xpriv::new_master(NetworkKind::Main, &seed).expect("seed aceita pelo BIP32")
}

fn pk_do_no(no: &Xpriv) -> CompressedPublicKey {
    let secp = secp();
    let xpub = Xpub::from_priv(&secp, no);
    CompressedPublicKey(xpub.public_key)
}

#[test]
fn o_json_oficial_tem_as_quatro_contas_e_os_tres_casos_do_bip39() {
    let v = vetores();
    let ids: Vec<&str> = v["contas"]
        .as_array()
        .expect("seção contas")
        .iter()
        .map(|c| c["id"].as_str().expect("id"))
        .collect();
    assert_eq!(ids, ["bip86", "bip84", "bip49", "bip44"]);
    assert_eq!(v["bip39"].as_array().expect("seção bip39").len(), 3);
    assert!(
        v["fonte"]["transcricao"].is_string(),
        "o JSON registra a fonte"
    );
}

#[test]
fn as_quatro_contas_do_tui_seguem_os_bips() {
    let v = vetores();
    let esperadas = v["contas"].as_array().expect("seção contas");
    assert_eq!(contas::CONTAS.len(), esperadas.len(), "número de contas");
    for esperada in esperadas {
        let id = texto(esperada, "id");
        let conta = contas::CONTAS
            .iter()
            .find(|c| c.id == id)
            .unwrap_or_else(|| panic!("conta {id} ausente"));
        assert_eq!(conta.path, texto(esperada, "path"), "caminho de {id}");
        assert_eq!(conta.kind, texto(esperada, "kind"), "tipo de {id}");
        assert_eq!(
            conta.versao_xprv,
            versao(esperada, "versaoXprv"),
            "versão xprv de {id}"
        );
        assert_eq!(
            conta.versao_xpub,
            versao(esperada, "versaoXpub"),
            "versão xpub de {id}"
        );
    }
}

#[test]
fn bip39_seed_e_chave_mestre() {
    let v = vetores();
    for caso in v["bip39"].as_array().expect("seção bip39") {
        let lang = idioma(texto(caso, "lang"));
        let frase = texto(caso, "mnemonic");
        let mnemonic = Mnemonic::parse_in(lang, frase).expect("frase do vetor");
        let seed = mnemonic.to_seed(texto(caso, "passphrase"));
        assert_eq!(hex(&seed), texto(caso, "seed"), "seed BIP39 de {frase}");
        let m = mestre(&mnemonic, texto(caso, "passphrase"));
        assert_eq!(
            com_versao(m.encode(), 0x0488_ade4),
            texto(caso, "xprv"),
            "xprv mestre de {frase}"
        );
    }
}

/* Confere raiz, conta e endereços de um caso BIP84/BIP86. */
fn conferir_bip(v: &Value, seccao: &str) {
    let caso = &v[seccao];
    let lang = idioma("english");
    let frase = texto(caso, "mnemonic");
    let mnemonic = Mnemonic::parse_in(lang, frase).expect("frase do vetor");
    let m = mestre(&mnemonic, texto(caso, "passphrase"));
    let secp = secp();

    assert_eq!(
        com_versao(m.encode(), versao(caso, "versaoXprv")),
        texto(caso, "raizXprv"),
        "{seccao}: chave mestre"
    );
    let xpub_mestre = Xpub::from_priv(&secp, &m);
    assert_eq!(
        com_versao(xpub_mestre.encode(), versao(caso, "versaoXpub")),
        texto(caso, "raizXpub"),
        "{seccao}: chave pública mestre"
    );

    let conta = m
        .derive_priv(&secp, &caminho(texto(caso, "path")))
        .expect("derivação da conta");
    assert_eq!(
        com_versao(conta.encode(), versao(caso, "versaoXprv")),
        texto(caso, "contaXprv"),
        "{seccao}: xprv da conta"
    );
    let xpub_conta = Xpub::from_priv(&secp, &conta);
    assert_eq!(
        com_versao(xpub_conta.encode(), versao(caso, "versaoXpub")),
        texto(caso, "contaXpub"),
        "{seccao}: xpub da conta"
    );

    let kind = texto(caso, "kind");
    for alvo in caso["enderecos"].as_array().expect("endereços") {
        let completo = format!("{}/{}", texto(caso, "path"), &texto(alvo, "caminho")[2..]);
        let no = m
            .derive_priv(&secp, &caminho(&completo))
            .expect("derivação");
        let pk = pk_do_no(&no);
        let esperado = endereco(kind, &secp, &pk).to_string();
        assert_eq!(
            esperado,
            texto(alvo, "endereco"),
            "{seccao}: endereço {}",
            texto(alvo, "caminho")
        );
        if alvo.get("internalKey").is_some() {
            let xonly = pk.0.x_only_public_key().0;
            assert_eq!(
                hex(&xonly.serialize()),
                texto(alvo, "internalKey"),
                "internal key"
            );
            let (saida, _paridade) = xonly.tap_tweak(&secp, None);
            assert_eq!(
                hex(&saida.to_x_only_public_key().serialize()),
                texto(alvo, "outputKey"),
                "output key do Taproot"
            );
        }
        if alvo.get("scriptPubKey").is_some() {
            let nosso = endereco(kind, &secp, &pk);
            assert_eq!(
                hex(nosso.script_pubkey().as_bytes()),
                texto(alvo, "scriptPubKey"),
                "scriptPubKey"
            );
        }
    }
}

#[test]
fn bip84_conta_e_enderecos() {
    conferir_bip(&vetores(), "bip84");
}

#[test]
fn bip86_conta_enderecos_e_tweak_do_taproot() {
    conferir_bip(&vetores(), "bip86");
}

#[test]
fn bip49_uprv_upub_e_endereco_p2sh_de_testnet() {
    let v = vetores();
    let caso = &v["bip49"];
    let mnemonic = Mnemonic::parse_in(Language::English, texto(caso, "mnemonic")).expect("frase");
    let m = mestre(&mnemonic, texto(caso, "passphrase"));
    let secp = secp();

    assert_eq!(
        com_versao(m.encode(), versao(caso, "versaoXprv")),
        texto(caso, "raizXprv"),
        "bip49: uprv mestre"
    );
    let conta = m
        .derive_priv(&secp, &caminho(texto(caso, "path")))
        .expect("derivação da conta");
    assert_eq!(
        com_versao(conta.encode(), versao(caso, "versaoXprv")),
        texto(caso, "contaXprv"),
        "bip49: uprv da conta"
    );
    let xpub_conta = Xpub::from_priv(&secp, &conta);
    assert_eq!(
        com_versao(xpub_conta.encode(), versao(caso, "versaoXpub")),
        texto(caso, "contaXpub"),
        "bip49: upub da conta"
    );

    let completo = format!(
        "{}/{}",
        texto(caso, "path"),
        &texto(caso, "caminhoFilho")[2..]
    );
    let no = m
        .derive_priv(&secp, &caminho(&completo))
        .expect("derivação");
    let pk = pk_do_no(&no);
    let pub_comprimida = pk.0.serialize();
    assert_eq!(hex(&pub_comprimida), texto(caso, "pub"), "pubkey do filho");

    let keyhash = Hash160::hash(&pub_comprimida).to_byte_array();
    assert_eq!(hex(&keyhash), texto(caso, "keyhash"), "hash160 da pubkey");

    let mut redeem = vec![0x00, 0x14];
    redeem.extend_from_slice(&keyhash);
    assert_eq!(
        hex(&redeem),
        texto(caso, "redeemScript"),
        "script de resgate"
    );

    let hash_redeem = Hash160::hash(&redeem).to_byte_array();
    assert_eq!(
        hex(&hash_redeem),
        texto(caso, "hashDoRedeem"),
        "hash160 do resgate"
    );

    let mut com_prefixo = vec![0xc4];
    com_prefixo.extend_from_slice(&hash_redeem);
    assert_eq!(
        base58::encode_check(&com_prefixo),
        texto(caso, "endereco"),
        "endereço P2SH de testnet"
    );
}

#[test]
fn as_quatro_contas_batem_com_a_referencia() {
    // Cobre as quatro contas (inclusive BIP44, que nenhum BIP publica) e os
    // dois primeiros endereços de cada ramo contra o crate de referência.
    let v = vetores();
    let caso = &v["bip84"];
    let frase = texto(caso, "mnemonic");
    let passphrase = caso["passphrase"].as_str().unwrap_or("");
    let mnemonic = Mnemonic::parse_in(Language::English, frase).expect("frase oficial");
    let seed = mnemonic.to_seed(passphrase);
    let master = Xpriv::new_master(NetworkKind::Main, &seed).expect("mestra");
    let secp = secp();

    let (fingerprint, nossas) =
        contas::derivar_frase_em(frase, passphrase, IdiomaUi::Pt).expect("derivação");
    assert_eq!(
        fingerprint,
        hex(&bitcoin::hashes::hash160::Hash::hash(&pk_do_no(&master).0.serialize())[..4])
            .to_string()
            .split_at(8)
            .0
    );
    assert_eq!(nossas.len(), contas::CONTAS.len());
    for (conta, nossa) in contas::CONTAS.iter().zip(nossas.iter()) {
        assert_eq!(conta.id, nossa.id);
        let node = master
            .derive_priv(&secp, &caminho(conta.path))
            .expect("conta");
        assert_eq!(
            com_versao(node.encode(), conta.versao_xprv),
            nossa.xprv,
            "{} xprv",
            conta.id
        );
        assert_eq!(
            com_versao(Xpub::from_priv(&secp, &node).encode(), conta.versao_xpub),
            nossa.xpub,
            "{} xpub",
            conta.id
        );
        for (ramo, esperado) in [(0u32, &nossa.recebimento), (1, &nossa.troco)] {
            let filho = node
                .derive_priv(
                    &secp,
                    &[
                        ChildNumber::from_normal_idx(ramo).unwrap(),
                        ChildNumber::from_normal_idx(0).unwrap(),
                    ],
                )
                .expect("filho");
            let pk = pk_do_no(&filho);
            assert_eq!(
                endereco(conta.kind, &secp, &pk).to_string(),
                *esperado,
                "{} ramo {ramo}",
                conta.id
            );
        }
    }
}

#[test]
fn entropia_de_rolagens_usa_o_sha256_do_artigo() {
    // SHA-256 da sequência ASCII das faces, com o piso de 100 faces
    // (ceil(256 / log2 6)) antes de virar entropia de 256 bits.
    let minimo = cofre_btc::nucleo::entropia::MINIMO_ROLAGENS;
    let mut rolagens = b"123456".repeat(17);
    rolagens.truncate(minimo);
    let hash = cofre_btc::entropia::de_rolagens(&rolagens).expect("faces válidas");
    let hex: String = hash.iter().map(|b| format!("{b:02x}")).collect();
    assert_eq!(
        hex,
        "e56403e8522ddeae1b44a1e8148b1ba4d3b4c626ccf20980056eedcc7e0c0f35"
    );

    assert!(
        cofre_btc::entropia::de_rolagens(b"123456").is_err(),
        "sequência curta não vira entropia de 256 bits"
    );
    let curtas = vec![b'1'; minimo - 1];
    assert!(
        cofre_btc::entropia::de_rolagens(&curtas).is_err(),
        "uma face abaixo do piso é recusada"
    );

    let mut com_face_invalida = vec![b'1'; minimo];
    com_face_invalida[0] = b'0';
    assert!(
        cofre_btc::entropia::de_rolagens(&com_face_invalida).is_err(),
        "recusa face fora de 1 a 6"
    );
    let mut com_espaco = vec![b'1'; minimo];
    com_espaco[50] = b' ';
    assert!(
        cofre_btc::entropia::de_rolagens(&com_espaco).is_err(),
        "recusa separador: a string tem de ser contínua"
    );
}

#[test]
fn entropia_de_bits_e_de_hex_concordam() {
    // 256 bits vindos de texto e de hex dão a mesma frase e a mesma chave.
    let bits = "1".repeat(256);
    let de_bits = cofre_btc::entropia::de_bits(&bits).expect("256 bits válidos");
    let de_hex = cofre_btc::entropia::de_hex(&"ff".repeat(32)).expect("hex válido");
    assert_eq!(&de_bits[..], &de_hex[..], "mesmos bytes pelas duas rotas");

    assert!(
        cofre_btc::entropia::de_bits("0101").is_err(),
        "recusa menos de 256 bits"
    );
    assert!(
        cofre_btc::entropia::de_bits(&"2".repeat(256)).is_err(),
        "recusa bit diferente de 0 e 1"
    );
    assert!(
        cofre_btc::entropia::de_hex("ff").is_err(),
        "recusa hex curto"
    );
}
