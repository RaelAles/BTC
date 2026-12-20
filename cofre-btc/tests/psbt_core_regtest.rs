//! Assinatura cruzada no Bitcoin Core em regtest.
//!
//! Sobe um `bitcoind` sem rede, financia uma saída para cada uma das quatro
//! contas derivadas da frase de teste, monta o PSBT v0, assina com o núcleo do
//! TUI e submete a transação final com `sendrawtransaction`. Se o Core aceitar
//! (e devolver o mesmo txid), witness/scriptSig/sighash estão válidos para o
//! consenso. O teste é marcado `#[ignore]` porque precisa de
//! `bitcoind`/`bitcoin-cli` no PATH e não deve contar como cobertura no CI;
//! para rodar à mão:
//!
//!   cargo test --locked --test psbt_core_regtest -- --ignored --nocapture

use cofre_btc::i18n::IdiomaUi;
use cofre_btc::nucleo::base64::{codificar_hex, decodificar_hex};
use cofre_btc::nucleo::bip32::{self, ChaveEstendida, TPUB};
use cofre_btc::nucleo::psbt::{Mapa, Psbt};
use cofre_btc::nucleo::tx::{OutPoint, Transacao, TxIn, TxOut};
use cofre_btc::psbt::{self, Carteira};
use serde_json::Value;
use std::net::TcpListener;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

struct Core {
    datadir: PathBuf,
    conn: Vec<String>,
    carteira: String,
    processo: Child,
}

impl Drop for Core {
    fn drop(&mut self) {
        let _ = self.processo.kill();
        let _ = self.processo.wait();
        let _ = std::fs::remove_dir_all(&self.datadir);
    }
}

fn executavel(nome: &str) -> bool {
    Command::new(nome)
        .arg("--version")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

impl Core {
    fn subir() -> Result<Core, String> {
        let porta = {
            let listener = TcpListener::bind("127.0.0.1:0").map_err(|e| e.to_string())?;
            listener.local_addr().map_err(|e| e.to_string())?.port()
        };
        let carimbo = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let datadir =
            std::env::temp_dir().join(format!("cofre-btc-core-{}-{carimbo}", std::process::id()));
        std::fs::create_dir_all(&datadir).map_err(|e| e.to_string())?;
        let conn = vec![
            "-regtest".to_string(),
            format!("-datadir={}", datadir.display()),
            format!("-rpcport={porta}"),
            "-rpcuser=tui".to_string(),
            "-rpcpassword=tui".to_string(),
        ];
        let processo = Command::new("bitcoind")
            .args([
                "-regtest",
                &format!("-datadir={}", datadir.display()),
                "-server=1",
                "-listen=0",
                "-dnsseed=0",
                "-discover=0",
                "-maxconnections=0",
                "-rpcbind=127.0.0.1",
                "-rpcallowip=127.0.0.1",
                &format!("-rpcport={porta}"),
                "-rpcuser=tui",
                "-rpcpassword=tui",
                "-txindex=1",
                "-fallbackfee=0.0001",
                "-printtoconsole=0",
            ])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("não consegui subir bitcoind: {e}"))?;
        let core = Core {
            datadir,
            conn,
            carteira: "tui-regtest".to_string(),
            processo,
        };
        let inicio = Instant::now();
        loop {
            if core.rpc(&["getblockchaininfo"]).is_ok() {
                break;
            }
            if inicio.elapsed() > Duration::from_secs(60) {
                return Err("bitcoind não respondeu em 60s".into());
            }
            std::thread::sleep(Duration::from_millis(200));
        }
        let _ = core.rpc(&["createwallet", &core.carteira]);
        Ok(core)
    }

    fn rpc(&self, args: &[&str]) -> Result<String, String> {
        self.rpc_com(None, args)
    }

    fn rpc_carteira(&self, args: &[&str]) -> Result<String, String> {
        self.rpc_com(Some(&self.carteira), args)
    }

    fn rpc_com(&self, carteira: Option<&str>, args: &[&str]) -> Result<String, String> {
        let mut cmd = Command::new("bitcoin-cli");
        cmd.args(&self.conn);
        if let Some(carteira) = carteira {
            cmd.arg(format!("-rpcwallet={carteira}"));
        }
        cmd.args(args);
        let saida = cmd.output().map_err(|e| format!("bitcoin-cli: {e}"))?;
        if !saida.status.success() {
            return Err(format!(
                "bitcoin-cli {:?}: {}",
                args,
                String::from_utf8_lossy(&saida.stderr).trim()
            ));
        }
        Ok(String::from_utf8_lossy(&saida.stdout).trim().to_string())
    }

    fn json(&self, carteira: Option<&str>, args: &[&str]) -> Result<Value, String> {
        let texto = self.rpc_com(carteira, args)?;
        serde_json::from_str(&texto).map_err(|e| format!("JSON do Core inválido: {e}"))
    }

    fn mina(&self, endereco: &str, blocos: u32) -> Result<(), String> {
        let n = blocos.to_string();
        self.rpc(&["generatetoaddress", &n, endereco]).map(|_| ())
    }
}

fn script_de_endereco(core: &Core, endereco: &str) -> Result<Vec<u8>, String> {
    let info = core.json(Some(&core.carteira), &["getaddressinfo", endereco])?;
    let hex = info["scriptPubKey"]
        .as_str()
        .or_else(|| info["script"].as_str())
        .ok_or_else(|| format!("getaddressinfo sem scriptPubKey para {endereco}"))?;
    decodificar_hex(hex).ok_or_else(|| "scriptPubKey inválido".into())
}

fn caminho(texto: &str) -> Vec<u32> {
    texto
        .trim()
        .split('/')
        .skip(1)
        .map(|parte| {
            let endurecido = parte.ends_with('\'') || parte.ends_with('h');
            let numero: u32 = parte
                .trim_end_matches(['\'', 'h'])
                .parse()
                .expect("índice do caminho");
            numero | if endurecido { 0x8000_0000 } else { 0 }
        })
        .collect()
}

fn hex(bytes: &[u8]) -> String {
    codificar_hex(bytes)
}

type DadosConta = (
    bip32::Xpub,
    [u8; 33],
    Option<[u8; 32]>,
    cofre_btc::nucleo::endereco::Endereco,
);

fn xpub_canonica(
    texto: &str,
    tipo: cofre_btc::nucleo::endereco::Tipo,
) -> Result<DadosConta, String> {
    let mut xpub = match bip32::decodificar(texto) {
        Some(ChaveEstendida::Publica(xpub)) => xpub,
        _ => return Err("xpub inválida na conta".into()),
    };
    xpub.versao = TPUB;
    let ponto = xpub
        .derivar(0)
        .and_then(|p| p.derivar(0))
        .ok_or("derivação 0/0 falhou")?
        .ponto;
    let publica = ponto.comprimido().ok_or("ponto inválido")?;
    let xonly = Some(
        ponto
            .com_y_par()
            .and_then(|p| p.x_apenas())
            .ok_or("x-only inválido")?,
    );
    let endereco = cofre_btc::nucleo::endereco::de_chave(
        tipo,
        &ponto,
        cofre_btc::nucleo::endereco::Rede::Principal,
    )
    .ok_or("endereço da chave")?;
    Ok((xpub, publica, xonly, endereco))
}

#[test]
#[ignore = "requer bitcoind/bitcoin-cli no PATH; rode com `-- --ignored --nocapture`"]
fn psbt_assinado_pelo_tui_e_aceito_pelo_core_em_regtest() {
    assert!(
        executavel("bitcoind") && executavel("bitcoin-cli"),
        "teste de regtest requer bitcoind e bitcoin-cli no PATH; rode com `cargo test --locked --test psbt_core_regtest -- --ignored --nocapture`"
    );
    let vetores: Value =
        serde_json::from_str(include_str!("psbt-vectors.json")).expect("vetores do PSBT");
    let frase = vetores["mnemonic"].as_str().expect("frase dos vetores");
    let (fingerprint, derivadas) =
        cofre_btc::contas::derivar_frase_em(frase, "", IdiomaUi::Pt).expect("derivação");
    let fingerprint_bytes = decodificar_hex(&fingerprint).expect("fingerprint hex");
    let carteira =
        Carteira::nova_em(frase, "", &fingerprint, &derivadas, IdiomaUi::Pt).expect("carteira");

    let core = Core::subir().expect("bitcoind de regtest");
    let endereco_mineracao = core
        .rpc_carteira(&["getnewaddress", "", "bech32"])
        .expect("endereço de mineração");
    core.mina(&endereco_mineracao, 101)
        .expect("minerar 101 blocos");

    let mut entradas_para_enviar = Vec::new();
    for derivada in &derivadas {
        let tipo = match derivada.id {
            "bip44" => cofre_btc::nucleo::endereco::Tipo::P2pkh,
            "bip49" => cofre_btc::nucleo::endereco::Tipo::P2shP2wpkh,
            "bip84" => cofre_btc::nucleo::endereco::Tipo::P2wpkh,
            "bip86" => cofre_btc::nucleo::endereco::Tipo::P2tr,
            outro => panic!("conta inesperada: {outro}"),
        };
        let (xpub, publica, xonly, nosso_endereco) =
            xpub_canonica(&derivada.xpub, tipo).expect("xpub");
        let xpub_texto = xpub.codificar();
        let descricao = match derivada.id {
            "bip44" => format!("pkh({xpub_texto}/0/0)"),
            "bip49" => format!("sh(wpkh({xpub_texto}/0/0))"),
            "bip84" => format!("wpkh({xpub_texto}/0/0)"),
            "bip86" => format!("tr({xpub_texto}/0/0)"),
            outro => panic!("conta inesperada: {outro}"),
        };
        let info = core
            .json(None, &["getdescriptorinfo", &descricao])
            .expect("descriptor");
        let descricao = info["descriptor"].as_str().expect("descriptor canônico");
        let enderecos = core
            .json(None, &["deriveaddresses", descricao])
            .expect("deriveaddresses");
        let endereco = enderecos
            .as_array()
            .and_then(|a| a.first())
            .and_then(Value::as_str)
            .expect("endereço derivado pelo Core")
            .to_string();
        let script = script_de_endereco(&core, &endereco).expect("script do endereço");
        assert_eq!(
            hex(&script),
            hex(&nosso_endereco.script),
            "{}: script do Core difere do nosso",
            derivada.id
        );
        let txid = core
            .rpc_carteira(&["sendtoaddress", &endereco, "0.01"])
            .expect("financiar endereço");
        entradas_para_enviar.push((
            derivada.id,
            txid,
            script,
            publica,
            xonly,
            caminho(derivada.path),
        ));
    }
    core.mina(&endereco_mineracao, 1)
        .expect("confirmar financiamentos");

    let endereco_destino = core
        .rpc_carteira(&["getnewaddress", "", "bech32"])
        .expect("endereço de destino");
    let script_destino = script_de_endereco(&core, &endereco_destino).expect("script destino");

    for (id, txid_financiamento, script_esperado, publica, xonly, caminho_conta) in
        entradas_para_enviar
    {
        let raw_hex = core
            .rpc(&["getrawtransaction", &txid_financiamento, "false"])
            .expect("transação de financiamento");
        let raw = decodificar_hex(&raw_hex).expect("raw hex");
        let (tx_anterior, consumido) = Transacao::ler(&raw).expect("transação anterior");
        assert_eq!(consumido, raw.len());
        let (vout, utxo) = tx_anterior
            .saidas
            .iter()
            .enumerate()
            .find(|(_, saida)| saida.script == script_esperado)
            .expect("saída do financiamento");
        let valor_saida = utxo.valor.checked_sub(5_000).expect("taxa");

        let mut txid_interno = [0u8; 32];
        let display = decodificar_hex(&txid_financiamento).expect("txid");
        for i in 0..32 {
            txid_interno[i] = display[31 - i];
        }
        let mut caminho_completo = caminho_conta;
        caminho_completo.push(0);
        caminho_completo.push(0);
        let tx = Transacao {
            versao: 2,
            entradas: vec![TxIn {
                anterior: OutPoint {
                    txid: txid_interno,
                    vout: vout as u32,
                },
                script_sig: Vec::new(),
                sequencia: 0xffff_ffff,
            }],
            saidas: vec![TxOut {
                valor: valor_saida,
                script: script_destino.clone(),
            }],
            locktime: 0,
            testemunhas: Vec::new(),
        };

        let mut globais = Mapa::default();
        globais.definir_simples(0x00, tx.serializar());
        let mut entrada = Mapa::default();
        entrada.definir_simples(0x00, raw.clone());
        entrada.definir_simples(0x01, utxo.serializar());
        let mut valor_origem = fingerprint_bytes.clone();
        for indice in &caminho_completo {
            valor_origem.extend_from_slice(&indice.to_le_bytes());
        }
        if id == "bip86" {
            let mut chave = vec![0x16u8];
            chave.extend_from_slice(&xonly.expect("x-only do Taproot"));
            let mut valor = vec![0x00u8];
            valor.extend_from_slice(&valor_origem);
            entrada.definir(chave, valor);
        } else {
            let mut chave = vec![0x06u8];
            chave.extend_from_slice(&publica);
            entrada.definir(chave, valor_origem);
        }
        let psbt = Psbt {
            globais,
            entradas: vec![entrada],
            saidas: vec![Mapa::default()],
            tx,
        };
        let bytes = psbt.escrever();
        let mut aux = || [7u8; 32];
        let assinado = psbt::assinar_em(&bytes, &carteira, &mut aux, IdiomaUi::Pt)
            .unwrap_or_else(|e| panic!("{id}: assinatura recusada: {e}"));
        let aceito = core
            .rpc(&["sendrawtransaction", &assinado.tx_hex])
            .unwrap_or_else(|e| panic!("{id}: Core recusou a transação: {e}"));
        assert_eq!(aceito, assinado.txid, "{id}: txid do Core difere do nosso");
    }
    // Uma mineração final garante que todas as transações entraram em bloco.
    core.mina(&endereco_mineracao, 1)
        .expect("minerar bloco final");
}
