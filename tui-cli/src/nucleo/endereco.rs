//! Endereços Bitcoin: P2PKH, P2SH-P2WPKH, P2WPKH e P2TR (Taproot).
//!
//! Cada endereço é derivado de um ponto da curva e sabe voltar ao seu
//! `scriptPubKey` — e o caminho contrário também existe, para o assinador
//! reconhecer o que a PSBT manda pagar. O Taproot segue o BIP341: a chave
//! interna é usada com ordenada par (x-only), o tweak é
//! `tagged_hash("TapTweak", x)` e a saída é `P + t·G`, também com y par.

use super::base58;
use super::bech32;
use super::hash::{hash160, tagged_hash};
use super::secp::campos::Fn;
use super::secp::curva::Ponto;

/// Rede principal ou de teste (só muda prefixo, HRP e byte de versão).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rede {
    Principal,
    Teste,
}

impl Rede {
    pub fn hrp(self) -> &'static str {
        match self {
            Rede::Principal => "bc",
            Rede::Teste => "tb",
        }
    }

    fn versao_p2pkh(self) -> u8 {
        match self {
            Rede::Principal => 0x00,
            Rede::Teste => 0x6f,
        }
    }

    fn versao_p2sh(self) -> u8 {
        match self {
            Rede::Principal => 0x05,
            Rede::Teste => 0xc4,
        }
    }

    pub fn nome(self) -> &'static str {
        match self {
            Rede::Principal => "mainnet",
            Rede::Teste => "testnet",
        }
    }
}

/// Os quatro tipos de conta do Cofre.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tipo {
    P2pkh,
    P2shP2wpkh,
    P2wpkh,
    P2tr,
}

impl Tipo {
    pub fn nome(self) -> &'static str {
        match self {
            Tipo::P2pkh => "p2pkh",
            Tipo::P2shP2wpkh => "p2sh-p2wpkh",
            Tipo::P2wpkh => "p2wpkh",
            Tipo::P2tr => "p2tr",
        }
    }

    pub fn bip(self) -> &'static str {
        match self {
            Tipo::P2pkh => "bip44",
            Tipo::P2shP2wpkh => "bip49",
            Tipo::P2wpkh => "bip84",
            Tipo::P2tr => "bip86",
        }
    }
}

/// Endereço e o script que ele representa.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Endereco {
    pub texto: String,
    pub script: Vec<u8>,
}

/// Endereço de uma chave pública, por tipo.
pub fn de_chave(tipo: Tipo, chave: &Ponto, rede: Rede) -> Option<Endereco> {
    let comprimida = chave.comprimido()?;
    let pubkey_hash = hash160(&comprimida);

    let script = match tipo {
        Tipo::P2pkh => {
            let mut script = vec![0x76, 0xa9, 0x14];
            script.extend_from_slice(&pubkey_hash);
            script.extend_from_slice(&[0x88, 0xac]);
            script
        }
        Tipo::P2wpkh => {
            let mut script = vec![0x00, 0x14];
            script.extend_from_slice(&pubkey_hash);
            script
        }
        Tipo::P2shP2wpkh => {
            // O redeemScript é `OP_0 <20 bytes>`; o endereço é o hash dele.
            let mut redeem = vec![0x00, 0x14];
            redeem.extend_from_slice(&pubkey_hash);
            let mut script = vec![0xa9, 0x14];
            script.extend_from_slice(&hash160(&redeem));
            script.push(0x87);
            script
        }
        Tipo::P2tr => {
            let (x, _) = chave.com_y_par()?.afim()?;
            let tweak = Fn::de_bytes(&tagged_hash("TapTweak", &x.bytes()))?;
            let saida = chave.com_y_par()?.ajustar(&tweak).com_y_par()?;
            let mut script = vec![0x51, 0x20];
            script.extend_from_slice(&saida.x_apenas()?);
            script
        }
    };

    let texto = match tipo {
        Tipo::P2pkh => {
            let mut payload = vec![rede.versao_p2pkh()];
            payload.extend_from_slice(&pubkey_hash);
            base58::codificar_check(&payload)
        }
        Tipo::P2shP2wpkh => {
            let mut payload = vec![rede.versao_p2sh()];
            payload.extend_from_slice(&script[2..22]);
            base58::codificar_check(&payload)
        }
        Tipo::P2wpkh => bech32::endereco(rede.hrp(), 0, &pubkey_hash)?,
        Tipo::P2tr => bech32::endereco(rede.hrp(), 1, &script[2..])?,
    };
    Some(Endereco { texto, script })
}

/// Só o texto do endereço.
pub fn texto(tipo: Tipo, chave: &Ponto, rede: Rede) -> Option<String> {
    Some(de_chave(tipo, chave, rede)?.texto)
}

/// Endereço a partir do `scriptPubKey`, quando o formato é reconhecido.
pub fn de_script(script: &[u8], rede: Rede) -> Option<String> {
    match script {
        // P2PKH: OP_DUP OP_HASH160 <20> OP_EQUALVERIFY OP_CHECKSIG
        [0x76, 0xa9, 0x14, dados @ .., 0x88, 0xac] if dados.len() == 20 => {
            let mut payload = vec![rede.versao_p2pkh()];
            payload.extend_from_slice(dados);
            Some(base58::codificar_check(&payload))
        }
        // P2SH: OP_HASH160 <20> OP_EQUAL
        [0xa9, 0x14, dados @ .., 0x87] if dados.len() == 20 => {
            let mut payload = vec![rede.versao_p2sh()];
            payload.extend_from_slice(dados);
            Some(base58::codificar_check(&payload))
        }
        // Testemunha: OP_0/OP_n <programa>
        [versao, tamanho, dados @ ..] if dados.len() == *tamanho as usize => {
            let versao = match versao {
                0x00 => 0,
                0x51..=0x60 => versao - 0x50,
                _ => return None,
            };
            if !(2..=40).contains(&dados.len()) {
                return None;
            }
            bech32::endereco(rede.hrp(), versao, dados)
        }
        _ => None,
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn ponto(segredo: u64) -> Ponto {
        Ponto::multiplicar_gerador(&Fn::de_u64(segredo))
    }

    #[test]
    fn cada_tipo_vai_e_volta_pelo_script() {
        let chave = ponto(0x1234_5678);
        for tipo in [Tipo::P2pkh, Tipo::P2shP2wpkh, Tipo::P2wpkh, Tipo::P2tr] {
            for rede in [Rede::Principal, Rede::Teste] {
                let endereco = de_chave(tipo, &chave, rede).expect("endereço");
                assert_eq!(
                    de_script(&endereco.script, rede).as_deref(),
                    Some(endereco.texto.as_str()),
                    "{} {}",
                    tipo.nome(),
                    rede.nome()
                );
                if rede == Rede::Principal {
                    match tipo {
                        Tipo::P2pkh => assert!(endereco.texto.starts_with('1')),
                        Tipo::P2shP2wpkh => assert!(endereco.texto.starts_with('3')),
                        Tipo::P2wpkh => assert!(endereco.texto.starts_with("bc1q")),
                        Tipo::P2tr => assert!(endereco.texto.starts_with("bc1p")),
                    }
                } else if matches!(tipo, Tipo::P2wpkh | Tipo::P2tr) {
                    assert!(endereco.texto.starts_with("tb1"), "{}", endereco.texto);
                } else {
                    assert!(
                        endereco.texto.starts_with('m')
                            || endereco.texto.starts_with('n')
                            || endereco.texto.starts_with('2'),
                        "{}",
                        endereco.texto
                    );
                }
            }
        }
    }

    #[test]
    fn script_desconhecido_devolve_none() {
        assert!(de_script(&[], Rede::Principal).is_none());
        assert!(de_script(&[0x6a], Rede::Principal).is_none());
        assert!(de_script(&[0x00, 0x14, 0x00], Rede::Principal).is_none());
        // OP_RETURN não é endereço.
        assert!(de_script(&[0x6a, 0x02, 0x00, 0x01], Rede::Principal).is_none());
    }

    #[test]
    fn taproot_usa_chave_interna_com_y_par() {
        let chave = ponto(3);
        let negada = Ponto {
            x: chave.x,
            y: chave.y.negar(),
            z: chave.z,
        };
        // A mesma chave interna e a negada dão o mesmo endereço Taproot.
        assert_eq!(
            de_chave(Tipo::P2tr, &chave, Rede::Principal).unwrap().texto,
            de_chave(Tipo::P2tr, &negada, Rede::Principal)
                .unwrap()
                .texto
        );
    }
}
