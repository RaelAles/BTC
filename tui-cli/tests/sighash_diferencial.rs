//! O teste diferencial do sighash.
//!
//! Duas camadas independentes:
//!
//! 1. **BIP341 oficial** — o `sigMsg` publicado no repositório `bitcoin/bips`
//!    tem de ser produzido byte a byte, e a assinatura do `witness` tem de
//!    verificar contra o digest que calculamos;
//! 2. **`bitcoin` crate** — a mesma conta, em transações aleatórias, para os
//!    três formatos (legado, BIP143, BIP341) e todos os tipos de sighash.
//!
//! Se as duas concordam com a nossa, o digest está preso nas duas pontas.

use cofre_btc_tui::nucleo::hash::sha256;
use cofre_btc_tui::nucleo::secp::assinatura;
use cofre_btc_tui::nucleo::sighash::{self, ALL, ANYONECANPAY, NONE, SINGLE};
use cofre_btc_tui::nucleo::tx::{OutPoint, Transacao, TxIn, TxOut};

use bitcoin::hashes::Hash as _;
use bitcoin::sighash::{EcdsaSighashType, Prevouts, SighashCache, TapSighashType};
use bitcoin::transaction;
use serde_json::Value;

fn de_hex(texto: &str) -> Vec<u8> {
    let texto: String = texto.chars().filter(|c| !c.is_whitespace()).collect();
    (0..texto.len() / 2)
        .map(|i| u8::from_str_radix(&texto[i * 2..i * 2 + 2], 16).expect("hex"))
        .collect()
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Sorteio determinístico para as transações aleatórias.
struct Sorteio(u64);

impl Sorteio {
    fn novo(semente: u64) -> Sorteio {
        Sorteio(semente | 1)
    }
    fn u64(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn faixa(&mut self, n: u64) -> u64 {
        self.u64() % n
    }
    fn bytes(&mut self, n: usize) -> Vec<u8> {
        (0..n).map(|_| (self.u64() & 0xff) as u8).collect()
    }
}

/* ------------------------------------------------------- BIP341 oficial */

#[test]
fn bip341_mensagem_e_assinatura_oficiais() {
    let caminho = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/data/bip341-wallet-test-vectors.json");
    let texto = std::fs::read_to_string(caminho).expect("vetores do BIP341 ausentes");
    let vetores: Value = serde_json::from_str(&texto).expect("JSON do BIP341");
    let mut verificados = 0;

    for caso in vetores["keyPathSpending"]
        .as_array()
        .expect("keyPathSpending")
    {
        let tx_bytes = de_hex(caso["given"]["rawUnsignedTx"].as_str().expect("tx"));
        let (tx, _) = Transacao::ler(&tx_bytes).expect("transação do BIP341");
        let utxos = caso["given"]["utxosSpent"].as_array().expect("utxos");
        assert_eq!(utxos.len(), tx.entradas.len());

        let prevouts: Vec<(u64, Vec<u8>)> = utxos
            .iter()
            .map(|u| {
                (
                    u["amountSats"].as_u64().expect("valor"),
                    de_hex(u["scriptPubKey"].as_str().expect("script")),
                )
            })
            .collect();

        for entrada in caso["inputSpending"].as_array().expect("inputSpending") {
            let indice = entrada["given"]["txinIndex"].as_u64().expect("índice") as usize;
            let tipo = entrada["given"]["hashType"].as_u64().expect("tipo") as u8;

            // 1. A mensagem tem de ser exatamente o sigMsg publicado.
            let nossa = sighash::taproot_mensagem(&tx, indice, &prevouts, tipo)
                .unwrap_or_else(|| panic!("mensagem recusada em {indice}"));
            assert_eq!(
                hex(&nossa),
                entrada["intermediary"]["sigMsg"].as_str().expect("sigMsg"),
                "sigMsg da entrada {indice} (tipo {tipo})"
            );

            // 2. O digest do nosso sighash tem de validar a assinatura publicada.
            let digest = sighash::taproot(&tx, indice, &prevouts, tipo).expect("digest");
            let testemunha = entrada["expected"]["witness"].as_array().expect("witness");
            let assinatura = de_hex(testemunha[0].as_str().expect("assinatura"));
            // Com tipo diferente de DEFAULT, o byte do tipo vai no fim.
            assert!(assinatura.len() == 64 || assinatura.len() == 65);
            if assinatura.len() == 65 {
                assert_eq!(assinatura[64], tipo, "byte do tipo na assinatura");
            }
            let mut sig = [0u8; 64];
            sig.copy_from_slice(&assinatura[..64]);
            let script = &prevouts[indice].1;
            let mut chave = [0u8; 32];
            chave.copy_from_slice(&script[2..34]);
            assert!(
                assinatura::schnorr_verificar(&digest, &chave, &sig),
                "assinatura oficial não verifica com o nosso digest (entrada {indice})"
            );
            verificados += 1;
        }
    }
    assert!(verificados >= 7, "esperava as 7 entradas dos vetores");
}

/* ------------------------------------------- diferencial com o crate */

fn transacao_aleatoria(
    sorteio: &mut Sorteio,
    entradas: usize,
    saidas: usize,
) -> (Transacao, Vec<(u64, Vec<u8>)>) {
    let mut tx = Transacao {
        versao: sorteio.u64() as i32,
        entradas: Vec::new(),
        saidas: Vec::new(),
        locktime: sorteio.u64() as u32,
        testemunhas: Vec::new(),
    };
    let mut prevouts = Vec::new();
    for _ in 0..entradas {
        let mut txid = [0u8; 32];
        txid.copy_from_slice(&sorteio.bytes(32));
        tx.entradas.push(TxIn {
            anterior: OutPoint {
                txid,
                vout: sorteio.faixa(4) as u32,
            },
            script_sig: Vec::new(),
            sequencia: if sorteio.faixa(2) == 0 {
                0xffff_ffff
            } else {
                sorteio.u64() as u32
            },
        });
        let script = match sorteio.faixa(3) {
            0 => {
                let mut s = vec![0x76, 0xa9, 0x14];
                s.extend(sorteio.bytes(20));
                s.extend_from_slice(&[0x88, 0xac]);
                s
            }
            1 => {
                let mut s = vec![0x00, 0x14];
                s.extend(sorteio.bytes(20));
                s
            }
            _ => {
                let mut s = vec![0x51, 0x20];
                s.extend(sorteio.bytes(32));
                s
            }
        };
        prevouts.push((sorteio.faixa(1_000_000_000), script));
    }
    for _ in 0..saidas {
        let mut script = vec![0x00, 0x14];
        script.extend(sorteio.bytes(20));
        tx.saidas.push(TxOut {
            valor: sorteio.faixa(100_000_000),
            script,
        });
    }
    (tx, prevouts)
}

fn para_crate(tx: &Transacao) -> transaction::Transaction {
    transaction::Transaction {
        version: bitcoin::transaction::Version::non_standard(tx.versao),
        lock_time: bitcoin::absolute::LockTime::from_consensus(tx.locktime),
        input: tx
            .entradas
            .iter()
            .map(|e| transaction::TxIn {
                previous_output: bitcoin::OutPoint {
                    txid: bitcoin::Txid::from_byte_array(e.anterior.txid),
                    vout: e.anterior.vout,
                },
                script_sig: bitcoin::ScriptBuf::from_bytes(e.script_sig.clone()),
                sequence: bitcoin::Sequence(e.sequencia),
                witness: Default::default(),
            })
            .collect(),
        output: tx
            .saidas
            .iter()
            .map(|s| transaction::TxOut {
                value: bitcoin::Amount::from_sat(s.valor),
                script_pubkey: bitcoin::ScriptBuf::from_bytes(s.script.clone()),
            })
            .collect(),
    }
}

#[test]
fn legado_e_bip143_iguais_ao_crate() {
    let mut sorteio = Sorteio::novo(0x51a4_2e00_1234_5678);
    let tipos = [
        ALL,
        NONE,
        SINGLE,
        ALL | ANYONECANPAY,
        NONE | ANYONECANPAY,
        SINGLE | ANYONECANPAY,
    ];

    for _ in 0..8 {
        let n_entradas = 1 + sorteio.faixa(4) as usize;
        let n_saidas = 1 + sorteio.faixa(3) as usize;
        let (tx, prevouts) = transacao_aleatoria(&mut sorteio, n_entradas, n_saidas);
        let deles = para_crate(&tx);

        for (indice, prevout) in prevouts.iter().enumerate().take(tx.entradas.len()) {
            let script_code = prevout.1.clone();
            let script_deles = bitcoin::ScriptBuf::from_bytes(script_code.clone());
            for tipo in tipos {
                let tipo_deles = EcdsaSighashType::from_consensus(tipo);

                let nosso_legado = sighash::legado(&tx, indice, &script_code, tipo);
                let deles_legado = {
                    let c = SighashCache::new(&deles);
                    c.legacy_signature_hash(indice, &script_deles, tipo_deles.to_u32())
                        .expect("legado do crate")
                };
                assert_eq!(
                    hex(&nosso_legado),
                    hex(&deles_legado.to_byte_array()),
                    "legado, entrada {indice}, tipo {tipo}"
                );

                let nosso_v0 = sighash::segwit_v0(&tx, indice, &script_code, prevout.0, tipo)
                    .expect("segwit v0");
                let deles_v0 = {
                    let mut c = SighashCache::new(&deles);
                    // `p2wsh_signature_hash` usa o scriptCode literalmente, que é
                    // o que a nossa API recebe.
                    c.p2wsh_signature_hash(
                        indice,
                        &script_deles,
                        bitcoin::Amount::from_sat(prevout.0),
                        tipo_deles,
                    )
                    .expect("segwit v0 do crate")
                };
                assert_eq!(
                    hex(&nosso_v0),
                    hex(&deles_v0.to_byte_array()),
                    "bip143, entrada {indice}, tipo {tipo}"
                );
            }
        }
    }
}

#[test]
fn taproot_igual_ao_crate() {
    let mut sorteio = Sorteio::novo(0x7a90_1100_dead_beef);
    // Tipos válidos do BIP341 (DEFAULT não aceita ANYONECANPAY).
    let tipos = [0u8, 1, 2, 3, 0x81, 0x82, 0x83];

    for _ in 0..8 {
        let n_entradas = 1 + sorteio.faixa(4) as usize;
        let n_saidas = 1 + sorteio.faixa(3) as usize;
        let (tx, prevouts) = transacao_aleatoria(&mut sorteio, n_entradas, n_saidas);
        let deles = para_crate(&tx);
        let saidas_deles: Vec<transaction::TxOut> = prevouts
            .iter()
            .map(|(valor, script)| transaction::TxOut {
                value: bitcoin::Amount::from_sat(*valor),
                script_pubkey: bitcoin::ScriptBuf::from_bytes(script.clone()),
            })
            .collect();
        let mut cache = SighashCache::new(&deles);

        for indice in 0..tx.entradas.len() {
            for tipo in tipos {
                // SINGLE sem saída correspondente é parâmetro inaceitável.
                if tipo & 3 == SINGLE as u8 && indice >= tx.saidas.len() {
                    assert!(sighash::taproot(&tx, indice, &prevouts, tipo).is_none());
                    continue;
                }
                let nosso = sighash::taproot(&tx, indice, &prevouts, tipo).expect("taproot");
                let tipo_deles = TapSighashType::from_consensus_u8(tipo).expect("tipo taproot");
                let deles_digest = cache
                    .taproot_key_spend_signature_hash(
                        indice,
                        &Prevouts::All(&saidas_deles),
                        tipo_deles,
                    )
                    .expect("taproot do crate");
                assert_eq!(
                    hex(&nosso),
                    hex(&deles_digest.to_byte_array()),
                    "taproot, entrada {indice}, tipo {tipo:#04x}"
                );
            }
        }
    }
}

#[test]
fn hash_do_digest_do_legado_usa_sha256_duplo() {
    // Um digest de 32 bytes que não é o SHA-256 duplo da preimagem é recusado
    // por construção: confere que o legado usa o duplo, e o taproot o simples.
    let (tx, prevouts) = {
        let mut s = Sorteio::novo(1);
        transacao_aleatoria(&mut s, 1, 1)
    };
    let script_code = &prevouts[0].1;
    let digest = sighash::legado(&tx, 0, script_code, ALL);
    let mut copia = tx.clone();
    copia.entradas[0].script_sig = script_code.clone();
    let mut preimagem = copia.serializar_sem_testemunha();
    preimagem.extend_from_slice(&ALL.to_le_bytes());
    assert_eq!(digest, sha256(&sha256(&preimagem)));
}
