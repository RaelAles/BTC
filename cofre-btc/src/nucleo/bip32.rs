//! BIP32: chaves estendidas, derivação e serialização Base58Check.
//!
//! Mesma conta do BIP32, escrita aqui: `I = HMAC-SHA512(cadeia, dados)`, com
//! `dados` = `0x00 || chave || índice` no filho endurecido e
//! `ponto_comprimido || índice` no normal. A chave do filho é
//! `(IL + chave) mod n`; a pública é `IL·G + K`.
//!
//! Os bytes de versão (`xprv`, `zprv`, `uprv`, `tprv`, …) são dados da chave
//! estendida, não da derivação: quem chama escolhe a versão para exibir. Na
//! leitura, a versão e o tipo da chave têm de combinar — é uma das recusas que
//! os vetores oficiais do BIP32 cobram.

use super::base58;
use super::hash::{hash160, hmac_sha512};
use super::secp::campos::Fn;
use super::secp::curva::Ponto;
use super::segredo::{sobrescrever, Zeravel};

pub const XPRV: u32 = 0x0488_ade4;
pub const XPUB: u32 = 0x0488_b21e;
pub const YPRV: u32 = 0x049d_7878;
pub const YPUB: u32 = 0x049d_7cb2;
pub const ZPRV: u32 = 0x04b2_430c;
pub const ZPUB: u32 = 0x04b2_4746;
pub const UPRV: u32 = 0x044a_4e28;
pub const UPUB: u32 = 0x044a_5262;
pub const VPRV: u32 = 0x045f_18bc;
pub const VPUB: u32 = 0x045f_1cf6;
pub const TPRV: u32 = 0x0435_8394;
pub const TPUB: u32 = 0x0435_87cf;

/// Marca de índice endurecido.
pub const ENDURECIDO: u32 = 0x8000_0000;

const VERSOES_PRIVADAS: [u32; 6] = [XPRV, YPRV, ZPRV, UPRV, VPRV, TPRV];
const VERSOES_PUBLICAS: [u32; 6] = [XPUB, YPUB, ZPUB, UPUB, VPUB, TPUB];

/// Chave estendida privada.
#[derive(Clone, PartialEq, Eq)]
pub struct Xpriv {
    pub versao: u32,
    pub profundidade: u8,
    pub impressao_pai: [u8; 4],
    pub filho: u32,
    pub cadeia: [u8; 32],
    pub chave: Fn,
}

impl std::fmt::Debug for Xpriv {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Xpriv")
            .field("versao", &self.versao)
            .field("profundidade", &self.profundidade)
            .field("impressao_pai", &self.impressao_pai)
            .field("filho", &self.filho)
            .field("cadeia", &"<segredo>")
            .field("chave", &"<segredo>")
            .finish()
    }
}

impl Zeravel for Xpriv {
    fn zerar(&mut self) {
        self.chave.zerar();
        self.cadeia.zerar();
    }
}

/// A chave privada da mestra não fica na memória depois que o valor cai.
impl Drop for Xpriv {
    fn drop(&mut self) {
        self.zerar();
    }
}

/// Chave estendida pública.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Xpub {
    pub versao: u32,
    pub profundidade: u8,
    pub impressao_pai: [u8; 4],
    pub filho: u32,
    pub cadeia: [u8; 32],
    pub ponto: Ponto,
}

/// O que veio de um texto: a versão decide.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ChaveEstendida {
    Privada(Xpriv),
    Publica(Xpub),
}

fn dados_do_filho(
    versao: u32,
    profundidade: u8,
    impressao_pai: [u8; 4],
    filho: u32,
    cadeia: [u8; 32],
    chave: [u8; 33],
) -> [u8; 78] {
    let mut bytes = [0u8; 78];
    bytes[0..4].copy_from_slice(&versao.to_be_bytes());
    bytes[4] = profundidade;
    bytes[5..9].copy_from_slice(&impressao_pai);
    bytes[9..13].copy_from_slice(&filho.to_be_bytes());
    bytes[13..45].copy_from_slice(&cadeia);
    bytes[45..78].copy_from_slice(&chave);
    bytes
}

impl Xpriv {
    /// Chave mestra: `I = HMAC-SHA512("Bitcoin seed", seed)`.
    pub fn mestre(seed: &[u8], versao: u32) -> Option<Xpriv> {
        let mut i = hmac_sha512(b"Bitcoin seed", seed);
        let mut chave_bytes = [0u8; 32];
        chave_bytes.copy_from_slice(&i[..32]);
        let mut cadeia = [0u8; 32];
        cadeia.copy_from_slice(&i[32..]);
        i.zerar();
        let chave = match Fn::de_bytes(&chave_bytes) {
            Some(chave) => chave,
            None => {
                chave_bytes.zerar();
                cadeia.zerar();
                return None;
            }
        };
        chave_bytes.zerar();
        if chave.e_zero() {
            cadeia.zerar();
            return None;
        }
        Some(Xpriv {
            versao,
            profundidade: 0,
            impressao_pai: [0u8; 4],
            filho: 0,
            cadeia,
            chave,
        })
    }

    pub fn publica(&self, versao: u32) -> Xpub {
        Xpub {
            versao,
            profundidade: self.profundidade,
            impressao_pai: self.impressao_pai,
            filho: self.filho,
            cadeia: self.cadeia,
            ponto: Ponto::multiplicar_gerador(&self.chave),
        }
    }

    fn chave_comprimida(&self) -> [u8; 33] {
        Ponto::multiplicar_gerador(&self.chave)
            .comprimido()
            .expect("chave válida gera ponto válido")
    }

    /// Impressão digital desta chave (os 4 primeiros bytes do HASH160 da
    /// pública), que o filho guarda como `impressao_pai`.
    pub fn impressao(&self) -> [u8; 4] {
        let mut saida = [0u8; 4];
        saida.copy_from_slice(&hash160(&self.chave_comprimida())[..4]);
        saida
    }

    /// Deriva o filho `indice`; `indice >= 2^31` é endurecido.
    pub fn derivar(&self, indice: u32) -> Option<Xpriv> {
        let mut dados = Vec::with_capacity(37);
        if indice & ENDURECIDO != 0 {
            dados.push(0x00);
            let mut chave_bytes = self.chave.bytes();
            dados.extend_from_slice(&chave_bytes);
            sobrescrever(&mut chave_bytes);
        } else {
            let mut comprimida = self.chave_comprimida();
            dados.extend_from_slice(&comprimida);
            sobrescrever(&mut comprimida);
        }
        dados.extend_from_slice(&indice.to_be_bytes());

        let mut i = hmac_sha512(&self.cadeia, &dados);
        dados.zerar();
        let mut esquerda = [0u8; 32];
        esquerda.copy_from_slice(&i[..32]);
        let mut cadeia = [0u8; 32];
        cadeia.copy_from_slice(&i[32..]);
        i.zerar();
        let mut il = match Fn::de_bytes(&esquerda) {
            Some(il) => il,
            None => {
                esquerda.zerar();
                cadeia.zerar();
                return None;
            }
        };
        esquerda.zerar();
        let nova = il.somar(&self.chave);
        il.zerar();
        if nova.e_zero() {
            cadeia.zerar();
            return None;
        }
        let Some(profundidade) = self.profundidade.checked_add(1) else {
            cadeia.zerar();
            return None;
        };
        Some(Xpriv {
            versao: self.versao,
            profundidade,
            impressao_pai: self.impressao(),
            filho: indice,
            cadeia,
            chave: nova,
        })
    }

    /// `m/84'/0'/0'/0/5` (ou só `m`). Aceita `'` e `h` como marca endurecida.
    pub fn derivar_caminho(&self, caminho: &str) -> Option<Xpriv> {
        let mut atual = self.clone();
        let mut partes = caminho.trim().split('/');
        if partes.next()?.trim() != "m" {
            return None;
        }
        for parte in partes {
            let parte = parte.trim();
            if parte.is_empty() {
                return None;
            }
            let (numero, endurecido) = match parte
                .strip_suffix('\'')
                .or_else(|| parte.strip_suffix('h'))
                .or_else(|| parte.strip_suffix('H'))
            {
                Some(n) => (n, true),
                None => (parte, false),
            };
            let valor: u32 = numero.parse().ok()?;
            if valor >= ENDURECIDO {
                return None;
            }
            atual = atual.derivar(valor | if endurecido { ENDURECIDO } else { 0 })?;
        }
        Some(atual)
    }

    /// Os 78 bytes da chave estendida (sem o checksum).
    pub fn bytes(&self) -> [u8; 78] {
        let mut chave = [0u8; 33];
        chave[1..].copy_from_slice(&self.chave.bytes());
        let saida = dados_do_filho(
            self.versao,
            self.profundidade,
            self.impressao_pai,
            self.filho,
            self.cadeia,
            chave,
        );
        // A cópia local do escalar não fica na pilha depois de usada.
        sobrescrever(&mut chave);
        saida
    }

    pub fn codificar(&self) -> String {
        base58::codificar_check(&self.bytes())
    }
}

impl Xpub {
    /// Deriva o filho `indice`. Índice endurecido exige a chave privada: é
    /// recusado, como o BIP32 manda.
    pub fn derivar(&self, indice: u32) -> Option<Xpub> {
        if indice & ENDURECIDO != 0 {
            return None;
        }
        let mut dados = Vec::with_capacity(37);
        let mut comprimido = self.ponto.comprimido()?;
        dados.extend_from_slice(&comprimido);
        sobrescrever(&mut comprimido);
        dados.extend_from_slice(&indice.to_be_bytes());

        let mut i = hmac_sha512(&self.cadeia, &dados);
        dados.zerar();
        let mut esquerda = [0u8; 32];
        esquerda.copy_from_slice(&i[..32]);
        let mut cadeia = [0u8; 32];
        cadeia.copy_from_slice(&i[32..]);
        i.zerar();
        let mut il = match Fn::de_bytes(&esquerda) {
            Some(v) => v,
            None => {
                esquerda.zerar();
                cadeia.zerar();
                return None;
            }
        };
        esquerda.zerar();
        let mut intermediario = Ponto::multiplicar_gerador(&il);
        let ponto = intermediario.somar(&self.ponto);
        intermediario.zerar();
        il.zerar();
        if ponto.e_infinito() {
            cadeia.zerar();
            return None;
        }
        let Some(profundidade) = self.profundidade.checked_add(1) else {
            cadeia.zerar();
            return None;
        };
        Some(Xpub {
            versao: self.versao,
            profundidade,
            impressao_pai: self.impressao(),
            filho: indice,
            cadeia,
            ponto,
        })
    }

    /// HASH160 da chave pública, o identificador do BIP32.
    pub fn identificador(&self) -> [u8; 20] {
        hash160(&self.ponto.comprimido().expect("chave válida"))
    }

    pub fn impressao(&self) -> [u8; 4] {
        let mut saida = [0u8; 4];
        saida.copy_from_slice(&self.identificador()[..4]);
        saida
    }

    pub fn bytes(&self) -> [u8; 78] {
        dados_do_filho(
            self.versao,
            self.profundidade,
            self.impressao_pai,
            self.filho,
            self.cadeia,
            self.ponto.comprimido().expect("chave válida"),
        )
    }

    pub fn codificar(&self) -> String {
        base58::codificar_check(&self.bytes())
    }
}

/// Lê uma chave estendida em texto, conferindo versão, tipo de chave,
/// profundidade e validade do escalar.
pub fn decodificar(texto: &str) -> Option<ChaveEstendida> {
    let mut bytes = base58::decodificar_check(texto)?;
    if bytes.len() != 78 {
        bytes.zerar();
        return None;
    }
    let versao = u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
    let profundidade = bytes[4];
    let mut impressao_pai = [0u8; 4];
    impressao_pai.copy_from_slice(&bytes[5..9]);
    let filho = u32::from_be_bytes([bytes[9], bytes[10], bytes[11], bytes[12]]);
    let mut cadeia = [0u8; 32];
    cadeia.copy_from_slice(&bytes[13..45]);
    let chave = &bytes[45..78];

    // Profundidade zero obriga impressão digital e índice zerados.
    if profundidade == 0 && (impressao_pai != [0u8; 4] || filho != 0) {
        bytes.zerar();
        return None;
    }
    // Filho endurecido com profundidade > 0 é normal; nada a conferir aqui.

    if VERSOES_PRIVADAS.contains(&versao) {
        if chave[0] != 0x00 {
            bytes.zerar();
            return None;
        }
        let mut escalar = [0u8; 32];
        escalar.copy_from_slice(&chave[1..]);
        let chave = match Fn::de_bytes(&escalar) {
            Some(v) => v,
            None => {
                escalar.zerar();
                bytes.zerar();
                return None;
            }
        };
        // O escalar já virou `Fn`: os bytes decodificados do Base58Check e o
        // array local não ficam na pilha depois de usados.
        escalar.zerar();
        bytes.zerar();
        if chave.e_zero() {
            return None;
        }
        return Some(ChaveEstendida::Privada(Xpriv {
            versao,
            profundidade,
            impressao_pai,
            filho,
            cadeia,
            chave,
        }));
    }

    if VERSOES_PUBLICAS.contains(&versao) {
        let ponto = match Ponto::de_sec1(chave) {
            Some(p) => p,
            None => {
                bytes.zerar();
                return None;
            }
        };
        bytes.zerar();
        return Some(ChaveEstendida::Publica(Xpub {
            versao,
            profundidade,
            impressao_pai,
            filho,
            cadeia,
            ponto,
        }));
    }

    bytes.zerar();
    None
}

#[cfg(test)]
mod testes {
    use super::*;

    fn seed() -> Vec<u8> {
        (0u8..16).collect()
    }

    #[test]
    fn chave_mestra_do_vetor_1_do_bip32() {
        let mestre = Xpriv::mestre(&seed(), XPRV).unwrap();
        assert_eq!(
            mestre.codificar(),
            "xprv9s21ZrQH143K3QTDL4LXw2F7HEK3wJUD2nW2nRk4stbPy6cq3jPPqjiChkVvvNKmPGJxWUtg6LnF5kejMRNNU3TGtRBeJgk33yuGBxrMPHi"
        );
        assert_eq!(
            mestre.publica(XPUB).codificar(),
            "xpub661MyMwAqRbcFtXgS5sYJABqqG9YLmC4Q1Rdap9gSE8NqtwybGhePY2gZ29ESFjqJoCu1Rupje8YtGqsefD265TMg7usUDFdp6W1EGMcet8"
        );
    }

    #[test]
    fn caminho_endurecido_e_normal() {
        let mestre = Xpriv::mestre(&seed(), XPRV).unwrap();
        let filho = mestre.derivar_caminho("m/0'/1").unwrap();
        assert_eq!(
            filho.codificar(),
            "xprv9wTYmMFdV23N2TdNG573QoEsfRrWKQgWeibmLntzniatZvR9BmLnvSxqu53Kw1UmYPxLgboyZQaXwTCg8MSY3H2EU4pWcQDnRnrVA1xe8fs"
        );
        // Derivar pela pública dá a mesma pública.
        let pela_privada = mestre
            .derivar(ENDURECIDO)
            .unwrap()
            .derivar(1)
            .unwrap()
            .publica(XPUB);
        let pela_publica = mestre.publica(XPUB).derivar(ENDURECIDO).is_none();
        assert!(pela_publica, "índice endurecido exige a privada");
        let pela_publica = mestre
            .derivar(ENDURECIDO)
            .unwrap()
            .publica(XPUB)
            .derivar(1)
            .unwrap();
        assert_eq!(pela_privada, pela_publica);
    }

    #[test]
    fn texto_vai_e_volta() {
        let mestre = Xpriv::mestre(&seed(), ZPRV).unwrap();
        assert!(mestre.codificar().starts_with("zprv"));
        let lida = decodificar(&mestre.codificar()).unwrap();
        assert_eq!(lida, ChaveEstendida::Privada(mestre.clone()));

        let publica = mestre.publica(ZPUB);
        assert!(publica.codificar().starts_with("zpub"));
        assert_eq!(
            decodificar(&publica.codificar()).unwrap(),
            ChaveEstendida::Publica(publica)
        );
    }

    #[test]
    fn versao_e_tipo_precisam_combinar() {
        let mestre = Xpriv::mestre(&seed(), XPRV).unwrap();
        // Trocar a versão da privada pela de pública e recodificar.
        let mut bytes = mestre.bytes();
        bytes[0..4].copy_from_slice(&XPUB.to_be_bytes());
        let falsa = base58::codificar_check(&bytes);
        assert!(
            decodificar(&falsa).is_none(),
            "versão de pública com chave privada"
        );

        // Versão desconhecida.
        let mut bytes = mestre.bytes();
        bytes[0..4].copy_from_slice(&0x1234_5678u32.to_be_bytes());
        assert!(decodificar(&base58::codificar_check(&bytes)).is_none());
    }

    #[test]
    fn caminho_malformado_e_recusado() {
        let mestre = Xpriv::mestre(&seed(), XPRV).unwrap();
        assert!(mestre.derivar_caminho("m/abc").is_none());
        assert!(mestre.derivar_caminho("m//1").is_none());
        assert!(mestre.derivar_caminho("m/2147483648").is_none());
        assert!(mestre.derivar_caminho("m/1''").is_none());
        assert_eq!(mestre.derivar_caminho("m").unwrap(), mestre);
        assert_eq!(
            mestre.derivar_caminho("m/0h").unwrap(),
            mestre.derivar(ENDURECIDO).unwrap()
        );
    }

    #[test]
    fn profundidade_zero_exige_pai_zerado() {
        let mestre = Xpriv::mestre(&seed(), XPRV).unwrap();
        let mut bytes = mestre.bytes();
        bytes[5] = 0xff; // impressão do pai sem profundidade
        assert!(decodificar(&base58::codificar_check(&bytes)).is_none());
    }
}
