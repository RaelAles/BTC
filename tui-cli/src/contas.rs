//! As quatro contas do Cofre, derivadas com `bitcoin::bip32` e `libsecp256k1`.
//!
//! Mesmos caminhos, mesmos tipos de endereço e mesmos bytes de versão do
//! `cofre-btc.html` (HD_ACCOUNTS). Qualquer mudança aqui tem de manter
//! `scripts/check-tui-parity.mjs` verde.

use bip39::Mnemonic;
use bitcoin::base58;
use bitcoin::bip32::{ChildNumber, Xpriv, Xpub};
use bitcoin::hashes::Hash as _;
use bitcoin::key::CompressedPublicKey;
use bitcoin::secp256k1::{Secp256k1, Signing, Verification};
use bitcoin::{Address, KnownHrp, NetworkKind};
use zeroize::Zeroizing;

/// Uma conta do Cofre: caminho, tipo de endereço e versão das chaves
/// estendidas. As versões zpub/ypub/uprv vêm dos BIPs 49/84 e são o que o
/// Cofre mostra; o Bitcoin Core só aceita xpub, e é por isso que a conversão
/// fica explícita aqui.
pub struct Conta {
    pub id: &'static str,
    pub path: &'static str,
    pub kind: &'static str,
    pub versao_xprv: u32,
    pub versao_xpub: u32,
    /// Propósito endurecido e tipo de moeda endurecido: m/<propósito>'/<moeda>'/0'
    pub proposito: u32,
    pub moeda: u32,
    pub indice_conta: u32,
}

pub const CONTAS: [Conta; 4] = [
    Conta {
        id: "bip86",
        path: "m/86'/0'/0'",
        kind: "p2tr",
        versao_xprv: 0x0488_ade4,
        versao_xpub: 0x0488_b21e,
        proposito: 86,
        moeda: 0,
        indice_conta: 0,
    },
    Conta {
        id: "bip84",
        path: "m/84'/0'/0'",
        kind: "p2wpkh",
        versao_xprv: 0x04b2_430c,
        versao_xpub: 0x04b2_4746,
        proposito: 84,
        moeda: 0,
        indice_conta: 0,
    },
    Conta {
        id: "bip49",
        path: "m/49'/0'/0'",
        kind: "p2sh-p2wpkh",
        versao_xprv: 0x049d_7878,
        versao_xpub: 0x049d_7cb2,
        proposito: 49,
        moeda: 0,
        indice_conta: 0,
    },
    Conta {
        id: "bip44",
        path: "m/44'/0'/0'",
        kind: "p2pkh",
        versao_xprv: 0x0488_ade4,
        versao_xpub: 0x0488_b21e,
        proposito: 44,
        moeda: 0,
        indice_conta: 0,
    },
];

/// Endereço e chaves de uma conta já derivada.
pub struct Derivada {
    pub id: &'static str,
    pub path: &'static str,
    pub kind: &'static str,
    pub xprv: String,
    pub xpub: String,
    pub recebimento: String,
    pub troco: String,
}

/// `m/<proposito>'/<moeda>'/<conta>'`
pub fn caminho_da_conta(conta: &Conta) -> [ChildNumber; 3] {
    [
        ChildNumber::from_hardened_idx(conta.proposito).expect("propósito < 2^31"),
        ChildNumber::from_hardened_idx(conta.moeda).expect("moeda < 2^31"),
        ChildNumber::from_hardened_idx(conta.indice_conta).expect("índice de conta < 2^31"),
    ]
}

/// Base58Check sobre os 78 bytes da chave estendida, com o byte de versão
/// trocado. `Xpriv::encode`/`Xpub::encode` já devolvem os 78 bytes com a versão
/// da rede; aqui só os quatro primeiros bytes mudam.
pub fn com_versao(mut bytes: [u8; 78], versao: u32) -> String {
    bytes[0..4].copy_from_slice(&versao.to_be_bytes());
    base58::encode_check(&bytes)
}

pub fn endereco<C: Signing + Verification>(
    kind: &str,
    secp: &Secp256k1<C>,
    pk: &CompressedPublicKey,
) -> Address {
    match kind {
        "p2pkh" => Address::p2pkh(pk, NetworkKind::Main),
        "p2wpkh" => Address::p2wpkh(pk, KnownHrp::Mainnet),
        "p2sh-p2wpkh" => Address::p2shwpkh(pk, NetworkKind::Main),
        // BIP341: chave interna é x-only, com a ordenada par, e o tweak do
        // Taproot é aplicado por dentro do rust-bitcoin.
        "p2tr" => Address::p2tr(secp, pk.0.x_only_public_key().0, None, KnownHrp::Mainnet),
        outro => panic!("tipo de endereço desconhecido: {outro}"),
    }
}

/// Deriva a conta e os dois primeiros endereços (recebimento e troco) a partir
/// da chave mestra. Não há caminho arbitrário: são as quatro contas do Cofre.
pub fn derivar<C: Signing + Verification>(secp: &Secp256k1<C>, mestre: &Xpriv) -> Vec<Derivada> {
    CONTAS
        .iter()
        .map(|conta| {
            let no = mestre
                .derive_priv(secp, &caminho_da_conta(conta))
                .expect("derivação endurecida não falha");
            let pub_no = Xpub::from_priv(secp, &no);
            let primeiro = |ramo: u32| -> String {
                let filho = pub_no
                    .derive_pub(
                        secp,
                        &[
                            ChildNumber::from_normal_idx(ramo).expect("ramo < 2^31"),
                            ChildNumber::from_normal_idx(0).expect("índice < 2^31"),
                        ],
                    )
                    .expect("derivação normal não falha");
                let pk = CompressedPublicKey(filho.public_key);
                endereco(conta.kind, secp, &pk).to_string()
            };
            Derivada {
                id: conta.id,
                path: conta.path,
                kind: conta.kind,
                xprv: com_versao(no.encode(), conta.versao_xprv),
                xpub: com_versao(pub_no.encode(), conta.versao_xpub),
                recebimento: primeiro(0),
                troco: primeiro(1),
            }
        })
        .collect()
}

/// Frase + frase secreta viram a chave mestra e as quatro contas. A entrada
/// pode estar em qualquer uma das dez listas do BIP39; a lista é deduzida da
/// própria frase, como no Cofre.
pub fn derivar_frase(frase: &str, passphrase: &str) -> Result<(String, Vec<Derivada>), String> {
    let lang = Mnemonic::language_of(frase)
        .map_err(|e| format!("frase não reconhecida em nenhuma lista do BIP39: {e}"))?;
    let mnemonic = Mnemonic::parse_in(lang, frase).map_err(|e| format!("frase inválida: {e}"))?;
    let seed = Zeroizing::new(mnemonic.to_seed(passphrase));
    let secp = Secp256k1::new();
    let mestre = Xpriv::new_master(NetworkKind::Main, seed.as_ref())
        .map_err(|e| format!("BIP32 recusou a seed: {e}"))?;
    let fingerprint = impressao_digital(&secp, &mestre);
    Ok((fingerprint, derivar(&secp, &mestre)))
}

/// Impressão digital da mestra: os 4 primeiros bytes do hash160 da pública.
pub fn impressao_digital<C: Signing + Verification>(secp: &Secp256k1<C>, mestre: &Xpriv) -> String {
    let xpub = Xpub::from_priv(secp, mestre);
    let id = xpub.identifier();
    id.to_byte_array()[..4]
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}
