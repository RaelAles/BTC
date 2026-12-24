//! Paridade do PSBT com os vetores versionados do Monitor.
//!
//! `psbt-vectors.json` traz casos fixos com a análise e o PSBT assinado com
//! `aux` zerado; o TUI tem de chegar aos mesmos bytes e números. As recusas
//! cobrem as validações que o assinador aplica na importação.

use bitcoin::base64::engine::general_purpose::STANDARD as BASE64;
use bitcoin::base64::Engine as _;
use cofre_btc::contas;
use cofre_btc::i18n::{Chave, IdiomaUi};
use cofre_btc::nucleo::bip32::{self, Xpriv};
use cofre_btc::nucleo::bip39;
use cofre_btc::nucleo::endereco::{self, Rede};
use cofre_btc::nucleo::psbt as nucleo_psbt;
use cofre_btc::nucleo::secp::curva::Ponto;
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

fn indices_do_caminho(caminho: &str) -> Vec<u32> {
    caminho
        .trim()
        .split('/')
        .skip(1)
        .map(|parte| {
            let endurecido = parte.ends_with('\'') || parte.ends_with('h');
            let numero: u32 = parte.trim_end_matches(['\'', 'h']).parse().expect("índice");
            numero | if endurecido { 0x8000_0000 } else { 0 }
        })
        .collect()
}

/// PSBT do vetor `com_troco` com a saída própria (index 1) trocada por uma
/// chave derivada em `caminho`, com o script de `tipo`. Sem `manter_pagamento`,
/// remove a saída externa para sobrar só a saída própria na revisão.
fn psbt_com_saida_em(v: &Value, caminho: &str, tipo: Tipo, manter_pagamento: bool) -> Vec<u8> {
    let caso = &v["casos"]["com_troco"];
    let mut psbt = nucleo_psbt::ler(&bytes(&caso["psbt"])).expect("psbt do vetor");
    let origem_antiga = psbt.saidas[1]
        .do_tipo(0x02)
        .first()
        .expect("origem da saída de troco")
        .valor
        .clone();
    let mut impressao = [0u8; 4];
    impressao.copy_from_slice(&origem_antiga[..4]);
    if !manter_pagamento {
        psbt.tx.saidas.remove(0);
        psbt.saidas.remove(0);
    }
    let indice_saida = if manter_pagamento { 1 } else { 0 };
    let frase = v["mnemonic"].as_str().expect("frase");
    let passphrase = v["passphrase"].as_str().unwrap_or("");
    let idioma = bip39::idioma_da_frase(frase).expect("idioma da frase");
    assert!(bip39::validar(frase, idioma), "frase do vetor inválida");
    let seed = bip39::frase_para_seed(frase, passphrase);
    let mestre = Xpriv::mestre(&seed[..], bip32::XPRV).expect("chave mestra");
    let no = mestre
        .derivar_caminho(caminho)
        .expect("derivação do caminho");
    let ponto = Ponto::multiplicar_gerador(&no.chave);
    let endereco = endereco::de_chave(tipo, &ponto, Rede::Principal).expect("endereço");
    psbt.tx.saidas[indice_saida].script = endereco.script;
    let mapa = &mut psbt.saidas[indice_saida];
    mapa.remover(0x02);
    let mut chave = vec![0x02u8];
    chave.extend_from_slice(&ponto.comprimido().expect("pública"));
    let mut valor = impressao.to_vec();
    for indice in indices_do_caminho(caminho) {
        valor.extend_from_slice(&indice.to_le_bytes());
    }
    mapa.definir(chave, valor);
    psbt.globais
        .definir_simples(0x00, psbt.tx.serializar_sem_testemunha());
    psbt.escrever()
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
fn troco_exige_caminho_exato_da_conta_tipo_e_indice_limitado() {
    let v = vetores();
    let c = carteira(&v);
    let casos = [
        ("m/84'/0'/0'/1/2000000000", Tipo::P2wpkh, "índice absurdo"),
        (
            "m/84'/0'/0'/7/7/1/0",
            Tipo::P2wpkh,
            "fora do formato da conta",
        ),
        ("m/84'/0'/0'/1/0", Tipo::P2pkh, "tipo de script trocado"),
    ];
    for (caminho, tipo_saida, motivo) in casos {
        /* Com o pagamento externo junto, o PSBT passa a ter dois destinos
        externos e é recusado na revisão. */
        let com_pagamento = psbt_com_saida_em(&v, caminho, tipo_saida, true);
        assert!(
            psbt::analisar_em(&com_pagamento, &c, IdiomaUi::Pt).is_err(),
            "{motivo}: o PSBT com pagamento e saída fora do padrão deveria ser recusado"
        );
        assert!(
            psbt::assinar_em(&com_pagamento, &c, &mut || [0u8; 32], IdiomaUi::Pt).is_err(),
            "{motivo}: não pode assinar o PSBT recusado"
        );

        /* Sem o pagamento, a saída existe e é revisada, mas nunca como troco:
        fica externa e o caminho aparece na análise. */
        let sozinha = psbt_com_saida_em(&v, caminho, tipo_saida, false);
        let a = psbt::analisar_em(&sozinha, &c, IdiomaUi::Pt)
            .unwrap_or_else(|e| panic!("{motivo}: análise recusou: {e}"));
        assert_eq!(
            a.saidas[0].destino,
            Destino::Externo,
            "{motivo}: saída fora do padrão não pode ser troco"
        );
        assert_eq!(
            a.saidas[0].path.as_deref(),
            Some(caminho),
            "{motivo}: a análise guarda o caminho para a tela mostrar"
        );
    }
}

#[test]
fn duas_saidas_de_troco_sao_recusadas() {
    let v = vetores();
    let c = carteira(&v);
    let caso = &v["casos"]["com_troco"];
    let mut psbt = nucleo_psbt::ler(&bytes(&caso["psbt"])).expect("psbt do vetor");
    /* Duplica a saída própria (o troco) do vetor: a política é 1 destino
    externo + no máximo 1 troco, e duas saídas de troco embaçam o resumo. */
    let saida_tx = psbt.tx.saidas[1].clone();
    let mapa_troco = psbt.saidas[1].clone();
    psbt.tx.saidas.push(saida_tx);
    psbt.saidas.push(mapa_troco);
    psbt.globais
        .definir_simples(0x00, psbt.tx.serializar_sem_testemunha());
    let psbt = psbt.escrever();

    let erro = psbt::analisar_em(&psbt, &c, IdiomaUi::Pt)
        .err()
        .expect("duas saídas de troco deveriam ser recusadas");
    assert_eq!(erro, IdiomaUi::Pt.t(Chave::MaisDeUmTroco));
    assert!(
        psbt::assinar_em(&psbt, &c, &mut || [0u8; 32], IdiomaUi::Pt).is_err(),
        "não pode assinar o PSBT recusado"
    );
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
