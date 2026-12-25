//! PSBT v0 (BIP174 + BIP371): leitura, escrita, assinatura e finalização.
//!
//! O mapa de chaves/valores é guardado **na ordem em que veio**, com os campos
//! desconhecidos preservados: um PSBT que passa por aqui e não é assinado sai
//! idêntico, e um assinado leva os campos finais na mesma posição que um
//! finalizador BIP174 produziria — é o que permite comparar byte a byte com os
//! vetores versionados em `tests/psbt-vectors.json`.
//!
//! A leitura é rígida de propósito: chave repetida, campo malformado, versão
//! diferente de 0, transação não assinada em formato witness, `scriptSig`
//! preenchido ou bytes sobrando invalidam o arquivo. Um PSBT é entrada não
//! confiável; recusar cedo é mais seguro que "consertar".

use super::base64::{codificar_base64, codificar_hex, decodificar_base64, decodificar_hex};
use super::endereco::Tipo;
use super::secp::assinatura;
use super::secp::campos::Fn;
use super::secp::curva::Ponto;
use super::segredo::sobrescrever;
use super::sighash;
use super::tx::{escrever_varint, ler_varint, push_dados, Transacao, TxOut};

use std::collections::HashSet;

const MARCA: [u8; 5] = [0x70, 0x73, 0x62, 0x74, 0xff];

/// Campos que o finalizador apaga depois de gerar os campos finais.
const APAGAR_AO_FINALIZAR: &[u8] = &[
    0x02, 0x03, 0x04, 0x05, 0x06, 0x09, 0x0a, 0x0b, 0x0c, 0x0d, 0x11, 0x12, 0x13, 0x14, 0x15, 0x16,
    0x17, 0x18,
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Campo {
    pub chave: Vec<u8>,
    pub valor: Vec<u8>,
}

/// Mapa do BIP174: pares chave/valor, na ordem de leitura.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Mapa {
    campos: Vec<Campo>,
}

impl Mapa {
    pub fn campos(&self) -> &[Campo] {
        &self.campos
    }

    /// Valor do campo cuja chave é exatamente `chave`.
    pub fn chave_exata(&self, chave: &[u8]) -> Option<&[u8]> {
        self.campos
            .iter()
            .find(|c| c.chave == chave)
            .map(|c| c.valor.as_slice())
    }

    /// Valor do campo de tipo `tipo` com chave de um byte só.
    pub fn simples(&self, tipo: u8) -> Option<&[u8]> {
        self.chave_exata(&[tipo])
    }

    /// Todos os campos que começam com `tipo` (as chaves com dado acoplado).
    pub fn do_tipo(&self, tipo: u8) -> Vec<&Campo> {
        self.campos
            .iter()
            .filter(|c| c.chave.first() == Some(&tipo))
            .collect()
    }

    /// Define o valor; substitui se a chave existir, senão acrescenta no fim.
    pub fn definir(&mut self, chave: Vec<u8>, valor: Vec<u8>) {
        match self.campos.iter_mut().find(|c| c.chave == chave) {
            Some(campo) => campo.valor = valor,
            None => self.campos.push(Campo { chave, valor }),
        }
    }

    pub fn definir_simples(&mut self, tipo: u8, valor: Vec<u8>) {
        self.definir(vec![tipo], valor);
    }

    pub fn remover(&mut self, tipo: u8) {
        self.campos.retain(|c| c.chave.first() != Some(&tipo));
    }

    fn ler(bytes: &[u8], pos: &mut usize) -> Result<Mapa, String> {
        let mut mapa = Mapa::default();
        // Chaves já vistas: a detecção de repetição fica O(1) amortizado em
        // vez de varrer o mapa a cada campo — um PSBT de 4 MiB cheio de
        // campos seria um DoS quadrático.
        let mut vistas: HashSet<&[u8]> = HashSet::new();
        loop {
            let tamanho = ler_varint(bytes, pos).ok_or("PSBT truncado ou incompleto")?;
            if tamanho == 0 {
                return Ok(mapa);
            }
            let Ok(tamanho) = usize::try_from(tamanho) else {
                return Err("PSBT truncado ou incompleto".into());
            };
            let Some(trecho) = ler_trecho(bytes, *pos, tamanho) else {
                return Err("PSBT truncado ou incompleto".into());
            };
            let chave = trecho.to_vec();
            *pos += tamanho;
            if chave.is_empty() {
                return Err("PSBT inválido: chave vazia em um mapa".into());
            }
            if !vistas.insert(trecho) {
                return Err("PSBT inválido: chave repetida em um mapa".into());
            }
            let tamanho = ler_varint(bytes, pos).ok_or("PSBT truncado ou incompleto")?;
            let Ok(tamanho) = usize::try_from(tamanho) else {
                return Err("PSBT truncado ou incompleto".into());
            };
            let Some(trecho) = ler_trecho(bytes, *pos, tamanho) else {
                return Err("PSBT truncado ou incompleto".into());
            };
            let valor = trecho.to_vec();
            *pos += tamanho;
            mapa.campos.push(Campo { chave, valor });
        }
    }

    fn escrever(&self, saida: &mut Vec<u8>) {
        for campo in &self.campos {
            saida.extend(escrever_varint(campo.chave.len() as u64));
            saida.extend_from_slice(&campo.chave);
            saida.extend(escrever_varint(campo.valor.len() as u64));
            saida.extend_from_slice(&campo.valor);
        }
        saida.push(0x00);
    }
}

/// Um PSBT v0 carregado.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Psbt {
    pub globais: Mapa,
    pub entradas: Vec<Mapa>,
    pub saidas: Vec<Mapa>,
    pub tx: Transacao,
}

/* --------------------------------------------------------------- utilidades */

/// Fatia `bytes[pos..pos + n]`, devolvendo `None` em vez de estourar.
fn ler_trecho(bytes: &[u8], pos: usize, n: usize) -> Option<&[u8]> {
    bytes.get(pos..pos.checked_add(n)?)
}

fn pubkey_valida(bytes: &[u8]) -> bool {
    matches!(bytes.len(), 33 | 65)
        && (bytes[0] == 0x02 || bytes[0] == 0x03 || bytes[0] == 0x04)
        && if bytes.len() == 65 {
            bytes[0] == 0x04
        } else {
            bytes[0] != 0x04
        }
}

fn caminho_valido(valor: &[u8]) -> bool {
    valor.len() >= 4 && (valor.len() - 4).is_multiple_of(4)
}

/// Valor de `tap_bip32_derivation`: quantidade de hashes de folha, os hashes,
/// a impressão digital e o caminho.
fn derivacao_tap_valida(valor: &[u8]) -> bool {
    let mut pos = 0usize;
    let Some(n) = ler_varint(valor, &mut pos) else {
        return false;
    };
    if n > 128 {
        return false;
    }
    let Some(_) = valor.get(pos..pos + n as usize * 32) else {
        return false;
    };
    pos += n as usize * 32;
    caminho_valido(&valor[pos..])
}

fn testemunha_valida(valor: &[u8]) -> bool {
    let mut pos = 0usize;
    let Some(itens) = ler_varint(valor, &mut pos) else {
        return false;
    };
    if itens == 0 || itens > 1000 {
        return false;
    }
    for _ in 0..itens {
        let Some(n) = ler_varint(valor, &mut pos) else {
            return false;
        };
        let Ok(n) = usize::try_from(n) else {
            return false;
        };
        if n == 0 || ler_trecho(valor, pos, n).is_none() {
            return false;
        }
        pos += n;
    }
    pos == valor.len()
}

fn valor_u32(valor: &[u8]) -> Option<u32> {
    Some(u32::from_le_bytes(valor.try_into().ok()?))
}

/* ---------------------------------------------------------------- leitura */

fn validar_mapa(mapa: &Mapa, escopo: &str) -> Result<(), String> {
    for campo in mapa.campos() {
        let tipo = campo.chave[0];
        let acoplado = &campo.chave[1..];
        let valor = &campo.valor;
        match escopo {
            "global" => match tipo {
                0x00 => {
                    if !acoplado.is_empty() {
                        return Err("PSBT inválido: unsigned tx com dado acoplado".into());
                    }
                }
                0x01 => {
                    if acoplado.len() != 78 {
                        return Err("PSBT inválido: xpub com tamanho incorreto".into());
                    }
                    if valor.len() != 4 + 4 * acoplado[4] as usize {
                        return Err("PSBT inválido: xpub com caminho malformado".into());
                    }
                }
                0xfb => {
                    if !acoplado.is_empty() || valor.len() != 4 {
                        return Err("PSBT inválido: version fora do formato".into());
                    }
                }
                0x02..=0x06 => {
                    return Err(format!(
                        "PSBT inválido: o campo global {tipo:#04x} é exclusivo do PSBT v2"
                    ))
                }
                _ => {}
            },
            "entrada" => match tipo {
                0x00 => {
                    if !acoplado.is_empty() {
                        return Err("PSBT inválido: non_witness_utxo com dado acoplado".into());
                    }
                    let (_, fim) = Transacao::ler(valor)
                        .ok_or("PSBT inválido: non_witness_utxo não é uma transação")?;
                    if fim != valor.len() {
                        return Err("PSBT inválido: non_witness_utxo com bytes extras".into());
                    }
                }
                0x01 => {
                    if !acoplado.is_empty() {
                        return Err("PSBT inválido: witness_utxo com dado acoplado".into());
                    }
                    let mut pos = 0usize;
                    TxOut::ler(valor, &mut pos)
                        .ok_or("PSBT inválido: witness_utxo não é uma saída")?;
                    if pos != valor.len() {
                        return Err("PSBT inválido: witness_utxo com bytes extras".into());
                    }
                }
                0x02 => {
                    if !pubkey_valida(acoplado) {
                        return Err("PSBT inválido: partial_sig com pubkey inválida".into());
                    }
                    if valor.is_empty() {
                        return Err("PSBT inválido: partial_sig vazia".into());
                    }
                }
                0x03 => {
                    if !acoplado.is_empty() || valor.len() != 4 {
                        return Err("PSBT inválido: sighash_type fora do formato".into());
                    }
                }
                0x04 | 0x05 | 0x07 | 0x09 => {
                    if !acoplado.is_empty() {
                        return Err(format!(
                            "PSBT inválido: o campo {tipo:#04x} não leva dado na chave"
                        ));
                    }
                }
                0x06 => {
                    if !pubkey_valida(acoplado) {
                        return Err("PSBT inválido: bip32_derivation com pubkey inválida".into());
                    }
                    if !caminho_valido(valor) {
                        return Err("PSBT inválido: bip32_derivation com caminho malformado".into());
                    }
                }
                0x08 => {
                    if !acoplado.is_empty() || !testemunha_valida(valor) {
                        return Err("PSBT inválido: final_scriptWitness malformada".into());
                    }
                }
                0x0a | 0x0c => {
                    if acoplado.len() != 20 {
                        return Err("PSBT inválido: preimagem com hash de tamanho errado".into());
                    }
                }
                0x0b | 0x0d => {
                    if acoplado.len() != 32 {
                        return Err("PSBT inválido: preimagem com hash de tamanho errado".into());
                    }
                }
                0x0e..=0x10 => {
                    return Err(format!(
                        "PSBT inválido: o campo {tipo:#04x} é exclusivo do PSBT v2"
                    ))
                }
                0x11 | 0x12 => {
                    if !acoplado.is_empty() || valor.len() != 4 {
                        return Err("PSBT inválido: timelock fora do formato".into());
                    }
                }
                0x13 => {
                    if !acoplado.is_empty() {
                        return Err("PSBT inválido: tap_key_sig não leva dado na chave".into());
                    }
                    if valor.len() != 64 && valor.len() != 65 {
                        return Err("PSBT inválido: tap_key_sig com tamanho inválido".into());
                    }
                }
                0x14 => {
                    if acoplado.len() != 64 {
                        return Err("PSBT inválido: tap_script_sig com chave inválida".into());
                    }
                    if valor.len() != 64 && valor.len() != 65 {
                        return Err("PSBT inválido: tap_script_sig com tamanho inválido".into());
                    }
                }
                0x15 => {
                    if acoplado.len() != 32 + 1 || valor.len() < 33 {
                        return Err("PSBT inválido: tap_leaf_script malformado".into());
                    }
                }
                0x16 => {
                    if acoplado.len() != 32 || !derivacao_tap_valida(valor) {
                        return Err("PSBT inválido: tap_bip32_derivation malformada".into());
                    }
                }
                0x17 | 0x18 if (!acoplado.is_empty() || valor.len() != 32) => {
                    return Err("PSBT inválido: chave de 32 bytes malformada".into());
                }
                _ => {}
            },
            _ => match tipo {
                0x00 | 0x01 => {
                    if !acoplado.is_empty() {
                        return Err(format!(
                            "PSBT inválido: o campo {tipo:#04x} não leva dado na chave"
                        ));
                    }
                }
                0x02 => {
                    if !pubkey_valida(acoplado) || !caminho_valido(valor) {
                        return Err("PSBT inválido: bip32_derivation de saída malformada".into());
                    }
                }
                0x03 | 0x04 => {
                    return Err(format!(
                        "PSBT inválido: o campo {tipo:#04x} é exclusivo do PSBT v2"
                    ))
                }
                0x05 => {
                    if !acoplado.is_empty() || valor.len() != 32 {
                        return Err("PSBT inválido: tap_internal_key malformada".into());
                    }
                }
                0x06 => {
                    if !acoplado.is_empty() {
                        return Err("PSBT inválido: tap_tree não leva dado na chave".into());
                    }
                }
                0x07 if (acoplado.len() != 32 || !derivacao_tap_valida(valor)) => {
                    return Err("PSBT inválido: tap_bip32_derivation malformada".into());
                }
                _ => {}
            },
        }
    }
    Ok(())
}

/// Lê um PSBT v0 em bytes.
pub fn ler(bytes: &[u8]) -> Result<Psbt, String> {
    if bytes.len() < 5 || bytes[..5] != MARCA {
        return Err("o arquivo não começa com a marca PSBT; não é um PSBT".into());
    }
    let mut pos = 5usize;
    let globais = Mapa::ler(bytes, &mut pos)?;

    let versao = match globais.simples(0xfb) {
        Some(v) => valor_u32(v).ok_or("PSBT inválido: version com tamanho errado")?,
        None => 0,
    };
    if versao != 0 {
        return Err(format!(
            "este PSBT é v{versao}; o assinador só lê e assina PSBT v0"
        ));
    }
    validar_mapa(&globais, "global")?;

    let nao_assinada = globais
        .simples(0x00)
        .ok_or("PSBT sem a transação não assinada (unsigned tx)")?;
    let (tx, fim) = Transacao::ler(nao_assinada)
        .ok_or("PSBT inválido: a transação não assinada não é uma transação")?;
    if fim != nao_assinada.len() {
        return Err("PSBT inválido: a transação não assinada tem bytes extras".into());
    }
    if !tx.testemunhas.is_empty() {
        return Err(
            "a transação não assinada veio no formato witness; PSBT v0 exige o formato antigo"
                .into(),
        );
    }
    if tx.entradas.iter().any(|e| !e.script_sig.is_empty()) {
        return Err(
            "a transação não assinada veio com scriptSig; PSBT v0 exige scriptSig vazio".into(),
        );
    }

    let mut entradas = Vec::with_capacity(tx.entradas.len());
    for _ in 0..tx.entradas.len() {
        let mapa = Mapa::ler(bytes, &mut pos)?;
        validar_mapa(&mapa, "entrada")?;
        entradas.push(mapa);
    }
    let mut saidas = Vec::with_capacity(tx.saidas.len());
    for _ in 0..tx.saidas.len() {
        let mapa = Mapa::ler(bytes, &mut pos)?;
        validar_mapa(&mapa, "saida")?;
        saidas.push(mapa);
    }
    if pos != bytes.len() {
        return Err("há bytes extras depois do fim do PSBT; arquivo corrompido".into());
    }

    Ok(Psbt {
        globais,
        entradas,
        saidas,
        tx,
    })
}

impl Psbt {
    pub fn escrever(&self) -> Vec<u8> {
        let mut saida = MARCA.to_vec();
        self.globais.escrever(&mut saida);
        for mapa in &self.entradas {
            mapa.escrever(&mut saida);
        }
        for mapa in &self.saidas {
            mapa.escrever(&mut saida);
        }
        saida
    }

    pub fn base64(&self) -> String {
        codificar_base64(&self.escrever())
    }

    pub fn hex(&self) -> String {
        codificar_hex(&self.escrever())
    }

    /// Aceita o texto do PSBT em base64 ou em hexadecimal.
    pub fn de_texto(texto: &str) -> Result<Psbt, String> {
        let compacto: String = texto.chars().filter(|c| !c.is_whitespace()).collect();
        if compacto.is_empty() {
            return Err("o arquivo PSBT está vazio".into());
        }
        // A marca psbt\xff em base64 começa sempre por "cHNidP8"; uma
        // sequência só hexadecimal é a outra forma.
        let bytes = if compacto.len().is_multiple_of(2)
            && compacto.bytes().all(|b| b.is_ascii_hexdigit())
        {
            decodificar_hex(&compacto)
        } else {
            decodificar_base64(&compacto)
        }
        .ok_or("não foi possível decodificar o arquivo como PSBT (base64/hex inválido)")?;
        ler(&bytes)
    }

    /// Saída anterior gasta por `indice`, a partir de `witness_utxo` ou do
    /// `non_witness_utxo`.
    pub fn prevout(&self, indice: usize) -> Result<TxOut, String> {
        let mapa = self.entradas.get(indice).ok_or("entrada fora da faixa")?;
        // A transação anterior inteira vem primeiro: é a única forma de
        // conferir o valor contra o txid. O `witness_utxo` sozinho fica como
        // último recurso para leitura, nunca para assinar.
        if let Some(valor) = mapa.simples(0x00) {
            let (tx, _) = Transacao::ler(valor).ok_or("non_witness_utxo inválido")?;
            let outpoint = &self.tx.entradas[indice].anterior;
            let saida = tx
                .saidas
                .get(outpoint.vout as usize)
                .ok_or("non_witness_utxo não tem a saída apontada pelo outpoint")?;
            if tx.txid() != outpoint.txid {
                return Err("o non_witness_utxo não é a transação do outpoint".into());
            }
            // Com os dois UTXOs presentes, eles têm de descrever o mesmo
            // gasto; o núcleo cruza os dois antes de entregar o prevout.
            if let Some(valor) = mapa.simples(0x01) {
                let mut pos = 0usize;
                let declarado = TxOut::ler(valor, &mut pos).ok_or("witness_utxo inválido")?;
                if pos != valor.len() {
                    return Err("witness_utxo com bytes extras".into());
                }
                if declarado.valor != saida.valor || declarado.script != saida.script {
                    return Err("witness_utxo contradiz o non_witness_utxo".into());
                }
            }
            return Ok(saida.clone());
        }
        if let Some(valor) = mapa.simples(0x01) {
            let mut pos = 0usize;
            let saida = TxOut::ler(valor, &mut pos).ok_or("witness_utxo inválido")?;
            /* Consumo exato, como na validação do mapa e na camada de app:
            bytes sobrando depois da saída invalidam o witness_utxo. */
            if pos != valor.len() {
                return Err("witness_utxo com bytes extras".into());
            }
            return Ok(saida);
        }
        Err("a entrada não traz o UTXO (non_witness_utxo ou witness_utxo)".into())
    }

    /// Todos os prevouts, na ordem das entradas (o Taproot exige todos).
    pub fn prevouts(&self) -> Result<Vec<(u64, Vec<u8>)>, String> {
        (0..self.entradas.len())
            .map(|i| self.prevout(i).map(|utxo| (utxo.valor, utxo.script)))
            .collect()
    }
}

/* ------------------------------------------------------------- assinatura */

/// Chave que assina uma entrada, com o caminho que a originou.
pub struct ChaveDeEntrada {
    pub indice: usize,
    pub tipo: Tipo,
    pub segredo: Fn,
    /// Caminho completo desde a mestra (`m/84'/0'/0'/0/0` vira `[84|h, 0|h, 0|h, 0, 0]`).
    pub caminho: Vec<u32>,
    pub impressao: [u8; 4],
    pub publica: [u8; 33],
}

/// O escalar de assinatura não fica na memória depois que a chave cai.
impl Drop for ChaveDeEntrada {
    fn drop(&mut self) {
        self.segredo.zerar();
    }
}

fn bytes_do_caminho(caminho: &[u32]) -> Vec<u8> {
    let mut saida = Vec::with_capacity(caminho.len() * 4);
    for indice in caminho {
        saida.extend_from_slice(&indice.to_le_bytes());
    }
    saida
}

fn script_p2pkh(pubkey: &[u8; 33]) -> Vec<u8> {
    let mut script = vec![0x76, 0xa9, 0x14];
    script.extend_from_slice(&super::hash::hash160(pubkey));
    script.extend_from_slice(&[0x88, 0xac]);
    script
}

fn script_p2wpkh(pubkey: &[u8; 33]) -> Vec<u8> {
    let mut script = vec![0x00, 0x14];
    script.extend_from_slice(&super::hash::hash160(pubkey));
    script
}

/// SIGHASH de uma entrada: o campo 0x03 manda, com o padrão de cada tipo.
fn tipo_de_sighash(mapa: &Mapa, tipo: Tipo) -> Result<u32, String> {
    match mapa.simples(0x03) {
        Some(valor) => valor_u32(valor).ok_or("sighash_type com tamanho errado".into()),
        None => Ok(if tipo == Tipo::P2tr {
            0x00
        } else {
            sighash::ALL
        }),
    }
}

fn entradas_ja_assinadas(psbt: &Psbt) -> bool {
    psbt.entradas.iter().any(|mapa| {
        // partial_sig tem chave `0x02 || pubkey`: não é `simples(0x02)`.
        // Campo final com valor vazio não é assinatura: só a presença da
        // chave não conta (mesma regra do `assinado()` da camada de app).
        mapa.do_tipo(0x02).iter().any(|c| !c.valor.is_empty())
            || mapa.simples(0x07).is_some_and(|v| !v.is_empty())
            || mapa.simples(0x08).is_some_and(|v| !v.is_empty())
            || mapa.simples(0x13).is_some_and(|v| !v.is_empty())
            || !mapa.do_tipo(0x14).is_empty()
    })
}

/// Assina as entradas indicadas e finaliza cada uma.
///
/// `aux` fornece os 32 bytes de `aux_rand` do Schnorr por entrada; o chamador
/// decide de onde vêm (CSPRNG do sistema, no app). Fora do Taproot o
/// assinador só assina `SIGHASH_ALL`; no Taproot, só `SIGHASH_DEFAULT` — as
/// mesmas recusas do Monitor BTC.
pub fn assinar<F>(psbt: &mut Psbt, chaves: &[ChaveDeEntrada], mut aux: F) -> Result<(), String>
where
    F: FnMut(usize) -> Result<[u8; 32], String>,
{
    // Defesa em profundidade: a camada de app recusa antes, mas o núcleo
    // não assina um PSBT vazio de entradas ou de saídas.
    if psbt.tx.entradas.is_empty() || psbt.tx.saidas.is_empty() {
        return Err("PSBT sem entradas ou saídas".into());
    }
    if entradas_ja_assinadas(psbt) {
        return Err(
            "este PSBT já tem assinatura (parcial ou final); o assinador só assina PSBT sem assinatura"
                .into(),
        );
    }
    let prevouts = psbt.prevouts()?;

    // Primeiro laço: só valida e assina em memória. Nada é escrito no PSBT
    // antes de todas as entradas passarem, para uma falha na última não
    // deixar as anteriores finalizadas pela metade.
    enum Finalizada {
        Taproot {
            indice: usize,
            assinatura: Vec<u8>,
            testemunha: Vec<u8>,
        },
        Ecdsa {
            indice: usize,
            publica: [u8; 33],
            der: Vec<u8>,
            derivacao: Vec<u8>,
            testemunha: Vec<u8>,
            redeem: Option<Vec<u8>>,
            script_final: Vec<u8>,
            usa_testemunha: bool,
        },
    }

    let mut finalizadas = Vec::with_capacity(chaves.len());
    for chave in chaves {
        let indice = chave.indice;
        let mapa = psbt
            .entradas
            .get(indice)
            .ok_or_else(|| format!("entrada {indice} fora da faixa"))?;
        let prevout = prevouts
            .get(indice)
            .ok_or_else(|| format!("entrada {indice} fora da faixa"))?;
        let tipo = tipo_de_sighash(mapa, chave.tipo)?;

        if chave.tipo == Tipo::P2tr {
            if tipo != 0x00 {
                return Err(format!(
                    "entrada {indice}: SIGHASH {tipo} no Taproot; use SIGHASH_DEFAULT (0x00)"
                ));
            }
            if mapa.simples(0x00).is_none() {
                return Err(format!(
                    "entrada {indice}: sem non_witness_utxo; sem a transação anterior o valor não pode ser conferido"
                ));
            }
            if prevout.1.len() != 34 || prevout.1[0] != 0x51 || prevout.1[1] != 0x20 {
                return Err(format!("entrada {indice}: o UTXO não é uma saída Taproot"));
            }
            let digest = sighash::taproot(&psbt.tx, indice, &prevouts, 0x00)
                .ok_or_else(|| format!("entrada {indice}: não foi possível calcular o sighash"))?;

            // Chave interna com y par; o tweak do BIP341 entra no escalar.
            let mut interna = Ponto::multiplicar_gerador(&chave.segredo);
            let mut par = match interna.com_y_par() {
                Some(p) => p,
                None => {
                    interna.zerar();
                    return Err(format!("entrada {indice}: chave interna inválida"));
                }
            };
            let x = match par.x_apenas() {
                Some(x) => x,
                None => {
                    par.zerar();
                    interna.zerar();
                    return Err(format!("entrada {indice}: chave interna inválida"));
                }
            };
            let tweak = match Fn::de_bytes(&super::hash::tagged_hash("TapTweak", &x)) {
                Some(t) => t,
                None => {
                    par.zerar();
                    interna.zerar();
                    return Err(format!("entrada {indice}: tweak inválido"));
                }
            };
            let mut saida = match par.ajustar(&tweak).com_y_par() {
                Some(s) => s,
                None => {
                    par.zerar();
                    interna.zerar();
                    return Err(format!("entrada {indice}: chave de saída inválida"));
                }
            };
            let chave_saida = match saida.x_apenas() {
                Some(k) => k,
                None => {
                    saida.zerar();
                    par.zerar();
                    interna.zerar();
                    return Err(format!("entrada {indice}: chave de saída inválida"));
                }
            };
            if chave_saida[..] != prevout.1[2..] {
                saida.zerar();
                par.zerar();
                interna.zerar();
                return Err(format!(
                    "entrada {indice}: a chave derivada não corresponde à saída Taproot; PSBT inconsistente"
                ));
            }

            let interna_impar = interna.afim().map(|(_, y)| y.e_impar()).unwrap_or(false);
            // Seleção sem ramo: o bit de paridade da chave interna não pode
            // virar um desvio que o vaze (scalar_cond_negate da libsecp256k1).
            let mut base = chave.segredo.negar_condicional(interna_impar);
            let mut ajustada = base.somar(&tweak);
            let mut aux_bytes = match aux(indice) {
                Ok(a) => a,
                Err(e) => {
                    ajustada.zerar();
                    base.zerar();
                    saida.zerar();
                    par.zerar();
                    interna.zerar();
                    return Err(e);
                }
            };
            let assinatura_res = assinatura::schnorr_assinar(&digest, &ajustada, &aux_bytes);
            // `aux` pode ser público no BIP340, mas não precisa ficar na
            // pilha depois de usado (e o chamador pode ter vindo de CSPRNG).
            sobrescrever(&mut aux_bytes);
            ajustada.zerar();
            base.zerar();
            saida.zerar();
            par.zerar();
            interna.zerar();
            let assinatura = assinatura_res
                .ok_or_else(|| format!("entrada {indice}: falha ao assinar no Taproot"))?;
            // Autoconferência como no ECDSA: uma falha aqui impede o arquivo.
            if !assinatura::schnorr_verificar(&digest, &chave_saida, &assinatura) {
                return Err(format!(
                    "entrada {indice}: falha interna ao verificar a assinatura Schnorr; nenhum arquivo foi gerado"
                ));
            }

            let mut testemunha = escrever_varint(1);
            testemunha.extend(escrever_varint(assinatura.len() as u64));
            testemunha.extend_from_slice(&assinatura);
            finalizadas.push(Finalizada::Taproot {
                indice,
                assinatura: assinatura.to_vec(),
                testemunha,
            });
        } else {
            if tipo != sighash::ALL {
                return Err(format!(
                    "entrada {indice}: SIGHASH {tipo}; o assinador só assina SIGHASH_ALL (0x01) fora do Taproot"
                ));
            }
            // Todas as entradas exigem a transação anterior inteira: com só o
            // `witness_utxo`, o coordenador pode mentir sobre o valor e, com
            // isso, sobre a taxa mostrada (mesma regra do assinador).
            if mapa.simples(0x00).is_none() {
                return Err(format!(
                    "entrada {indice}: sem non_witness_utxo; sem a transação anterior o valor não pode ser conferido"
                ));
            }
            let ponto = Ponto::multiplicar_gerador(&chave.segredo);
            if ponto.comprimido() != Some(chave.publica) {
                return Err(format!(
                    "entrada {indice}: a chave pública não corresponde à privada; PSBT inconsistente"
                ));
            }
            let (script_code, eh_segwit) = match chave.tipo {
                Tipo::P2pkh => (prevout.1.clone(), false),
                Tipo::P2shP2wpkh | Tipo::P2wpkh => (script_p2pkh(&chave.publica), true),
                Tipo::P2tr => unreachable!(),
            };
            // O UTXO tem de ser o script que a chave gera.
            let esperado = match chave.tipo {
                Tipo::P2pkh => script_p2pkh(&chave.publica),
                Tipo::P2wpkh => script_p2wpkh(&chave.publica),
                Tipo::P2shP2wpkh => {
                    let mut script = vec![0xa9, 0x14];
                    script.extend_from_slice(&super::hash::hash160(&script_p2wpkh(&chave.publica)));
                    script.push(0x87);
                    script
                }
                Tipo::P2tr => unreachable!(),
            };
            if prevout.1 != esperado {
                return Err(format!(
                    "entrada {indice}: o UTXO não é o script da chave derivada; PSBT inconsistente"
                ));
            }

            let digest = if eh_segwit {
                sighash::segwit_v0(&psbt.tx, indice, &script_code, prevout.0, tipo)
            } else {
                Some(sighash::legado(&psbt.tx, indice, &script_code, tipo))
            }
            .ok_or_else(|| format!("entrada {indice}: não foi possível calcular o sighash"))?;

            let assinatura = assinatura::assinar(&digest, &chave.segredo)
                .ok_or_else(|| format!("entrada {indice}: falha ao assinar"))?;
            // Autoconferência: se não verificar aqui, nada sai.
            if !assinatura::verificar(&digest, &ponto, &assinatura) {
                return Err(format!(
                    "entrada {indice}: falha interna ao verificar a assinatura; nenhum arquivo foi gerado"
                ));
            }

            let mut der = assinatura::der_codificar(&assinatura);
            der.push(tipo as u8);

            let mut derivacao = chave.impressao.to_vec();
            derivacao.extend_from_slice(&bytes_do_caminho(&chave.caminho));

            let testemunha = {
                let mut t = escrever_varint(2);
                t.extend(escrever_varint(der.len() as u64));
                t.extend_from_slice(&der);
                t.extend(escrever_varint(chave.publica.len() as u64));
                t.extend_from_slice(&chave.publica);
                t
            };

            let (redeem, script_final) = match chave.tipo {
                Tipo::P2pkh => {
                    let mut script = push_dados(&der);
                    script.extend(push_dados(&chave.publica));
                    (None, script)
                }
                Tipo::P2shP2wpkh => {
                    let redeem = script_p2wpkh(&chave.publica);
                    (Some(redeem.clone()), push_dados(&redeem))
                }
                Tipo::P2wpkh => (None, Vec::new()),
                Tipo::P2tr => unreachable!(),
            };

            finalizadas.push(Finalizada::Ecdsa {
                indice,
                publica: chave.publica,
                der,
                derivacao,
                testemunha,
                redeem,
                script_final,
                usa_testemunha: chave.tipo != Tipo::P2pkh,
            });
        }
    }

    // Segundo laço: tudo validado, agora escreve numa cópia. Só depois de a
    // PSBT final verificar é que o chamador recebe a alteração.
    let mut final_psbt = psbt.clone();
    for finalizada in finalizadas {
        match finalizada {
            Finalizada::Taproot {
                indice,
                assinatura,
                testemunha,
            } => {
                let mapa = final_psbt
                    .entradas
                    .get_mut(indice)
                    .ok_or_else(|| format!("entrada {indice} fora da faixa"))?;
                mapa.definir_simples(0x13, assinatura);
                mapa.definir_simples(0x07, Vec::new());
                mapa.definir_simples(0x08, testemunha);
                for tipo in APAGAR_AO_FINALIZAR {
                    mapa.remover(*tipo);
                }
            }
            Finalizada::Ecdsa {
                indice,
                publica,
                der,
                derivacao,
                testemunha,
                redeem,
                script_final,
                usa_testemunha,
            } => {
                let mapa = final_psbt
                    .entradas
                    .get_mut(indice)
                    .ok_or_else(|| format!("entrada {indice} fora da faixa"))?;
                mapa.definir(
                    {
                        let mut chave_mapa = vec![0x02];
                        chave_mapa.extend_from_slice(&publica);
                        chave_mapa
                    },
                    der,
                );
                mapa.definir(
                    {
                        let mut chave_mapa = vec![0x06];
                        chave_mapa.extend_from_slice(&publica);
                        chave_mapa
                    },
                    derivacao,
                );
                if let Some(redeem) = redeem {
                    mapa.definir_simples(0x04, redeem);
                }
                mapa.definir_simples(0x07, script_final);
                if usa_testemunha {
                    mapa.definir_simples(0x08, testemunha);
                }
                // Os campos parciais caem: o PSBT finalizado leva só UTXO + finais.
                for tipo in APAGAR_AO_FINALIZAR {
                    mapa.remover(*tipo);
                }
            }
        }
    }

    // Terceiro laço: a PSBT final montada tem de verificar com as funções de
    // verificação final, que também conferem o script/prevout. Sem isto, um
    // erro de montagem de testemunha/scriptSig sairia gravado.
    for chave in chaves {
        let ok = if chave.tipo == Tipo::P2tr {
            verificar_final_schnorr(&final_psbt, chave.indice)
        } else {
            verificar_final_ecdsa(&final_psbt, chave.indice, chave.tipo)
        };
        if !ok {
            return Err(format!(
                "entrada {}: a assinatura final não verifica; nenhum arquivo foi gerado",
                chave.indice
            ));
        }
    }
    *psbt = final_psbt;
    Ok(())
}

/// Transação final, montada a partir dos campos finais de cada entrada.
pub fn transacao_final(psbt: &Psbt) -> Result<Transacao, String> {
    if psbt.tx.entradas.is_empty() {
        return Err("PSBT sem entradas; não há o que assinar".into());
    }
    if psbt.tx.saidas.is_empty() {
        return Err("PSBT sem saídas; não há para onde enviar".into());
    }
    let mut script_sigs = Vec::with_capacity(psbt.entradas.len());
    let mut testemunhas = Vec::with_capacity(psbt.entradas.len());
    for (i, mapa) in psbt.entradas.iter().enumerate() {
        let prevout = psbt.prevout(i)?;
        let final_script = mapa.simples(0x07);
        let final_testemunha = mapa.simples(0x08);
        if final_script.is_none() && final_testemunha.is_none() {
            return Err(format!("entrada {i}: não está finalizada"));
        }
        let eh_segwit =
            prevout.script.first() == Some(&0x00) || prevout.script.first() == Some(&0x51);
        let eh_p2sh = prevout.script.first() == Some(&0xa9) && prevout.script.len() == 23;

        let script_sig = final_script.map(|v| v.to_vec()).unwrap_or_default();
        let mut pilha = Vec::new();
        if let Some(valor) = final_testemunha {
            let mut pos = 0usize;
            let itens = ler_varint(valor, &mut pos).ok_or("testemunha final inválida")?;
            for _ in 0..itens {
                let n = ler_varint(valor, &mut pos).ok_or("testemunha final inválida")?;
                let Ok(n) = usize::try_from(n) else {
                    return Err(format!("entrada {i}: testemunha final truncada"));
                };
                let Some(dado) = ler_trecho(valor, pos, n) else {
                    return Err(format!("entrada {i}: testemunha final truncada"));
                };
                pilha.push(dado.to_vec());
                pos += n;
            }
            // Consumo exato, como em `verificar_final_schnorr`: bytes
            // sobrando depois dos itens invalidam a testemunha final.
            if pos != valor.len() {
                return Err(format!("entrada {i}: testemunha final com bytes sobrando"));
            }
        }
        // Um witness em entrada não-segwit invalida a transação.
        if !pilha.is_empty() && !(eh_segwit || eh_p2sh) {
            return Err(format!(
                "entrada {i}: testemunha em entrada que não é segwit"
            ));
        }
        if eh_segwit && !eh_p2sh && pilha.is_empty() {
            return Err(format!("entrada {i}: entrada segwit sem testemunha final"));
        }
        script_sigs.push(script_sig);
        testemunhas.push(pilha);
    }
    psbt.tx
        .com_assinaturas(&script_sigs, &testemunhas)
        .ok_or_else(|| "não foi possível montar a transação final".to_string())
}

/// Taxa em satoshis: entradas menos saídas.
pub fn taxa(psbt: &Psbt) -> Result<u64, String> {
    let prevouts = psbt.prevouts()?;
    let entradas = prevouts.iter().try_fold(0u64, |total, p| {
        total
            .checked_add(p.0)
            .ok_or_else(|| "as entradas somam mais que o limite representável".to_string())
    })?;
    let saidas = psbt.tx.saidas.iter().try_fold(0u64, |total, s| {
        total
            .checked_add(s.valor)
            .ok_or_else(|| "as saídas somam mais que o limite representável".to_string())
    })?;
    entradas
        .checked_sub(saidas)
        .ok_or_else(|| "as saídas somam mais que as entradas".to_string())
}

/// Confere se uma assinatura ECDSA final de uma entrada é válida, inclusive
/// que o scriptSig/testemunha e a pubkey correspondem ao scriptPubKey do UTXO.
pub fn verificar_final_ecdsa(psbt: &Psbt, indice: usize, tipo: Tipo) -> bool {
    let Ok(prevouts) = psbt.prevouts() else {
        return false;
    };
    let Some(mapa) = psbt.entradas.get(indice) else {
        return false;
    };
    let Some(prevout) = prevouts.get(indice) else {
        return false;
    };
    if tipo == Tipo::P2tr {
        return false;
    }
    let (assinatura, pubkey) = match tipo {
        Tipo::P2pkh => {
            let Some(script) = mapa.simples(0x07) else {
                return false;
            };
            let mut pos = 0usize;
            let Some(a) = super::tx::ler_push(script, &mut pos) else {
                return false;
            };
            let Some(p) = super::tx::ler_push(script, &mut pos) else {
                return false;
            };
            if pos != script.len() {
                return false;
            }
            (a, p)
        }
        Tipo::P2shP2wpkh | Tipo::P2wpkh => {
            let Some(testemunha) = mapa.simples(0x08) else {
                return false;
            };
            let mut pos = 0usize;
            let Some(itens) = ler_varint(testemunha, &mut pos) else {
                return false;
            };
            if itens != 2 {
                return false;
            }
            let mut itens_lidos = Vec::with_capacity(2);
            for _ in 0..2 {
                let Some(n) = ler_varint(testemunha, &mut pos) else {
                    return false;
                };
                let Ok(n) = usize::try_from(n) else {
                    return false;
                };
                let Some(dado) = ler_trecho(testemunha, pos, n) else {
                    return false;
                };
                itens_lidos.push(dado.to_vec());
                pos += n;
            }
            if pos != testemunha.len() {
                return false;
            }
            (itens_lidos[0].clone(), itens_lidos[1].clone())
        }
        Tipo::P2tr => unreachable!(),
    };
    if assinatura.is_empty() || pubkey.len() != 33 {
        return false;
    }
    let mut pubkey33 = [0u8; 33];
    pubkey33.copy_from_slice(&pubkey);

    let esperado = match tipo {
        Tipo::P2pkh => script_p2pkh(&pubkey33),
        Tipo::P2wpkh => {
            if mapa.simples(0x07).is_some_and(|v| !v.is_empty()) {
                return false;
            }
            script_p2wpkh(&pubkey33)
        }
        Tipo::P2shP2wpkh => {
            let redeem = script_p2wpkh(&pubkey33);
            let Some(script_sig) = mapa.simples(0x07) else {
                return false;
            };
            if script_sig != push_dados(&redeem) {
                return false;
            }
            let mut p2sh = vec![0xa9, 0x14];
            p2sh.extend_from_slice(&super::hash::hash160(&redeem));
            p2sh.push(0x87);
            p2sh
        }
        Tipo::P2tr => unreachable!(),
    };
    if prevout.1 != esperado {
        return false;
    }

    let tipo_sighash = assinatura[assinatura.len() - 1] as u32;
    // O assinador só produz SIGHASH_ALL (0x01); qualquer outro byte não
    // corresponde a um digest que esta função calcula e invalida a entrada.
    if tipo_sighash != sighash::ALL {
        return false;
    }
    let Some(parsed) = assinatura::der_decodificar(&assinatura[..assinatura.len() - 1]) else {
        return false;
    };
    let Some(ponto) = Ponto::de_sec1(&pubkey33) else {
        return false;
    };
    let digest = match tipo {
        Tipo::P2pkh => sighash::legado(&psbt.tx, indice, &prevout.1, tipo_sighash),
        _ => {
            let Some(digest) = sighash::segwit_v0(
                &psbt.tx,
                indice,
                &script_p2pkh(&pubkey33),
                prevout.0,
                tipo_sighash,
            ) else {
                return false;
            };
            digest
        }
    };
    assinatura::verificar(&digest, &ponto, &parsed)
}

/// Confere a assinatura Schnorr final de uma entrada Taproot.
pub fn verificar_final_schnorr(psbt: &Psbt, indice: usize) -> bool {
    let Ok(prevouts) = psbt.prevouts() else {
        return false;
    };
    let mapa = match psbt.entradas.get(indice) {
        Some(mapa) => mapa,
        None => return false,
    };
    let Some(testemunha) = mapa.simples(0x08) else {
        return false;
    };
    let mut pos = 0usize;
    let Some(itens) = ler_varint(testemunha, &mut pos) else {
        return false;
    };
    if itens != 1 {
        return false;
    }
    let Some(n) = ler_varint(testemunha, &mut pos) else {
        return false;
    };
    let Ok(n) = usize::try_from(n) else {
        return false;
    };
    let Some(sig) = ler_trecho(testemunha, pos, n) else {
        return false;
    };
    if sig.len() != 64 || pos + n != testemunha.len() {
        return false;
    }
    if mapa.simples(0x07).is_some_and(|v| !v.is_empty()) {
        return false;
    }
    let mut assinatura = [0u8; 64];
    assinatura.copy_from_slice(sig);
    let Some(digest) = sighash::taproot(&psbt.tx, indice, &prevouts, 0x00) else {
        return false;
    };
    let Some(prevout) = prevouts.get(indice) else {
        return false;
    };
    let script = &prevout.1;
    if script.len() != 34 {
        return false;
    }
    let mut chave = [0u8; 32];
    chave.copy_from_slice(&script[2..]);
    assinatura::schnorr_verificar(&digest, &chave, &assinatura)
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn mapa_com_tamanho_hostil_nao_entra_em_panico() {
        // `0xff` + oito bytes manda `ler_varint` para u64::MAX; a soma com a
        // posição não pode estourar nem no mapa nem no valor.
        let mut bytes = MARCA.to_vec();
        bytes.extend_from_slice(&[0xff; 9]);
        assert!(ler(&bytes).is_err());
    }

    #[test]
    fn testemunha_com_tamanho_hostil_nao_entra_em_panico() {
        // Um item válido e, depois dele, um comprimento de u64::MAX.
        let mut valor = vec![0x01];
        valor.extend_from_slice(&[0xff; 9]);
        assert!(!testemunha_valida(&valor));
    }
}
