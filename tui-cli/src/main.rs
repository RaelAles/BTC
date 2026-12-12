//! Assinador offline — entropia, BIP39, BIP32 e as quatro contas, com um
//! menu de terminal que abre em quatro opções (gerar / restaurar / sobre /
//! sair) e, depois da escolha, navega entre Chave e Assinar.
//!
//! `Assinar` lê e assina PSBT v0. O caminho de geração de chave é conferido
//! contra os vetores oficiais dos BIPs 39/49/84/86 (`cargo test --locked`) e
//! contra o Cofre (`npm run check:tui`).

use bip39::{Language, Mnemonic};
use bitcoin::bip32::Xpriv;
use bitcoin::secp256k1::Secp256k1;
use cofre_tui::app::{Aba, App, Fonte};
use cofre_tui::ui::{self, Acao, Mapa};
use cofre_tui::{contas, entropia};
use crossterm::event::{
    self, DisableBracketedPaste, DisableMouseCapture, EnableBracketedPaste, EnableMouseCapture,
    Event, KeyCode, KeyEventKind, KeyModifiers, MouseButton, MouseEventKind,
};
use crossterm::execute;
use ratatui::DefaultTerminal;
use std::io::{self, BufRead, Write};
use std::time::Duration;
use zeroize::Zeroizing;

const USO: &str = "\
cofre-tui — assinador offline (menu)

USO
  cofre-tui [menu]                                   (sem argumento abre o menu)
  cofre-tui gerar   [--idioma <nome>] [--entropia <256 bits>] [--hex <64 hex>] [--json]
  cofre-tui derivar [--json]                         (frase e frase secreta da entrada padrão)
  cofre-tui ajuda

A frase secreta do keygen vem da variável COFRE_PASSPHRASE; `--passphrase <p>`
existe só para o teste de paridade, porque argv é público (`ps`, histórico do
shell).

Menu: na abertura, Gerar, Restaurar, Sobre e Sair, centralizados. Gerar abre a escolha
da lista BIP39 (as dez oficiais, com setas e Enter ou clique; Esc volta) e
depois a fonte de entropia: automático (CSPRNG do sistema), moeda (cara/coroa,
256 lançamentos) ou dado (1–6, com 1 2 3 = 0 e 4 5 6 = 1, 256 lançamentos).
Na coleta, as setas percorrem a grade (◄ ► trocam de coluna no dado),
`backspace` desfaz o último bit e Esc volta à fonte.
Restaurar abre a importação das 24 palavras, um campo
por palavra em três colunas, com autocompletar pela lista (ou listas) em que as
palavras anteriores cabem. Sobre explica o que é a ferramenta. Depois
da escolha, a coluna traz Chave, Assinar e Sair: ↑ ↓, Tab, 1 2 3, clique;
Enter aciona o item em foco (as setas alcançam o sair), e `q` ou Esc saem. Em
qualquer tela, `PgUp`/`PgDn`, as setas ▲/▼ e a roda do mouse rolam o conteúdo
que passa da janela; na tela Chave ficam à vista a frase, os binários, o hex,
as privadas e
as públicas. Na tela
Assinar, `f` abre o seletor de arquivo e Enter assina; o PSBT assinado é
gravado na mesma pasta, com `assinado-` no nome. Nada é gravado no sistema:
a sessão é amnésica.

Em `derivar`, a entrada padrão tem duas linhas: a frase de 24 palavras e, na
segunda, a frase secreta (vazia quando não houver). Nada de frase por argv.

Idiomas: english, spanish, french, italian, czech, portuguese, japanese,
korean, chinese-simplified, chinese-traditional.
";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let codigo = match args.first().map(String::as_str) {
        None => menu(),
        Some("menu") => menu(),
        Some("gerar") => gerar(&args[1..]),
        Some("derivar") => derivar(&args[1..]),
        Some("ajuda") | Some("--help") | Some("-h") => {
            print!("{USO}");
            0
        }
        Some(outro) => {
            eprintln!("erro: subcomando desconhecido: {outro}\n");
            eprint!("{USO}");
            2
        }
    };
    std::process::exit(codigo);
}

/* ------------------------------------------------------------------- menu */

fn menu() -> i32 {
    /* Sem tty não há como desenhar. Em vez de pânico no meio da abertura, um
    recado e o caminho de quem só quer a linha de comando. */
    let mut terminal = match ratatui::try_init() {
        Ok(t) => t,
        Err(e) => {
            eprintln!("erro: o menu precisa de um terminal interativo ({e})");
            eprintln!("sem terminal, use: cofre-tui gerar | derivar | ajuda");
            return 2;
        }
    };
    let _ = execute!(io::stdout(), EnableMouseCapture, EnableBracketedPaste);
    let resultado = laco(&mut terminal);
    let _ = execute!(io::stdout(), DisableMouseCapture, DisableBracketedPaste);
    ratatui::restore();
    match resultado {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("erro: {e}");
            1
        }
    }
}

fn laco(terminal: &mut DefaultTerminal) -> io::Result<()> {
    let mut estado = App::novo();
    let mut mapa = Mapa {
        abas: Vec::new(),
        acoes: Vec::new(),
    };

    loop {
        terminal.draw(|f| {
            mapa = ui::desenhar(f, &estado);
        })?;

        if !event::poll(Duration::from_millis(250))? {
            continue;
        }
        match event::read()? {
            Event::Key(tecla) => {
                if tecla.kind != KeyEventKind::Press {
                    continue;
                }
                if teclado(&mut estado, tecla.code, tecla.modifiers) {
                    return Ok(());
                }
                if estado.sair {
                    return Ok(());
                }
            }
            Event::Mouse(mouse) => {
                /* A roda anda de linha em linha; `rolar` já limita ao máximo
                medido no último desenho, então quando tudo cabe ela não faz
                nada. O movimento do ponteiro só guarda a posição: o próximo
                desenho acende o alvo sob o mouse (VG-EFE-08). */
                match mouse.kind {
                    MouseEventKind::Moved => {
                        let posicao = (mouse.column, mouse.row);
                        if estado.ponteiro != Some(posicao) {
                            estado.ponteiro = Some(posicao);
                        }
                    }
                    MouseEventKind::ScrollUp => estado.rolar(-1),
                    MouseEventKind::ScrollDown => estado.rolar(1),
                    MouseEventKind::Down(MouseButton::Left) => {
                        estado.ponteiro = Some((mouse.column, mouse.row));
                        let pos = ratatui::layout::Position::new(mouse.column, mouse.row);
                        if let Some(aba) = mapa.aba_em(pos) {
                            estado.ir_para(aba);
                        } else if let Some(acao) = mapa.acao_em(pos) {
                            executar(&mut estado, acao);
                            if estado.sair {
                                return Ok(());
                            }
                        }
                    }
                    _ => {}
                }
            }
            /* Colar a frase inteira é o caminho natural para restaurar uma
            carteira; as palavras entram a partir do campo em foco. */
            Event::Paste(texto) => {
                estado.colar_importacao(&texto);
            }
            _ => {}
        }
    }
}

/// Devolve `true` quando o laço deve terminar.
fn teclado(estado: &mut App, codigo: KeyCode, mods: KeyModifiers) -> bool {
    /* Importação: o teclado é do formulário; Enter aceita a sugestão e
    avança (confirma na frase secreta), Esc volta. */
    if estado.importacao.is_some() {
        match codigo {
            KeyCode::Esc => estado.cancelar_importacao(),
            KeyCode::Enter => estado.enter_importacao(),
            KeyCode::Tab | KeyCode::Down => estado.seguinte_importacao(),
            KeyCode::BackTab | KeyCode::Up => estado.anterior_importacao(),
            KeyCode::Right => estado.avancar_importacao(),
            KeyCode::Left => estado.retroceder_importacao(),
            KeyCode::Backspace => estado.apagar_importacao(),
            KeyCode::PageUp => estado.rolar_pagina(-1),
            KeyCode::PageDown => estado.rolar_pagina(1),
            KeyCode::Char('c') if mods.contains(KeyModifiers::CONTROL) => return true,
            KeyCode::Char(c) => estado.digitar_importacao(c),
            _ => {}
        }
        return false;
    }

    /* Navegador de arquivo: setas e Enter; Esc volta. */
    if estado.seletor.is_some() {
        match codigo {
            KeyCode::Esc => estado.fechar_seletor(),
            KeyCode::Enter => estado.escolher_no_seletor(),
            KeyCode::Up => estado.mover_seletor(-1),
            KeyCode::Down => estado.mover_seletor(1),
            KeyCode::PageUp => estado.rolar_pagina(-1),
            KeyCode::PageDown => estado.rolar_pagina(1),
            KeyCode::Char('q') => return true,
            KeyCode::Char('c') if mods.contains(KeyModifiers::CONTROL) => return true,
            _ => {}
        }
        return false;
    }

    /* Coleta manual: as setas movem o foco, Enter ou o dígito registram um
    bit (o dígito também deixa a seta na face apertada), backspace desfaz e
    Esc volta à fonte. Aos 256 a frase nasce. */
    if estado.coleta.is_some() {
        match codigo {
            KeyCode::Char('c') if mods.contains(KeyModifiers::CONTROL) => return true,
            KeyCode::Esc => estado.cancelar_coleta(),
            KeyCode::Backspace => estado.desfazer_lancamento(),
            KeyCode::Enter => {
                if estado.coleta_no_voltar() {
                    estado.cancelar_coleta();
                } else {
                    let foco = estado.coleta.as_ref().map(|c| c.foco).unwrap_or(0);
                    registrar_lancamento(estado, foco);
                }
            }
            KeyCode::Up | KeyCode::BackTab => estado.mover_coleta(-1),
            KeyCode::Down | KeyCode::Tab => estado.mover_coleta(1),
            KeyCode::Left => estado.mover_coluna_coleta(-1),
            KeyCode::Right => estado.mover_coluna_coleta(1),
            KeyCode::PageUp => estado.rolar_pagina(-1),
            KeyCode::PageDown => estado.rolar_pagina(1),
            KeyCode::Char(digito) => {
                if let Some(n) = digito.to_digit(10) {
                    if n >= 1 {
                        /* A seta vai para a face apertada, além do bit. */
                        estado.focar_lancamento(n as usize - 1);
                        registrar_lancamento(estado, n as usize - 1);
                    }
                }
            }
            _ => {}
        }
        return false;
    }

    /* Escolha da fonte de entropia: setas e Tab percorrem (o último item é o
    voltar), Enter escolhe, Esc volta à lista de idiomas. */
    if estado.idioma_escolhido.is_some() {
        match codigo {
            KeyCode::Esc => estado.voltar_idioma(),
            KeyCode::Char('c') if mods.contains(KeyModifiers::CONTROL) => return true,
            KeyCode::Up | KeyCode::BackTab => estado.mover_fonte(-1),
            KeyCode::Down | KeyCode::Tab => estado.mover_fonte(1),
            KeyCode::PageUp => estado.rolar_pagina(-1),
            KeyCode::PageDown => estado.rolar_pagina(1),
            KeyCode::Char('1') => escolher_fonte(estado, Fonte::Automatico),
            KeyCode::Char('2') => escolher_fonte(estado, Fonte::Moeda),
            KeyCode::Char('3') => escolher_fonte(estado, Fonte::Dado),
            KeyCode::Enter => {
                if estado.fonte_no_voltar() {
                    estado.voltar_idioma();
                } else {
                    escolher_fonte(estado, Fonte::TODAS[estado.foco_fonte]);
                }
            }
            _ => {}
        }
        return false;
    }

    /* A escolha de idioma é a tela: setas e Enter percorrem a lista, voltar
    incluso; Esc volta. */
    if estado.idioma_pendente {
        match codigo {
            KeyCode::Esc => estado.cancelar_idioma(),
            KeyCode::Enter => {
                if estado.foco_idioma == ui::IDIOMAS.len() {
                    estado.cancelar_idioma();
                } else {
                    let lang = ui::IDIOMAS[estado.foco_idioma].0;
                    executar(estado, Acao::EscolherIdioma(lang));
                }
            }
            KeyCode::Up | KeyCode::BackTab => {
                estado.foco_idioma = (estado.foco_idioma + ui::ITENS_IDIOMA - 1) % ui::ITENS_IDIOMA;
            }
            KeyCode::Down | KeyCode::Tab => {
                estado.foco_idioma = (estado.foco_idioma + 1) % ui::ITENS_IDIOMA;
            }
            KeyCode::PageUp => estado.rolar_pagina(-1),
            KeyCode::PageDown => estado.rolar_pagina(1),
            KeyCode::Char('q') => return true,
            KeyCode::Char('c') if mods.contains(KeyModifiers::CONTROL) => return true,
            _ => {}
        }
        return false;
    }

    /* A tela Sobre é a tela: Esc, Enter e `q` voltam à tela inicial; nada é
    lido nem gravado. */
    if estado.sobre {
        match codigo {
            KeyCode::Esc | KeyCode::Enter | KeyCode::Char('q') => estado.fechar_sobre(),
            KeyCode::PageUp => estado.rolar_pagina(-1),
            KeyCode::PageDown => estado.rolar_pagina(1),
            KeyCode::Char('c') if mods.contains(KeyModifiers::CONTROL) => return true,
            KeyCode::Char('t') => estado.claro = !estado.claro,
            _ => {}
        }
        return false;
    }

    /* Primeira tela: gerar, restaurar, sobre e sair. Setas e Tab trocam o
    foco; Enter escolhe; Esc e `q` saem. Nada é gravado. */
    if estado.inicial {
        match codigo {
            KeyCode::Esc | KeyCode::Char('q') => return true,
            KeyCode::Char('c') if mods.contains(KeyModifiers::CONTROL) => return true,
            KeyCode::Up | KeyCode::BackTab => {
                estado.foco_inicial = (estado.foco_inicial + 3) % 4;
            }
            KeyCode::Down | KeyCode::Tab => {
                estado.foco_inicial = (estado.foco_inicial + 1) % 4;
            }
            KeyCode::PageUp => estado.rolar_pagina(-1),
            KeyCode::PageDown => estado.rolar_pagina(1),
            KeyCode::Char('1') => {
                estado.foco_inicial = 0;
                executar(estado, Acao::IniciarGerar);
            }
            KeyCode::Char('2') => {
                estado.foco_inicial = 1;
                executar(estado, Acao::IniciarRestaurar);
            }
            KeyCode::Char('3') => {
                estado.foco_inicial = 2;
                executar(estado, Acao::Sobre);
            }
            KeyCode::Char('t') => estado.claro = !estado.claro,
            KeyCode::Enter => {
                let acao = match estado.foco_inicial {
                    0 => Acao::IniciarGerar,
                    1 => Acao::IniciarRestaurar,
                    2 => Acao::Sobre,
                    _ => Acao::Sair,
                };
                executar(estado, acao);
            }
            _ => {}
        }
        return false;
    }

    match codigo {
        KeyCode::Char('q') => return true,
        KeyCode::Esc => return true,
        KeyCode::Char('c') if mods.contains(KeyModifiers::CONTROL) => return true,
        KeyCode::Tab | KeyCode::Right | KeyCode::Down => estado.mover_foco_menu(1),
        KeyCode::BackTab | KeyCode::Left | KeyCode::Up => estado.mover_foco_menu(-1),
        KeyCode::Char('1') => estado.ir_para(Aba::Chave),
        KeyCode::Char('2') => estado.ir_para(Aba::Assinar),
        KeyCode::Char('3') => executar(estado, Acao::Sair),
        KeyCode::Enter => {
            /* Enter aciona o item em foco na coluna: o `sair`, a assinatura do
            PSBT na aba Assinar ou nada, na aba Chave. */
            if estado.sair_em_foco() {
                executar(estado, Acao::Sair);
            } else if estado.aba == Aba::Assinar
                && estado.analise.is_some()
                && estado.assinado.is_none()
            {
                executar(estado, Acao::AssinarPsbt);
            }
        }
        KeyCode::PageDown => estado.rolar_pagina(1),
        KeyCode::PageUp => estado.rolar_pagina(-1),
        KeyCode::Char('f') if estado.aba == Aba::Assinar && !estado.sair_em_foco() => {
            estado.abrir_seletor();
        }
        KeyCode::Char('t') => estado.claro = !estado.claro,
        _ => {}
    }
    false
}

fn executar(estado: &mut App, acao: Acao) {
    match acao {
        Acao::IniciarGerar => estado.abrir_idioma(),
        Acao::IniciarRestaurar => estado.abrir_importacao(),
        Acao::Sobre => estado.abrir_sobre(),
        Acao::FecharSobre => estado.fechar_sobre(),
        Acao::Sair => estado.sair = true,
        Acao::EscolherIdioma(lang) => estado.escolher_idioma(lang),
        Acao::VoltarIdioma => estado.cancelar_idioma(),
        Acao::VoltarFonte => estado.voltar_idioma(),
        Acao::EscolherFonte(fonte) => escolher_fonte(estado, fonte),
        Acao::RegistrarLancamento(indice) => {
            /* O foco acompanha o clique: o Enter seguinte registra a face que o
            operador apertou, não a que estava sob o ►. */
            estado.focar_lancamento(indice);
            registrar_lancamento(estado, indice);
        }
        Acao::CancelarColeta => estado.cancelar_coleta(),
        Acao::FocarImportacao(campo) => estado.focar_importacao(campo),
        Acao::EscolherSugestao(i) => estado.escolher_sugestao_importacao(i),
        Acao::ConfirmarImportacao => estado.confirmar_importacao(),
        Acao::CancelarImportacao => estado.cancelar_importacao(),
        Acao::AbrirArquivo => estado.abrir_seletor(),
        Acao::EntradaArquivo(i) => {
            if let Some(s) = estado.seletor.as_mut() {
                s.cursor = i;
            }
            estado.escolher_no_seletor();
        }
        Acao::FecharSeletor => estado.fechar_seletor(),
        Acao::AssinarPsbt => {
            if let Err(e) = estado.assinar_psbt() {
                estado.aviso = Some(e);
            }
        }
        Acao::Tema => estado.claro = !estado.claro,
        Acao::Rolar(direcao) => estado.rolar_pagina(direcao),
    }
}

/// Escolhe a fonte de entropia. `automático` gera na hora com o CSPRNG do
/// sistema; `moeda` e `dado` abrem a coleta de 256 lançamentos.
fn escolher_fonte(estado: &mut App, fonte: Fonte) {
    /* O foco acompanha a escolha: ao voltar da coleta, a fonte em vigor
    continua marcada na tela anterior. */
    estado.foco_fonte = fonte.indice();
    match fonte {
        Fonte::Automatico => gerar_automatico(estado),
        Fonte::Moeda | Fonte::Dado => estado.iniciar_coleta(fonte),
    }
}

/// Registra um lançamento e, aos 256 bits, gera a frase no idioma escolhido.
fn registrar_lancamento(estado: &mut App, indice: usize) {
    estado.registrar_lancamento(indice);
    if estado.coleta_completa() {
        concluir_coleta(estado);
    }
}

/// Produz a frase no idioma escolhido com o CSPRNG do sistema. A entropia
/// pendente cai (e é zerada pelo `Zeroizing`) assim que vira `Mnemonic`.
fn gerar_automatico(estado: &mut App) {
    let Some(lang) = estado.idioma_escolhido else {
        return;
    };
    let bits = entropia::do_sistema();
    match Mnemonic::from_entropy_in(lang, bits.as_ref()) {
        Ok(m) => abrir_chave(estado, &m, ""),
        Err(e) => estado.aviso = Some(format!("entropia recusada pelo BIP39: {e}")),
    }
}

/// Os 256 lançamentos completos viram frase: a coleta sai do estado (e os
/// bits são zerados ao fim) e a chave é derivada no idioma escolhido.
fn concluir_coleta(estado: &mut App) {
    let Some(coleta) = estado.tomar_coleta() else {
        return;
    };
    match Mnemonic::from_entropy_in(coleta.idioma, coleta.bits.as_ref()) {
        Ok(m) => abrir_chave(estado, &m, ""),
        Err(e) => estado.aviso = Some(format!("entropia recusada pelo BIP39: {e}")),
    }
}

/// Deriva a chave e leva para a tela Chave.
fn abrir_chave(estado: &mut App, mnemonic: &Mnemonic, passphrase: &str) {
    let frase = mnemonic.to_string();
    match contas::derivar_frase(&frase, passphrase) {
        Ok((fingerprint, derivadas)) => estado.guardar(
            Zeroizing::new(frase),
            Zeroizing::new(passphrase.to_string()),
            fingerprint,
            derivadas,
        ),
        Err(e) => estado.aviso = Some(e),
    }
}

/* ------------------------------------------------------------ linha de comando */

fn valor<'a>(args: &'a [String], nome: &str) -> Option<&'a str> {
    args.iter()
        .position(|a| a == nome)
        .and_then(|i| args.get(i + 1))
        .map(String::as_str)
}

/// Frase secreta do keygen em `gerar`. O caminho normal é a variável de
/// ambiente; `--passphrase` continua atendendo o teste de paridade, mas fica
/// visível em `ps` e no histórico do shell, então não é o caminho documentado.
fn frase_secreta(args: &[String]) -> Result<String, String> {
    if let Some(p) = valor(args, "--passphrase") {
        return Ok(p.to_string());
    }
    match std::env::var("COFRE_PASSPHRASE") {
        Ok(p) => Ok(p),
        Err(std::env::VarError::NotPresent) => Ok(String::new()),
        Err(e) => Err(format!("COFRE_PASSPHRASE ilegível: {e}")),
    }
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

fn gerar(args: &[String]) -> i32 {
    let json = tem(args, "--json");
    let passphrase = match frase_secreta(args) {
        Ok(p) => p,
        Err(msg) => return erro(&msg),
    };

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
    imprimir(&mnemonic, &passphrase, json)
}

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
        (None, Some(p)) => p.trim_end_matches(['\r', '\n']).to_string(),
        (None, None) => String::new(),
    };

    let lang = match Mnemonic::language_of(frase) {
        Ok(l) => l,
        Err(e) => {
            return erro(&format!(
                "frase não reconhecida em nenhuma lista do BIP39: {e}"
            ))
        }
    };
    let mnemonic = match Mnemonic::parse_in(lang, frase) {
        Ok(m) => m,
        Err(e) => return erro(&format!("frase inválida: {e}")),
    };
    imprimir(&mnemonic, &passphrase, json)
}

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
        let contas_json: Vec<String> = derivadas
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
            contas_json.join(",")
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
