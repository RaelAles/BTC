//! Análise e assinatura de PSBT v0 sobre o núcleo (sem dependência).
//!
//! A análise é a tela de revisão: é ela que decide o que a pessoa vê antes de
//! assinar (valor, destino, troco, taxa, vsize, locktime) e é ela que recusa o
//! que o assinador não deve assinar. As regras são as do Monitor BTC, uma a
//! uma, porque é essa a paridade que `tests/psbt.rs` cobra.
//!
//! A chave privada só é aberta no momento de assinar; a análise usa as contas
//! públicas (`crate::nucleo::contas`) para achar a origem de cada entrada.

use crate::i18n::{Chave as Txt, IdiomaUi};
use crate::nucleo::bip32::{self, Xpriv, Xpub};
use crate::nucleo::bip39;
use crate::nucleo::endereco::{self, Rede};

pub use crate::nucleo::endereco::Tipo;
use crate::nucleo::psbt::{self as nucleo_psbt, ChaveDeEntrada, Mapa, Psbt};
use crate::nucleo::secp::curva::Ponto;
use crate::nucleo::segredo::Segredo;
use crate::nucleo::tx::{OutPoint, Transacao, TxOut};

const ENDURECIDO: u32 = 0x8000_0000;

/// Maior índice aceito numa saída própria (troco ou recebimento). O Monitor
/// varre cada ramo com margem de 50 endereços; este teto é folgado para
/// carteiras antigas e barra índices escolhidos para ficar fora da varredura.
pub const LIMITE_INDICE_SAIDA: u32 = 10_000;

/// Teto de níveis por caminho declarado numa origem. Carteiras padrão não
/// passam de 5; 32 é folgado e impede que um PSBT hostil declare caminhos de
/// até 255 níveis (o teto do BIP32) e force derivações caras — DoS local.
const MAX_NIVEIS_ORIGEM: usize = 32;

/// Teto de origens escaneadas por mapa. O assinador só varre carteiras
/// padrão; o teto barra PSBT hostil com milhares de origens de caminho longo.
const MAX_ORIGENS: usize = 64;

/// Teto global de derivações na análise de um PSBT. Os tetos por mapa não
/// bastam porque `procura` roda para cada entrada/saída: um PSBT hostil com
/// centenas de mapas × `MAX_ORIGENS` origens multiplicaria o custo na thread
/// da TUI. O orçamento é compartilhado entre todos os mapas.
const MAX_DERIVACOES_PSBT: usize = 4096;

/// Orçamento de derivações restante na análise do PSBT atual.
struct Orcamento {
    restantes: usize,
}

impl Orcamento {
    fn novo() -> Orcamento {
        Orcamento {
            restantes: MAX_DERIVACOES_PSBT,
        }
    }

    /// Consome `quantas` derivações; devolve `false` quando o teto é atingido.
    fn cobrar(&mut self, quantas: usize) -> bool {
        match self.restantes.checked_sub(quantas) {
            Some(resto) => {
                self.restantes = resto;
                true
            }
            None => {
                self.restantes = 0;
                false
            }
        }
    }

    fn esgotado(&self) -> bool {
        self.restantes == 0
    }
}

/* ------------------------------------------------------------------ tipos */

/// Conta pública da sessão: o xpub da conta (o que o lado watch-only tem) e a
/// impressão digital dela, que o PSBT pode declarar.
pub struct ContaPublica {
    pub path: String,
    pub caminho: Vec<u32>,
    pub tipo: Tipo,
    pub xpub: Xpub,
    pub fingerprint: [u8; 4],
}

/// Sessão de análise/assinatura.
pub struct Carteira {
    frase: Segredo<String>,
    passphrase: Segredo<String>,
    pub mestre: [u8; 4],
    pub contas: Vec<ContaPublica>,
}

/// Quem assina uma entrada: o caminho completo que o PSBT declarou.
#[derive(Clone)]
pub struct ChaveDerivada {
    pub caminho: Vec<u32>,
    pub path: String,
    pub chain: u32,
    pub index: u32,
    pub tipo: Tipo,
    pub pubkey: [u8; 33],
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Destino {
    Externo,
    Troco,
    Recebimento,
    Outro,
}

#[derive(Clone)]
pub struct Entrada {
    pub index: usize,
    pub valor: u64,
    pub script: Vec<u8>,
    pub tipo: Tipo,
    pub endereco: String,
    pub path: Option<String>,
    pub chave: Option<ChaveDerivada>,
}

#[derive(Clone)]
pub struct Saida {
    pub index: usize,
    pub valor: u64,
    pub script: Vec<u8>,
    /// Tipo do contrato do assinador; `None` para script fora dele.
    pub tipo: Option<Tipo>,
    pub endereco: String,
    pub destino: Destino,
    pub origem_declarada: bool,
    pub path: Option<String>,
}

pub struct Analise {
    pub psbt: Psbt,
    pub entradas: Vec<Entrada>,
    pub saidas: Vec<Saida>,
    /// Soma das saídas que não são troco: base do percentual da taxa.
    /// Inclui envio para endereço de recebimento da própria carteira, porque
    /// o valor sai da carteira; só o troco volta. Regra canônica: ver
    /// `feePctText` em `public/app.js`.
    pub total_enviado: u64,
    pub fee: u64,
    pub vsize: u64,
    /// O vsize é estimado (PSBT sem finalização) ou o real da final.
    pub vsize_estimado: bool,
    pub feerate: f64,
    pub fee_acima_500: bool,
    pub txid: String,
    pub txid_estimado: bool,
    pub ja_assinado: bool,
    pub locktime: u32,
    pub sequencias: Vec<u32>,
    pub rbf: bool,
}

pub struct Assinado {
    pub psbt_base64: String,
    pub tx_hex: String,
    pub txid: String,
    pub vsize: u64,
    pub fee: u64,
}

/* ------------------------------------------------------------- carteira */

fn fp_de_hex(texto: &str, lang: IdiomaUi) -> Result<[u8; 4], String> {
    if texto.len() != 8 {
        return Err(lang.t(Txt::ImpressaoInvalida).into());
    }
    let mut saida = [0u8; 4];
    for i in 0..4 {
        saida[i] = u8::from_str_radix(&texto[i * 2..i * 2 + 2], 16)
            .map_err(|_| lang.t(Txt::ImpressaoInvalida).to_string())?;
    }
    Ok(saida)
}

fn fp_da_xpub(xpub: &Xpub) -> [u8; 4] {
    xpub.impressao()
}

fn indices_do_texto(path: &str, lang: IdiomaUi) -> Result<Vec<u32>, String> {
    let mut saida = Vec::new();
    let mut partes = path.trim().split('/');
    if partes.next().map(str::trim) != Some("m") {
        return Err(lang.t(Txt::CaminhoContaMalformado).into());
    }
    for parte in partes {
        let parte = parte.trim();
        if parte.is_empty() {
            return Err(lang.t(Txt::CaminhoContaMalformado).into());
        }
        let (numero, endurecido) = match parte.strip_suffix('\'') {
            Some(n) => (n, true),
            None => (parte, false),
        };
        let valor: u32 = numero
            .parse()
            .map_err(|_| lang.t(Txt::CaminhoContaMalformado).to_string())?;
        if valor >= ENDURECIDO {
            return Err(lang.t(Txt::CaminhoContaMalformado).into());
        }
        saida.push(valor | if endurecido { ENDURECIDO } else { 0 });
    }
    Ok(saida)
}

impl Carteira {
    pub fn nova_em(
        frase: &str,
        passphrase: &str,
        fingerprint: &str,
        derivadas: &[crate::nucleo::contas::Derivada],
        lang: IdiomaUi,
    ) -> Result<Carteira, String> {
        let mestre = fp_de_hex(fingerprint, lang)?;
        let mut contas = Vec::with_capacity(derivadas.len());
        for derivada in derivadas {
            let xpub = match bip32::decodificar(&derivada.xpub) {
                Some(bip32::ChaveEstendida::Publica(xpub)) => xpub,
                _ => {
                    return Err(lang.fmt(Txt::XpubInvalidaConta, &[derivada.id]));
                }
            };
            let tabela = crate::nucleo::contas::CONTAS
                .iter()
                .find(|c| c.id == derivada.id);
            let Some(tabela) = tabela else {
                return Err(lang.fmt(Txt::ContaDesconhecida, &[derivada.id]));
            };
            contas.push(ContaPublica {
                path: derivada.path.to_string(),
                caminho: indices_do_texto(derivada.path, lang)?,
                tipo: tabela.tipo,
                fingerprint: fp_da_xpub(&xpub),
                xpub,
            });
        }
        Ok(Carteira {
            frase: Segredo::novo(frase.to_string()),
            passphrase: Segredo::novo(passphrase.to_string()),
            mestre,
            contas,
        })
    }

    fn privada(&self, lang: IdiomaUi) -> Result<Xpriv, String> {
        let seed = bip39::frase_para_seed(&self.frase, &self.passphrase);
        Xpriv::mestre(&seed[..], bip32::XPRV)
            .ok_or_else(|| lang.t(Txt::Bip32RecusouSeed).to_string())
    }
}

/* ------------------------------------------------------------ utilidades */

fn varint(n: usize) -> u64 {
    if n < 0xfd {
        1
    } else if n <= 0xffff {
        3
    } else if n <= 0xffff_ffff {
        5
    } else {
        9
    }
}

fn peso_do_tipo(tipo: Tipo) -> u64 {
    match tipo {
        Tipo::P2pkh => 592,
        Tipo::P2shP2wpkh => 364,
        Tipo::P2wpkh => 272,
        Tipo::P2tr => 231,
    }
}

fn segwit(tipo: Tipo) -> bool {
    tipo != Tipo::P2pkh
}

fn estimar_vsize(entradas: &[Entrada], saidas: &[Saida]) -> u64 {
    let mut peso = 4 * (4 + 4) + 4 * (varint(entradas.len()) + varint(saidas.len()));
    if entradas.iter().any(|e| segwit(e.tipo)) {
        peso += 2;
    }
    for e in entradas {
        peso += peso_do_tipo(e.tipo);
    }
    for s in saidas {
        peso += 4 * (8 + varint(s.script.len()) + s.script.len() as u64);
    }
    peso.div_ceil(4)
}

fn assinado(mapa: &Mapa) -> bool {
    mapa.do_tipo(0x02)
        .iter()
        .any(|c| c.chave.len() > 1 && !c.valor.is_empty())
        || mapa.simples(0x13).is_some_and(|v| !v.is_empty())
        || mapa.simples(0x07).map(|v| !v.is_empty()).unwrap_or(false)
        || mapa.simples(0x08).map(|v| !v.is_empty()).unwrap_or(false)
}

fn outpoints_unicos(transacao: &Transacao) -> bool {
    let mut vistos: Vec<&OutPoint> = Vec::with_capacity(transacao.entradas.len());
    for entrada in &transacao.entradas {
        if vistos.contains(&&entrada.anterior) {
            return false;
        }
        vistos.push(&entrada.anterior);
    }
    true
}

#[derive(Clone, Copy)]
enum Classe {
    P2pkh,
    P2sh,
    P2wpkh,
    P2wsh,
    P2tr,
    Witness,
    Outro,
}

impl Classe {
    fn tipo(self) -> Option<Tipo> {
        match self {
            Classe::P2pkh => Some(Tipo::P2pkh),
            Classe::P2sh => Some(Tipo::P2shP2wpkh),
            Classe::P2wpkh => Some(Tipo::P2wpkh),
            Classe::P2tr => Some(Tipo::P2tr),
            Classe::P2wsh | Classe::Witness | Classe::Outro => None,
        }
    }
}

fn classe_do_script(script: &[u8]) -> Classe {
    if script.len() == 25 && script[..3] == [0x76, 0xa9, 0x14] && script[23..] == [0x88, 0xac] {
        return Classe::P2pkh;
    }
    if script.len() == 23 && script[..2] == [0xa9, 0x14] && script[22] == 0x87 {
        return Classe::P2sh;
    }
    if script.len() == 22 && script[0] == 0x00 && script[1] == 20 {
        return Classe::P2wpkh;
    }
    if script.len() == 34 && script[0] == 0x00 && script[1] == 32 {
        return Classe::P2wsh;
    }
    if script.len() == 34 && script[0] == 0x51 && script[1] == 32 {
        return Classe::P2tr;
    }
    if (4..=42).contains(&script.len())
        && (script[0] == 0x00 || (0x51..=0x60).contains(&script[0]))
        && script[1] as usize == script.len() - 2
    {
        if script[0] == 0 && script.len() != 22 && script.len() != 34 {
            return Classe::Outro;
        }
        return Classe::Witness;
    }
    Classe::Outro
}

fn tipo_da_entrada(script: &[u8], lang: IdiomaUi) -> Result<Tipo, String> {
    match classe_do_script(script) {
        Classe::P2pkh => Ok(Tipo::P2pkh),
        Classe::P2sh => Ok(Tipo::P2shP2wpkh),
        Classe::P2wpkh => Ok(Tipo::P2wpkh),
        Classe::P2tr => Ok(Tipo::P2tr),
        Classe::P2wsh => Err(lang.t(Txt::EntradaP2wshNaoSuportada).into()),
        Classe::Witness | Classe::Outro => Err(lang.t(Txt::EntradaScriptNaoSuportado).into()),
    }
}

fn script_de_pub(chave: &Ponto, tipo: Tipo) -> Option<Vec<u8>> {
    Some(endereco::de_chave(tipo, chave, Rede::Principal)?.script)
}

/// O assinador só suporta mainnet: a revisão sempre formata o endereço com o
/// prefixo/HRP principal. PSBT de testnet/regtest não é suportado.
fn endereco_do_script(script: &[u8]) -> String {
    endereco::de_script(script, Rede::Principal)
        .unwrap_or_else(|| crate::nucleo::base64::codificar_hex(script))
}

/* ----------------------------------------------------- origem da chave */

/// Uma origem declarada no PSBT: a chave que o mapa diz e o caminho.
struct Origem {
    /// Chave de 33 bytes (comprimida) ou 32 (x-only, no Taproot).
    chave: Vec<u8>,
    impressao: [u8; 4],
    caminho: Vec<u32>,
    /// Hashes de folha do Taproot (só key path é aceito: tem de estar vazio).
    folhas: usize,
}

/// Origens do BIP32 (0x06 em entradas, 0x02 em saídas). A chave declarada não
/// é validada na curva, então o custo de conferir cada origem é a derivação
/// inteira do caminho; origens com caminho mais fundo que o teto são
/// ignoradas (não recusa o PSBT) e `MAX_ORIGENS` limita o total.
fn origens_bip32(mapa: &Mapa, campo: u8) -> Vec<Origem> {
    mapa.do_tipo(campo)
        .into_iter()
        .filter_map(|campo| {
            let valor = &campo.valor;
            if valor.len() < 4 || (valor.len() - 4) % 4 != 0 {
                return None;
            }
            let mut impressao = [0u8; 4];
            impressao.copy_from_slice(&valor[..4]);
            let caminho: Vec<u32> = valor[4..]
                .as_chunks::<4>()
                .0
                .iter()
                .map(|p| u32::from_le_bytes([p[0], p[1], p[2], p[3]]))
                .collect();
            if caminho.len() > MAX_NIVEIS_ORIGEM {
                return None;
            }
            Some(Origem {
                chave: campo.chave[1..].to_vec(),
                impressao,
                caminho,
                folhas: 0,
            })
        })
        .take(MAX_ORIGENS)
        .collect()
}

/// Origens do Taproot (0x16 em entradas, 0x07 em saídas). Mesmos tetos do
/// BIP32: caminho mais fundo que o teto é ignorado e `MAX_ORIGENS` limita o
/// total, para um PSBT hostil não forçar derivações caras.
fn origens_tap(mapa: &Mapa, campo: u8) -> Vec<Origem> {
    mapa.do_tipo(campo)
        .into_iter()
        .filter_map(|campo| {
            let valor = &campo.valor;
            let mut pos = 0usize;
            let n = crate::nucleo::tx::ler_varint(valor, &mut pos)? as usize;
            pos += n * 32;
            if pos > valor.len()
                || valor.len() - pos < 4
                || !(valor.len() - pos - 4).is_multiple_of(4)
            {
                return None;
            }
            let mut impressao = [0u8; 4];
            impressao.copy_from_slice(&valor[pos..pos + 4]);
            let caminho: Vec<u32> = valor[pos + 4..]
                .as_chunks::<4>()
                .0
                .iter()
                .map(|p| u32::from_le_bytes([p[0], p[1], p[2], p[3]]))
                .collect();
            if caminho.len() > MAX_NIVEIS_ORIGEM {
                return None;
            }
            Some(Origem {
                chave: campo.chave[1..].to_vec(),
                impressao,
                caminho,
                folhas: n,
            })
        })
        .take(MAX_ORIGENS)
        .collect()
}

pub fn path_text(indices: &[u32]) -> String {
    let mut s = String::from("m");
    for v in indices {
        s.push('/');
        if *v >= ENDURECIDO {
            s.push_str(&(v - ENDURECIDO).to_string());
            s.push('\'');
        } else {
            s.push_str(&v.to_string());
        }
    }
    s
}

struct Alvo<'a> {
    tipo: Tipo,
    script: &'a [u8],
}

fn procura(
    carteira: &Carteira,
    mestre: &mut Option<Xpriv>,
    origens: Vec<Origem>,
    tipo: Tipo,
    script: &[u8],
    lang: IdiomaUi,
    orcamento: &mut Orcamento,
) -> Result<Option<ChaveDerivada>, String> {
    let alvo = Alvo { tipo, script };
    for origem in origens {
        if orcamento.esgotado() {
            break;
        }
        if tipo == Tipo::P2tr {
            // Só key path: origem com hash de folha não assina aqui.
            if origem.folhas != 0 {
                continue;
            }
        }
        if let Some(k) = candidato(carteira, mestre, &origem, &alvo, lang, orcamento)? {
            return Ok(Some(k));
        }
    }
    Ok(None)
}

fn candidato(
    carteira: &Carteira,
    mestre: &mut Option<Xpriv>,
    origem: &Origem,
    alvo: &Alvo<'_>,
    lang: IdiomaUi,
    orcamento: &mut Orcamento,
) -> Result<Option<ChaveDerivada>, String> {
    let indices = &origem.caminho;
    let bem_formado = indices.len() >= 5
        && indices[indices.len() - 2] < ENDURECIDO
        && indices[indices.len() - 1] < ENDURECIDO;
    let chain = if bem_formado {
        indices[indices.len() - 2]
    } else {
        0
    };
    let index = if bem_formado {
        indices[indices.len() - 1]
    } else {
        0
    };
    let prefixo = if indices.len() >= 3 {
        path_text(&indices[..3])
    } else {
        String::new()
    };
    let conta_prefixo = carteira.contas.iter().find(|c| c.path == prefixo);
    let da_raiz = origem.impressao == carteira.mestre;

    // Caminho de cinco níveis, com a conta no prefixo e a impressão da raiz
    // ou da conta.
    if indices.len() == 5 && bem_formado {
        if let Some(conta) = conta_prefixo {
            if da_raiz || origem.impressao == conta.fingerprint {
                if let Some(k) = tentar_conta(conta, chain, index, origem, alvo, orcamento) {
                    return Ok(Some(k));
                }
            }
        }
    }

    if da_raiz {
        if bem_formado {
            // O prefixo não identifica a conta quando a xpub é simples (BIP44
            // e BIP86 usam a mesma versão): as quatro entram como candidatas.
            for conta in &carteira.contas {
                if let Some(k) = tentar_conta(conta, chain, index, origem, alvo, orcamento) {
                    return Ok(Some(k));
                }
            }
            if indices.len() != 5 {
                if let Some(k) = tentar_caminho(carteira, mestre, origem, alvo, lang, orcamento)? {
                    return Ok(Some(k));
                }
            }
        } else if let Some(k) = tentar_caminho(carteira, mestre, origem, alvo, lang, orcamento)? {
            return Ok(Some(k));
        }
        return Ok(None);
    }

    if let Some(conta) = conta_prefixo {
        if origem.impressao == conta.fingerprint {
            if indices.len() == 5 && bem_formado {
                if let Some(k) = tentar_conta(conta, chain, index, origem, alvo, orcamento) {
                    return Ok(Some(k));
                }
            } else if let Some(k) = tentar_caminho(carteira, mestre, origem, alvo, lang, orcamento)?
            {
                return Ok(Some(k));
            }
        }
    }
    if bem_formado {
        for conta in carteira
            .contas
            .iter()
            .filter(|c| c.fingerprint == origem.impressao)
        {
            if let Some(k) = tentar_conta(conta, chain, index, origem, alvo, orcamento) {
                return Ok(Some(k));
            }
        }
    }
    Ok(None)
}

fn tentar_conta(
    conta: &ContaPublica,
    chain: u32,
    index: u32,
    origem: &Origem,
    alvo: &Alvo<'_>,
    orcamento: &mut Orcamento,
) -> Option<ChaveDerivada> {
    if !orcamento.cobrar(1) {
        return None;
    }
    let filho = conta.xpub.derivar(chain)?;
    if !orcamento.cobrar(1) {
        return None;
    }
    let filho = filho.derivar(index)?;
    let chave = filho.ponto;
    if !bate(&chave, origem, alvo.tipo) {
        return None;
    }
    if script_de_pub(&chave, alvo.tipo)? != alvo.script {
        return None;
    }
    let mut caminho = conta.caminho.clone();
    caminho.push(chain);
    caminho.push(index);
    Some(chave_derivada(caminho, chain, index, alvo.tipo, chave))
}

fn tentar_caminho(
    carteira: &Carteira,
    mestre: &mut Option<Xpriv>,
    origem: &Origem,
    alvo: &Alvo<'_>,
    lang: IdiomaUi,
    orcamento: &mut Orcamento,
) -> Result<Option<ChaveDerivada>, String> {
    let custo = origem.caminho.len().saturating_add(1);
    if !orcamento.cobrar(custo) {
        return Ok(None);
    }
    if mestre.is_none() {
        *mestre = Some(carteira.privada(lang)?);
    }
    let raiz = mestre.as_ref().expect("mestre preenchido acima");
    let mut no = raiz.clone();
    for indice in &origem.caminho {
        no = no
            .derivar(*indice)
            .ok_or_else(|| lang.t(Txt::CaminhoDerivacaoInvalido).to_string())?;
    }
    let chave = Ponto::multiplicar_gerador(&no.chave);
    if !bate(&chave, origem, alvo.tipo) {
        return Ok(None);
    }
    if script_de_pub(&chave, alvo.tipo).as_deref() != Some(alvo.script) {
        return Ok(None);
    }
    let indices = &origem.caminho;
    let (chain, index) = if indices.len() >= 2 {
        (indices[indices.len() - 2], indices[indices.len() - 1])
    } else {
        (0, 0)
    };
    Ok(Some(chave_derivada(
        indices.clone(),
        chain,
        index,
        alvo.tipo,
        chave,
    )))
}

/// Só é saída própria (troco/recebimento) o caminho exato de uma das contas
/// da sessão, com ramo 0 ou 1, índice dentro do limite e o mesmo tipo de
/// script da conta. Qualquer outro caminho derivado da seed fica externo: o
/// assinador não pode chamar de troco um destino que a carteira não varre.
fn destino_da_saida(carteira: &Carteira, chave: &ChaveDerivada) -> Destino {
    let indices = &chave.caminho;
    if indices.len() != 5 {
        return Destino::Externo;
    }
    if indices[3] >= ENDURECIDO || indices[4] >= ENDURECIDO || indices[4] >= LIMITE_INDICE_SAIDA {
        return Destino::Externo;
    }
    let Some(conta) = carteira
        .contas
        .iter()
        .find(|c| c.caminho.as_slice() == &indices[..3])
    else {
        return Destino::Externo;
    };
    if conta.tipo != chave.tipo {
        return Destino::Externo;
    }
    match indices[3] {
        0 => Destino::Recebimento,
        1 => Destino::Troco,
        _ => Destino::Externo,
    }
}

fn chave_derivada(
    caminho: Vec<u32>,
    chain: u32,
    index: u32,
    tipo: Tipo,
    chave: Ponto,
) -> ChaveDerivada {
    let pubkey = chave.comprimido().expect("chave válida");
    ChaveDerivada {
        path: path_text(&caminho),
        caminho,
        chain,
        index,
        tipo,
        pubkey,
    }
}

fn bate(chave: &Ponto, origem: &Origem, tipo: Tipo) -> bool {
    if tipo == Tipo::P2tr {
        if origem.chave.len() != 32 {
            return false;
        }
        return chave
            .com_y_par()
            .and_then(|p| p.x_apenas())
            .map(|x| x.as_slice() == origem.chave.as_slice())
            .unwrap_or(false);
    }
    match chave.comprimido() {
        Some(comprimida) => comprimida.as_slice() == origem.chave.as_slice(),
        None => false,
    }
}

/* --------------------------------------------------------------- análise */

fn prevout(psbt: &Psbt, i: usize, lang: IdiomaUi) -> Result<(TxOut, bool), String> {
    let mapa = &psbt.entradas[i];
    if let Some(valor) = mapa.simples(0x00) {
        let (tx, fim) = Transacao::ler(valor).ok_or(lang.t(Txt::NonWitnessInvalido))?;
        if fim != valor.len() {
            return Err(lang.t(Txt::NonWitnessBytesExtras).into());
        }
        let outpoint = &psbt.tx.entradas[i].anterior;
        if tx.txid() != outpoint.txid {
            return Err(lang.t(Txt::NonWitnessTxidInconsistente).into());
        }
        let saida = tx
            .saidas
            .get(outpoint.vout as usize)
            .ok_or(lang.t(Txt::NonWitnessSemSaida))?;
        return Ok((saida.clone(), true));
    }
    if let Some(valor) = mapa.simples(0x01) {
        let mut pos = 0usize;
        let saida = TxOut::ler(valor, &mut pos).ok_or(lang.t(Txt::WitnessInvalido))?;
        if pos != valor.len() {
            return Err(lang.t(Txt::WitnessBytesExtras).into());
        }
        return Ok((saida, false));
    }
    Err(lang.t(Txt::EntradaSemUtxo).into())
}

pub fn analisar_em(bytes: &[u8], carteira: &Carteira, lang: IdiomaUi) -> Result<Analise, String> {
    let psbt = nucleo_psbt::ler(bytes)?;

    if psbt.tx.entradas.is_empty() {
        return Err(lang.t(Txt::PsbtSemEntradas).into());
    }
    if psbt.tx.saidas.is_empty() {
        return Err(lang.t(Txt::PsbtSemSaidas).into());
    }
    if !outpoints_unicos(&psbt.tx) {
        return Err(lang.t(Txt::OutpointRepetido).into());
    }

    let mut mestre: Option<Xpriv> = None;
    let mut orcamento = Orcamento::novo();
    let ja_assinado = psbt.entradas.iter().any(assinado);

    let mut entradas = Vec::with_capacity(psbt.entradas.len());
    let mut total_in = 0u64;
    for i in 0..psbt.entradas.len() {
        let mapa = &psbt.entradas[i];
        let (prev, tem_nwu) = prevout(&psbt, i, lang)?;
        let tipo = tipo_da_entrada(&prev.script, lang)?;

        // Com os dois UTXOs presentes, eles têm de descrever o mesmo gasto.
        if tem_nwu {
            if let Some(valor) = mapa.simples(0x01) {
                let mut pos = 0usize;
                let declarado = TxOut::ler(valor, &mut pos).ok_or(lang.t(Txt::WitnessInvalido))?;
                if declarado != prev {
                    return Err(lang.t(Txt::UtxosDiferentes).into());
                }
            }
        }

        if mapa.simples(0x05).is_some() {
            return Err(lang.t(Txt::WitnessScriptNaoSuportado).into());
        }
        if mapa.do_tipo(0x14).iter().any(|c| c.chave.len() > 1)
            || mapa.do_tipo(0x15).iter().any(|c| c.chave.len() > 1)
            || mapa.simples(0x18).is_some()
        {
            return Err(lang.t(Txt::TaprootScriptPathNaoSuportado).into());
        }
        if mapa.simples(0x11).is_some() || mapa.simples(0x12).is_some() {
            return Err(lang.t(Txt::TimeLockNaoSuportado).into());
        }

        let origens = if tipo == Tipo::P2tr {
            origens_tap(mapa, 0x16)
        } else {
            origens_bip32(mapa, 0x06)
        };
        let chave = procura(
            carteira,
            &mut mestre,
            origens,
            tipo,
            &prev.script,
            lang,
            &mut orcamento,
        )?;

        if chave.is_none() && !ja_assinado {
            return Err(lang.t(Txt::EntradaSemOrigemBip32).into());
        }
        if let Some(k) = &chave {
            let ponto = Ponto::de_sec1(&k.pubkey).ok_or(lang.t(Txt::ChavePublicaInvalida))?;
            let esperado = script_de_pub(&ponto, tipo).ok_or(lang.t(Txt::ScriptDaChaveInvalido))?;
            if esperado != prev.script {
                return Err(lang.t(Txt::OrigemBip32Inconsistente).into());
            }
        }

        if !ja_assinado {
            let hash = match mapa.simples(0x03) {
                Some(v) => u32::from_le_bytes(
                    v.try_into()
                        .map_err(|_| lang.t(Txt::SighashTamanhoErrado).to_string())?,
                ),
                None => {
                    if tipo == Tipo::P2tr {
                        0x00
                    } else {
                        0x01
                    }
                }
            };
            if tipo == Tipo::P2tr && hash != 0x00 {
                return Err(lang.fmt(Txt::SighashTaproot, &[&hash.to_string()]));
            }
            if tipo != Tipo::P2tr && hash != 0x01 {
                return Err(lang.fmt(Txt::SighashForaTaproot, &[&hash.to_string()]));
            }
        }

        total_in = total_in
            .checked_add(prev.valor)
            .ok_or(lang.t(Txt::EntradasSomaLimite))?;
        entradas.push(Entrada {
            index: i,
            valor: prev.valor,
            endereco: endereco_do_script(&prev.script),
            script: prev.script.clone(),
            tipo,
            path: chave.as_ref().map(|k| k.path.clone()),
            chave,
        });

        /* O assinador confere o non_witness_utxo depois das validações da entrada;
        a checagem fica aqui para manter a mesma ordem de recusa. */
        if !tem_nwu {
            return Err(lang.t(Txt::EntradaSemNonWitness).into());
        }
    }

    let mut saidas = Vec::with_capacity(psbt.tx.saidas.len());
    let mut total_out = 0u64;
    let mut total_enviado = 0u64;
    for j in 0..psbt.tx.saidas.len() {
        let out = &psbt.tx.saidas[j];
        let mapa = &psbt.saidas[j];
        let classe = classe_do_script(&out.script);
        let tipo = classe.tipo();
        let origem_declarada = mapa.do_tipo(0x02).iter().any(|c| c.chave.len() > 1)
            || mapa.do_tipo(0x07).iter().any(|c| c.chave.len() > 1);

        let (destino, path) = match tipo {
            Some(tipo) => {
                let origens = if tipo == Tipo::P2tr {
                    origens_tap(mapa, 0x07)
                } else {
                    origens_bip32(mapa, 0x02)
                };
                let chave = procura(
                    carteira,
                    &mut mestre,
                    origens,
                    tipo,
                    &out.script,
                    lang,
                    &mut orcamento,
                )?;
                match chave {
                    Some(k) => {
                        let d = destino_da_saida(carteira, &k);
                        (d, Some(k.path.clone()))
                    }
                    None => (Destino::Externo, None),
                }
            }
            /* P2WSH não tem tipo no contrato, mas não é "não padronizado":
            fica externo. A varredura com tipo errado só casaria por engano. */
            None if matches!(classe, Classe::P2wsh) => (Destino::Externo, None),
            None => (Destino::Outro, None),
        };

        total_out = total_out
            .checked_add(out.valor)
            .ok_or(lang.t(Txt::SaidasSomaLimite))?;
        if destino != Destino::Troco {
            total_enviado = total_enviado
                .checked_add(out.valor)
                .ok_or(lang.t(Txt::SaidasSomaLimite))?;
        }
        saidas.push(Saida {
            index: j,
            valor: out.valor,
            endereco: endereco_do_script(&out.script),
            script: out.script.clone(),
            tipo,
            destino,
            origem_declarada,
            path,
        });
    }

    if saidas.iter().any(|s| s.destino == Destino::Outro) {
        return Err(lang.t(Txt::SaidaNaoPadronizada).into());
    }
    /* A política declara 1 destino externo + no máximo 1 troco: duas saídas
    próprias de troco embaçam o resumo (qual delas volta para a carteira?) e
    o assinador recusa antes de mostrar qualquer número. */
    if saidas
        .iter()
        .filter(|s| s.destino == Destino::Troco)
        .count()
        > 1
    {
        return Err(lang.t(Txt::MaisDeUmTroco).into());
    }
    let externas: Vec<&Saida> = saidas
        .iter()
        .filter(|s| s.destino == Destino::Externo)
        .collect();
    if externas.len() > 1 {
        if externas.iter().any(|s| !s.origem_declarada) {
            return Err(lang.t(Txt::SaidaSemOrigemBip32).into());
        }
        return Err(lang.t(Txt::MaisDeUmDestinoExterno).into());
    }
    if total_in < total_out {
        return Err(lang.t(Txt::SaidasMaioresEntradas).into());
    }
    let fee = total_in - total_out;
    if fee == 0 {
        return Err(lang.t(Txt::TaxaZero).into());
    }
    let vsize_estimado = estimar_vsize(&entradas, &saidas);

    let mut sequencias: Vec<u32> = Vec::new();
    for entrada in &psbt.tx.entradas {
        if !sequencias.contains(&entrada.sequencia) {
            sequencias.push(entrada.sequencia);
        }
    }
    let rbf = psbt.tx.entradas.iter().any(|i| i.sequencia < 0xffff_fffe);

    let txid_unsigned = psbt.tx.txid_hex();
    let txid_estimado_tipo = entradas
        .iter()
        .any(|e| matches!(e.tipo, Tipo::P2pkh | Tipo::P2shP2wpkh));
    /* PSBT finalizado tem vsize e txid reais; só os campos finais permitem
    montar a transação. */
    let finalizado = psbt.entradas.iter().all(|mapa| {
        mapa.simples(0x07).map(|v| !v.is_empty()).unwrap_or(false)
            || mapa.simples(0x08).map(|v| !v.is_empty()).unwrap_or(false)
    });
    let (txid, vsize, txid_estimado) = if ja_assinado && finalizado {
        match nucleo_psbt::transacao_final(&psbt) {
            Ok(tx) => (tx.txid_hex(), tx.vsize() as u64, false),
            Err(_) => (txid_unsigned, vsize_estimado, txid_estimado_tipo),
        }
    } else {
        (txid_unsigned, vsize_estimado, txid_estimado_tipo)
    };
    let feerate = if vsize > 0 {
        fee as f64 / vsize as f64
    } else {
        0.0
    };
    let fee_acima_500 = feerate > 500.0;
    let vsize_ainda_estimado = !(ja_assinado && finalizado);
    let locktime = psbt.tx.locktime;

    Ok(Analise {
        txid,
        psbt,
        entradas,
        saidas,
        total_enviado,
        fee,
        vsize,
        vsize_estimado: vsize_ainda_estimado,
        feerate,
        fee_acima_500,
        txid_estimado,
        ja_assinado,
        locktime,
        sequencias,
        rbf,
    })
}

/* --------------------------------------------------------------- assinar */

pub fn assinar_em(
    bytes: &[u8],
    carteira: &Carteira,
    aux: &mut dyn FnMut() -> [u8; 32],
    lang: IdiomaUi,
) -> Result<Assinado, String> {
    let analise = analisar_em(bytes, carteira, lang)?;
    if analise.ja_assinado {
        return Err(lang.t(Txt::PsbtJaAssinado).into());
    }
    let mut psbt = analise.psbt.clone();
    let mestre = carteira.privada(lang)?;

    let mut chaves = Vec::with_capacity(analise.entradas.len());
    for entrada in &analise.entradas {
        let chave = entrada
            .chave
            .as_ref()
            .ok_or(lang.t(Txt::EntradaSemChaveAssinador))?;
        let mut no = mestre.clone();
        for indice in &chave.caminho {
            no = no
                .derivar(*indice)
                .ok_or(lang.t(Txt::CaminhoDerivacaoInvalidoAssinar))?;
        }
        let ponto = Ponto::multiplicar_gerador(&no.chave);
        let esperado = script_de_pub(&ponto, chave.tipo).ok_or(lang.t(Txt::ChaveInvalida))?;
        if esperado != entrada.script {
            return Err(lang.t(Txt::ChaveDerivadaNaoCorresponde).into());
        }
        chaves.push(ChaveDeEntrada {
            indice: entrada.index,
            tipo: chave.tipo,
            segredo: no.chave,
            caminho: chave.caminho.clone(),
            impressao: carteira.mestre,
            publica: ponto.comprimido().ok_or(lang.t(Txt::ChaveInvalida))?,
        });
    }

    let sorteio = aux;
    nucleo_psbt::assinar(&mut psbt, &chaves, |_| Ok(sorteio()))?;

    let final_tx = nucleo_psbt::transacao_final(&psbt)?;
    // Em PSBT só de segwit/Taproot o scriptSig é vazio, então o txid final é
    // o mesmo que a revisão mostrou; em P2PKH/P2SH-P2WPKH o scriptSig entra
    // no txid e a comparação não vale.
    let script_sig_muda_txid = analise
        .entradas
        .iter()
        .any(|e| matches!(e.tipo, Tipo::P2pkh | Tipo::P2shP2wpkh));
    if !script_sig_muda_txid && final_tx.txid_hex() != analise.txid {
        return Err(lang.t(Txt::TxidFinalDiferente).into());
    }
    // Confere a PSBT final montada (assinatura, scriptSig/testemunha e o
    // vínculo com o prevout) antes de entregar o resultado a quem grava.
    for entrada in &analise.entradas {
        let ok = if entrada.tipo == Tipo::P2tr {
            nucleo_psbt::verificar_final_schnorr(&psbt, entrada.index)
        } else {
            nucleo_psbt::verificar_final_ecdsa(&psbt, entrada.index, entrada.tipo)
        };
        if !ok {
            return Err(lang.fmt(Txt::AssinaturaNaoVerifica, &[&entrada.index.to_string()]));
        }
    }
    let fee = nucleo_psbt::taxa(&psbt)?;
    Ok(Assinado {
        psbt_base64: psbt.base64(),
        tx_hex: crate::nucleo::base64::codificar_hex(&final_tx.serializar()),
        txid: final_tx.txid_hex(),
        vsize: final_tx.vsize() as u64,
        fee,
    })
}

/// `aux_rand` do Schnorr a partir do CSPRNG do sistema.
pub fn aux_do_sistema() -> [u8; 32] {
    *crate::nucleo::entropia::do_sistema()
}

/// Aceita o arquivo PSBT em base64, hexadecimal ou no formato binário do
/// BIP174 (`psbt\xff…`).
pub fn decodificar_arquivo_em(bytes: &[u8], lang: IdiomaUi) -> Result<Vec<u8>, String> {
    // O `.psbt` canônico do BIP174 é binário; o seletor de arquivo entrega os
    // bytes crus, então este atalho evita recusar o formato que a rede usa.
    if bytes.starts_with(b"psbt\xff") {
        return Ok(bytes.to_vec());
    }
    let texto = std::str::from_utf8(bytes).map_err(|_| lang.t(Txt::ArquivoNaoPsbt).to_string())?;
    let compacto: String = texto.chars().filter(|c| !c.is_whitespace()).collect();
    if compacto.is_empty() {
        return Err(lang.t(Txt::ArquivoPsbtVazio).into());
    }
    if compacto.len().is_multiple_of(2) && compacto.bytes().all(|b| b.is_ascii_hexdigit()) {
        crate::nucleo::base64::decodificar_hex(&compacto)
            .ok_or_else(|| lang.t(Txt::PsbtHexInvalido).to_string())
    } else {
        crate::nucleo::base64::decodificar_base64(&compacto)
            .ok_or_else(|| lang.t(Txt::PsbtBase64Invalido).to_string())
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn o_tipo_so_existe_para_os_scripts_do_contrato() {
        assert_eq!(
            classe_do_script(
                &[0x00, 0x14]
                    .iter()
                    .chain(&[0u8; 20])
                    .copied()
                    .collect::<Vec<_>>()
            )
            .tipo(),
            Some(Tipo::P2wpkh)
        );
        let p2wsh: Vec<u8> = [&[0x00u8, 0x20][..], &[0u8; 32]].concat();
        assert!(classe_do_script(&p2wsh).tipo().is_none());
        let op_return = [0x6au8, 0x01, 0x00];
        assert!(classe_do_script(&op_return).tipo().is_none());
    }

    #[test]
    fn estimativa_de_vsize_cresce_com_as_entradas() {
        let entrada = |tipo| Entrada {
            index: 0,
            valor: 1,
            script: vec![0u8; 22],
            tipo,
            endereco: String::new(),
            path: None,
            chave: None,
        };
        let saida = Saida {
            index: 0,
            valor: 1,
            script: vec![0u8; 22],
            tipo: Some(Tipo::P2wpkh),
            endereco: String::new(),
            destino: Destino::Externo,
            origem_declarada: false,
            path: None,
        };
        let uma = estimar_vsize(&[entrada(Tipo::P2wpkh)], std::slice::from_ref(&saida));
        let duas = estimar_vsize(
            &[entrada(Tipo::P2wpkh), entrada(Tipo::P2wpkh)],
            std::slice::from_ref(&saida),
        );
        assert!(duas > uma);
        // P2PKH pesa mais que P2WPKH na mesma transação.
        let caro = estimar_vsize(&[entrada(Tipo::P2pkh)], &[saida]);
        assert!(caro > uma);
    }

    #[test]
    fn caminho_vira_texto_do_bip32() {
        assert_eq!(
            path_text(&[ENDURECIDO | 84, ENDURECIDO, ENDURECIDO, 0, 7]),
            "m/84'/0'/0'/0/7"
        );
    }

    #[test]
    fn fingerprint_de_hex() {
        assert_eq!(
            fp_de_hex("73c5da0a", IdiomaUi::Pt).unwrap(),
            [0x73, 0xc5, 0xda, 0x0a]
        );
        assert!(fp_de_hex("73c5", IdiomaUi::Pt).is_err());
        assert!(fp_de_hex("zzzzzzzz", IdiomaUi::Pt).is_err());
    }

    #[test]
    fn aux_do_sistema_e_fresco_e_nao_e_zero() {
        // A probabilidade de duas leituras de 256 bits coincidirem é 2^-256;
        // um `aux` constante ou zerado reproduziria o modo aleatório quebrado.
        let a = aux_do_sistema();
        let b = aux_do_sistema();
        assert_ne!(a, [0u8; 32]);
        assert_ne!(a, b);
    }

    #[test]
    fn outpoint_repetido_e_recusado() {
        use crate::nucleo::tx::TxIn;
        let tx = Transacao {
            versao: 2,
            entradas: vec![
                TxIn {
                    anterior: OutPoint {
                        txid: [0x11; 32],
                        vout: 0,
                    },
                    script_sig: Vec::new(),
                    sequencia: 0xffff_ffff,
                },
                TxIn {
                    anterior: OutPoint {
                        txid: [0x11; 32],
                        vout: 0,
                    },
                    script_sig: Vec::new(),
                    sequencia: 0xffff_ffff,
                },
            ],
            saidas: Vec::new(),
            locktime: 0,
            testemunhas: Vec::new(),
        };
        assert!(!outpoints_unicos(&tx));
        let mut unico = tx;
        unico.entradas[1].anterior.vout = 1;
        assert!(outpoints_unicos(&unico));
    }

    #[test]
    fn script_de_testemunha_exige_o_tamanho_no_segundo_byte() {
        let mut p2wpkh = vec![0x00, 0x14];
        p2wpkh.extend_from_slice(&[0u8; 20]);
        assert!(matches!(classe_do_script(&p2wpkh), Classe::P2wpkh));
        let mut malformado = p2wpkh.clone();
        malformado[1] = 0x13;
        assert!(matches!(classe_do_script(&malformado), Classe::Outro));

        let mut p2wsh = vec![0x00, 0x20];
        p2wsh.extend_from_slice(&[0u8; 32]);
        assert!(matches!(classe_do_script(&p2wsh), Classe::P2wsh));
        let mut malformado = p2wsh.clone();
        malformado[1] = 0x13;
        assert!(matches!(classe_do_script(&malformado), Classe::Outro));

        let mut p2tr = vec![0x51, 0x20];
        p2tr.extend_from_slice(&[0u8; 32]);
        assert!(matches!(classe_do_script(&p2tr), Classe::P2tr));
        let mut malformado = p2tr.clone();
        malformado[1] = 0x13;
        assert!(matches!(classe_do_script(&malformado), Classe::Outro));
    }

    /// Chave de um campo de origem (0x06/0x16): o tipo + a chave em si,
    /// distinta por `i` para montar mapas com muitos campos.
    fn chave_de_origem(tipo: u8, tam_chave: usize, i: u8) -> Vec<u8> {
        let mut chave = vec![tipo];
        chave.resize(1 + tam_chave, i);
        chave
    }

    /// Valor de um BIP32 derivation: impressão de 4 bytes + `niveis` índices.
    fn valor_bip32(niveis: usize) -> Vec<u8> {
        let mut valor = vec![0xaa, 0xbb, 0xcc, 0xdd];
        for i in 0..niveis {
            valor.extend_from_slice(&(i as u32).to_le_bytes());
        }
        valor
    }

    /// Valor de um tap_bip32_derivation: varint com zero folhas (só key path)
    /// + impressão de 4 bytes + `niveis` índices.
    fn valor_tap(niveis: usize) -> Vec<u8> {
        let mut valor = vec![0x00];
        valor.extend_from_slice(&[0xaa, 0xbb, 0xcc, 0xdd]);
        for i in 0..niveis {
            valor.extend_from_slice(&(i as u32).to_le_bytes());
        }
        valor
    }

    #[test]
    fn origem_bip32_com_caminho_fundo_demais_e_ignorada() {
        let mut mapa = Mapa::default();
        mapa.definir(
            chave_de_origem(0x06, 33, 0),
            valor_bip32(MAX_NIVEIS_ORIGEM + 1),
        );
        assert!(origens_bip32(&mapa, 0x06).is_empty());
    }

    #[test]
    fn origens_bip32_cortam_no_teto_de_origens() {
        let mut mapa = Mapa::default();
        for i in 0..100 {
            mapa.definir(chave_de_origem(0x06, 33, i), valor_bip32(1));
        }
        assert_eq!(origens_bip32(&mapa, 0x06).len(), MAX_ORIGENS);
    }

    #[test]
    fn origem_tap_com_caminho_fundo_demais_e_ignorada() {
        let mut mapa = Mapa::default();
        mapa.definir(
            chave_de_origem(0x16, 32, 0),
            valor_tap(MAX_NIVEIS_ORIGEM + 1),
        );
        assert!(origens_tap(&mapa, 0x16).is_empty());
    }

    #[test]
    fn origens_tap_cortam_no_teto_de_origens() {
        let mut mapa = Mapa::default();
        for i in 0..100 {
            mapa.definir(chave_de_origem(0x16, 32, i), valor_tap(1));
        }
        assert_eq!(origens_tap(&mapa, 0x16).len(), MAX_ORIGENS);
    }
}
