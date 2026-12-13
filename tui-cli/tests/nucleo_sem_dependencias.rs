//! Invariante: `src/nucleo` não importa crate de terceiro.
//!
//! É o teste que impede a promessa de "zero dependências" de apodrecer. Ele
//! olha o código do núcleo, que é o que vira binário (as dependências de teste
//! ficam em `[dev-dependencies]`). Qualquer `use` de raiz diferente de `std`,
//! `core`, `alloc`, `super`, `self` ou `crate` falha aqui.

use std::path::{Path, PathBuf};

fn arquivos(dir: &Path, saida: &mut Vec<PathBuf>) {
    if dir.is_file() {
        saida.push(dir.to_path_buf());
        return;
    }
    for entrada in std::fs::read_dir(dir).expect("diretório do núcleo") {
        let caminho = entrada.expect("entrada").path();
        if caminho.is_dir() {
            arquivos(&caminho, saida);
        } else if caminho.extension().is_some_and(|e| e == "rs") {
            saida.push(caminho);
        }
    }
}

fn raiz_do_use(linha: &str) -> Option<String> {
    let resto = linha.trim().strip_prefix("use ")?;
    let raiz: String = resto
        .chars()
        .take_while(|c| c.is_alphanumeric() || *c == '_')
        .collect();
    Some(raiz)
}

fn conferir(raiz: &Path, minimo: usize) {
    let mut lista = Vec::new();
    arquivos(raiz, &mut lista);
    assert!(
        lista.len() >= minimo,
        "esperava os módulos de {}",
        raiz.display()
    );

    // Módulos do próprio núcleo: quem importa `bip39::…` apontando para
    // `super::bip39` está falando do nosso, não do crate.
    let mut permitidas: Vec<String> = ["std", "core", "alloc", "super", "self", "crate"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    if raiz.is_dir() {
        for entrada in std::fs::read_dir(raiz).expect("diretório") {
            let caminho = entrada.expect("entrada").path();
            if let Some(nome) = caminho.file_stem().and_then(|n| n.to_str()) {
                permitidas.push(nome.to_string());
            }
        }
    }
    const EXTERNOS: &[&str] = &[
        "bitcoin",
        "bip39",
        "ratatui",
        "crossterm",
        "getrandom",
        "zeroize",
        "serde",
        "serde_json",
    ];
    let mut achados = Vec::new();
    for arquivo in &lista {
        let texto = std::fs::read_to_string(arquivo).expect("ler módulo");
        for (numero, linha) in texto.lines().enumerate() {
            if let Some(raiz_use) = raiz_do_use(linha) {
                if !permitidas.iter().any(|p| p == &raiz_use) {
                    achados.push(format!(
                        "{}:{}: {}",
                        arquivo.display(),
                        numero + 1,
                        linha.trim()
                    ));
                }
            }
            // Caminho qualificado também conta: `bitcoin::base58::encode(…)`
            // no meio de uma função importa tanto quanto um `use`.
            for externo in EXTERNOS {
                if permitidas.iter().any(|p| p == externo) {
                    continue; // é módulo nosso, não o crate de mesmo nome
                }
                if linha.contains(&format!("{externo}::")) {
                    achados.push(format!(
                        "{}:{}: {}",
                        arquivo.display(),
                        numero + 1,
                        linha.trim()
                    ));
                }
            }
            assert!(
                !linha.trim_start().starts_with("extern crate"),
                "{}:{}: extern crate no núcleo",
                arquivo.display(),
                numero + 1
            );
        }
    }
    assert!(
        achados.is_empty(),
        "código sem dependência importa crate de terceiro:\n{}",
        achados.join("\n")
    );
}

#[test]
fn nucleo_so_usa_std_e_o_proprio_crate() {
    conferir(
        &PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src/nucleo"),
        5,
    );
}

#[test]
fn o_terminal_tambem_nao_usa_crate_de_terceiro() {
    // A camada de terminal fala com `termios` por `extern "C"`, não por crate.
    conferir(
        &PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src/term.rs"),
        0,
    );
}
