//! BIP39, BIP32 e endereços: as fontes oficiais e a comparação com as
//! bibliotecas de referência.
//!
//! Três camadas em cada seção: (1) o dado oficial (arquivo do `bitcoin/bips`
//! com sha256 fixado, ou o JSON de vetores que o projeto já mantém), (2) o
//! nosso núcleo, (3) o crate de referência em `[dev-dependencies]`, que nunca
//! entra no binário.

use cofre_btc_tui::nucleo::bip32::{self, ChaveEstendida, Xpriv, XPRV, XPUB};
use cofre_btc_tui::nucleo::bip39::{self, Idioma, IDIOMAS};
use cofre_btc_tui::nucleo::endereco::{self, Rede, Tipo};
use cofre_btc_tui::nucleo::nfkd::nfkd;
use cofre_btc_tui::nucleo::secp::campos::Fn;
use cofre_btc_tui::nucleo::secp::curva::Ponto;

use serde_json::Value;
use std::path::PathBuf;

fn raiz() -> PathBuf {
    let mut caminho = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    caminho.pop();
    caminho
}

fn json(relativo: &str) -> Value {
    let caminho = raiz().join(relativo);
    let texto = std::fs::read_to_string(&caminho)
        .unwrap_or_else(|e| panic!("não consegui ler {}: {e}", caminho.display()));
    serde_json::from_str(&texto).expect("JSON inválido")
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn de_hex(texto: &str) -> Vec<u8> {
    (0..texto.len() / 2)
        .map(|i| u8::from_str_radix(&texto[i * 2..i * 2 + 2], 16).expect("hex"))
        .collect()
}

/* ------------------------------------------------- listas oficiais do BIP39 */

#[test]
fn as_dez_listas_sao_as_do_bips() {
    // sha256 das cópias em tests/data/bip39, transcritas de
    // github.com/bitcoin/bips/tree/master/bip-0039.
    let esperados: &[(&str, &str)] = &[
        (
            "english",
            "2f5eed53a4727b4bf8880d8f3f199efc90e58503646d9ff8eff3a2ed3b24dbda",
        ),
        (
            "spanish",
            "46846a5a0139d1e3cb77293e521c2865f7bcdb82c44e8d0a06a2cd0ecba48c0b",
        ),
        (
            "french",
            "ebc3959ab7801a1df6bac4fa7d970652f1df76b683cd2f4003c941c63d517e59",
        ),
        (
            "italian",
            "d392c49fdb700a24cd1fceb237c1f65dcc128f6b34a8aacb58b59384b5c648c2",
        ),
        (
            "czech",
            "7e80e161c3e93d9554c2efb78d4e3cebf8fc727e9c52e03b83b94406bdcc95fc",
        ),
        (
            "portuguese",
            "2685e9c194c82ae67e10ba59d9ea5345a23dc093e92276fc5361f6667d79cd3f",
        ),
        (
            "japanese",
            "2eed0aef492291e061633d7ad8117f1a2b03eb80a29d0e4e3117ac2528d05ffd",
        ),
        (
            "korean",
            "9e95f86c167de88f450f0aaf89e87f6624a57f973c67b516e338e8e8b8897f60",
        ),
        (
            "chinese_simplified",
            "5c5942792bd8340cb8b27cd592f1015edf56a8c5b26276ee18a482428e7c5726",
        ),
        (
            "chinese_traditional",
            "417b26b3d8500a4ae3d59717d7011952db6fc2fb84b807f3f94ac734e89c1b5f",
        ),
    ];
    use bitcoin::hashes::{sha256, Hash as _};
    for (nome, esperado) in esperados {
        let caminho = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/data/bip39")
            .join(format!("{nome}.txt"));
        let bytes = std::fs::read(&caminho).expect("lista do BIP39 ausente");
        assert_eq!(
            sha256::Hash::hash(&bytes).to_string(),
            *esperado,
            "a lista {nome} mudou"
        );
    }
}

/* -------------------------------------------------- BIP39: vetores oficiais */

#[test]
fn bip39_vetores_do_projeto() {
    let vetores = json("test/vectors/official-bip.json");
    let casos = vetores["bip39"]
        .as_array()
        .expect("lista de vetores do BIP39");
    assert!(casos.len() >= 3);
    for caso in casos {
        let idioma = Idioma::de_nome(caso["lang"].as_str().expect("lang")).expect("idioma");
        let entropia = de_hex(caso["entropia"].as_str().expect("entropia"));
        let frase = caso["mnemonic"].as_str().expect("mnemonic");
        let senha = caso["passphrase"].as_str().expect("passphrase");

        // As listas oficiais estão em NFKD; o JSON guarda a forma composta em
        // alguns idiomas. Comparar depois da normalização é comparar o que o
        // BIP39 define.
        assert_eq!(
            nfkd(
                bip39::entropia_para_frase(&entropia, idioma)
                    .as_deref()
                    .unwrap()
            ),
            nfkd(frase),
            "entropia → frase ({})",
            idioma.nome()
        );
        assert_eq!(
            bip39::frase_para_entropia(frase, idioma).as_deref(),
            Some(entropia.as_slice()),
            "frase → entropia ({})",
            idioma.nome()
        );
        assert_eq!(
            hex(&bip39::frase_para_seed(frase, senha)[..]),
            caso["seed"].as_str().expect("seed"),
            "seed ({})",
            idioma.nome()
        );
        let mestre =
            Xpriv::mestre(&bip39::frase_para_seed(frase, senha)[..], XPRV).expect("mestra");
        assert_eq!(
            mestre.codificar(),
            caso["xprv"].as_str().expect("xprv"),
            "xprv da mestra ({})",
            idioma.nome()
        );
    }
}

/* ------------------------------------------ BIP39: comparação com o crate */

#[test]
fn bip39_igual_ao_crate_de_referencia() {
    let mut estado = 0x243f_6a88_85a3_08d3u64;
    let mut proximo = || {
        estado ^= estado << 13;
        estado ^= estado >> 7;
        estado ^= estado << 17;
        estado
    };

    for idioma in IDIOMAS {
        let do_crate = match idioma {
            Idioma::English => ::bip39::Language::English,
            Idioma::Spanish => ::bip39::Language::Spanish,
            Idioma::French => ::bip39::Language::French,
            Idioma::Italian => ::bip39::Language::Italian,
            Idioma::Czech => ::bip39::Language::Czech,
            Idioma::Portuguese => ::bip39::Language::Portuguese,
            Idioma::Japanese => ::bip39::Language::Japanese,
            Idioma::Korean => ::bip39::Language::Korean,
            Idioma::ChineseSimplified => ::bip39::Language::SimplifiedChinese,
            Idioma::ChineseTraditional => ::bip39::Language::TraditionalChinese,
        };
        for tamanho in [16usize, 20, 24, 28, 32] {
            let mut entropia = vec![0u8; tamanho];
            for byte in entropia.iter_mut() {
                *byte = (proximo() & 0xff) as u8;
            }
            let nossa = bip39::entropia_para_frase(&entropia, idioma).expect("frase");
            let deles = ::bip39::Mnemonic::from_entropy_in(do_crate, &entropia)
                .expect("mnemônico")
                .to_string();
            assert_eq!(nossa, deles, "frase em {}", idioma.nome());

            let senha = "senha teste";
            let nosso_seed = bip39::frase_para_seed(&nossa, senha);
            let deles_seed = ::bip39::Mnemonic::parse_in(do_crate, &nossa)
                .expect("mnemônico")
                .to_seed(senha);
            assert_eq!(
                nosso_seed[..].to_vec(),
                deles_seed,
                "seed em {}",
                idioma.nome()
            );
            assert_eq!(
                bip39::frase_para_entropia(&nossa, idioma).as_deref(),
                Some(entropia.as_slice()),
                "volta em {}",
                idioma.nome()
            );
        }
    }
}

/* ------------------------------------------------- BIP32: vetores oficiais */

#[test]
fn bip32_vetores_oficiais() {
    let vetores = json("cofre-btc/tests/data/bip32-vetores.json");
    let validos = vetores["validos"].as_array().expect("vetores válidos");
    let mut cadeias = 0;
    for vetor in validos {
        let seed = de_hex(vetor["seed"].as_str().expect("seed"));
        let mestre = Xpriv::mestre(&seed[..], XPRV).expect("mestra");
        for cadeia in vetor["cadeias"].as_array().expect("cadeias") {
            let caminho = cadeia["path"].as_str().expect("path");
            let no = mestre.derivar_caminho(caminho).expect("derivação");
            assert_eq!(
                no.codificar(),
                cadeia["xprv"].as_str().expect("xprv"),
                "xprv de {caminho}"
            );
            assert_eq!(
                no.publica(XPUB).codificar(),
                cadeia["xpub"].as_str().expect("xpub"),
                "xpub de {caminho}"
            );
            cadeias += 1;
        }
    }
    assert!(cadeias >= 17, "esperava as 17 cadeias dos vetores 1–4");
}

#[test]
fn bip32_recusa_todas_as_chaves_invalidas_do_bip() {
    let vetores = json("cofre-btc/tests/data/bip32-vetores.json");
    let invalidos = vetores["invalidos"].as_array().expect("vetores inválidos");
    assert!(invalidos.len() >= 16);
    for caso in invalidos {
        let chave = caso["chave"].as_str().expect("chave");
        let motivo = caso["motivo"].as_str().unwrap_or("");
        assert!(
            bip32::decodificar(chave).is_none(),
            "aceitou chave inválida ({motivo}): {chave}"
        );
    }
}

/* ------------------------------------------- BIP32: comparação com o crate */

#[test]
fn bip32_igual_ao_crate_de_referencia() {
    use bitcoin::bip32::{ChildNumber, Xpriv as XprivDeles};
    use bitcoin::NetworkKind;

    let mut estado = 0x1319_8a2e_0370_7344u64;
    let mut proximo = || {
        estado ^= estado << 13;
        estado ^= estado >> 7;
        estado ^= estado << 17;
        estado
    };

    for _ in 0..12 {
        let mut seed = Vec::new();
        for _ in 0..32 {
            seed.push((proximo() & 0xff) as u8);
        }
        let mestre = Xpriv::mestre(&seed[..], XPRV).expect("mestra");
        let deles = XprivDeles::new_master(NetworkKind::Main, &seed).expect("mestra deles");
        assert_eq!(mestre.codificar(), deles.to_string());

        let mut indices = Vec::new();
        let mut nosso = mestre.clone();
        let mut deles_atual = deles;
        for _ in 0..5 {
            let bruto = (proximo() % 0x8000_0000) as u32;
            let endurecido = proximo() & 1 == 0;
            let indice = bruto | if endurecido { bip32::ENDURECIDO } else { 0 };
            indices.push(indice);
            nosso = nosso.derivar(indice).expect("derivação nossa");
            let child = if endurecido {
                ChildNumber::from_hardened_idx(bruto).expect("endurecido")
            } else {
                ChildNumber::from_normal_idx(bruto).expect("normal")
            };
            deles_atual = deles_atual
                .derive_priv(&bitcoin::secp256k1::Secp256k1::new(), &[child])
                .expect("derivação deles");
        }
        assert_eq!(nosso.codificar(), deles_atual.to_string());
        assert_eq!(
            nosso.publica(XPUB).codificar(),
            bitcoin::bip32::Xpub::from_priv(&bitcoin::secp256k1::Secp256k1::new(), &deles_atual)
                .to_string()
        );

        // E a leitura do texto deles dá a nossa chave.
        assert_eq!(
            bip32::decodificar(&deles_atual.to_string()),
            Some(ChaveEstendida::Privada(nosso))
        );
    }
}

/* --------------------------------------------------- endereços: as 4 contas */

fn ponto_do_xpriv(no: &Xpriv) -> Ponto {
    Ponto::multiplicar_gerador(&no.chave)
}

#[test]
fn enderecos_das_contas_do_projeto() {
    let vetores = json("test/vectors/official-bip.json");

    // BIP84: caminho da conta + uma lista de filhos com pub/endereço.
    for (secao, tipo, rede) in [("bip84", Tipo::P2wpkh, Rede::Principal)] {
        let caso = &vetores[secao];
        let idioma =
            bip39::idioma_da_frase(caso["mnemonic"].as_str().expect("mnemonic")).expect("idioma");
        let seed = bip39::frase_para_seed(
            caso["mnemonic"].as_str().expect("mnemonic"),
            caso["passphrase"].as_str().unwrap_or(""),
        );
        let mestre = Xpriv::mestre(&seed[..], XPRV).expect("mestra");
        let conta = mestre
            .derivar_caminho(caso["path"].as_str().expect("path"))
            .expect("conta");
        for filho in caso["enderecos"].as_array().expect("enderecos") {
            let caminho = filho["caminho"].as_str().expect("caminho");
            let no = conta.derivar_caminho(caminho).expect("filho");
            let ponto = ponto_do_xpriv(&no);
            assert_eq!(
                no.publica(XPUB).ponto.comprimido().unwrap().to_vec(),
                de_hex(filho["pub"].as_str().expect("pub")),
                "{secao} {caminho} pub"
            );
            assert_eq!(
                endereco::texto(tipo, &ponto, rede).expect("endereço"),
                filho["endereco"].as_str().expect("endereco"),
                "{secao} {caminho}"
            );
        }
        let _ = idioma;
    }

    // BIP49: um único filho, em testnet, com os campos soltos.
    {
        let caso = &vetores["bip49"];
        let seed = bip39::frase_para_seed(
            caso["mnemonic"].as_str().expect("mnemonic"),
            caso["passphrase"].as_str().unwrap_or(""),
        );
        let conta = Xpriv::mestre(&seed[..], XPRV)
            .unwrap()
            .derivar_caminho(caso["path"].as_str().expect("path"))
            .expect("conta bip49");
        let no = conta
            .derivar_caminho(caso["caminhoFilho"].as_str().expect("caminhoFilho"))
            .expect("filho bip49");
        let ponto = ponto_do_xpriv(&no);
        assert_eq!(
            no.publica(XPUB).ponto.comprimido().unwrap().to_vec(),
            de_hex(caso["pub"].as_str().expect("pub")),
            "bip49 pub"
        );
        assert_eq!(
            endereco::texto(Tipo::P2shP2wpkh, &ponto, Rede::Teste).expect("endereço"),
            caso["endereco"].as_str().expect("endereco"),
            "bip49 endereço"
        );
        // O redeemScript e o hash do endereço também vêm no vetor.
        let completo = endereco::de_chave(Tipo::P2shP2wpkh, &ponto, Rede::Teste).unwrap();
        let mut redeem = vec![0x00, 0x14];
        redeem.extend_from_slice(&cofre_btc_tui::nucleo::hash::hash160(
            &ponto.comprimido().unwrap(),
        ));
        assert_eq!(
            hex(&redeem),
            caso["redeemScript"].as_str().expect("redeemScript")
        );
        assert_eq!(
            hex(&completo.script),
            format!("a914{}87", caso["hashDoRedeem"].as_str().unwrap())
        );
    }

    // BIP86: além do endereço, a chave interna e a de saída do Taproot.
    let caso = &vetores["bip86"];
    let seed = bip39::frase_para_seed(
        caso["mnemonic"].as_str().expect("mnemonic"),
        caso["passphrase"].as_str().unwrap_or(""),
    );
    let conta = Xpriv::mestre(&seed[..], XPRV)
        .unwrap()
        .derivar_caminho(caso["path"].as_str().expect("path"))
        .expect("conta bip86");
    for filho in caso["enderecos"].as_array().expect("enderecos") {
        let caminho = filho["caminho"].as_str().expect("caminho");
        let no = conta.derivar_caminho(caminho).expect("filho");
        let ponto = ponto_do_xpriv(&no);
        let interna = ponto.com_y_par().unwrap();
        assert_eq!(
            hex(&interna.x_apenas().unwrap()),
            filho["internalKey"].as_str().expect("internalKey"),
            "{caminho} chave interna"
        );
        let endereco_completo =
            endereco::de_chave(Tipo::P2tr, &ponto, Rede::Principal).expect("endereço taproot");
        assert_eq!(
            hex(&endereco_completo.script),
            filho["scriptPubKey"].as_str().expect("scriptPubKey"),
            "{caminho} script"
        );
        assert_eq!(
            endereco_completo.texto,
            filho["endereco"].as_str().expect("endereco"),
            "{caminho}"
        );
        assert_eq!(
            hex(&endereco_completo.script[2..]),
            filho["outputKey"].as_str().expect("outputKey"),
            "{caminho} chave de saída"
        );
    }
}

/* ------------------------------------------ endereços: comparação com o crate */

#[test]
fn enderecos_iguais_aos_do_crate_de_referencia() {
    use bitcoin::key::CompressedPublicKey;
    use bitcoin::secp256k1::{Secp256k1, XOnlyPublicKey};
    use bitcoin::{Address, KnownHrp, NetworkKind};

    let secp = Secp256k1::new();
    let mut estado = 0x0f6d_2e5a_1b3c_4d5eu64;
    let mut proximo = || {
        estado ^= estado << 13;
        estado ^= estado >> 7;
        estado ^= estado << 17;
        estado
    };

    for _ in 0..10 {
        let mut segredo = [0u8; 32];
        for byte in segredo.iter_mut() {
            *byte = (proximo() & 0xff) as u8;
        }
        let Some(d) = Fn::de_bytes(&segredo) else {
            continue;
        };
        if d.e_zero() {
            continue;
        }
        let ponto = Ponto::multiplicar_gerador(&d);
        let comprimida = ponto.comprimido().unwrap();
        let pk = CompressedPublicKey::from_slice(&comprimida).expect("chave deles");

        let casos = [
            (
                Tipo::P2pkh,
                Address::p2pkh(pk, NetworkKind::Main).to_string(),
            ),
            (
                Tipo::P2shP2wpkh,
                Address::p2shwpkh(&pk, NetworkKind::Main).to_string(),
            ),
            (
                Tipo::P2wpkh,
                Address::p2wpkh(&pk, KnownHrp::Mainnet).to_string(),
            ),
        ];
        for (tipo, esperado) in casos {
            assert_eq!(
                endereco::texto(tipo, &ponto, Rede::Principal).unwrap(),
                esperado,
                "{}",
                tipo.nome()
            );
            // E o script que produzimos é o mesmo do crate.
            let nosso = endereco::de_chave(tipo, &ponto, Rede::Principal).unwrap();
            let deles = esperado
                .parse::<Address<bitcoin::address::NetworkUnchecked>>()
                .expect("endereço deles")
                .assume_checked();
            assert_eq!(hex(&nosso.script), hex(deles.script_pubkey().as_bytes()));
        }

        let taproot = Address::p2tr(
            &secp,
            XOnlyPublicKey::from_slice(&ponto.com_y_par().unwrap().x_apenas().unwrap()).unwrap(),
            None,
            KnownHrp::Mainnet,
        )
        .to_string();
        assert_eq!(
            endereco::texto(Tipo::P2tr, &ponto, Rede::Principal).unwrap(),
            taproot
        );
    }
}
