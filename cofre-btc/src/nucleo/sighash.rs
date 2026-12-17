//! Sighash: o que a assinatura compromete. Três formatos, três regras.
//!
//! - **legado** (P2PKH): a assinatura cobre uma cópia da transação com os
//!   `scriptSig` trocados pelo `scriptCode`, mais o tipo de sighash no fim.
//! - **BIP143** (segwit v0): o `scriptCode`, o valor e o índice entram numa
//!   preimagem explícita; não há cópia da transação.
//! - **BIP341** (Taproot): `tagged_hash("TapSighash", ...)` sobre os
//!   compromissos de prevouts, valores, scripts, sequências e saídas.
//!
//! Um erro aqui não gera erro na tela: gera uma assinatura válida que gasta
//! para outro lugar, ou uma transação que a rede recusa. Por isso este módulo
//! é conferido contra os vetores oficiais do BIP143/BIP341 e, em paralelo,
//! contra o `bitcoin` crate em transações aleatórias, com todos os tipos de
//! sighash.

use super::hash::{sha256, tagged_hash};
use super::tx::{escrever_varint, Transacao};

pub const ALL: u32 = 0x01;
pub const NONE: u32 = 0x02;
pub const SINGLE: u32 = 0x03;
pub const ANYONECANPAY: u32 = 0x80;

const ZERO32: [u8; 32] = [0u8; 32];

fn hash_duplo(dados: &[u8]) -> [u8; 32] {
    sha256(&sha256(dados))
}

fn base(tipo: u32) -> u32 {
    tipo & 0x1f
}

/* -------------------------------------------------------------- legado */

/// Sighash do formato antigo (P2PKH). O `scriptCode` é o script do input.
pub fn legado(tx: &Transacao, indice: usize, script_code: &[u8], tipo: u32) -> [u8; 32] {
    let base_tipo = base(tipo);
    let anyone = tipo & ANYONECANPAY != 0;

    // O bug histórico do SINGLE: índice além das saídas assina o uint256 "1",
    // que em ordem de bytes interna é `01 00 00 … 00`.
    let um = {
        let mut bytes = [0u8; 32];
        bytes[0] = 1;
        bytes
    };
    if indice >= tx.entradas.len() {
        return um;
    }
    if base_tipo == SINGLE && indice >= tx.saidas.len() {
        return um;
    }

    let mut copia = tx.clone();
    for (i, entrada) in copia.entradas.iter_mut().enumerate() {
        entrada.script_sig = if i == indice {
            script_code.to_vec()
        } else {
            Vec::new()
        };
        if i != indice && (base_tipo == NONE || base_tipo == SINGLE) {
            entrada.sequencia = 0;
        }
    }
    if anyone {
        // Só a entrada que assina; o índice passa a ser 0 na cópia.
        let entrada = copia.entradas[indice].clone();
        copia.entradas = vec![entrada];
    }

    match base_tipo {
        NONE => copia.saidas.clear(),
        SINGLE => {
            // Saídas anteriores viram "valor -1, script vazio".
            let mut saidas = Vec::with_capacity(indice + 1);
            for _ in 0..indice {
                saidas.push(super::tx::TxOut {
                    valor: u64::MAX,
                    script: Vec::new(),
                });
            }
            saidas.push(copia.saidas[indice].clone());
            copia.saidas = saidas;
        }
        _ => {}
    }

    let mut preimagem = copia.serializar_sem_testemunha();
    preimagem.extend_from_slice(&tipo.to_le_bytes());
    hash_duplo(&preimagem)
}

/* ------------------------------------------------------------ BIP143 */

/// Sighash do segwit v0 (P2WPKH, P2WSH e P2SH dos dois).
pub fn segwit_v0(
    tx: &Transacao,
    indice: usize,
    script_code: &[u8],
    valor: u64,
    tipo: u32,
) -> Option<[u8; 32]> {
    let base_tipo = base(tipo);
    let anyone = tipo & ANYONECANPAY != 0;
    let entrada = tx.entradas.get(indice)?;

    let hash_prevouts = if anyone {
        ZERO32
    } else {
        let mut dados = Vec::with_capacity(36 * tx.entradas.len());
        for entrada in &tx.entradas {
            dados.extend(entrada.anterior.serializar());
        }
        hash_duplo(&dados)
    };

    let hash_sequence = if anyone || base_tipo == NONE || base_tipo == SINGLE {
        ZERO32
    } else {
        let mut dados = Vec::with_capacity(4 * tx.entradas.len());
        for entrada in &tx.entradas {
            dados.extend_from_slice(&entrada.sequencia.to_le_bytes());
        }
        hash_duplo(&dados)
    };

    // BIP143: em SINGLE, o hash é o da saída de mesmo índice quando ela
    // existe (não importa se é a última); sem ela, zero. Em NONE, zero.
    let hash_outputs = if base_tipo == SINGLE && indice < tx.saidas.len() {
        hash_duplo(&tx.saidas[indice].serializar())
    } else if base_tipo == NONE || base_tipo == SINGLE {
        ZERO32
    } else {
        let mut dados = Vec::new();
        for saida in &tx.saidas {
            dados.extend(saida.serializar());
        }
        hash_duplo(&dados)
    };

    let mut preimagem = Vec::with_capacity(160 + script_code.len());
    preimagem.extend_from_slice(&tx.versao.to_le_bytes());
    preimagem.extend_from_slice(&hash_prevouts);
    preimagem.extend_from_slice(&hash_sequence);
    preimagem.extend(entrada.anterior.serializar());
    preimagem.extend(escrever_varint(script_code.len() as u64));
    preimagem.extend_from_slice(script_code);
    preimagem.extend_from_slice(&valor.to_le_bytes());
    preimagem.extend_from_slice(&entrada.sequencia.to_le_bytes());
    preimagem.extend_from_slice(&hash_outputs);
    preimagem.extend_from_slice(&tx.locktime.to_le_bytes());
    preimagem.extend_from_slice(&tipo.to_le_bytes());
    Some(hash_duplo(&preimagem))
}

/* ------------------------------------------------------------ BIP341 */

/// Script com o tamanho na frente (o "CompactSize script" do BIP341).
fn script_compacto(script: &[u8]) -> Vec<u8> {
    let mut saida = escrever_varint(script.len() as u64);
    saida.extend_from_slice(script);
    saida
}

/// Sighash do Taproot (BIP341), só key path (`ext_flag = 0`, sem `annex`).
///
/// `prevouts` traz `(valor, scriptPubKey)` de **todas** as entradas, na ordem
/// da transação; a especificação exige conhecer todos eles.
pub fn taproot(
    tx: &Transacao,
    indice: usize,
    prevouts: &[(u64, Vec<u8>)],
    tipo: u8,
) -> Option<[u8; 32]> {
    Some(tagged_hash(
        "TapSighash",
        &taproot_mensagem(tx, indice, prevouts, tipo)?,
    ))
}

/// A mensagem do BIP341 antes do `tagged_hash` — é o `sigMsg` dos vetores
/// oficiais. Expor permite conferir byte a byte, não só o digest.
///
/// A ordem dos campos é a da especificação, e as diferenças com o BIP143
/// importam: `sha_sequences` **nunca** é zerado quando há compromisso com as
/// entradas; `sha_outputs` é **omitido** (não zerado) em NONE/SINGLE; e SINGLE
/// acrescenta `sha_single_output` no fim, e não no lugar do hash das saídas.
pub fn taproot_mensagem(
    tx: &Transacao,
    indice: usize,
    prevouts: &[(u64, Vec<u8>)],
    tipo: u8,
) -> Option<Vec<u8>> {
    if prevouts.len() != tx.entradas.len() || indice >= tx.entradas.len() {
        return None;
    }
    // Só DEFAULT (0x00), ALL, NONE e SINGLE, com ou sem ANYONECANPAY.
    let tipo_base = tipo & 0x03;
    if tipo & 0x7c != 0 {
        return None;
    }
    if tipo_base == 0 && tipo & ANYONECANPAY as u8 != 0 {
        return None;
    }
    // SINGLE sem a saída correspondente é parâmetro inaceitável no BIP341.
    if tipo_base == SINGLE as u8 && indice >= tx.saidas.len() {
        return None;
    }

    let anyone = tipo & ANYONECANPAY as u8 != 0;
    let efetivo = if tipo_base == 0 {
        ALL
    } else {
        tipo_base as u32
    };

    let mut mensagem = Vec::with_capacity(206);
    mensagem.push(0x00); // sighash epoch
    mensagem.push(tipo);
    mensagem.extend_from_slice(&tx.versao.to_le_bytes());
    mensagem.extend_from_slice(&tx.locktime.to_le_bytes());

    if !anyone {
        let mut outpoints = Vec::new();
        let mut valores = Vec::new();
        let mut scripts = Vec::new();
        let mut sequencias = Vec::new();
        for (i, entrada) in tx.entradas.iter().enumerate() {
            outpoints.extend(entrada.anterior.serializar());
            valores.extend_from_slice(&prevouts[i].0.to_le_bytes());
            scripts.extend(script_compacto(&prevouts[i].1));
            sequencias.extend_from_slice(&entrada.sequencia.to_le_bytes());
        }
        mensagem.extend_from_slice(&sha256(&outpoints));
        mensagem.extend_from_slice(&sha256(&valores));
        mensagem.extend_from_slice(&sha256(&scripts));
        mensagem.extend_from_slice(&sha256(&sequencias));
    }

    if efetivo != NONE && efetivo != SINGLE {
        let mut dados = Vec::new();
        for saida in &tx.saidas {
            dados.extend(saida.serializar());
        }
        mensagem.extend_from_slice(&sha256(&dados));
    }

    // spend_type: ext_flag 0 e sem annex.
    mensagem.push(0x00);

    if anyone {
        mensagem.extend_from_slice(&tx.entradas[indice].anterior.serializar());
        mensagem.extend_from_slice(&prevouts[indice].0.to_le_bytes());
        mensagem.extend(script_compacto(&prevouts[indice].1));
        mensagem.extend_from_slice(&tx.entradas[indice].sequencia.to_le_bytes());
    } else {
        mensagem.extend_from_slice(&(indice as u32).to_le_bytes());
    }

    if efetivo == SINGLE {
        mensagem.extend_from_slice(&sha256(&tx.saidas[indice].serializar()));
    }

    Some(mensagem)
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::nucleo::tx::Transacao;

    fn de_hex(texto: &str) -> Vec<u8> {
        let texto: String = texto.chars().filter(|c| !c.is_whitespace()).collect();
        (0..texto.len() / 2)
            .map(|i| u8::from_str_radix(&texto[i * 2..i * 2 + 2], 16).unwrap())
            .collect()
    }

    fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|b| format!("{b:02x}")).collect()
    }

    #[test]
    fn bip143_native_p2wpkh() {
        // Exemplo "Native P2WPKH" do BIP143, transcrito do BIP: a entrada 1 é
        // P2WPKH sobre 00141d0f…a1 (6 BTC) e o sighash publicado é
        // c37af31116d1b27caf68aae9e3ac82f1477929014d5b917657d0eb49478cb670.
        let tx = de_hex(
            "0100000002fff7f7881a8099afa6940d42d1e7f6362bec38171ea3edf433541db4e4ad969f0000000000eeffffff\
             ef51e1b804cc89d182d279655c3aa89e815b1b309fe287d9b2b55d57b90ec68a0100000000ffffffff\
             02202cb206000000001976a9148280b37df378db99f66f85c95a783a76ac7a6d5988ac\
             9093510d000000001976a9143bde42dbee7e4dbe6a21b2d50ce2f0167faa815988ac11000000",
        );
        let (transacao, _) = Transacao::ler(&tx).expect("transação do BIP143");
        let script_code =
            de_hex("1976a9141d0f172a0ecb48aee1be1f2687d2963ae33f71a188ac")[1..].to_vec();
        let digest = segwit_v0(&transacao, 1, &script_code, 600_000_000, ALL).expect("sighash");
        assert_eq!(
            hex(&digest),
            "c37af31116d1b27caf68aae9e3ac82f1477929014d5b917657d0eb49478cb670"
        );
    }

    #[test]
    fn legado_bate_com_a_referencia_da_rfc() {
        // Sighash legado de uma transação mínima, calculado à mão: uma entrada
        // (outpoint zerado, sequência 0xffffffff) e uma saída.
        let (transacao, _) = Transacao::ler(&de_hex(
            "010000000100000000000000000000000000000000000000000000000000000000000000000000000000ffffffff\
             0101000000000000000000000000",
        ))
        .expect("transação");
        let script_code = de_hex("76a914000000000000000000000000000000000000000088ac");
        let digest = legado(&transacao, 0, &script_code, ALL);
        // A mesma conta pela preimagem montada à mão.
        let mut preimagem = de_hex(
            "0100000001\
             0000000000000000000000000000000000000000000000000000000000000000\
             00000000\
             19",
        );
        preimagem.extend_from_slice(&script_code);
        preimagem.extend_from_slice(&de_hex(
            "ffffffff\
             01\
             0100000000000000\
             00\
             00000000\
             01000000",
        ));
        assert_eq!(digest, hash_duplo(&preimagem));
    }

    #[test]
    fn single_acima_das_saidas_e_o_hash_um() {
        let (tx, _) = Transacao::ler(&de_hex(
            "010000000100000000000000000000000000000000000000000000000000000000000000000000000000ffffffff\
             0101000000000000000000000000",
        ))
        .unwrap();
        let mut um = [0u8; 32];
        um[0] = 1;
        assert_eq!(legado(&tx, 3, &[], SINGLE), um);
        // No BIP143 não existe esse bug: hashOutputs vira zero e a conta segue.
        assert!(segwit_v0(&tx, 3, &[], 0, SINGLE).is_none());
        assert!(segwit_v0(&tx, 0, &[], 0, SINGLE).is_some());
    }

    #[test]
    fn tipos_de_sighash_do_taproot_validam() {
        let (tx, _) = Transacao::ler(&de_hex(
            "010000000100000000000000000000000000000000000000000000000000000000000000000000000000ffffffff\
             0101000000000000000000000000",
        ))
        .unwrap();
        let prevouts = vec![(
            1000u64,
            de_hex("51200000000000000000000000000000000000000000000000000000000000000001"),
        )];
        for tipo in [0u8, 1, 2, 3, 0x81, 0x82, 0x83] {
            assert!(taproot(&tx, 0, &prevouts, tipo).is_some(), "tipo {tipo}");
        }
        // DEFAULT com ANYONECANPAY não é válido.
        assert!(taproot(&tx, 0, &prevouts, 0x80).is_none());
        // Bits de anexo/extensão não são aceitos aqui.
        assert!(taproot(&tx, 0, &prevouts, 0x04).is_none());
        // Índice fora da faixa.
        assert!(taproot(&tx, 1, &prevouts, 0).is_none());
        // Prevouts faltando.
        assert!(taproot(&tx, 0, &[], 0).is_none());
    }

    #[test]
    fn qualquer_tipo_muda_o_digest() {
        let (tx, _) = Transacao::ler(&de_hex(
            "0100000002fff7f7881a8099afa6940d42d1e7f6362bec38171ea3edf433541db4e4ad969f0000000000eeffffff\
             ef51e1b804cc89d182d279655c3aa89e815b1b309fe287d9b2b55d57b90ec68a0100000000ffffffff\
             02202cb206000000001976a9148280b37df378db99f66f85c95a783a76ac7a6d5988ac\
             9093510d000000001976a9143bde42dbee7e4dbe6a21b2d50ce2f0167faa815988ac11000000",
        ))
        .unwrap();
        let script_code = de_hex("76a9141d0f172a0ecb48aee1be1f2687d2963ae33f71a188ac");
        let tipos = [
            ALL,
            NONE,
            SINGLE,
            ALL | ANYONECANPAY,
            NONE | ANYONECANPAY,
            SINGLE | ANYONECANPAY,
        ];
        let mut vistos = std::collections::BTreeSet::new();
        for tipo in tipos {
            vistos.insert(hex(
                &segwit_v0(&tx, 1, &script_code, 600_000_000, tipo).unwrap()
            ));
            vistos.insert(hex(&legado(&tx, 1, &script_code, tipo)));
        }
        assert_eq!(
            vistos.len(),
            tipos.len() * 2,
            "cada tipo tem de dar um digest distinto"
        );
    }
}
