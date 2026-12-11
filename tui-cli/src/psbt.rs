//! PSBT v0: leitura, revisão e assinatura, com as mesmas regras do Cofre
//! (`public/cofre-btc.html`, `analyzePsbt`/`signPsbt`).
//!
//! O contrato é o do Cofre: o assinador só aceita p2pkh, p2sh-p2wpkh, p2wpkh
//! e p2tr key path; exige `non_witness_utxo` em todas as entradas, uma única
//! saída externa (o troco tem de ser identificável), taxa maior que zero e
//! `SIGHASH_ALL` fora do Taproot / `SIGHASH_DEFAULT` dentro. Já assinado é
//! exibido, nunca assinado de novo. A análise usa as chaves públicas das
//! contas; a derivação privada só entra no caminho fora do padrão de cinco
//! níveis (o Cofre também deriva a raiz nesse caso) e no momento de assinar.
//!
//! A paridade é conferida por `tests/psbt.rs` contra
//! `tests/psbt-vectors.json`, gerado pelo próprio núcleo do Cofre.

use crate::contas::Derivada;
use bip39::Mnemonic;
use bitcoin::base64::engine::general_purpose::STANDARD as BASE64;
use bitcoin::base64::Engine as _;
use bitcoin::bip32::{ChildNumber, DerivationPath, Fingerprint, Xpriv, Xpub};
use bitcoin::ecdsa;
use bitcoin::hashes::Hash as _;
use bitcoin::key::{CompressedPublicKey, Keypair, TapTweak, XOnlyPublicKey};
use bitcoin::psbt::{Input as PsbtInput, Psbt};
use bitcoin::secp256k1::{Message, Secp256k1};
use bitcoin::sighash::{EcdsaSighashType, Prevouts, SighashCache, TapSighashType};
use bitcoin::taproot::TapLeafHash;
use bitcoin::{
    Address, Amount, KnownHrp, Network, NetworkKind, OutPoint, Script, ScriptBuf, TxOut, Txid,
    Witness,
};
use std::collections::BTreeMap;
use zeroize::Zeroizing;

/* ------------------------------------------------------------------ tipos */

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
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

    /// Peso da entrada, em unidades de peso, como no Cofre: 148, 91, 68 e
    /// 57,75 vB. O vsize estimado arredonda a soma para cima.
    fn peso(self) -> u64 {
        match self {
            Tipo::P2pkh => 592,
            Tipo::P2shP2wpkh => 364,
            Tipo::P2wpkh => 272,
            Tipo::P2tr => 231,
        }
    }

    fn segwit(self) -> bool {
        self != Tipo::P2pkh
    }
}

/// Conta pública da sessão: o xpub da conta (o que o lado watch-only tem) e a
/// impressão digital dela, que o PSBT do Monitor declara.
pub struct ContaPublica {
    pub id: &'static str,
    pub path: String,
    pub caminho: DerivationPath,
    pub tipo: Tipo,
    pub xpub: Xpub,
    pub fingerprint: Fingerprint,
}

/// Sessão de análise/assinatura. Guarda a frase e a frase secreta para a
/// derivação privada no momento de assinar; a análise usa as contas públicas,
/// exceto o caminho fora do padrão de cinco níveis, que exige a raiz (como no
/// Cofre). Os dados acompanham o `Zeroizing` de `app::Chave`.
pub struct Carteira {
    frase: Zeroizing<String>,
    passphrase: Zeroizing<String>,
    pub mestre: Fingerprint,
    pub contas: Vec<ContaPublica>,
}

/// Quem assina uma entrada: o caminho completo que o PSBT declarou (ou o
/// caminho da conta, quando a origem veio por impressão digital).
#[derive(Clone)]
pub struct ChaveDerivada {
    pub caminho: DerivationPath,
    pub path: String,
    pub conta: &'static str,
    pub chain: u32,
    pub index: u32,
    pub tipo: Tipo,
    pub pubkey: bitcoin::secp256k1::PublicKey,
    pub xonly: Option<XOnlyPublicKey>,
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
    pub outpoint: OutPoint,
    pub valor: u64,
    pub script: ScriptBuf,
    pub tipo: Tipo,
    pub endereco: String,
    pub path: Option<String>,
    pub chave: Option<ChaveDerivada>,
}

#[derive(Clone)]
pub struct Saida {
    pub index: usize,
    pub valor: u64,
    pub script: ScriptBuf,
    /// Tipo do contrato do Cofre; `None` para script fora dele (P2WSH,
    /// witness de outra versão, não padronizado).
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
    pub total_in: u64,
    pub total_out: u64,
    pub fee: u64,
    pub vsize: u64,
    /// O vsize é estimado (PSBT sem finalização) ou o real da transação final.
    pub vsize_estimado: bool,
    pub feerate: f64,
    pub fee_nota: Option<&'static str>,
    pub txid: Txid,
    pub txid_estimado: bool,
    pub ja_assinado: bool,
    pub locktime: u32,
    pub sequencias: Vec<u32>,
    pub rbf: bool,
}

pub struct Assinado {
    pub psbt: Vec<u8>,
    pub psbt_base64: String,
    pub tx_hex: String,
    pub txid: Txid,
    pub vsize: u64,
    pub fee: u64,
    pub total_in: u64,
    pub total_out: u64,
    pub entradas: Vec<Entrada>,
    pub saidas: Vec<Saida>,
}

/* ------------------------------------------------------------- carteira */

impl Carteira {
    pub fn nova(
        frase: &str,
        passphrase: &str,
        fingerprint: &str,
        derivadas: &[Derivada],
    ) -> Result<Self, String> {
        let mestre = fp_de_hex(fingerprint)?;
        let mut contas = Vec::with_capacity(derivadas.len());
        for d in derivadas {
            let xpub = xpub_do_texto(&d.xpub)?;
            let fingerprint = fp_da_xpub(&xpub);
            let caminho: DerivationPath = d
                .path
                .parse()
                .map_err(|e| format!("caminho inválido {}: {e}", d.path))?;
            let tipo = tipo_do_nome(d.kind)?;
            contas.push(ContaPublica {
                id: d.id,
                path: d.path.to_string(),
                caminho,
                tipo,
                xpub,
                fingerprint,
            });
        }
        Ok(Carteira {
            frase: Zeroizing::new(frase.to_string()),
            passphrase: Zeroizing::new(passphrase.to_string()),
            mestre,
            contas,
        })
    }
}

fn tipo_do_nome(nome: &str) -> Result<Tipo, String> {
    match nome {
        "p2pkh" => Ok(Tipo::P2pkh),
        "p2sh-p2wpkh" => Ok(Tipo::P2shP2wpkh),
        "p2wpkh" => Ok(Tipo::P2wpkh),
        "p2tr" => Ok(Tipo::P2tr),
        outro => Err(format!("tipo de endereço desconhecido: {outro}")),
    }
}

fn fp_de_hex(texto: &str) -> Result<Fingerprint, String> {
    let bytes = hex_decode(texto).ok_or("impressão digital inválida")?;
    if bytes.len() != 4 {
        return Err("impressão digital inválida".into());
    }
    Ok(Fingerprint::from([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

/// O xpub exibido pode ser zpub/ypub (BIP49/84). Para a análise, só os 78
/// bytes importam: troca a versão pela xpub e lê a chave pública.
fn xpub_do_texto(texto: &str) -> Result<Xpub, String> {
    let mut bytes =
        bitcoin::base58::decode_check(texto).map_err(|e| format!("xpub inválida: {e}"))?;
    if bytes.len() != 78 {
        return Err("xpub inválida: tamanho".into());
    }
    bytes[0..4].copy_from_slice(&0x0488_b21e_u32.to_be_bytes());
    Xpub::decode(&bytes).map_err(|e| format!("xpub inválida: {e}"))
}

fn fp_da_xpub(xpub: &Xpub) -> Fingerprint {
    let id = xpub.identifier().to_byte_array();
    Fingerprint::from([id[0], id[1], id[2], id[3]])
}

fn master_priv(c: &Carteira) -> Result<Xpriv, String> {
    let lang = Mnemonic::language_of(c.frase.as_str())
        .map_err(|e| format!("frase não reconhecida em nenhuma lista do BIP39: {e}"))?;
    let mnemonic =
        Mnemonic::parse_in(lang, c.frase.as_str()).map_err(|e| format!("frase inválida: {e}"))?;
    let seed = Zeroizing::new(mnemonic.to_seed(c.passphrase.as_str()));
    Xpriv::new_master(NetworkKind::Main, seed.as_ref())
        .map_err(|e| format!("BIP32 recusou a seed: {e}"))
}

/* ---------------------------------------------------------------- análise */

pub fn analisar(bytes: &[u8], carteira: &Carteira) -> Result<Analise, String> {
    let psbt = Psbt::deserialize(bytes).map_err(|e| format!("PSBT inválido: {e}"))?;
    if psbt.version != 0 {
        return Err(format!(
            "este PSBT é v{}; o Cofre só lê e assina PSBT v0. Exporte em v0.",
            psbt.version
        ));
    }
    if psbt.unsigned_tx.input.is_empty() {
        return Err("PSBT sem entradas; não há o que assinar.".into());
    }
    if psbt.unsigned_tx.output.is_empty() {
        return Err("PSBT sem saídas; não há para onde enviar.".into());
    }
    for (i, inp) in psbt.unsigned_tx.input.iter().enumerate() {
        if !inp.script_sig.is_empty() {
            return Err(format!(
                "a entrada {i} já tem scriptSig na transação não assinada; PSBT v0 exige scriptSig vazio."
            ));
        }
        if !inp.witness.is_empty() {
            return Err(
                "a transação não assinada veio no formato witness; PSBT v0 exige o formato antigo."
                    .into(),
            );
        }
    }
    if psbt.inputs.len() != psbt.unsigned_tx.input.len()
        || psbt.outputs.len() != psbt.unsigned_tx.output.len()
    {
        return Err("PSBT inválido: mapas de entrada/saída não batem com a transação.".into());
    }

    let secp = Secp256k1::new();
    let mut mestre: Option<Xpriv> = None;
    let ja_assinado = psbt.inputs.iter().any(assinado);

    let mut entradas = Vec::with_capacity(psbt.inputs.len());
    let mut total_in = 0u64;
    for i in 0..psbt.inputs.len() {
        let map = &psbt.inputs[i];
        let (prev, tem_nwu) = prevout(&psbt, i)?;
        let tipo = tipo_da_entrada(&prev.script_pubkey)?;

        if map.witness_script.is_some() {
            return Err("uma entrada: witness_script (P2WSH/multisig) não suportado.".into());
        }
        if !map.tap_script_sigs.is_empty()
            || !map.tap_scripts.is_empty()
            || map.tap_merkle_root.is_some()
        {
            return Err(
                "uma entrada: Taproot com script path não suportado; o Cofre só assina key path."
                    .into(),
            );
        }
        if map
            .unknown
            .keys()
            .any(|k| k.type_value == 0x11 || k.type_value == 0x12)
        {
            return Err(
                "uma entrada: time lock exigido pelo PSBT não suportado; o Cofre não confere travas de tempo."
                    .into(),
            );
        }

        let chave = if tipo == Tipo::P2tr {
            procura(
                carteira,
                &mut mestre,
                map.tap_key_origins_map(),
                tipo,
                &prev.script_pubkey,
                &secp,
            )?
        } else {
            procura(
                carteira,
                &mut mestre,
                map.bip32_map(),
                tipo,
                &prev.script_pubkey,
                &secp,
            )?
        };

        if chave.is_none() && !ja_assinado {
            return Err(
                "uma entrada: sem origem BIP32 de uma chave do Cofre; inclua o caminho de derivação no PSBT."
                    .into(),
            );
        }
        if let Some(k) = &chave {
            let esperado = script_de_pub(&secp, &k.pubkey, tipo);
            if esperado != prev.script_pubkey {
                return Err(
                    "uma entrada: a origem BIP32 deriva uma chave que não corresponde ao script; PSBT inconsistente."
                        .into(),
                );
            }
        }

        if !ja_assinado {
            let hash = map
                .sighash_type
                .map(|h| h.to_u32())
                .unwrap_or(if tipo == Tipo::P2tr { 0x00 } else { 0x01 });
            if tipo == Tipo::P2tr && hash != 0x00 {
                return Err(format!(
                    "uma entrada: SIGHASH {hash} no Taproot; o Cofre só assina SIGHASH_DEFAULT (0x00)."
                ));
            }
            if tipo != Tipo::P2tr && hash != 0x01 {
                return Err(format!(
                    "uma entrada: SIGHASH {hash}; o Cofre só assina SIGHASH_ALL (0x01) fora do Taproot."
                ));
            }
        }

        total_in = total_in
            .checked_add(prev.value.to_sat())
            .ok_or("entradas somam mais que o limite representável")?;
        entradas.push(Entrada {
            index: i,
            outpoint: psbt.unsigned_tx.input[i].previous_output,
            valor: prev.value.to_sat(),
            endereco: endereco_do_script(&prev.script_pubkey),
            script: prev.script_pubkey.clone(),
            tipo,
            path: chave.as_ref().map(|k| k.path.clone()),
            chave,
        });

        /* O Cofre confere o non_witness_utxo depois de todas as validações
        de entrada; a checagem é aqui para manter a mesma ordem de recusa. */
        if !tem_nwu {
            return Err(
                "uma entrada: sem non_witness_utxo; sem a transação anterior o valor não pode ser conferido."
                    .into(),
            );
        }
    }

    let mut saidas = Vec::with_capacity(psbt.outputs.len());
    let mut total_out = 0u64;
    for j in 0..psbt.outputs.len() {
        let out = &psbt.unsigned_tx.output[j];
        let map = &psbt.outputs[j];
        let tipo_saida = classe_do_script(&out.script_pubkey);
        let tipo = tipo_saida.tipo();
        let origem_declarada = !map.bip32_derivation.is_empty() || !map.tap_key_origins.is_empty();

        let (destino, path) = match tipo {
            Some(tipo) => {
                let chave = if tipo == Tipo::P2tr {
                    procura(
                        carteira,
                        &mut mestre,
                        map.tap_key_origins_map(),
                        tipo,
                        &out.script_pubkey,
                        &secp,
                    )?
                } else {
                    procura(
                        carteira,
                        &mut mestre,
                        map.bip32_map(),
                        tipo,
                        &out.script_pubkey,
                        &secp,
                    )?
                };
                match chave {
                    Some(k) => {
                        let d = if k.chain == 1 {
                            Destino::Troco
                        } else {
                            Destino::Recebimento
                        };
                        (d, Some(k.path.clone()))
                    }
                    None => (Destino::Externo, None),
                }
            }
            /* P2WSH também não tem tipo no contrato, mas o Cofre não o trata
            como script não padronizado: não acha chave e a saída fica
            externa. A busca com tipo errado só poderia casar por engano, e
            o script confere antes de qualquer chave — por isso a saída não
            passa pela varredura. */
            None if matches!(tipo_saida, Classe::P2wsh) => (Destino::Externo, None),
            None => (Destino::Outro, None),
        };

        total_out = total_out
            .checked_add(out.value.to_sat())
            .ok_or("saídas somam mais que o limite representável")?;
        saidas.push(Saida {
            index: j,
            valor: out.value.to_sat(),
            endereco: endereco_do_script(&out.script_pubkey),
            script: out.script_pubkey.clone(),
            tipo,
            destino,
            origem_declarada,
            path,
        });
    }

    if saidas.iter().any(|s| s.destino == Destino::Outro) {
        return Err(
            "uma saída: script não padronizado; o Cofre só assina PSBT com saídas padronizadas."
                .into(),
        );
    }
    let externas: Vec<&Saida> = saidas
        .iter()
        .filter(|s| s.destino == Destino::Externo)
        .collect();
    if externas.len() > 1 {
        if externas.iter().any(|s| !s.origem_declarada) {
            return Err(
                "uma saída: há saída própria sem origem BIP32; o troco não pode ser identificado; confira no coordenador."
                    .into(),
            );
        }
        return Err(
            "uma saída: mais de um destino externo; o Cofre só assina um pagamento externo por PSBT."
                .into(),
        );
    }
    if total_in < total_out {
        return Err(
            "saídas somam mais que as entradas; a taxa seria negativa. PSBT inconsistente.".into(),
        );
    }
    let fee = total_in - total_out;
    if fee == 0 {
        return Err("PSBT com taxa zero: a rede pode recusar a transação.".into());
    }
    let vsize = estimar_vsize(&entradas, &saidas);

    let sequencias = {
        let mut v: Vec<u32> = Vec::new();
        for i in &psbt.unsigned_tx.input {
            if !v.contains(&i.sequence.0) {
                v.push(i.sequence.0);
            }
        }
        v
    };
    let rbf = psbt
        .unsigned_tx
        .input
        .iter()
        .any(|i| i.sequence.0 < 0xffff_fffe);

    let txid_unsigned = psbt.unsigned_tx.compute_txid();
    let txid_estimado_tipo = entradas
        .iter()
        .any(|e| matches!(e.tipo, Tipo::P2pkh | Tipo::P2shP2wpkh));
    /* PSBT finalizado tem vsize e txid reais, como o resumo do Cofre depois de
    assinar; só os campos finais permitem montar a transação. */
    let finalizado = psbt
        .inputs
        .iter()
        .all(|i| i.final_script_sig.is_some() || i.final_script_witness.is_some());
    let (txid, vsize, txid_estimado) = if ja_assinado && finalizado {
        let tx = psbt.clone().extract_tx_unchecked_fee_rate();
        (tx.compute_txid(), tx.vsize() as u64, false)
    } else {
        (txid_unsigned, vsize, txid_estimado_tipo)
    };
    /* Taxa por vB e a marca de taxa alta sempre sobre o vsize em vigor: com o
    PSBT finalizado o vsize é o real, então a taxa exibida não mistura o
    número real com o estimado. */
    let feerate = if vsize > 0 {
        fee as f64 / vsize as f64
    } else {
        0.0
    };
    let fee_nota = if feerate > 500.0 {
        Some("acima de 500 sat/vB")
    } else {
        None
    };
    let vsize_ainda_estimado = !(ja_assinado && finalizado);
    let locktime = psbt.unsigned_tx.lock_time.to_consensus_u32();
    Ok(Analise {
        txid,
        psbt,
        entradas,
        saidas,
        total_in,
        total_out,
        fee,
        vsize,
        vsize_estimado: vsize_ainda_estimado,
        feerate,
        fee_nota,
        txid_estimado,
        ja_assinado,
        locktime,
        sequencias,
        rbf,
    })
}

fn prevout(psbt: &Psbt, i: usize) -> Result<(TxOut, bool), String> {
    let map = &psbt.inputs[i];
    let outpoint = psbt.unsigned_tx.input[i].previous_output;
    let da_witness = map.witness_utxo.clone();
    let do_nwu = match &map.non_witness_utxo {
        Some(tx) => {
            if tx.compute_txid() != outpoint.txid {
                return Err(
                    "uma entrada: non_witness_utxo não corresponde ao txid; PSBT inconsistente."
                        .into(),
                );
            }
            let vout = outpoint.vout as usize;
            let out = tx
                .output
                .get(vout)
                .ok_or("uma entrada: vout não existe no non_witness_utxo.")?;
            Some(out.clone())
        }
        None => None,
    };
    if let (Some(w), Some(n)) = (&da_witness, &do_nwu) {
        if w != n {
            return Err(
                "uma entrada: witness_utxo e non_witness_utxo descrevem UTXOs diferentes.".into(),
            );
        }
    }
    let tem_nwu = do_nwu.is_some();
    let prev = da_witness
        .or(do_nwu)
        .ok_or("uma entrada: sem UTXO (witness_utxo/non_witness_utxo); não dá para revisar valor, taxa e script.")?;
    Ok((prev, tem_nwu))
}

fn estimar_vsize(entradas: &[Entrada], saidas: &[Saida]) -> u64 {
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
    let mut peso = 4 * (4 + 4) + 4 * (varint(entradas.len()) + varint(saidas.len()));
    let segwit = entradas.iter().any(|e| e.tipo.segwit());
    for e in entradas {
        peso += e.tipo.peso();
    }
    if segwit {
        peso += 2;
    }
    for s in saidas {
        peso += 4 * (8 + varint(s.script.len()) + s.script.len() as u64);
    }
    peso.div_ceil(4)
}

fn assinado(map: &PsbtInput) -> bool {
    !map.partial_sigs.is_empty()
        || map.tap_key_sig.is_some()
        || map
            .final_script_sig
            .as_ref()
            .map(|s| !s.is_empty())
            .unwrap_or(false)
        || map
            .final_script_witness
            .as_ref()
            .map(|w| !w.is_empty())
            .unwrap_or(false)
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
    /// Tipo do contrato do Cofre. Fora de p2pkh/p2sh-p2wpkh/p2wpkh/p2tr não
    /// há tipo: P2WSH, witness de outra versão e script não padronizado não
    /// entram no contrato do assinador, e dizer que são p2wpkh seria mentira
    /// num campo público da análise.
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

fn classe_do_script(script: &Script) -> Classe {
    if script.is_p2pkh() {
        return Classe::P2pkh;
    }
    if script.is_p2sh() {
        return Classe::P2sh;
    }
    if script.is_p2wpkh() {
        return Classe::P2wpkh;
    }
    if script.is_p2wsh() {
        return Classe::P2wsh;
    }
    if script.is_p2tr() {
        return Classe::P2tr;
    }
    let b = script.as_bytes();
    if (4..=42).contains(&b.len())
        && (b[0] == 0 || (0x51..=0x60).contains(&b[0]))
        && b[1] as usize == b.len() - 2
    {
        if b[0] == 0 && b.len() != 22 && b.len() != 34 {
            return Classe::Outro;
        }
        return Classe::Witness;
    }
    Classe::Outro
}

fn tipo_da_entrada(script: &Script) -> Result<Tipo, String> {
    match classe_do_script(script) {
        Classe::P2pkh => Ok(Tipo::P2pkh),
        Classe::P2sh => Ok(Tipo::P2shP2wpkh),
        Classe::P2wpkh => Ok(Tipo::P2wpkh),
        Classe::P2tr => Ok(Tipo::P2tr),
        Classe::P2wsh => Err(
            "uma entrada: P2WSH não suportado; o Cofre assina p2pkh, p2sh-p2wpkh, p2wpkh e p2tr key path."
                .into(),
        ),
        Classe::Witness | Classe::Outro => Err(
            "uma entrada: script não suportado; use p2pkh, p2sh-p2wpkh, p2wpkh ou p2tr key path."
                .into(),
        ),
    }
}

fn script_de_pub(
    secp: &Secp256k1<bitcoin::secp256k1::All>,
    pk: &bitcoin::secp256k1::PublicKey,
    tipo: Tipo,
) -> ScriptBuf {
    let comp = CompressedPublicKey(*pk);
    match tipo {
        Tipo::P2pkh => Address::p2pkh(comp, NetworkKind::Main).script_pubkey(),
        Tipo::P2shP2wpkh => Address::p2shwpkh(&comp, NetworkKind::Main).script_pubkey(),
        Tipo::P2wpkh => Address::p2wpkh(&comp, KnownHrp::Mainnet).script_pubkey(),
        Tipo::P2tr => {
            let (xonly, _) = pk.x_only_public_key();
            Address::p2tr(secp, xonly, None, KnownHrp::Mainnet).script_pubkey()
        }
    }
}

fn endereco_do_script(script: &Script) -> String {
    Address::from_script(script, Network::Bitcoin)
        .map(|a| a.to_string())
        .unwrap_or_else(|_| hex_encode(script.as_bytes()))
}

/* ----------------------------------------------------- origem da chave */

enum MapaDerivacao<'a> {
    Bip32(&'a BTreeMap<bitcoin::secp256k1::PublicKey, (Fingerprint, DerivationPath)>),
    Tap(&'a BTreeMap<XOnlyPublicKey, (Vec<TapLeafHash>, (Fingerprint, DerivationPath))>),
}

trait Derivacoes {
    fn bip32_map(&self) -> MapaDerivacao<'_>;
    fn tap_key_origins_map(&self) -> MapaDerivacao<'_>;
}

impl Derivacoes for PsbtInput {
    fn bip32_map(&self) -> MapaDerivacao<'_> {
        MapaDerivacao::Bip32(&self.bip32_derivation)
    }
    fn tap_key_origins_map(&self) -> MapaDerivacao<'_> {
        MapaDerivacao::Tap(&self.tap_key_origins)
    }
}

impl Derivacoes for bitcoin::psbt::Output {
    fn bip32_map(&self) -> MapaDerivacao<'_> {
        MapaDerivacao::Bip32(&self.bip32_derivation)
    }
    fn tap_key_origins_map(&self) -> MapaDerivacao<'_> {
        MapaDerivacao::Tap(&self.tap_key_origins)
    }
}

struct Alvo<'a> {
    tipo: Tipo,
    script: &'a Script,
    secp: &'a Secp256k1<bitcoin::secp256k1::All>,
}

fn procura(
    carteira: &Carteira,
    mestre: &mut Option<Xpriv>,
    mapa: MapaDerivacao<'_>,
    tipo: Tipo,
    script: &Script,
    secp: &Secp256k1<bitcoin::secp256k1::All>,
) -> Result<Option<ChaveDerivada>, String> {
    let alvo = Alvo { tipo, script, secp };
    match mapa {
        MapaDerivacao::Bip32(derivs) => {
            for (mapa_pk, (fp, caminho)) in derivs {
                if let Some(k) = candidato(
                    carteira,
                    mestre,
                    ChaveRef::Publica(*mapa_pk),
                    fp,
                    caminho,
                    &alvo,
                )? {
                    return Ok(Some(k));
                }
            }
        }
        MapaDerivacao::Tap(derivs) => {
            for (xonly, (leafs, (fp, caminho))) in derivs {
                /* Só key path: a origem com hash de folha não assina aqui. */
                if !leafs.is_empty() {
                    continue;
                }
                if let Some(k) =
                    candidato(carteira, mestre, ChaveRef::Tap(*xonly), fp, caminho, &alvo)?
                {
                    return Ok(Some(k));
                }
            }
        }
    }
    Ok(None)
}

enum ChaveRef {
    Publica(bitcoin::secp256k1::PublicKey),
    Tap(XOnlyPublicKey),
}

fn candidato(
    carteira: &Carteira,
    mestre: &mut Option<Xpriv>,
    chave_ref: ChaveRef,
    fp: &Fingerprint,
    caminho: &DerivationPath,
    alvo: &Alvo<'_>,
) -> Result<Option<ChaveDerivada>, String> {
    let indices = caminho.to_u32_vec();
    let bem_formado = indices.len() >= 5
        && indices[indices.len() - 2] < 0x8000_0000
        && indices[indices.len() - 1] < 0x8000_0000;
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

    /* Caminho de cinco níveis, com a conta declarada no prefixo e a
    impressão digital da raiz ou da conta: o caso do Cofre e do Monitor. */
    if indices.len() == 5 && bem_formado {
        if let Some(conta) = conta_prefixo {
            if fp == &carteira.mestre || fp == &conta.fingerprint {
                if let Some(k) = tentar_conta(conta, chain, index, &chave_ref, alvo) {
                    return Ok(Some(k));
                }
            }
        }
    }

    if fp == &carteira.mestre {
        if bem_formado {
            /* O prefixo não identifica a conta quando a xpub é simples (BIP44
            e BIP86 usam a mesma versão): as quatro contas entram como
            candidatas no par cadeia/índice. */
            for conta in &carteira.contas {
                if let Some(k) = tentar_conta(conta, chain, index, &chave_ref, alvo) {
                    return Ok(Some(k));
                }
            }
            if indices.len() != 5 {
                if let Some(k) = tentar_caminho(carteira, mestre, caminho, &chave_ref, alvo)? {
                    return Ok(Some(k));
                }
            }
        } else if let Some(k) = tentar_caminho(carteira, mestre, caminho, &chave_ref, alvo)? {
            return Ok(Some(k));
        }
        return Ok(None);
    }

    /* Impressão digital da conta: o prefixo do caminho é a conta, e o par
    final continua sendo cadeia/índice. Fora do caminho padrão, a derivação
    privada completa decide. */
    if let Some(conta) = conta_prefixo {
        if fp == &conta.fingerprint {
            if indices.len() == 5 && bem_formado {
                if let Some(k) = tentar_conta(conta, chain, index, &chave_ref, alvo) {
                    return Ok(Some(k));
                }
            } else if let Some(k) = tentar_caminho(carteira, mestre, caminho, &chave_ref, alvo)? {
                return Ok(Some(k));
            }
        }
    }
    if bem_formado {
        for conta in carteira.contas.iter().filter(|c| &c.fingerprint == fp) {
            if let Some(k) = tentar_conta(conta, chain, index, &chave_ref, alvo) {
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
    chave_ref: &ChaveRef,
    alvo: &Alvo<'_>,
) -> Option<ChaveDerivada> {
    let caminho = caminho_da_conta(conta, chain, index);
    let filho = conta
        .xpub
        .derive_pub(
            alvo.secp,
            &[
                ChildNumber::Normal { index: chain },
                ChildNumber::Normal { index },
            ],
        )
        .ok()?;
    let pk = filho.public_key;
    if !bate(&pk, chave_ref, alvo.tipo) {
        return None;
    }
    if script_de_pub(alvo.secp, &pk, alvo.tipo) != *alvo.script {
        return None;
    }
    Some(chave_derivada(
        conta.id, caminho, chain, index, alvo.tipo, pk,
    ))
}

fn tentar_caminho(
    carteira: &Carteira,
    mestre: &mut Option<Xpriv>,
    caminho: &DerivationPath,
    chave_ref: &ChaveRef,
    alvo: &Alvo<'_>,
) -> Result<Option<ChaveDerivada>, String> {
    if mestre.is_none() {
        *mestre = Some(master_priv(carteira)?);
    }
    let no = mestre
        .as_ref()
        .expect("mestre preenchido acima")
        .derive_priv(alvo.secp, caminho)
        .map_err(|e| format!("caminho de derivação inválido: {e}"))?;
    let pk = no.private_key.public_key(alvo.secp);
    if !bate(&pk, chave_ref, alvo.tipo) {
        return Ok(None);
    }
    if script_de_pub(alvo.secp, &pk, alvo.tipo) != *alvo.script {
        return Ok(None);
    }
    let indices = caminho.to_u32_vec();
    let (chain, index) = if indices.len() >= 2 {
        (indices[indices.len() - 2], indices[indices.len() - 1])
    } else {
        (0, 0)
    };
    let texto = path_text(&indices);
    let conta = carteira
        .contas
        .iter()
        .find(|c| texto.starts_with(&c.path))
        .map(|c| c.id)
        .unwrap_or("");
    Ok(Some(chave_derivada(
        conta,
        caminho.clone(),
        chain,
        index,
        alvo.tipo,
        pk,
    )))
}

fn chave_derivada(
    conta: &'static str,
    caminho: DerivationPath,
    chain: u32,
    index: u32,
    tipo: Tipo,
    pk: bitcoin::secp256k1::PublicKey,
) -> ChaveDerivada {
    let xonly = if tipo == Tipo::P2tr {
        Some(pk.x_only_public_key().0)
    } else {
        None
    };
    let path = path_text(&caminho.to_u32_vec());
    ChaveDerivada {
        path,
        caminho,
        conta,
        chain,
        index,
        tipo,
        pubkey: pk,
        xonly,
    }
}

fn caminho_da_conta(conta: &ContaPublica, chain: u32, index: u32) -> DerivationPath {
    let mut v: Vec<ChildNumber> = conta
        .caminho
        .to_u32_vec()
        .into_iter()
        .map(ChildNumber::from)
        .collect();
    v.push(ChildNumber::Normal { index: chain });
    v.push(ChildNumber::Normal { index });
    DerivationPath::from(v)
}

fn bate(pk: &bitcoin::secp256k1::PublicKey, chave_ref: &ChaveRef, tipo: Tipo) -> bool {
    match (tipo, chave_ref) {
        (Tipo::P2tr, ChaveRef::Tap(xonly)) => {
            pk.x_only_public_key().0.serialize() == xonly.serialize()
        }
        (_, ChaveRef::Publica(pk_psbt)) => pk == pk_psbt,
        _ => false,
    }
}

fn path_text(indices: &[u32]) -> String {
    let mut s = String::from("m");
    for v in indices {
        s.push('/');
        if *v >= 0x8000_0000 {
            s.push_str(&(v - 0x8000_0000).to_string());
            s.push('\'');
        } else {
            s.push_str(&v.to_string());
        }
    }
    s
}

/* --------------------------------------------------------------- assinar */

pub fn assinar(
    bytes: &[u8],
    carteira: &Carteira,
    aux: &mut dyn FnMut() -> [u8; 32],
) -> Result<Assinado, String> {
    let analise = analisar(bytes, carteira)?;
    if analise.ja_assinado {
        return Err(
            "este PSBT já tem assinatura (parcial ou final); o Cofre só assina PSBT sem assinatura."
                .into(),
        );
    }
    let secp = Secp256k1::new();
    let mestre = master_priv(carteira)?;
    let prevouts: Vec<TxOut> = analise
        .entradas
        .iter()
        .map(|e| TxOut {
            value: Amount::from_sat(e.valor),
            script_pubkey: e.script.clone(),
        })
        .collect();
    let mut psbt = analise.psbt.clone();

    for entrada in &analise.entradas {
        let chave = entrada
            .chave
            .as_ref()
            .ok_or("uma entrada: sem chave do Cofre para assinar.")?;
        let no = mestre
            .derive_priv(&secp, &chave.caminho)
            .map_err(|e| format!("derivação privada falhou: {e}"))?;
        let sk = no.private_key;
        let pk = sk.public_key(&secp);

        /* A chave derivada tem de ser a que a análise validou contra o script:
        caminho errado não assina nada. */
        if !bate(&pk, &chave_ref(chave), chave.tipo) {
            return Err(
                "uma entrada: a chave derivada não corresponde à chave pública do PSBT.".into(),
            );
        }
        if script_de_pub(&secp, &pk, chave.tipo) != entrada.script {
            return Err("uma entrada: a chave derivada não corresponde ao script.".into());
        }

        let mut cache = SighashCache::new(&psbt.unsigned_tx);
        let digest = match chave.tipo {
            Tipo::P2pkh => {
                let h = cache
                    .legacy_signature_hash(
                        entrada.index,
                        &entrada.script,
                        EcdsaSighashType::All.to_u32(),
                    )
                    .map_err(|e| format!("sighash p2pkh: {e}"))?;
                Message::from_digest(h.to_byte_array())
            }
            Tipo::P2wpkh => {
                let h = cache
                    .p2wpkh_signature_hash(
                        entrada.index,
                        &entrada.script,
                        Amount::from_sat(entrada.valor),
                        EcdsaSighashType::All,
                    )
                    .map_err(|e| format!("sighash p2wpkh: {e}"))?;
                Message::from_digest(h.to_byte_array())
            }
            Tipo::P2shP2wpkh => {
                let redeem = script_de_pub(&secp, &pk, Tipo::P2wpkh);
                let h = cache
                    .p2wpkh_signature_hash(
                        entrada.index,
                        &redeem,
                        Amount::from_sat(entrada.valor),
                        EcdsaSighashType::All,
                    )
                    .map_err(|e| format!("sighash p2sh-p2wpkh: {e}"))?;
                Message::from_digest(h.to_byte_array())
            }
            Tipo::P2tr => {
                let h = cache
                    .taproot_key_spend_signature_hash(
                        entrada.index,
                        &Prevouts::All(&prevouts),
                        TapSighashType::Default,
                    )
                    .map_err(|e| format!("sighash p2tr: {e}"))?;
                Message::from_digest(h.to_byte_array())
            }
        };

        let map = &mut psbt.inputs[entrada.index];
        limpar_campos(map);
        match chave.tipo {
            Tipo::P2tr => {
                let keypair = Keypair::from_secret_key(&secp, &sk)
                    .tap_tweak(&secp, None)
                    .to_keypair();
                let assinatura = secp.sign_schnorr_with_aux_rand(&digest, &keypair, &aux());
                let (xonly, _) = keypair.x_only_public_key();
                if secp.verify_schnorr(&assinatura, &digest, &xonly).is_err() {
                    return Err(
                        "uma entrada: falha interna ao verificar a assinatura Schnorr.".into(),
                    );
                }
                map.final_script_sig = Some(ScriptBuf::new());
                map.final_script_witness =
                    Some(Witness::from(vec![assinatura.serialize().to_vec()]));
            }
            tipo => {
                let assinatura = ecdsa::Signature {
                    signature: secp.sign_ecdsa(&digest, &sk),
                    sighash_type: EcdsaSighashType::All,
                };
                if secp
                    .verify_ecdsa(&digest, &assinatura.signature, &pk)
                    .is_err()
                {
                    return Err(
                        "uma entrada: falha interna ao verificar a assinatura; nenhum arquivo foi gerado."
                            .into(),
                    );
                }
                let sig = assinatura.serialize().to_vec();
                let pub_bytes = pk.serialize().to_vec();
                match tipo {
                    Tipo::P2pkh => {
                        map.final_script_sig = Some(push_script(&[&sig, &pub_bytes]));
                        map.final_script_witness = None;
                    }
                    Tipo::P2shP2wpkh => {
                        let redeem = script_de_pub(&secp, &pk, Tipo::P2wpkh);
                        map.final_script_sig = Some(push_script(&[redeem.as_bytes()]));
                        map.final_script_witness = Some(Witness::from(vec![sig, pub_bytes]));
                    }
                    Tipo::P2wpkh => {
                        map.final_script_sig = Some(ScriptBuf::new());
                        map.final_script_witness = Some(Witness::from(vec![sig, pub_bytes]));
                    }
                    Tipo::P2tr => unreachable!("tratado acima"),
                }
            }
        }
    }

    let bytes = psbt.serialize();
    let base64 = BASE64.encode(&bytes);
    let tx = psbt.clone().extract_tx_unchecked_fee_rate();
    let txid = tx.compute_txid();
    let vsize = tx.vsize() as u64;
    let tx_hex = bitcoin::consensus::encode::serialize_hex(&tx);
    Ok(Assinado {
        psbt: bytes,
        psbt_base64: base64,
        tx_hex,
        txid,
        vsize,
        fee: analise.fee,
        total_in: analise.total_in,
        total_out: analise.total_out,
        entradas: analise.entradas,
        saidas: analise.saidas,
    })
}

fn chave_ref(chave: &ChaveDerivada) -> ChaveRef {
    match chave.xonly {
        Some(x) => ChaveRef::Tap(x),
        None => ChaveRef::Publica(chave.pubkey),
    }
}

fn push_script(partes: &[&[u8]]) -> ScriptBuf {
    use bitcoin::script::PushBytesBuf;
    let mut s = ScriptBuf::new();
    for p in partes {
        let dado = PushBytesBuf::try_from(p.to_vec()).expect("push <= 520 bytes");
        s.push_slice(dado);
    }
    s
}

fn limpar_campos(map: &mut PsbtInput) {
    /* Espelha o `FINALIZED_DROP` do Cofre: o PSBT finalizado perde a origem
    das chaves (`bip32_derivation`, `tap_key_origins`, `tap_internal_key`)
    junto com as assinaturas parciais. É o que o Cofre faz — o arquivo sai
    com os campos finais e sem a dica de derivação —, por isso o segundo
    signatário de um multisig não encontra a origem neste arquivo; ela fica
    no PSBT original do coordenador. */
    map.partial_sigs.clear();
    map.sighash_type = None;
    map.redeem_script = None;
    map.witness_script = None;
    map.bip32_derivation.clear();
    map.ripemd160_preimages.clear();
    map.sha256_preimages.clear();
    map.hash160_preimages.clear();
    map.hash256_preimages.clear();
    map.tap_key_sig = None;
    map.tap_script_sigs.clear();
    map.tap_scripts.clear();
    map.tap_key_origins.clear();
    map.tap_internal_key = None;
    map.tap_merkle_root = None;
    map.unknown
        .retain(|k, _| !matches!(k.type_value, 0x09 | 0x11 | 0x12));
}

/* ------------------------------------------------------------------ hex */

fn hex_encode(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        s.push_str(&format!("{b:02x}"));
    }
    s
}

fn hex_decode(texto: &str) -> Option<Vec<u8>> {
    let s = texto.trim();
    if !s.len().is_multiple_of(2) || !s.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let mut out = Vec::with_capacity(s.len() / 2);
    for i in (0..s.len()).step_by(2) {
        out.push(u8::from_str_radix(&s[i..i + 2], 16).ok()?);
    }
    Some(out)
}

/// 32 bytes novos para o aux do Schnorr, um por entrada Taproot.
pub fn aux_do_sistema() -> [u8; 32] {
    let mut a = [0u8; 32];
    getrandom::fill(&mut a).expect("CSPRNG do sistema indisponível");
    a
}

/// Lê o arquivo como o Cofre: binário (`psbt\xff`), hex ou base64.
pub fn decodificar_arquivo(bytes: &[u8]) -> Result<Vec<u8>, String> {
    if bytes.len() >= 5 && &bytes[..5] == b"psbt\xff" {
        return Ok(bytes.to_vec());
    }
    let texto = std::str::from_utf8(bytes)
        .map_err(|_| "não foi possível decodificar o arquivo como PSBT (base64/hex inválido).")?;
    let compact: String = texto.chars().filter(|c| !c.is_whitespace()).collect();
    if compact.is_empty() {
        return Err("o arquivo PSBT está vazio.".into());
    }
    if let Some(hex) = hex_decode(&compact) {
        return Ok(hex);
    }
    /* O Cofre aceita base64 sem o `=` final; completa para o decodificador
    padrão e recusa comprimento ≡ 1 (mod 4), que não fecha um byte. */
    let mut base64 = compact;
    if base64.len() % 4 == 1 {
        return Err(
            "não foi possível decodificar o arquivo como PSBT (base64/hex inválido).".into(),
        );
    }
    while !base64.len().is_multiple_of(4) {
        base64.push('=');
    }
    let b = BASE64
        .decode(base64.as_bytes())
        .map_err(|_| "não foi possível decodificar o arquivo como PSBT (base64/hex inválido).")?;
    Ok(b)
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn o_tipo_so_existe_para_os_scripts_do_contrato() {
        /* `Saida.tipo` é campo público: script fora do contrato não pode sair
        rotulado como p2wpkh (a versão anterior fazia isso com P2WSH). */
        let mut p2wpkh = vec![0x00, 0x14];
        p2wpkh.extend([0x11u8; 20]);
        assert_eq!(
            classe_do_script(&ScriptBuf::from_bytes(p2wpkh)).tipo(),
            Some(Tipo::P2wpkh)
        );

        let mut p2wsh = vec![0x00, 0x20];
        p2wsh.extend([0x11u8; 32]);
        assert_eq!(classe_do_script(&ScriptBuf::from_bytes(p2wsh)).tipo(), None);

        assert_eq!(
            classe_do_script(&ScriptBuf::from_bytes(vec![0x6a, 0x01, 0x02])).tipo(),
            None
        );
    }
}
