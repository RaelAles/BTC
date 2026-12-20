//! Paridade do PSBT com os vetores versionados do Monitor.
//!
//! `psbt-vectors.json` traz casos fixos com a análise e o PSBT assinado com
//! `aux` zerado; o TUI tem de chegar aos mesmos bytes e números. As recusas
//! cobrem as validações que o assinador aplica na importação.

use bitcoin::base64::engine::general_purpose::STANDARD as BASE64;
use bitcoin::base64::Engine as _;
use cofre_btc::contas;
use cofre_btc::i18n::IdiomaUi;
use cofre_btc::psbt::{self, Carteira, Destino, Tipo};
use serde_json::Value;

fn vetores() -> Value {
    serde_json::from_str(include_str!("psbt-vectors.json")).expect("vetores do PSBT")
}

fn carteira(v: &Value) -> Carteira {
    let frase = v["mnemonic"].as_str().expect("frase");
    let passphrase = v["passphrase"].as_str().unwrap_or("");
    let (fingerprint, derivadas) =
        contas::derivar_frase_em(frase, passphrase, IdiomaUi::Pt).expect("derivação");
    Carteira::nova_em(frase, passphrase, &fingerprint, &derivadas, IdiomaUi::Pt).expect("carteira")
}

fn bytes(v: &Value) -> Vec<u8> {
    BASE64
        .decode(v.as_str().expect("base64").as_bytes())
        .expect("base64 do vetor")
}

fn tipo(nome: &str) -> Tipo {
    match nome {
        "p2pkh" => Tipo::P2pkh,
        "p2sh-p2wpkh" => Tipo::P2shP2wpkh,
        "p2wpkh" => Tipo::P2wpkh,
        "p2tr" => Tipo::P2tr,
        outro => panic!("tipo inesperado: {outro}"),
    }
}

#[test]
fn analise_e_assinatura_batem_com_os_vetores() {
    let v = vetores();
    let c = carteira(&v);
    for (nome, caso) in v["casos"].as_object().expect("casos") {
        let psbt = bytes(&caso["psbt"]);
        let esperado = &caso["analise"];
        let a = psbt::analisar_em(&psbt, &c, IdiomaUi::Pt)
            .unwrap_or_else(|e| panic!("{nome}: análise recusada: {e}"));

        assert_eq!(
            a.fee.to_string(),
            esperado["fee"].as_str().unwrap(),
            "{nome}: taxa"
        );
        assert_eq!(
            a.vsize,
            esperado["vsize"].as_u64().unwrap(),
            "{nome}: vsize"
        );
        assert_eq!(
            a.txid.to_string(),
            esperado["txid"].as_str().unwrap(),
            "{nome}: txid"
        );
        assert_eq!(
            a.txid_estimado,
            esperado["txidEstimado"].as_bool().unwrap(),
            "{nome}: txid estimado"
        );
        assert_eq!(
            a.ja_assinado,
            esperado["jaAssinado"].as_bool().unwrap(),
            "{nome}: já assinado"
        );

        let entradas = esperado["entradas"].as_array().expect("entradas");
        assert_eq!(
            a.entradas.len(),
            entradas.len(),
            "{nome}: número de entradas"
        );
        for (i, e) in entradas.iter().enumerate() {
            assert_eq!(
                a.entradas[i].tipo,
                tipo(e["tipo"].as_str().unwrap()),
                "{nome}: tipo da entrada {i}"
            );
            assert_eq!(
                a.entradas[i].path.as_deref(),
                Some(e["path"].as_str().unwrap()),
                "{nome}: caminho da entrada {i}"
            );
            assert_eq!(
                a.entradas[i].valor.to_string(),
                e["valor"].as_str().unwrap(),
                "{nome}: valor da entrada {i}"
            );
            assert_eq!(
                a.entradas[i].endereco,
                e["endereco"].as_str().unwrap(),
                "{nome}: endereço da entrada {i}"
            );
        }

        let saidas = esperado["saidas"].as_array().expect("saídas");
        assert_eq!(a.saidas.len(), saidas.len(), "{nome}: número de saídas");
        for (i, s) in saidas.iter().enumerate() {
            let destino = match s["proprio"].as_str().unwrap() {
                "externo" => Destino::Externo,
                "troco" => Destino::Troco,
                "recebimento" => Destino::Recebimento,
                outro => panic!("destino inesperado: {outro}"),
            };
            assert_eq!(a.saidas[i].destino, destino, "{nome}: destino da saída {i}");
            assert_eq!(
                a.saidas[i].valor.to_string(),
                s["valor"].as_str().unwrap(),
                "{nome}: valor da saída {i}"
            );
            assert_eq!(
                a.saidas[i].endereco,
                s["endereco"].as_str().unwrap(),
                "{nome}: endereço da saída {i}"
            );
            assert_eq!(
                a.saidas[i].path.as_deref().unwrap_or(""),
                s["path"].as_str().unwrap(),
                "{nome}: caminho da saída {i}"
            );
        }

        /* Aux fixo de 32 bytes zerados, o mesmo do vetor: ECDSA já é
        determinístico e o Taproot fecha a paridade. */
        let assinado = psbt::assinar_em(&psbt, &c, &mut || [0u8; 32], IdiomaUi::Pt)
            .unwrap_or_else(|e| panic!("{nome}: assinatura recusada: {e}"));
        let esperado = &caso["assinado"];
        assert_eq!(
            assinado.psbt_base64,
            esperado["psbtBase64"].as_str().unwrap(),
            "{nome}: PSBT assinado byte a byte"
        );
        assert_eq!(
            assinado.tx_hex,
            esperado["txHex"].as_str().unwrap(),
            "{nome}: hex da transação"
        );
        assert_eq!(
            assinado.txid.to_string(),
            esperado["txid"].as_str().unwrap(),
            "{nome}: txid assinado"
        );
        assert_eq!(
            assinado.vsize,
            esperado["vsize"].as_u64().unwrap(),
            "{nome}: vsize assinado"
        );
        assert_eq!(
            assinado.fee.to_string(),
            esperado["fee"].as_str().unwrap(),
            "{nome}: taxa assinada"
        );
    }
}

/// O `aux` do Schnorr é pedido uma vez por entrada Taproot (não às entradas
/// ECDSA) e um `aux` diferente muda a assinatura sem quebrar a validade: é a
/// garantia de que o app não está reutilizando o mesmo sorteio.
#[test]
fn aux_e_pedido_so_para_taproot_e_muda_a_assinatura() {
    let v = vetores();
    let c = carteira(&v);
    for (nome, caso) in v["casos"].as_object().expect("casos") {
        let psbt = bytes(&caso["psbt"]);
        let mut chamadas = 0usize;
        let mut aux = || {
            chamadas += 1;
            [0x5au8; 32]
        };
        let _ = psbt::assinar_em(&psbt, &c, &mut aux, IdiomaUi::Pt)
            .unwrap_or_else(|e| panic!("{nome}: assinatura com aux não-zero recusada: {e}"));
        assert_eq!(
            chamadas,
            usize::from(nome == "p2tr"),
            "{nome}: chamadas de aux"
        );
    }

    // No caso Taproot, `aux` zero e `aux` não-zero produzem PSBTs diferentes
    // (e ambos verificam, pois cada um foi conferido na assinatura).
    let caso = &v["casos"]["p2tr"];
    let psbt = bytes(&caso["psbt"]);
    let com_zero = psbt::assinar_em(&psbt, &c, &mut || [0u8; 32], IdiomaUi::Pt).expect("aux zero");
    let com_sorteio =
        psbt::assinar_em(&psbt, &c, &mut || [0x5au8; 32], IdiomaUi::Pt).expect("aux não-zero");
    assert_ne!(com_zero.psbt_base64, com_sorteio.psbt_base64);
    let outro_sorteio =
        psbt::assinar_em(&psbt, &c, &mut || [0xa5u8; 32], IdiomaUi::Pt).expect("outro aux");
    assert_ne!(com_sorteio.psbt_base64, outro_sorteio.psbt_base64);
}

/// PSBT finalizado não tem estimativa: a revisão mostra o vsize real, o mesmo
/// que a assinatura de referência devolveu, e a taxa por vB sai desse número. Com a
/// taxa calculada sobre a estimativa, o resumo misturava os dois.
#[test]
fn o_psbt_finalizado_usa_o_vsize_real_na_taxa_por_vb() {
    let v = vetores();
    let c = carteira(&v);
    let mut conferidos = 0;
    for (nome, caso) in v["casos"].as_object().expect("casos") {
        let assinado = &caso["assinado"];
        let real = assinado["vsize"].as_u64().expect("vsize assinado");
        let psbt = bytes(&assinado["psbtBase64"]);
        let a = psbt::analisar_em(&psbt, &c, IdiomaUi::Pt)
            .unwrap_or_else(|e| panic!("{nome}: análise do assinado recusada: {e}"));
        assert!(a.ja_assinado, "{nome}: o assinado está marcado");
        assert!(!a.vsize_estimado, "{nome}: finalizado não é estimativa");
        assert_eq!(a.vsize, real, "{nome}: vsize real do PSBT finalizado");
        let feerate = a.fee as f64 / real as f64;
        assert!(
            (a.feerate - feerate).abs() < 1e-9,
            "{nome}: taxa/vB sobre o vsize real ({} != {feerate})",
            a.feerate
        );
        /* A marca de taxa alta segue a mesma taxa. */
        assert_eq!(
            a.fee_acima_500,
            feerate > 500.0,
            "{nome}: a marca de taxa alta sai da taxa em vigor"
        );
        conferidos += 1;
    }
    assert_eq!(conferidos, v["casos"].as_object().expect("casos").len());
}

#[test]
fn base64_sem_padding_e_binario_psbt_sao_aceitos() {
    let v = vetores();
    let caso = &v["casos"].as_object().expect("casos")["p2wpkh"];
    let b64 = caso["psbt"].as_str().expect("psbt em base64");
    let esperado = bytes(&caso["psbt"]);
    assert!(b64.ends_with('='), "o vetor precisa de preenchimento");

    let sem_padding = b64.trim_end_matches('=');
    assert_eq!(
        psbt::decodificar_arquivo_em(sem_padding.as_bytes(), IdiomaUi::Pt).expect("base64 sem `=`"),
        esperado,
        "decodificar_arquivo aceita base64 sem padding"
    );
    assert_eq!(
        cofre_btc::nucleo::psbt::Psbt::de_texto(sem_padding)
            .expect("de_texto sem `=`")
            .escrever(),
        esperado,
        "Psbt::de_texto aceita base64 sem padding"
    );
    assert_eq!(
        psbt::decodificar_arquivo_em(&esperado, IdiomaUi::Pt).expect("formato binário psbt"),
        esperado,
        "o `.psbt` binário do BIP174 é aceito"
    );
}

#[test]
fn as_recusas_dos_vetores_valem_no_tui() {
    let v = vetores();
    let c = carteira(&v);
    let recusas = v["recusas"].as_object().expect("recusas");

    for (nome, caso) in recusas {
        let psbt = bytes(&caso["psbt"]);
        let esperado = caso["erro"].as_str();
        match esperado {
            Some(erro) => {
                let obtido = psbt::analisar_em(&psbt, &c, IdiomaUi::Pt)
                    .err()
                    .unwrap_or_else(|| {
                        panic!("{nome}: o TUI aceitou o que o vetor recusa ({erro})")
                    });
                /* A mensagem é a mesma dos dois lados: a comparação é de texto
                inteiro, sem liberar por palavra-chave — uma recusa por outro
                motivo não passa por engano. */
                assert_eq!(
                    obtido.to_lowercase(),
                    erro.to_lowercase(),
                    "{nome}: recusa diferente"
                );
                /* O que não analisa também não assina. */
                assert!(
                    psbt::assinar_em(&psbt, &c, &mut || [0u8; 32], IdiomaUi::Pt).is_err(),
                    "{nome}: assinou o que recusou"
                );
            }
            None => {
                let a = psbt::analisar_em(&psbt, &c, IdiomaUi::Pt)
                    .unwrap_or_else(|e| panic!("{nome}: o TUI recusou o que o vetor exibe: {e}"));
                assert!(a.ja_assinado, "{nome}: deveria estar marcado como assinado");
                let erro = psbt::assinar_em(&psbt, &c, &mut || [0u8; 32], IdiomaUi::Pt)
                    .err()
                    .expect("PSBT já assinado não pode ser assinado de novo");
                assert!(
                    erro.contains("já tem assinatura"),
                    "{nome}: erro de assinatura: {erro}"
                );
            }
        }
    }
}
