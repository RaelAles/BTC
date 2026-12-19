//! As quatro contas do Monitor, derivadas com o núcleo: `m/44'`, `m/49'`,
//! `m/84'` e `m/86'`, com os bytes de versão de chave estendida que cada BIP
//! usa para exibir (`xprv`, `yprv`, `zprv`, `uprv`).
//!
//! O caminho é fixo de propósito: não há derivação arbitrária. O que a tela e
//! o assinador usam é esta tabela.

use super::bip32::{self, Xpriv};
use super::bip39;
use super::endereco::{self, Rede, Tipo};
use super::secp::curva::Ponto;
use super::segredo::Zeravel;
use crate::i18n::{Chave as Txt, IdiomaUi};

/// Uma conta: caminho, tipo de endereço e versões de exibição.
pub struct Conta {
    pub id: &'static str,
    pub path: &'static str,
    pub kind: &'static str,
    pub versao_xprv: u32,
    pub versao_xpub: u32,
    /// `m/<proposito>'/<moeda>'/<indice>`
    pub proposito: u32,
    pub moeda: u32,
    pub indice_conta: u32,
    pub tipo: Tipo,
}

/// As quatro contas, na ordem em que o Monitor as mostra.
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
        tipo: Tipo::P2tr,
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
        tipo: Tipo::P2wpkh,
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
        tipo: Tipo::P2shP2wpkh,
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
        tipo: Tipo::P2pkh,
    },
];

/// Chaves e endereços de uma conta já derivada, como a tela mostra.
pub struct Derivada {
    pub id: &'static str,
    pub path: &'static str,
    pub kind: &'static str,
    pub xprv: String,
    pub xpub: String,
    pub recebimento: String,
    pub troco: String,
}

impl Drop for Derivada {
    fn drop(&mut self) {
        self.xprv.zerar();
    }
}

fn indices_da_conta(conta: &Conta) -> Vec<u32> {
    [conta.proposito, conta.moeda, conta.indice_conta]
        .iter()
        .map(|i| i | bip32::ENDURECIDO)
        .collect()
}

/// Deriva uma conta e os dois primeiros endereços (recebimento e troco).
pub fn derivar_conta(mestre: &Xpriv, conta: &Conta) -> Option<Derivada> {
    let mut no = mestre.clone();
    for indice in indices_da_conta(conta) {
        no = no.derivar(indice)?;
    }
    // A versão só afeta a escrita do texto; muda para as versões do BIP.
    let mut privada = no.clone();
    privada.versao = conta.versao_xprv;
    let mut publica = no.publica(conta.versao_xpub);

    let primeiro = |ramo: u32| -> Option<String> {
        let filho = publica.derivar(ramo)?.derivar(0)?;
        endereco::texto(conta.tipo, &filho.ponto, Rede::Principal)
    };
    let recebimento = primeiro(0)?;
    let troco = primeiro(1)?;
    // A conta pública não muda ao derivar; o `publica` acima é só da conta.
    publica.versao = conta.versao_xpub;

    Some(Derivada {
        id: conta.id,
        path: conta.path,
        kind: conta.kind,
        xprv: privada.codificar(),
        xpub: publica.codificar(),
        recebimento,
        troco,
    })
}

/// As quatro contas a partir da chave mestra.
pub fn derivar(mestre: &Xpriv) -> Vec<Derivada> {
    CONTAS
        .iter()
        .filter_map(|conta| derivar_conta(mestre, conta))
        .collect()
}

/// Impressão digital da mestra: os 4 primeiros bytes do HASH160 da pública.
pub fn impressao_digital(mestre: &Xpriv) -> String {
    let impressao = mestre.publica(bip32::XPUB).impressao();
    impressao.iter().map(|b| format!("{b:02x}")).collect()
}

/// Frase + passphrase viram a chave mestra e as quatro contas. A lista é
/// deduzida da própria frase.
pub fn derivar_frase(frase: &str, passphrase: &str) -> Result<(String, Vec<Derivada>), String> {
    derivar_frase_em(frase, passphrase, IdiomaUi::Pt)
}

pub fn derivar_frase_em(
    frase: &str,
    passphrase: &str,
    lang: IdiomaUi,
) -> Result<(String, Vec<Derivada>), String> {
    let idioma = bip39::idioma_da_frase(frase)
        .ok_or_else(|| lang.t(Txt::FraseNaoReconhecida).to_string())?;
    if !bip39::validar(frase, idioma) {
        return Err(lang.fmt(Txt::FraseInvalida, &[idioma.nome()]));
    }
    let seed = bip39::frase_para_seed(frase, passphrase);
    let mestre = Xpriv::mestre(&seed[..], bip32::XPRV)
        .ok_or_else(|| lang.t(Txt::Bip32RecusouSeed).to_string())?;
    let impressao = impressao_digital(&mestre);
    Ok((impressao, derivar(&mestre)))
}

/// Endereço de recebimento da conta para um índice (o que a análise de PSBT
/// confere).
pub fn endereco_do_caminho(mestre: &Xpriv, caminho: &[u32]) -> Option<(String, Tipo)> {
    let mut no = mestre.clone();
    for indice in caminho {
        no = no.derivar(*indice)?;
    }
    let primeiro = *caminho.first()?;
    let conta = CONTAS
        .iter()
        .find(|c| primeiro == c.proposito | bip32::ENDURECIDO)?;
    Some((
        endereco::texto(
            conta.tipo,
            &Ponto::multiplicar_gerador(&no.chave),
            Rede::Principal,
        )?,
        conta.tipo,
    ))
}

#[cfg(test)]
mod testes {
    use super::*;

    fn mestre() -> Xpriv {
        let frase = "abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about";
        let seed = bip39::frase_para_seed(frase, "");
        Xpriv::mestre(&seed[..], bip32::XPRV).expect("mestre")
    }

    #[test]
    fn as_quatro_contas_com_os_prefixos_do_bip() {
        let derivadas = derivar(&mestre());
        assert_eq!(derivadas.len(), 4);
        assert_eq!(derivadas[0].id, "bip86");
        assert!(derivadas[0].xprv.starts_with("xprv"));
        assert!(derivadas[0].recebimento.starts_with("bc1p"));
        assert!(derivadas[1].xprv.starts_with("zprv"));
        assert!(derivadas[1].recebimento.starts_with("bc1q"));
        assert!(derivadas[2].xprv.starts_with("yprv"));
        assert!(derivadas[2].recebimento.starts_with('3'));
        assert!(derivadas[3].xprv.starts_with("xprv"));
        assert!(derivadas[3].recebimento.starts_with('1'));
    }

    #[test]
    fn impressao_digital_e_da_mestra() {
        // 4 bytes, hexadecimal minúsculo.
        let fp = impressao_digital(&mestre());
        assert_eq!(fp.len(), 8);
        assert!(fp.chars().all(|c| c.is_ascii_hexdigit()));
    }

    #[test]
    fn frase_recusada_quando_invalida() {
        let boa = "abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about";
        assert!(derivar_frase(boa, "").is_ok());
        let ruim = boa.replace("about", "abandon");
        assert!(derivar_frase(&ruim, "").is_err());
        assert!(derivar_frase("palavra que não é do bip39", "").is_err());
    }

    #[test]
    fn endereco_do_caminho_confere_com_a_conta() {
        let m = mestre();
        let caminho = vec![
            84 | bip32::ENDURECIDO,
            bip32::ENDURECIDO,
            bip32::ENDURECIDO,
            0,
            0,
        ];
        let (endereco, tipo) = endereco_do_caminho(&m, &caminho).expect("endereço");
        assert_eq!(tipo, Tipo::P2wpkh);
        assert!(endereco.starts_with("bc1q"));
        // E é o mesmo da tabela das contas.
        let derivadas = derivar(&m);
        assert_eq!(derivadas[1].recebimento, endereco);
    }
}
