//! Assinador offline — fase 2: entropia, BIP39, BIP32 e as quatro contas.
//!
//! Ainda **não** lê PSBT e não assina nada. O que existe aqui é só o caminho de
//! geração de chave, e ele é o que os testes de `tui-cli/tests/vetores.rs`
//! conferem contra os vetores oficiais dos BIPs 39/49/84/86.
//!
//! Nenhuma frase secreta entra por argumento de linha de comando: ela ficaria no
//! histórico do shell. `derivar` lê da entrada padrão.

use bip39::{Language, Mnemonic};
use bitcoin::bip32::Xpriv;
use bitcoin::secp256k1::Secp256k1;
use cofre_tui::{contas, entropia};
use std::io::{self, BufRead, Write};
use zeroize::Zeroizing;

const USO: &str = "\
cofre-tui — assinador offline (fase 2: chave, sem PSBT)

USO
  cofre-tui gerar   [--idioma <nome>] [--entropia <256 bits>] [--hex <64 hex>] [--passphrase <p>] [--json]
  cofre-tui derivar [--passphrase <p>] [--json]      (a frase vem da entrada padrão)
  cofre-tui                                          (esta ajuda)

Em `derivar`, a entrada padrão tem duas linhas: a frase de 24 palavras e, na
segunda, a frase secreta (vazia quando não houver). Nada de frase por argv.

Idiomas: english, spanish, french, italian, czech, portuguese, japanese,
korean, chinese-simplified, chinese-traditional.
";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let codigo = match args.first().map(String::as_str) {
        Some("gerar") => gerar(&args[1..]),
        Some("derivar") => derivar(&args[1..]),
        Some("ajuda") | Some("--help") | Some("-h") => {
            print!("{USO}");
            0
        }
        _ => {
            eprint!("{USO}");
            2
        }
    };
    std::process::exit(codigo);
}

/* ------------------------------------------------------------------ flags */

fn valor<'a>(args: &'a [String], nome: &str) -> Option<&'a str> {
    args.iter()
        .position(|a| a == nome)
        .and_then(|i| args.get(i + 1))
        .map(String::as_str)
}

fn tem(args: &[String], nome: &str) -> bool {
    args.iter().any(|a| a == nome)
}

fn idioma(nome: &str) -> Result<Language, String> {
    match nome {
        "english" => Ok(Language::English),
        "spanish" => Ok(Language::Spanish),
        "french" => Ok(Language::French),
        "italian" => Ok(Language::Italian),
        "czech" => Ok(Language::Czech),
        "portuguese" => Ok(Language::Portuguese),
        "japanese" => Ok(Language::Japanese),
        "korean" => Ok(Language::Korean),
        "chinese-simplified" => Ok(Language::SimplifiedChinese),
        "chinese-traditional" => Ok(Language::TraditionalChinese),
        outro => Err(format!(
            "idioma desconhecido: {outro} (BIP39 tem dez listas; ver a ajuda)"
        )),
    }
}

/* ------------------------------------------------------------------ gerar */

fn gerar(args: &[String]) -> i32 {
    let json = tem(args, "--json");
    let passphrase = valor(args, "--passphrase").unwrap_or("");

    let bits = if let Some(bits) = valor(args, "--entropia") {
        match entropia::de_bits(bits) {
            Ok(b) => b,
            Err(e) => return erro(&e),
        }
    } else if let Some(hex) = valor(args, "--hex") {
        match entropia::de_hex(hex) {
            Ok(b) => b,
            Err(e) => return erro(&e),
        }
    } else {
        entropia::do_sistema()
    };

    let lang = match valor(args, "--idioma") {
        Some(nome) => match idioma(nome) {
            Ok(l) => l,
            Err(e) => return erro(&e),
        },
        None => Language::English,
    };

    let mnemonic = match Mnemonic::from_entropy_in(lang, bits.as_ref()) {
        Ok(m) => m,
        Err(e) => return erro(&format!("entropia recusada pelo BIP39: {e}")),
    };
    imprimir(&mnemonic, passphrase, json)
}

/* ---------------------------------------------------------------- derivar */

fn derivar(args: &[String]) -> i32 {
    let json = tem(args, "--json");
    let passphrase_no_argv = valor(args, "--passphrase");

    let entrada = io::stdin().lock();
    let mut linhas = entrada.lines().map_while(Result::ok);
    let frase = linhas.next().unwrap_or_default();
    let da_entrada = linhas.next();
    let frase = frase.trim();
    if frase.is_empty() {
        return erro("frase vazia: a entrada padrão tem de trazer a frase de 24 palavras");
    }
    let passphrase = match (passphrase_no_argv, da_entrada) {
        (Some(p), _) => p.to_string(),
        (None, Some(p)) => p.trim_end_matches('\n').to_string(),
        (None, None) => String::new(),
    };

    let lang = match Mnemonic::language_of(frase) {
        Ok(l) => l,
        Err(e) => return erro(&format!("frase não reconhecida em nenhuma lista do BIP39: {e}")),
    };
    let mnemonic = match Mnemonic::parse_in(lang, frase) {
        Ok(m) => m,
        Err(e) => return erro(&format!("frase inválida: {e}")),
    };
    imprimir(&mnemonic, &passphrase, json)
}

/* ------------------------------------------------------------------ saída */

fn erro(msg: &str) -> i32 {
    eprintln!("erro: {msg}");
    1
}

fn escapar(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

fn imprimir(mnemonic: &Mnemonic, passphrase: &str, json: bool) -> i32 {
    let seed = Zeroizing::new(mnemonic.to_seed(passphrase));
    let secp = Secp256k1::new();
    let mestre = match Xpriv::new_master(bitcoin::NetworkKind::Main, seed.as_ref()) {
        Ok(m) => m,
        Err(e) => return erro(&format!("BIP32 recusou a seed: {e}")),
    };
    let fp = contas::impressao_digital(&secp, &mestre);
    let derivadas = contas::derivar(&secp, &mestre);
    let frase = mnemonic.to_string();

    let mut saida = io::stdout().lock();
    if json {
        let contas: Vec<String> = derivadas
            .iter()
            .map(|c| {
                format!(
                    "{{\"id\":\"{}\",\"path\":\"{}\",\"kind\":\"{}\",\"xprv\":\"{}\",\"xpub\":\"{}\",\"recebimento\":\"{}\",\"troco\":\"{}\"}}",
                    c.id, c.path, c.kind, c.xprv, c.xpub, c.recebimento, c.troco
                )
            })
            .collect();
        let _ = writeln!(
            saida,
            "{{\"fingerprint\":\"{}\",\"frase\":\"{}\",\"contas\":[{}]}}",
            fp,
            escapar(&frase),
            contas.join(",")
        );
    } else {
        let _ = writeln!(saida, "frase  {frase}");
        let _ = writeln!(saida, "fp     {fp}");
        for c in &derivadas {
            let _ = writeln!(saida, "\n{}  {}  {}", c.id, c.path, c.kind);
            let _ = writeln!(saida, "  xprv  {}", c.xprv);
            let _ = writeln!(saida, "  xpub  {}", c.xpub);
            let _ = writeln!(saida, "  rec   {}", c.recebimento);
            let _ = writeln!(saida, "  troco {}", c.troco);
        }
    }
    let _ = saida.flush();
    0
}
