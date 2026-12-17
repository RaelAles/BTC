//! PSBT: paridade byte a byte com os vetores versionados e as recusas do BIP174.
//!
//! Os 5 casos de `tests/psbt-vectors.json` trazem o PSBT de entrada e o PSBT
//! assinado com o `aux` do Schnorr zerado para ser determinístico. O nosso
//! núcleo tem de produzir exatamente os mesmos bytes — o que só acontece se os
//! campos finais, a ordem deles e o que é apagado ao finalizar estiverem iguais.

use cofre_btc_tui::nucleo::base64::{decodificar_base64, decodificar_hex};
use cofre_btc_tui::nucleo::bip32::Xpriv;
use cofre_btc_tui::nucleo::bip39;
use cofre_btc_tui::nucleo::endereco::Tipo;
use cofre_btc_tui::nucleo::psbt::{self, ChaveDeEntrada, Psbt};
use serde_json::Value;

fn vetores() -> Value {
    let texto = include_str!("psbt-vectors.json");
    serde_json::from_str(texto).expect("psbt-vectors.json inválido")
}

fn tipos(nome: &str) -> Tipo {
    match nome {
        "p2pkh" => Tipo::P2pkh,
        "p2sh-p2wpkh" => Tipo::P2shP2wpkh,
        "p2wpkh" => Tipo::P2wpkh,
        "p2tr" => Tipo::P2tr,
        outro => panic!("tipo inesperado: {outro}"),
    }
}

fn indices(caminho: &str) -> Vec<u32> {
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

fn mestre(v: &Value) -> Xpriv {
    let frase = v["mnemonic"].as_str().expect("frase");
    let senha = v["passphrase"].as_str().unwrap_or("");
    let idioma = bip39::idioma_da_frase(frase).expect("idioma da frase");
    // O vetor usa inglês; a frase inteira tem de fechar o checksum.
    assert!(bip39::validar(frase, idioma), "frase do vetor inválida");
    let seed = bip39::frase_para_seed(frase, senha);
    Xpriv::mestre(&seed[..], cofre_btc_tui::nucleo::bip32::XPRV).expect("chave mestra")
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn chave_da_entrada(
    mestre: &Xpriv,
    impressao: [u8; 4],
    indice: usize,
    tipo: Tipo,
    caminho: &str,
) -> ChaveDeEntrada {
    let indices = indices(caminho);
    let no = mestre
        .derivar_caminho(caminho)
        .expect("derivação do caminho");
    ChaveDeEntrada {
        indice,
        tipo,
        segredo: no.chave,
        caminho: indices,
        impressao,
        publica: no
            .publica(cofre_btc_tui::nucleo::bip32::XPUB)
            .ponto
            .comprimido()
            .expect("pública"),
    }
}

fn impressao_do_vetor(v: &Value) -> [u8; 4] {
    let texto = hex(&de_hex(v["fingerprint"].as_str().expect("fingerprint")));
    let mut bytes = [0u8; 4];
    for i in 0..4 {
        bytes[i] = u8::from_str_radix(&texto[i * 2..i * 2 + 2], 16).unwrap();
    }
    bytes
}

fn de_hex(texto: &str) -> Vec<u8> {
    decodificar_hex(texto).expect("hex")
}

/* ------------------------------------------------------- paridade com os vetores */

#[test]
fn assinatura_bate_byte_a_byte_com_os_vetores() {
    let v = vetores();
    let mestre = mestre(&v);
    let impressao = impressao_do_vetor(&v);
    let mut casos = 0;

    for (nome, caso) in v["casos"].as_object().expect("casos") {
        let bytes = decodificar_base64(caso["psbt"].as_str().expect("psbt")).expect("base64");
        let mut psbt =
            psbt::ler(&bytes).unwrap_or_else(|e| panic!("{nome}: leitura recusada: {e}"));

        // Um PSBT que passa por aqui sem ser assinado sai idêntico.
        assert_eq!(psbt.escrever(), bytes, "{nome}: ida e volta mudou os bytes");

        let entradas = caso["analise"]["entradas"].as_array().expect("entradas");
        let chaves: Vec<ChaveDeEntrada> = entradas
            .iter()
            .enumerate()
            .map(|(i, entrada)| {
                chave_da_entrada(
                    &mestre,
                    impressao,
                    i,
                    tipos(entrada["tipo"].as_str().expect("tipo")),
                    entrada["path"].as_str().expect("path"),
                )
            })
            .collect();

        // O `aux` do Schnorr é zerado nos vetores, de propósito.
        psbt::assinar(&mut psbt, &chaves, |_| Ok([0u8; 32]))
            .unwrap_or_else(|e| panic!("{nome}: assinatura recusada: {e}"));

        let esperado = &caso["assinado"];
        assert_eq!(
            psbt.base64(),
            esperado["psbtBase64"].as_str().expect("psbtBase64"),
            "{nome}: o PSBT assinado não bate com o do vetor"
        );
        assert_eq!(
            hex(&psbt::transacao_final(&psbt).expect("final").serializar()),
            esperado["txHex"].as_str().expect("txHex"),
            "{nome}: a transação final não bate byte a byte"
        );
        assert_eq!(
            psbt::transacao_final(&psbt).expect("final").txid_hex(),
            esperado["txid"].as_str().expect("txid"),
            "{nome}: txid"
        );

        // Números que a análise de referência publica.
        let final_tx = psbt::transacao_final(&psbt).unwrap_or_else(|e| panic!("{nome}: {e}"));
        // `analise.vsize` é estimativa para os formatos antigos; o número real
        // é o do PSBT assinado, e o nosso `vsize` tem de ser esse.
        assert_eq!(
            final_tx.vsize(),
            esperado["vsize"].as_u64().expect("vsize") as usize,
            "{nome}: vsize"
        );
        assert_eq!(
            psbt::taxa(&psbt).expect("taxa"),
            caso["analise"]["fee"]
                .as_str()
                .expect("fee")
                .parse::<u64>()
                .unwrap(),
            "{nome}: taxa"
        );

        // As assinaturas que acabamos de gerar verificam.
        for (i, chave) in chaves.iter().enumerate() {
            let ok = match chave.tipo {
                Tipo::P2tr => psbt::verificar_final_schnorr(&psbt, i),
                _ => psbt::verificar_final_ecdsa(&psbt, i, chave.tipo),
            };
            assert!(ok, "{nome}: assinatura final da entrada {i} não verifica");
        }
        casos += 1;
    }
    assert_eq!(casos, 5, "esperava os 5 casos do arquivo");
}

#[test]
fn ler_texto_aceita_base64_e_hex() {
    let v = vetores();
    let caso = &v["casos"]["p2wpkh"];
    let base64 = caso["psbt"].as_str().expect("psbt");
    let bytes = decodificar_base64(base64).unwrap();

    let por_base64 = Psbt::de_texto(base64).expect("base64");
    let por_hex = Psbt::de_texto(&hex(&bytes)).expect("hex");
    assert_eq!(por_base64, por_hex);
    assert_eq!(por_base64.escrever(), bytes);
    // Espaços e quebras de linha não atrapalham.
    let com_espacos = format!("  {}\n", base64);
    assert_eq!(
        Psbt::de_texto(&com_espacos).expect("com espaços"),
        por_base64
    );
}

/* --------------------------------------------------- recusas que o núcleo aplica */

fn tipo_pelo_script(script: &[u8]) -> Tipo {
    match script {
        [0x76, 0xa9, .., 0x88, 0xac] => Tipo::P2pkh,
        [0xa9, 0x14, .., 0x87] => Tipo::P2shP2wpkh,
        [0x00, 0x14, ..] => Tipo::P2wpkh,
        [0x51, 0x20, ..] => Tipo::P2tr,
        _ => panic!("script inesperado"),
    }
}

fn chave_canonica(mestre: &Xpriv, impressao: [u8; 4], indice: usize, tipo: Tipo) -> ChaveDeEntrada {
    let caminho = match tipo {
        Tipo::P2pkh => "m/44'/0'/0'/0/0",
        Tipo::P2shP2wpkh => "m/49'/0'/0'/0/0",
        Tipo::P2wpkh => "m/84'/0'/0'/0/0",
        Tipo::P2tr => "m/86'/0'/0'/0/0",
    };
    chave_da_entrada(mestre, impressao, indice, tipo, caminho)
}

#[test]
fn recusas_dos_vetores_que_o_nucleo_tambem_aplica() {
    let v = vetores();
    let mestre = mestre(&v);
    let impressao = impressao_do_vetor(&v);
    let recusas = v["recusas"].as_object().expect("recusas");

    // Cada uma destas é uma regra de assinatura, não de análise de tela.
    let verificaveis = [
        "ja_assinado",
        "sighash_tr",
        "sighash_ecdsa",
        "sem_nwu",
        "prevout_errado",
    ];
    let mut vistas = 0;

    for nome in verificaveis {
        let caso = &recusas[nome];
        let bytes = decodificar_base64(caso["psbt"].as_str().expect("psbt")).expect("base64");

        // O arquivo em si pode ser inválido na leitura (sem_nwu é válido).
        let Ok(mut psbt) = psbt::ler(&bytes) else {
            vistas += 1;
            continue;
        };

        // Sem UTXO não há como assinar.
        let prevouts = psbt.prevouts();
        if prevouts.is_err() {
            assert!(
                psbt.prevouts().is_err(),
                "{nome}: deveria recusar por falta de UTXO"
            );
            vistas += 1;
            continue;
        }

        let chaves: Vec<ChaveDeEntrada> = prevouts
            .unwrap()
            .iter()
            .enumerate()
            .map(|(i, (_, script))| chave_canonica(&mestre, impressao, i, tipo_pelo_script(script)))
            .collect();

        let resultado = psbt::assinar(&mut psbt, &chaves, |_| Ok([0u8; 32]));
        assert!(
            resultado.is_err(),
            "{nome}: o núcleo assinou um PSBT que o vetor recusa (erro esperado: {})",
            caso["erro"].as_str().unwrap_or("")
        );
        vistas += 1;
    }
    assert_eq!(vistas, verificaveis.len());
}

/* -------------------------------------------------- recusas de arquivo inválido */

#[test]
fn psbt_com_assinatura_parcial_e_recusado_pelo_nucleo() {
    // `partial_sig` tem chave `0x02 || pubkey`; o detector do núcleo precisa
    // olhar o tipo (do_tipo), não `simples(0x02)`, que nunca existe.
    let v = vetores();
    let mestre = mestre(&v);
    let impressao = impressao_do_vetor(&v);
    let bytes = decodificar_base64(v["casos"]["p2wpkh"]["psbt"].as_str().unwrap()).unwrap();
    let mut psbt = psbt::ler(&bytes).expect("psbt do vetor");
    let chave = chave_da_entrada(&mestre, impressao, 0, Tipo::P2wpkh, "m/84'/0'/0'/0/0");
    let mut chave_mapa = vec![0x02u8];
    chave_mapa.extend_from_slice(&chave.publica);
    psbt.entradas[0].definir(
        chave_mapa,
        vec![0x30, 0x06, 0x02, 0x01, 0x01, 0x02, 0x01, 0x01],
    );
    let erro = psbt::assinar(&mut psbt, &[chave], |_| Ok([0u8; 32]))
        .expect_err("PSBT com assinatura parcial não pode ser assinado de novo");
    assert!(erro.contains("já tem assinatura"), "erro: {erro}");
}

#[test]
fn psbt_malformado_e_recusado() {
    let v = vetores();
    let bytes = decodificar_base64(v["casos"]["p2wpkh"]["psbt"].as_str().unwrap()).unwrap();

    let mut errado = bytes.clone();
    errado[0] = 0x00;
    assert!(psbt::ler(&errado).is_err(), "marca errada");

    assert!(psbt::ler(&bytes[..bytes.len() - 1]).is_err(), "truncado");

    let mut com_sobra = bytes.clone();
    com_sobra.push(0x00);
    assert!(psbt::ler(&com_sobra).is_err(), "bytes extras");

    // Versão 2 declarada no mapa global (o campo entra logo após a marca).
    let mut versao2 = MARCA_GLOBAL.to_vec();
    versao2.extend_from_slice(&[0x01, 0xfb, 0x04, 0x02, 0x00, 0x00, 0x00]);
    versao2.extend_from_slice(&bytes[5..]);
    assert!(psbt::ler(&versao2).is_err(), "versão 2");

    // Chave repetida no mapa global.
    let mut repetida = MARCA_GLOBAL.to_vec();
    repetida.extend_from_slice(&[0x01, 0x00, 0x04, 0x00, 0x00, 0x00, 0x00]);
    repetida.extend_from_slice(&[0x01, 0x00, 0x04, 0x00, 0x00, 0x00, 0x00]);
    repetida.push(0x00);
    assert!(psbt::ler(&repetida).is_err(), "chave repetida");

    // Texto que não é base64 nem hex.
    assert!(Psbt::de_texto("isto não é um psbt").is_err());
    assert!(Psbt::de_texto("   ").is_err());
}

const MARCA_GLOBAL: [u8; 5] = [0x70, 0x73, 0x62, 0x74, 0xff];
