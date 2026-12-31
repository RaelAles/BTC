/* Telas conferidas no buffer, não no terminal.

`TestBackend` desenha num buffer de memória: dá para afirmar o que a tela
mostra, que cada retângulo devolvido como clicável está sobre o rótulo do
botão e — o que a identidade exige — que a moldura é ASCII e que os sinais
são só os do sistema (`+ - | = · [ ] ▲ ▼ ◄ ► ♠ ● ○`). */

use cofre_btc::app::{
    frase_de_teste as frase_valida, Aba, App, CampoImportacao, CampoPassfrase, Chave, Coleta,
    Fonte, Seletor, LANCAMENTOS,
};
use cofre_btc::contas::Derivada;
use cofre_btc::i18n::{self, Chave as Txt, IdiomaUi};
use cofre_btc::nucleo::bip39::Idioma;
use cofre_btc::nucleo::segredo::Segredo as Zeroizing;
use cofre_btc::tela::{largura_de, Color, Line, Position, Rect, Terminal, TestBackend};
use cofre_btc::ui::{self, Acao};
use cofre_btc::{contas, entropia, tema};
use serde_json::Value;
use std::fs;
use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const LARGURA: u16 = 100;
const ALTURA: u16 = 30;

/// Os únicos sinais que o sistema permite (VG-FND-06).
const SINAIS: &str = "+-=|·[]▲▼◄►♠●○";

fn desenhar(app: &App) -> (Terminal<TestBackend>, ui::Mapa) {
    desenhar_em(app, LARGURA, ALTURA)
}

fn desenhar_em(app: &App, largura: u16, altura: u16) -> (Terminal<TestBackend>, ui::Mapa) {
    let mut terminal = Terminal::new(TestBackend::new(largura, altura)).expect("terminal de teste");
    let mut mapa = None;
    terminal
        .draw(|f| mapa = Some(ui::desenhar(f, app)))
        .expect("desenho");
    (terminal, mapa.expect("mapa"))
}

fn texto(terminal: &Terminal<TestBackend>, area: Rect) -> String {
    let buf = terminal.backend().buffer();
    let mut linhas = Vec::new();
    for y in area.y..area.y + area.height {
        let mut linha = String::new();
        for x in area.x..area.x + area.width {
            let simbolo = buf
                .cell(Position::new(x, y))
                .map(|c| c.symbol())
                .unwrap_or(" ");
            linha.push_str(simbolo);
        }
        linhas.push(linha);
    }
    linhas.join("\n")
}

/// Coluna da célula em que o rótulo começa (o `►` do foco fica à esquerda).
fn coluna_do_rotulo(terminal: &Terminal<TestBackend>, area: Rect, rotulo: &str) -> Option<u16> {
    let alvo = rotulo.chars().next()?;
    let buf = terminal.backend().buffer();
    (area.x..area.x + area.width).find(|x| {
        buf.cell(Position::new(*x, area.y))
            .and_then(|c| c.symbol().chars().next())
            == Some(alvo)
    })
}

fn tudo(terminal: &Terminal<TestBackend>) -> String {
    texto(terminal, Rect::new(0, 0, LARGURA, ALTURA))
}

fn menu() -> Rect {
    Rect::new(0, 1, ui::LARGURA_MENU, ALTURA - 4)
}

fn conteudo() -> Rect {
    Rect::new(ui::LARGURA_MENU, 1, LARGURA - ui::LARGURA_MENU, ALTURA - 4)
}

/// Corpo do card na primeira tela: sem coluna de menu, as opções usam a
/// largura toda.
fn corpo_do_card() -> Rect {
    Rect::new(0, 1, LARGURA, ALTURA - 4)
}

/// Primeira célula de `agulha` dentro de `area`: o texto é desenhado célula a
/// célula, então o índice do caractere é a coluna na tela.
fn posicao_de(terminal: &Terminal<TestBackend>, area: Rect, agulha: &str) -> Option<Position> {
    for y in area.y..area.y + area.height {
        let linha = texto(terminal, Rect::new(area.x, y, area.width, 1));
        if let Some(i) = linha.find(agulha) {
            return Some(Position::new(area.x + linha[..i].chars().count() as u16, y));
        }
    }
    None
}

fn cor_da_celula(terminal: &Terminal<TestBackend>, pos: Position) -> Color {
    terminal
        .backend()
        .buffer()
        .cell(pos)
        .map(|c| c.fg)
        .unwrap_or(Color::Reset)
}

fn fundo_da_celula(terminal: &Terminal<TestBackend>, pos: Position) -> Color {
    terminal
        .backend()
        .buffer()
        .cell(pos)
        .map(|c| c.bg)
        .unwrap_or(Color::Reset)
}

fn chave_de_teste() -> Chave {
    let conta = |id: &'static str, path: &'static str, kind: &'static str, endereco: &str| {
        Derivada {
        id,
        path,
        kind,
        xprv: "zprvAdG4iTXWBoARxkkzNpNh8r6Qag3irQB8PzEMkAFeTRXxHpbF9z4QgEvBRmfvqWvGp42t42nvgGpNgYSJA9iefm1yYNZKEm7z6qUWCroSQnE".to_string(),
        xpub: "zpub6rFR7y4Q2AijBEqTUquhVz398htDFrtymD9xYYfG1m4wAcvPhXNfE3EfH1r1ADqtfSdVCToUG868RvUUkgDKf31mGDtKsAYz2oz2AGutZYs".to_string(),
        recebimento: endereco.to_string(),
        troco: endereco.to_string(),
    }
    };
    Chave {
        frase: Zeroizing::novo(
            "abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about"
                .to_string(),
        ),
        passphrase: Zeroizing::novo(String::new()),
        fingerprint: "73c5da0a".to_string(),
        /* 128 bits zero: os bits da frase de 12 palavras acima. `com_chave`
        passa por `guardar`, que recalcula a entropia da frase; o valor aqui
        existe só para o tipo `Chave` ficar completo. */
        entropia: Zeroizing::novo(vec![0u8; 16]),
        contas: vec![
            conta("bip86", "m/86'/0'/0'", "p2tr", "bc1p5cyxnuxmeuwuvkwfem96lqzszd02n6xdcjrs20cac6yqjjwudpxqkedrcr"),
            conta("bip84", "m/84'/0'/0'", "p2wpkh", "bc1qcr8te4kr609gcawutmrza0j4xv80jy8z306fyu"),
            conta("bip49", "m/49'/0'/0'", "p2sh-p2wpkh", "37VucYSaXLCAsxYyAPfbSi9eh4iEcbShgf"),
            conta("bip44", "m/44'/0'/0'", "p2pkh", "1LqBGSKuX5yYUonjxT5qGfpUsXKYYWeabA"),
        ],
    }
}

fn com_chave(app: &mut App) {
    let chave = chave_de_teste();
    app.guardar(
        Zeroizing::novo(chave.frase.to_string()),
        Zeroizing::novo(chave.passphrase.to_string()),
        chave.fingerprint,
        chave.contas,
    );
}

/* ------------------------------------------------------------- identidade */

#[test]
fn a_moldura_e_ascii_e_os_sinais_sao_os_do_sistema() {
    let mut app = App::novo();
    com_chave(&mut app);
    let (terminal, _) = desenhar(&app);
    let tela = tudo(&terminal);

    for c in tela.chars() {
        let u = c as u32;
        assert!(
            !(0x2500..=0x257F).contains(&u),
            "moldura Unicode: {c:?} U+{u:04X}"
        );
        assert!(!(0x1F000..=0x1FAFF).contains(&u), "emoji: {c:?} U+{u:04X}");
        if (0x2190..=0x27BF).contains(&u) {
            assert!(
                SINAIS.contains(c),
                "sinal fora do repertório: {c:?} U+{u:04X}"
            );
        }
    }

    /* O card: régua em cima, régua antes do rodapé, régua embaixo. */
    assert!(
        tela.lines().next().unwrap_or("").starts_with('+'),
        "régua no topo"
    );
    assert!(
        tela.lines().next().unwrap_or("").ends_with('+'),
        "régua fechada"
    );
    assert!(tela.contains('|'), "régua vertical entre menu e conteúdo");
    assert!(tela.contains("=="), "régua = sob o título da tela");
    assert!(tela.contains('♠'), "a marca do sistema está no card");
}

#[test]
fn o_menu_da_sessao_tem_chave_assinar_e_sair() {
    let mut app = App::novo();
    com_chave(&mut app);
    let (terminal, mapa) = desenhar(&app);
    let coluna = texto(&terminal, menu());
    for rotulo in ["CHAVE", "ASSINAR", "QRCODE", "SAIR"] {
        assert!(coluna.contains(rotulo), "menu sem {rotulo}:\n{coluna}");
    }
    assert!(
        !coluna.contains("GERAR"),
        "a opção gerar sai do menu depois da escolha"
    );
    assert_eq!(mapa.abas.len(), 3);

    let (_, area_chave) = mapa.abas[0];
    let (_, area_qrcode) = mapa.abas[1];
    let (_, area_assinar) = mapa.abas[2];
    assert!(
        texto(&terminal, area_chave).contains('►'),
        "Chave é o item em vigor"
    );
    assert!(!texto(&terminal, area_qrcode).contains('►'), "QRCode não é");
    assert!(
        !texto(&terminal, area_assinar).contains('►'),
        "Assinar não é"
    );
    assert_eq!(
        mapa.aba_em(Position::new(2, area_assinar.y)),
        Some(Aba::Assinar)
    );
    assert_eq!(
        mapa.aba_em(Position::new(2, area_qrcode.y)),
        Some(Aba::Qrcode)
    );

    let sair = mapa
        .acoes
        .iter()
        .find_map(|(a, r)| (*a == Acao::Sair).then_some(*r))
        .expect("item sair");
    assert!(texto(&terminal, sair).contains("SAIR"));
    assert_eq!(
        mapa.acao_em(Position::new(sair.x + 3, sair.y)),
        Some(Acao::Sair)
    );

    /* As setas alcançam o sair: o ► desce até ele e a aba em vigor continua
    marcada pela cor, sem o marcador. */
    app.mover_foco_menu(1);
    app.mover_foco_menu(1);
    app.mover_foco_menu(1);
    let (terminal, mapa) = desenhar(&app);
    let sair = mapa
        .acoes
        .iter()
        .find_map(|(a, r)| (*a == Acao::Sair).then_some(*r))
        .expect("item sair");
    assert!(
        texto(&terminal, sair).contains('►'),
        "o foco chegou ao sair pelas setas"
    );
    let (_, area_chave) = mapa.abas[0];
    assert!(
        !texto(&terminal, area_chave).contains('►'),
        "com o foco no sair, nenhuma aba leva o marcador"
    );
}

#[test]
fn o_sair_em_foco_fica_verde_e_explica_o_apagamento_da_sessao() {
    let mut app = App::novo();
    /* O tema do arranque vem do ambiente; o teste fixa o escuro. */
    app.claro = false;
    com_chave(&mut app);
    app.mover_foco_menu(1);
    app.mover_foco_menu(1);
    app.mover_foco_menu(1);
    assert!(app.sair_em_foco());

    let (terminal, mapa) = desenhar(&app);
    let sair = mapa
        .acoes
        .iter()
        .find_map(|(a, r)| (*a == Acao::Sair).then_some(*r))
        .expect("item sair");
    assert!(texto(&terminal, sair).contains('►'), "o sair tem o foco");

    /* Mesmo tratamento dos demais botões: o rótulo em foco usa --support. */
    let coluna = coluna_do_rotulo(&terminal, sair, "SAIR").expect("rótulo do sair");
    assert_eq!(
        cor_da_celula(&terminal, Position::new(coluna, sair.y)),
        tema::escuro().support,
        "o sair em foco fica verde, como os outros botões"
    );

    /* Um só item verde na coluna: as abas voltam a --accent quando o foco
    desce para o sair. */
    for (rotulo, (_, area)) in [
        ("CHAVE", mapa.abas[0]),
        ("QRCODE", mapa.abas[1]),
        ("ASSINAR", mapa.abas[2]),
    ] {
        let coluna = coluna_do_rotulo(&terminal, area, rotulo).expect("rótulo da aba");
        assert_eq!(
            cor_da_celula(&terminal, Position::new(coluna, area.y)),
            tema::escuro().accent,
            "{rotulo} não é o item em foco"
        );
    }

    /* A janela central troca o conteúdo: explica que nada é guardado e que
    tudo é apagado ao sair, no lugar da chave ou do PSBT. */
    let corpo = texto(&terminal, conteudo());
    assert!(corpo.contains("SAIR"), "título da janela:\n{corpo}");
    assert!(
        corpo.contains("Sair apaga tudo"),
        "o texto do sair aparece:\n{corpo}"
    );
    assert!(
        !corpo.contains("## mnemonic") && !corpo.contains("## privadas"),
        "a chave sai de cena:\n{corpo}"
    );

    /* De volta à aba, o conteúdo da tela volta com ela. */
    app.mover_foco_menu(1);
    assert!(!app.sair_em_foco());
    let (terminal, _) = desenhar(&app);
    assert!(texto(&terminal, conteudo()).contains("## mnemonic"));
}

#[test]
fn a_cor_segue_o_papel_do_token() {
    let mut app = App::novo();
    /* O tema do arranque vem do ambiente (`COLORFGBG`); o teste fixa o escuro
    para não depender do terminal que roda a suíte. */
    app.claro = false;
    com_chave(&mut app);
    let (terminal, mapa) = desenhar(&app);
    let t = tema::escuro();

    /* Item em vigor em --support; os demais em --accent (VG-BOT-01). */
    let (_, atual) = mapa.abas[0];
    assert_eq!(
        cor_da_celula(&terminal, Position::new(atual.x + 2, atual.y)),
        t.support
    );
    let (_, outro) = mapa.abas[1];
    assert_eq!(
        cor_da_celula(&terminal, Position::new(outro.x + 2, outro.y)),
        t.accent
    );

    /* A régua é --line: decorativa, nunca --fg. */
    let linha_regua = texto(&terminal, Rect::new(0, 0, LARGURA, 1));
    assert_eq!(cor_da_celula(&terminal, Position::new(5, 0)), t.line);
    assert_ne!(cor_da_celula(&terminal, Position::new(5, 0)), t.fg);
    assert!(linha_regua.starts_with('+'));
}

#[test]
fn o_ponteiro_acende_o_rotulo_sob_o_mouse_e_so_ele() {
    /* Hover do sistema (VG-EFE-08) no terminal: o ponteiro acende o alvo que o
    clique acertaria, e só ele. O item em vigor (`--support`) e o resto da
    tela ficam como estão — o CSS também não dá hover ao item em vigor. */
    let mut app = App::novo();
    app.claro = false;
    com_chave(&mut app);
    let t = tema::escuro();
    let (terminal, mapa) = desenhar(&app);

    let (_, chave) = mapa.abas[0];
    let (_, assinar) = mapa.abas[2];
    let x_chave = coluna_do_rotulo(&terminal, chave, "CHAVE").expect("rótulo do chave");
    let x_assinar = coluna_do_rotulo(&terminal, assinar, "ASSINAR").expect("rótulo do assinar");
    let chave = Position::new(x_chave, chave.y);
    let assinar = Position::new(x_assinar, assinar.y);
    assert_eq!(cor_da_celula(&terminal, assinar), t.accent, "em repouso");

    /* O ponteiro sobre a aba Assinar troca o rótulo para --fg; a aba em vigor
    continua em --support. */
    app.ponteiro = Some((assinar.x, assinar.y));
    let (terminal, _) = desenhar(&app);
    assert_eq!(cor_da_celula(&terminal, assinar), t.fg, "sob o ponteiro");
    assert_eq!(
        cor_da_celula(&terminal, chave),
        t.support,
        "o item em vigor não acende"
    );

    /* Fora de qualquer alvo, o rótulo volta ao repouso. */
    app.ponteiro = Some((LARGURA - 1, ALTURA - 1));
    let (terminal, _) = desenhar(&app);
    assert_eq!(cor_da_celula(&terminal, assinar), t.accent, "sem hover");

    /* O botão de tema é um alvo de uma célula e acende como os demais, sem
    acender o sair, que continua em --accent. */
    let (_, sair) = mapa
        .acoes
        .iter()
        .find(|(a, _)| *a == Acao::Sair)
        .expect("item sair");
    let x_sair = coluna_do_rotulo(&terminal, *sair, "SAIR").expect("rótulo do sair");
    let (_, tema) = mapa
        .acoes
        .iter()
        .find(|(a, _)| *a == Acao::Tema)
        .expect("botão de tema");
    app.ponteiro = Some((tema.x, tema.y));
    let (terminal, _) = desenhar(&app);
    assert_eq!(
        cor_da_celula(&terminal, Position::new(tema.x, tema.y)),
        t.fg
    );
    assert_eq!(
        cor_da_celula(&terminal, Position::new(x_sair, sair.y)),
        t.accent,
        "o sair fora do ponteiro fica em repouso"
    );
}

#[test]
fn sem_cor_a_moldura_fica_e_o_terminal_pinta() {
    /* `NO_COLOR` (o estado que o `App::novo()` guarda do ambiente): os papéis
    viram a cor do terminal e a moldura continua desenhada. A leitura da
    variável em si é testada em `tema::do_ambiente`. */
    let mut app = App::novo();
    app.claro = false;
    app.sem_cor = true;
    com_chave(&mut app);
    let (terminal, mapa) = desenhar(&app);
    let t = tema::mono();

    let (_, atual) = mapa.abas[0];
    assert_eq!(
        cor_da_celula(&terminal, Position::new(atual.x + 2, atual.y)),
        Color::Reset,
        "item em vigor sem cor (--support do terminal)"
    );
    let (_, outro) = mapa.abas[1];
    assert_eq!(
        cor_da_celula(&terminal, Position::new(outro.x + 2, outro.y)),
        Color::Reset,
        "item em repouso sem cor (--accent do terminal)"
    );
    let regua = texto(&terminal, Rect::new(0, 0, LARGURA, 1));
    assert!(regua.starts_with('+'), "a régua continua: {regua:?}");
    assert_eq!(
        cor_da_celula(&terminal, Position::new(5, 0)),
        t.line,
        "régua em --line"
    );

    /* A troca de tema da sessão não devolve a cor. */
    app.claro = true;
    let (terminal, _) = desenhar(&app);
    assert_eq!(
        cor_da_celula(&terminal, Position::new(5, 0)),
        t.line,
        "no claro sem cor a régua é a mesma"
    );
}

#[test]
fn o_tema_troca_por_gesto_e_o_rodape_mostra_o_estado() {
    let mut app = App::novo();
    app.claro = false;
    let (terminal, mapa) = desenhar(&app);
    let rodape = Rect::new(0, ALTURA - 2, LARGURA, 1);
    assert!(texto(&terminal, rodape).contains('○'), "escuro: ○");
    let botao = mapa
        .acoes
        .iter()
        .find(|(a, _)| *a == Acao::Tema)
        .map(|(_, r)| *r)
        .expect("botão de tema");
    assert_eq!(
        mapa.acao_em(Position::new(botao.x, botao.y)),
        Some(Acao::Tema)
    );

    app.claro = true;
    let (terminal, _) = desenhar(&app);
    assert!(texto(&terminal, rodape).contains('●'), "claro: ●");
    assert_eq!(
        fundo_da_celula(&terminal, Position::new(5, 5)),
        tema::claro().panel,
        "o fundo do card vem do token do tema claro"
    );
}

#[test]
fn terminal_pequeno_avisa_em_vez_de_desenhar_quebrado() {
    let mut terminal = Terminal::new(TestBackend::new(30, 6)).expect("terminal");
    terminal
        .draw(|f| {
            ui::desenhar(f, &App::novo());
        })
        .expect("desenho");
    let tela = texto(&terminal, Rect::new(0, 0, 30, 6));
    assert!(
        tela.contains("[ erro ]"),
        "aviso de terminal pequeno:\n{tela}"
    );
}

/* ------------------------------------------------------------------- telas */

#[test]
fn gerar_abre_as_dez_listas_oficiais_do_bip39() {
    let mut app = App::novo();
    app.abrir_idioma();
    let (terminal, mapa) = desenhar(&app);
    let corpo = texto(&terminal, corpo_do_card());
    /* Os nomes não latinos são largos: o ideograma ocupa duas colunas, e a
    metade direita fica sem símbolo. A conferência ignora as células da
    metade direita e o respiro. */
    let sem_respiro = corpo.replace(' ', "");
    for (_, nome) in ui::IDIOMAS {
        assert!(
            sem_respiro.contains(&nome.to_uppercase()),
            "a lista perdeu {nome}:\n{corpo}"
        );
    }
    assert!(
        corpo.contains("LISTA BIP39"),
        "título da tela em caixa alta"
    );

    /* A tela de idioma é uma tela no fluxo: a abertura fica sem menu. */
    assert!(
        mapa.abas.is_empty(),
        "o menu não responde por baixo da escolha"
    );

    let acoes: Vec<Acao> = mapa.acoes.iter().map(|(a, _)| *a).collect();
    for (lang, _) in ui::IDIOMAS {
        assert!(
            acoes.contains(&Acao::EscolherIdioma(lang)),
            "falta a ação de {lang:?}"
        );
    }
    assert_eq!(
        acoes
            .iter()
            .filter(|a| matches!(a, Acao::EscolherIdioma(_)))
            .count(),
        10,
        "as dez listas oficiais estão na tela"
    );
    assert_eq!(
        acoes.iter().filter(|a| **a == Acao::VoltarIdioma).count(),
        1
    );

    /* O português abre a lista, e as dez ficam numa coluna só. */
    assert_eq!(
        ui::IDIOMAS[0].1,
        "português",
        "português é a primeira opção"
    );
    let retangulo = |lang| {
        mapa.acoes
            .iter()
            .find_map(|(a, r)| (*a == Acao::EscolherIdioma(lang)).then_some(*r))
    };
    let c0 = retangulo(ui::IDIOMAS[0].0).expect("português");
    for i in 1..ui::IDIOMAS.len() {
        let r = retangulo(ui::IDIOMAS[i].0).expect("idioma da lista");
        assert_eq!(r.x, c0.x, "uma coluna só");
        assert_eq!(r.width, c0.width, "a largura é a da linha");
        assert_eq!(r.y, c0.y + i as u16, "desce linha a linha");
    }

    /* Todos os nomes começam na mesma coluna (FRANÇAIS não pula) e o bloco
    todo fica centralizado no card. */
    let inicio: Vec<u16> = ui::IDIOMAS
        .iter()
        .map(|(lang, nome)| {
            let r = retangulo(*lang).expect("idioma da lista");
            coluna_do_rotulo(&terminal, r, &nome.to_uppercase()).expect("rótulo na linha")
        })
        .collect();
    assert!(
        inicio.iter().all(|x| *x == inicio[0]),
        "nomes desalinhados: {inicio:?}"
    );
    let largura_bloco = ui::IDIOMAS
        .iter()
        .map(|(_, nome)| cofre_btc::tela::Line::from(nome.to_uppercase()).width() as u16)
        .max()
        .expect("idiomas");
    let esquerda = (inicio[0] - ui::RESPIRO_H) as i32;
    let direita = (LARGURA - ui::RESPIRO_H - (inicio[0] + largura_bloco)) as i32;
    assert!(
        (esquerda - direita).abs() <= 1,
        "bloco fora do centro: esquerda={esquerda} direita={direita}"
    );

    /* O voltar é o último item da lista, uma linha afastado dos nomes: mesma
    coluna, um passo depois do último idioma, com a linha em branco no meio
    e sem o atalho ao lado do rótulo. */
    let voltar = mapa
        .acoes
        .iter()
        .find_map(|(a, r)| (*a == Acao::VoltarIdioma).then_some(*r))
        .expect("voltar");
    let ultimo = retangulo(ui::IDIOMAS[ui::IDIOMAS.len() - 1].0).expect("último idioma");
    assert_eq!(
        voltar.y,
        ultimo.y + 2,
        "uma linha em branco entre a lista e o voltar"
    );
    let vao = texto(
        &terminal,
        Rect::new(inicio[0] - 2, voltar.y - 1, largura_bloco + 2, 1),
    );
    assert!(
        vao.trim().is_empty(),
        "a linha entre a lista e o voltar não tem texto: {vao:?}"
    );
    let linha = texto(&terminal, voltar);
    let x_voltar = coluna_do_rotulo(&terminal, voltar, "VOLTAR").expect("rótulo na linha");
    assert_eq!(
        x_voltar,
        inicio[ui::IDIOMAS.len() - 1],
        "o voltar entra na mesma coluna dos nomes"
    );
    assert!(
        !linha.contains("[ esc ]"),
        "sem atalho ao lado do voltar: {linha:?}"
    );

    /* Cada retângulo clicável está sobre o próprio rótulo. */
    for (acao, area) in &mapa.acoes {
        let esperado = match acao {
            Acao::EscolherIdioma(lang) => ui::IDIOMAS
                .iter()
                .find(|(l, _)| l == lang)
                .map(|(_, nome)| nome.to_uppercase())
                .expect("idioma da lista"),
            Acao::VoltarIdioma => "VOLTAR".to_string(),
            Acao::Tema => "○".to_string(),
            Acao::AbrirIdiomaUi => app.idioma_ui.codigo().to_string(),
            outra => panic!("ação inesperada na tela de idioma: {outra:?}"),
        };
        assert!(
            texto(&terminal, *area).replace(' ', "").contains(&esperado),
            "o retângulo de {acao:?} não tem {esperado:?}"
        );
    }

    let (_, primeiro) = mapa
        .acoes
        .iter()
        .find(|(a, _)| matches!(a, Acao::EscolherIdioma(_)))
        .expect("primeiro idioma");
    assert_eq!(
        mapa.acao_em(Position::new(primeiro.x + 3, primeiro.y)),
        Some(Acao::EscolherIdioma(ui::IDIOMAS[0].0)),
        "o clique cai no idioma da linha"
    );

    /* A tela também é ASCII: nada de moldura Unicode ou emoji. */
    for c in tudo(&terminal).chars() {
        let u = c as u32;
        assert!(
            !(0x2500..=0x257F).contains(&u),
            "moldura Unicode: {c:?} U+{u:04X}"
        );
        assert!(!(0x1F000..=0x1FAFF).contains(&u), "emoji: {c:?} U+{u:04X}");
        if (0x2190..=0x27BF).contains(&u) {
            assert!(
                SINAIS.contains(c),
                "sinal fora do repertório: {c:?} U+{u:04X}"
            );
        }
    }
}

/* --------------------------------------------------------------- entropia */

#[test]
fn o_ideograma_ocupa_duas_colunas_e_a_metade_direita_fica_vazia() {
    /* O nome não latino mede duas colunas por sinal, como no terminal. A
    metade direita de cada ideograma fica sem símbolo próprio: é o terminal
    que a preenche, e escrever nela apagaria metade do glifo — era o que
    deixava o resto da lista de idiomas na tela de entropia. */
    assert_eq!(Line::from("日本語").width(), 6);
    assert_eq!(Line::from("PORTUGUÊS").width(), 9);

    let mut app = App::novo();
    app.abrir_idioma();
    let (terminal, mapa) = desenhar(&app);
    let buf = terminal.backend().buffer();
    let linha = mapa
        .acoes
        .iter()
        .find_map(|(a, r)| (*a == Acao::EscolherIdioma(Idioma::Japanese)).then_some(*r))
        .expect("japonês na lista");
    let inicio = coluna_do_rotulo(&terminal, linha, "日本語").expect("rótulo na linha");
    let simbolos: Vec<&str> = (0..6)
        .map(|i| {
            buf.cell(Position::new(inicio + i, linha.y))
                .map(|c| c.symbol())
                .unwrap_or(" ")
        })
        .collect();
    assert_eq!(
        simbolos,
        vec!["日", "", "本", "", "語", ""],
        "cada ideograma em duas células, com a direita vazia"
    );

    /* A tela seguinte não herda nada da lista: a linha do voltar é só o
    rótulo e espaço, sem ideograma no meio. */
    app.escolher_idioma(Idioma::Japanese);
    let (terminal, mapa) = desenhar(&app);
    let voltar = mapa
        .acoes
        .iter()
        .find_map(|(a, r)| (*a == Acao::VoltarFonte).then_some(*r))
        .expect("voltar da fonte");
    let x = coluna_do_rotulo(&terminal, voltar, "VOLTAR").expect("rótulo na linha");
    let linha: String = texto(&terminal, Rect::new(x, voltar.y, 6, 1));
    assert_eq!(linha, "VOLTAR", "a linha do voltar na entropia");
    let largos: Vec<char> = texto(&terminal, corpo_do_card())
        .chars()
        .filter(|c| largura_de(*c) == 2)
        .collect();
    assert!(
        largos.is_empty(),
        "ideograma na tela de entropia: {largos:?}"
    );
}

#[test]
fn depois_do_idioma_a_tela_mostra_as_tres_fontes() {
    let mut app = App::novo();
    app.abrir_idioma();
    app.escolher_idioma(Idioma::Portuguese);
    let (terminal, mapa) = desenhar(&app);
    let corpo = texto(&terminal, corpo_do_card());
    assert!(corpo.contains("ENTROPIA"), "título da tela:\n{corpo}");
    assert!(corpo.contains("VOLTAR"), "o voltar fecha a tela:\n{corpo}");
    assert!(mapa.abas.is_empty(), "sem menu por baixo da fonte");
    for fonte in Fonte::TODAS {
        let rotulo = fonte.rotulo().to_uppercase();
        assert!(
            corpo.contains(&rotulo),
            "falta {}:\n{corpo}",
            fonte.rotulo()
        );
        assert!(
            mapa.acoes
                .iter()
                .any(|(a, _)| *a == Acao::EscolherFonte(fonte)),
            "falta a ação de {}",
            fonte.rotulo()
        );
    }

    /* Cada retângulo clicável está sobre o próprio rótulo. */
    for (acao, area) in &mapa.acoes {
        let esperado = match acao {
            Acao::EscolherFonte(fonte) => fonte.rotulo().to_uppercase(),
            Acao::VoltarFonte => "VOLTAR".to_string(),
            Acao::Tema => "○".to_string(),
            Acao::AbrirIdiomaUi => app.idioma_ui.codigo().to_string(),
            outra => panic!("ação inesperada na tela de fonte: {outra:?}"),
        };
        assert!(
            texto(&terminal, *area).contains(&esperado),
            "o retângulo de {acao:?} não tem {esperado:?}"
        );
    }

    /* O voltar fecha a tela: uma linha em branco depois do dado, na coluna das
    fontes e em caixa alta. */
    let (_, voltar) = mapa
        .acoes
        .iter()
        .find(|(a, _)| *a == Acao::VoltarFonte)
        .expect("voltar");
    /* O mouse não reusa a ação do idioma: na tela de entropia o foco está no
    idioma escolhido, e `VoltarIdioma` só zeraria a pendência (no-op). */
    assert!(
        !mapa.acoes.iter().any(|(a, _)| *a == Acao::VoltarIdioma),
        "o voltar da fonte devolve à lista de idiomas"
    );
    let (_, dado) = mapa
        .acoes
        .iter()
        .find(|(a, _)| *a == Acao::EscolherFonte(Fonte::Dado))
        .expect("dado");
    assert_eq!(voltar.y, dado.y + 2, "uma linha em branco antes do voltar");
    let x_voltar = coluna_do_rotulo(&terminal, Rect::new(0, voltar.y, LARGURA, 1), "VOLTAR")
        .expect("rótulo do voltar");
    let x_dado = coluna_do_rotulo(&terminal, Rect::new(0, dado.y, LARGURA, 1), "DADO")
        .expect("rótulo do dado");
    assert_eq!(x_voltar, x_dado, "o voltar alinha com a coluna das fontes");

    /* O clique na linha do dado escolhe aquela fonte. */
    let (_, linha) = mapa
        .acoes
        .iter()
        .find(|(a, _)| *a == Acao::EscolherFonte(Fonte::Dado))
        .expect("dado");
    assert_eq!(
        mapa.acao_em(Position::new(linha.x + 3, linha.y)),
        Some(Acao::EscolherFonte(Fonte::Dado))
    );

    /* A tela também é ASCII: nada de moldura Unicode ou emoji. */
    for c in tudo(&terminal).chars() {
        let u = c as u32;
        assert!(
            !(0x2500..=0x257F).contains(&u),
            "moldura Unicode: {c:?} U+{u:04X}"
        );
        assert!(!(0x1F000..=0x1FAFF).contains(&u), "emoji: {c:?} U+{u:04X}");
        if (0x2190..=0x27BF).contains(&u) {
            assert!(
                SINAIS.contains(c),
                "sinal fora do repertório: {c:?} U+{u:04X}"
            );
        }
    }
}

#[test]
fn o_desfazer_da_coleta_fica_inativo_ate_haver_lancamento() {
    let t = tema::escuro();
    for fonte in [Fonte::Moeda, Fonte::Dado] {
        let mut app = App::novo();
        app.claro = false;
        app.abrir_idioma();
        app.escolher_idioma(Idioma::English);
        app.iniciar_coleta(fonte);
        /* O foco pode pousar no desfazer, mas sem lançamento ele segue
        inativo: --dim, fora do mapa de cliques e com o ► visível para o
        operador não perder o foco. */
        let coleta = app.coleta.as_mut().expect("coleta");
        coleta.foco = coleta.desfazer();

        let (terminal, mapa) = desenhar(&app);
        let cancelar = mapa
            .acoes
            .iter()
            .find_map(|(a, r)| (*a == Acao::CancelarColeta).then_some(*r))
            .expect("cancelar sempre ativo");
        assert!(
            !mapa.acoes.iter().any(|(a, _)| *a == Acao::DesfazerColeta),
            "inativo não entra no mapa de cliques ({fonte:?})"
        );
        let linha_y = cancelar.y - 1;
        let linha = texto(&terminal, Rect::new(0, linha_y, LARGURA, 1));
        assert!(
            linha.contains('►'),
            "inativo em foco mostra o ► ({fonte:?}): {linha:?}"
        );
        let x = linha.find("DESFAZER").expect("rótulo visível") as u16;
        assert_eq!(
            cor_da_celula(&terminal, Position::new(x, linha_y)),
            t.dim,
            "inativo em --dim ({fonte:?})"
        );

        /* Com um lançamento, o botão fica ativo e clicável. */
        app.registrar_lancamento(0);
        app.coleta.as_mut().expect("coleta").foco = 0;
        let (terminal, mapa) = desenhar(&app);
        let desfazer = mapa
            .acoes
            .iter()
            .find_map(|(a, r)| (*a == Acao::DesfazerColeta).then_some(*r))
            .expect("ativo entra no mapa");
        let linha = texto(&terminal, Rect::new(0, desfazer.y, LARGURA, 1));
        let x = linha.find("DESFAZER").expect("rótulo visível") as u16;
        assert_eq!(
            cor_da_celula(&terminal, Position::new(x, desfazer.y)),
            t.accent,
            "ativo em --accent ({fonte:?})"
        );
    }
}

#[test]
fn a_coleta_de_moeda_mostra_cara_e_coroa_e_conta_os_lancamentos() {
    let mut app = App::novo();
    app.abrir_idioma();
    app.escolher_idioma(Idioma::English);
    app.iniciar_coleta(Fonte::Moeda);

    let (terminal, mapa) = desenhar(&app);
    let corpo = texto(&terminal, corpo_do_card());
    assert!(corpo.contains("MOEDA"), "título da tela:\n{corpo}");
    assert!(
        corpo.contains("CARA") && corpo.contains("COROA"),
        "as duas faces:\n{corpo}"
    );
    assert!(corpo.contains("000 / 256"), "contador zerado:\n{corpo}");
    assert!(
        !corpo.contains("cara = 0"),
        "a moeda não tem mapa do bit:\n{corpo}"
    );
    assert!(
        corpo.contains("CANCELAR") && corpo.contains("DESFAZER"),
        "as duas ações da coleta:\n{corpo}"
    );
    assert!(
        mapa.acoes.iter().any(|(a, _)| *a == Acao::CancelarColeta),
        "o cancelar responde ao clique"
    );
    assert!(
        !mapa.acoes.iter().any(|(a, _)| *a == Acao::DesfazerColeta),
        "com zero lançamentos o desfazer fica inativo"
    );

    let registrar: Vec<usize> = mapa
        .acoes
        .iter()
        .filter_map(|(a, _)| match a {
            Acao::RegistrarLancamento(i) => Some(*i),
            _ => None,
        })
        .collect();
    assert_eq!(registrar, vec![0, 1], "cara e coroa são as duas opções");

    /* Desfazer e cancelar descem uma linha em branco depois de COROA e ficam
    na coluna das opções, em caixa alta e sem atalho ao lado. */
    let (_, cancelar) = mapa
        .acoes
        .iter()
        .find(|(a, _)| *a == Acao::CancelarColeta)
        .expect("cancelar");
    let voltar = Rect::new(cancelar.x, cancelar.y - 1, cancelar.width, 1);
    let coroa = mapa
        .acoes
        .iter()
        .find_map(|(a, r)| (*a == Acao::RegistrarLancamento(1)).then_some(*r))
        .expect("coroa");
    assert_eq!(
        voltar.y,
        coroa.y + 2,
        "uma linha em branco antes do desfazer"
    );
    assert_eq!(
        cancelar.y,
        voltar.y + 1,
        "o cancelar fica abaixo do desfazer"
    );
    let x_cancelar = coluna_do_rotulo(&terminal, Rect::new(0, cancelar.y, LARGURA, 1), "CANCELAR")
        .expect("rótulo do cancelar");
    let x_voltar = coluna_do_rotulo(&terminal, Rect::new(0, voltar.y, LARGURA, 1), "DESFAZER")
        .expect("rótulo do desfazer");
    let x_cara = coluna_do_rotulo(&terminal, Rect::new(0, coroa.y - 1, LARGURA, 1), "CARA")
        .expect("rótulo do cara");
    assert_eq!(
        x_cancelar, x_cara,
        "o cancelar alinha com a coluna das opções"
    );
    assert_eq!(
        x_voltar, x_cara,
        "o desfazer alinha com a coluna das opções"
    );

    /* O clique em COROA registra o bit 1. */
    let (_, linha) = mapa
        .acoes
        .iter()
        .find(|(a, _)| *a == Acao::RegistrarLancamento(1))
        .expect("coroa");
    assert_eq!(
        mapa.acao_em(Position::new(linha.x + 3, linha.y)),
        Some(Acao::RegistrarLancamento(1))
    );

    /* Oito lançamentos enchem a primeira célula da barra e liberam o
    desfazer. */
    for _ in 0..8 {
        app.registrar_lancamento(1);
    }
    let (terminal, mapa) = desenhar(&app);
    let corpo = texto(&terminal, corpo_do_card());
    assert!(corpo.contains("008 / 256"), "contador andou:\n{corpo}");
    assert!(
        corpo.contains("[=-"),
        "a barra anda a cada oito bits:\n{corpo}"
    );
    assert!(
        mapa.acoes.iter().any(|(a, _)| *a == Acao::DesfazerColeta),
        "com lançamento o desfazer responde ao clique"
    );
}

#[test]
fn a_coleta_de_dado_mostra_1_a_6_e_fecha_os_256_lancamentos() {
    let mut app = App::novo();
    app.abrir_idioma();
    app.escolher_idioma(Idioma::Portuguese);
    app.iniciar_coleta(Fonte::Dado);

    let (terminal, mapa) = desenhar(&app);
    let corpo = texto(&terminal, corpo_do_card());
    assert!(corpo.contains("DADO"), "título da tela:\n{corpo}");
    assert!(
        !corpo.contains("1 2 3 = 0"),
        "sem mapa do bit no centro:\n{corpo}"
    );
    assert!(
        corpo.contains("CANCELAR") && corpo.contains("DESFAZER"),
        "as duas ações da coleta:\n{corpo}"
    );
    assert!(
        !mapa.acoes.iter().any(|(a, _)| *a == Acao::DesfazerColeta),
        "com zero lançamentos o desfazer fica inativo"
    );
    let registrar: Vec<usize> = mapa
        .acoes
        .iter()
        .filter_map(|(a, _)| match a {
            Acao::RegistrarLancamento(i) => Some(*i),
            _ => None,
        })
        .collect();
    assert_eq!(registrar, vec![0, 1, 2, 3, 4, 5], "as seis faces");

    /* Duas colunas: 1 2 3 descem na primeira e 4 5 6 na segunda, alinhadas
    no topo; cada clique cai só no número da própria coluna. */
    let retangulo = |i: usize| {
        mapa.acoes
            .iter()
            .find_map(|(a, r)| (*a == Acao::RegistrarLancamento(i)).then_some(*r))
    };
    let primeira: Vec<Rect> = (0..3).map(|i| retangulo(i).expect("1 a 3")).collect();
    let segunda: Vec<Rect> = (3..6).map(|i| retangulo(i).expect("4 a 6")).collect();
    assert!(
        primeira.iter().all(|r| r.x == primeira[0].x),
        "1 2 3 na mesma coluna: {primeira:?}"
    );
    assert!(
        segunda.iter().all(|r| r.x == segunda[0].x),
        "4 5 6 na mesma coluna: {segunda:?}"
    );
    assert!(
        segunda[0].x > primeira[0].x,
        "a segunda coluna fica à direita"
    );
    assert_eq!(primeira[1].y, primeira[0].y + 1, "desce linha a linha");
    assert_eq!(segunda[0].y, primeira[0].y, "as colunas alinham no topo");
    assert_eq!(
        mapa.acao_em(Position::new(primeira[2].x + 2, primeira[2].y)),
        Some(Acao::RegistrarLancamento(2)),
        "o clique em 3 registra 3"
    );
    assert_eq!(
        mapa.acao_em(Position::new(segunda[2].x + 2, segunda[2].y)),
        Some(Acao::RegistrarLancamento(5)),
        "o clique em 6 registra 6"
    );

    /* ◄► transitam entre as colunas: o foco sai do 3 e para no 6, e o
    rodapé anuncia a navegação pelas setas. */
    app.mover_coleta(2); // 3
    app.mover_coluna_coleta(1); // 6
    let (terminal, mapa) = desenhar(&app);
    let (_, foco) = mapa
        .acoes
        .iter()
        .find(|(a, _)| *a == Acao::RegistrarLancamento(5))
        .expect("6");
    assert!(
        texto(&terminal, Rect::new(foco.x, foco.y, 1, 1)).contains("►"),
        "o 6 recebe o foco"
    );
    assert!(
        tudo(&terminal).contains("[ ▲ ▼ ◄ ► ] mover"),
        "o rodapé anuncia a navegação pelas setas"
    );

    for _ in 0..LANCAMENTOS {
        app.registrar_lancamento(5);
    }
    assert!(app.coleta_completa());
    let coleta = app.tomar_coleta().expect("coleta completa");
    assert_eq!(coleta.idioma, Idioma::Portuguese);
    assert_eq!(
        &coleta.rolagens[..],
        &[b'6'; LANCAMENTOS][..],
        "só o 5, que é a face 6"
    );
    /* As 256 faces viram uma string ASCII; o SHA-256 dela é a entropia de
    256 bits que fecha uma frase BIP39 de 24 palavras. */
    let hash = entropia::de_rolagens(&coleta.rolagens[..]).expect("sequência de 256 faces válidas");
    let frase = cofre_btc::nucleo::bip39::entropia_para_frase(hash.as_ref(), coleta.idioma)
        .expect("entropia de 256 bits");
    assert_eq!(frase.split_whitespace().count(), 24);
}

#[test]
fn a_coleta_conta_as_opcoes_na_altura_do_bloco() {
    /* O bloco da coleta vai do contador ao cancelar; as linhas em branco entre
    a barra e as opções e entre elas e as ações também ocupam altura. Com
    uma linha a mais contada, o bloco descia e ficava fora do centro (e, em
    terminal justo, o cancelar caía fora da tela). */
    let mut app = App::novo();
    app.escolher_idioma(Idioma::English);
    app.iniciar_coleta(Fonte::Dado);
    let altura = 29;
    let (terminal, _) = desenhar_em(&app, LARGURA, altura);
    let area = Rect::new(2, 2, LARGURA - 4, altura - 6);
    let linhas: Vec<String> = texto(&terminal, area).lines().map(str::to_string).collect();
    let contador = linhas
        .iter()
        .position(|l| l.contains("LANÇAMENTOS"))
        .expect("contador da coleta");
    let ultima = linhas
        .iter()
        .position(|l| l.trim() == "CANCELAR")
        .expect("cancelar da coleta desenhado");

    /* O bloco começa depois do título e da régua (duas linhas). */
    let acima = contador - 2;
    let abaixo = linhas.len() - 1 - ultima;
    assert!(
        acima.abs_diff(abaixo) <= 1,
        "bloco centralizado: {acima} linhas acima do contador, {abaixo} abaixo do cancelar"
    );
}

#[test]
fn a_passphrase_do_keygen_e_a_ultima_janela_do_gerar() {
    /* Depois da entropia (e da coleta, quando houver), a frase fica à espera
    da passphrase: a janela mostra o campo, a legenda do vazio e as duas ações,
    sem menu por baixo, e só o `criar` gera a chave. */
    let frase = frase_valida();
    let mut app = App::novo();
    app.abrir_passfrase(
        Zeroizing::novo(frase.clone()),
        Idioma::English,
        Fonte::Automatico,
    );
    let (terminal, mapa) = desenhar(&app);
    let corpo = texto(&terminal, corpo_do_card());
    assert!(corpo.contains("PASSPHRASE"), "título da janela:\n{corpo}");
    assert!(corpo.contains("passphrase"), "rótulo do campo:\n{corpo}");
    assert!(
        corpo.contains("[ vazio gera sem passphrase ]"),
        "legenda do vazio:\n{corpo}"
    );
    assert!(corpo.contains("CRIAR"), "a ação que gera a chave:\n{corpo}");
    assert!(
        corpo.contains("CANCELAR"),
        "a ação que fecha a janela:\n{corpo}"
    );
    assert!(mapa.abas.is_empty(), "sem menu por baixo da janela");

    /* Cada retângulo clicável está sobre o próprio rótulo: as duas ações no
    rótulo do botão, o campo no rótulo e no valor (o cursor). */
    for (acao, area) in &mapa.acoes {
        let desenhado = texto(&terminal, *area);
        let (esperado, outro) = match acao {
            Acao::ConfirmarPassfrase => ("CRIAR".to_string(), None),
            Acao::VoltarPassfrase => ("CANCELAR".to_string(), None),
            Acao::FocarPassfrase(CampoPassfrase::Texto) => {
                ("passphrase".to_string(), Some("_".to_string()))
            }
            Acao::Tema => ("○".to_string(), None),
            Acao::AbrirIdiomaUi => (app.idioma_ui.codigo().to_string(), None),
            outra => panic!("ação inesperada na janela da passphrase: {outra:?}"),
        };
        assert!(
            desenhado.contains(&esperado) || outro.is_some_and(|o| desenhado.contains(&o)),
            "o retângulo de {acao:?} não tem {esperado:?}"
        );
    }

    /* O rótulo do campo, em foco, usa --support como os demais itens
    selecionáveis; o valor digitado fica em --fg. */
    app.claro = false;
    let t = tema::escuro();
    let (terminal, mapa) = desenhar(&app);
    let campo = mapa
        .acoes
        .iter()
        .find_map(|(a, r)| (*a == Acao::FocarPassfrase(CampoPassfrase::Texto)).then_some(*r))
        .expect("campo clicável");
    let linha = texto(&terminal, campo);
    let byte = linha.find("passphrase").expect("rótulo do campo");
    let desloc = linha[..byte].chars().count();
    assert_eq!(
        cor_da_celula(&terminal, Position::new(campo.x + desloc as u16, campo.y)),
        t.support,
        "rótulo da passphrase em foco"
    );

    /* O texto digitado aparece no lugar do `[ vazia ]`, e o `criar` gera a
    chave com ele: a mesma frase com passphrase é outra carteira. */
    for c in "senha".chars() {
        app.digitar_passfrase(c);
    }
    let (terminal, _) = desenhar(&app);
    assert!(
        texto(&terminal, corpo_do_card()).contains("senha"),
        "o valor digitado aparece na janela"
    );
    app.confirmar_passfrase();
    let chave = app.chave.as_ref().expect("a chave nasce no gerar");
    assert_eq!(chave.passphrase.as_str(), "senha");
    assert_eq!(chave.frase.as_str(), frase);
    let (com_senha, _) = contas::derivar_frase_em(&frase, "senha", IdiomaUi::Pt).expect("deriva");
    assert_eq!(chave.fingerprint, com_senha);

    /* A janela sai de cena: a tela em vigor é a Chave, com o menu de volta. */
    let (terminal, mapa) = desenhar(&app);
    assert!(app.passfrase.is_none());
    assert!(!mapa.abas.is_empty(), "o menu volta com a chave");
    assert!(
        texto(&terminal, corpo_do_card()).contains("## mnemonic"),
        "a tela Chave mostra a frase gerada"
    );
}

#[test]
fn a_passphrase_vazia_gera_a_carteira_sem_passphrase() {
    /* Seguir com o campo vazio é o mesmo que não ter passphrase: a chave é a
    da frase sozinha, e o `voltar` não deixa frase pendente para trás. */
    let frase = frase_valida();
    let mut app = App::novo();
    app.abrir_passfrase(
        Zeroizing::novo(frase.clone()),
        Idioma::English,
        Fonte::Automatico,
    );
    app.confirmar_passfrase();
    let chave = app.chave.as_ref().expect("a chave nasce no gerar");
    assert_eq!(chave.passphrase.as_str(), "");
    let (sem_senha, _) = contas::derivar_frase_em(&frase, "", IdiomaUi::Pt).expect("deriva");
    assert_eq!(chave.fingerprint, sem_senha);
}

#[test]
fn o_descarte_de_invisivel_acende_o_recado_na_linha_em_branco_da_janela() {
    /* Um invisível descartado acende o recado na linha em branco do bloco —
    acima das ações no keygen, entre o valor e o contador na importação —
    sem deslocar os demais elementos; um caractere válido o apaga. */
    let recado = "[ ! ] caractere invisível ignorado; confira a passphrase.";

    let mut app = App::novo();
    app.abrir_passfrase(
        Zeroizing::novo(frase_valida()),
        Idioma::English,
        Fonte::Automatico,
    );
    let (_, mapa_limpo) = desenhar(&app);
    let criar = mapa_limpo
        .acoes
        .iter()
        .find_map(|(a, r)| (*a == Acao::ConfirmarPassfrase).then_some(*r))
        .expect("botão criar");

    app.digitar_passfrase('\u{200B}');
    let (terminal, mapa) = desenhar(&app);
    let corpo = texto(&terminal, corpo_do_card());
    assert!(corpo.contains(recado), "o recado aparece:\n{corpo}");
    let criar_com_recado = mapa
        .acoes
        .iter()
        .find_map(|(a, r)| (*a == Acao::ConfirmarPassfrase).then_some(*r))
        .expect("botão criar com recado");
    assert_eq!(
        criar_com_recado.y, criar.y,
        "o recado ocupa a linha em branco, sem empurrar as ações"
    );
    assert!(
        texto(
            &terminal,
            Rect::new(
                corpo_do_card().x,
                criar_com_recado.y - 1,
                corpo_do_card().width,
                1
            )
        )
        .contains(recado),
        "o recado fica na linha imediatamente acima das ações"
    );

    app.digitar_passfrase('a');
    let (terminal, _) = desenhar(&app);
    assert!(
        !texto(&terminal, corpo_do_card()).contains(recado),
        "um caractere válido apaga o recado"
    );

    /* Na importação, o mesmo recado aparece entre o valor e o contador. */
    let mut app = App::novo();
    app.abrir_importacao();
    app.colar_importacao(&frase_valida());
    app.digitar_importacao('\u{200B}');
    let (terminal, _) = desenhar(&app);
    let corpo = texto(&terminal, corpo_do_card());
    let linhas: Vec<&str> = corpo.lines().collect();
    /* O campo em foco não mostra o `[ vazia ]`: a âncora é o rótulo do campo,
    com o recado duas linhas abaixo dele. */
    let rotulo = linhas
        .iter()
        .position(|l| l.contains("passphrase"))
        .expect("rótulo da passphrase");
    assert!(
        linhas[rotulo + 2].contains(recado),
        "o recado fica na linha entre o valor e o contador:\n{corpo}"
    );
}

#[test]
fn a_coluna_do_menu_nao_pula_entre_as_telas_do_fluxo() {
    /* Idioma, entropia, coleta e passphrase usam a mesma largura de referência:
    o primeiro item de cada uma começa na mesma coluna, então o menu não pula de
    uma tela para outra. */
    let coluna = |app: &App, alvo: Acao, rotulo: &str| {
        let (terminal, mapa) = desenhar(app);
        let linha = mapa
            .acoes
            .iter()
            .find_map(|(a, r)| (*a == alvo).then_some(*r))
            .unwrap_or_else(|| panic!("item ausente: {alvo:?}"));
        coluna_do_rotulo(&terminal, linha, rotulo).unwrap_or_else(|| panic!("rótulo {rotulo}"))
    };

    let x_inicial = coluna(&App::novo(), Acao::IniciarGerar, "GERAR");

    let mut idioma = App::novo();
    idioma.abrir_idioma();
    let x_idioma = coluna(
        &idioma,
        Acao::EscolherIdioma(Idioma::Portuguese),
        "PORTUGUÊS",
    );

    let mut entropia = App::novo();
    entropia.abrir_idioma();
    entropia.escolher_idioma(Idioma::English);
    let x_entropia = coluna(
        &entropia,
        Acao::EscolherFonte(Fonte::Automatico),
        "AUTOMÁTICO",
    );

    let mut moeda = App::novo();
    moeda.escolher_idioma(Idioma::English);
    moeda.iniciar_coleta(Fonte::Moeda);
    moeda.registrar_lancamento(0);
    let x_moeda = coluna(&moeda, Acao::RegistrarLancamento(0), "CARA");
    /* O cancelar e o desfazer da moeda entram na coluna do bloco: nenhum
    deles pode pular para a direita. */
    let x_cancelar = coluna(&moeda, Acao::CancelarColeta, "CANCELAR");
    let x_desfazer_coleta = coluna(&moeda, Acao::DesfazerColeta, "DESFAZER");

    let mut dado = App::novo();
    dado.escolher_idioma(Idioma::English);
    dado.iniciar_coleta(Fonte::Dado);
    let x_dado = coluna(&dado, Acao::RegistrarLancamento(0), "1");

    /* A janela da passphrase é a última do fluxo: as duas ações começam na
    coluna dos itens anteriores, no `GERAR` da abertura e no `DESFAZER` da
    coleta. */
    let mut passfrase = App::novo();
    passfrase.abrir_passfrase(
        Zeroizing::novo(frase_valida()),
        Idioma::English,
        Fonte::Dado,
    );
    let x_passfrase = coluna(&passfrase, Acao::ConfirmarPassfrase, "CRIAR");
    let x_passfrase_voltar = coluna(&passfrase, Acao::VoltarPassfrase, "CANCELAR");

    assert_eq!(
        x_inicial, x_idioma,
        "a abertura usa a mesma coluna da tela de idioma"
    );
    assert_eq!(
        x_idioma, x_entropia,
        "o menu não pula do idioma para a entropia"
    );
    assert_eq!(
        x_idioma, x_moeda,
        "a coleta mantém a coluna das telas anteriores"
    );
    assert_eq!(x_moeda, x_dado, "a moeda e o dado começam na mesma coluna");
    assert_eq!(
        x_cancelar, x_moeda,
        "o cancelar da moeda fica na coluna das opções"
    );
    assert_eq!(
        x_desfazer_coleta, x_moeda,
        "o desfazer da moeda fica na coluna das opções"
    );
    assert_eq!(
        x_passfrase, x_inicial,
        "o criar da passphrase fica na coluna do gerar da abertura"
    );
    assert_eq!(
        x_passfrase_voltar, x_cancelar,
        "o cancelar da passphrase fica na coluna das ações da coleta"
    );
}

#[test]
fn a_coleta_usa_a_mesma_ordem_de_bits_do_nucleo() {
    let mut c = Coleta::nova(Idioma::English, Fonte::Moeda);
    c.registrar(1); // coroa = 1
    for _ in 0..255 {
        c.registrar(0); // cara = 0
    }
    let esperado = entropia::de_bits(&format!("1{}", "0".repeat(255))).expect("256 bits");
    assert_eq!(
        &c.bits[..],
        &esperado[..],
        "primeiro lançamento no bit mais significativo"
    );
}

#[test]
fn a_primeira_tela_mostra_as_opcoes_na_coluna_do_fluxo() {
    let (terminal, mapa) = desenhar(&App::novo());
    let tela = texto(&terminal, corpo_do_card());
    assert!(tela.contains("GERAR"), "opção gerar:\n{tela}");
    assert!(tela.contains("RESTAURAR"), "opção restaurar:\n{tela}");
    assert!(tela.contains("SOBRE"), "opção sobre:\n{tela}");
    assert!(
        !tela.contains("CHAVE"),
        "o menu lateral só aparece depois da escolha"
    );
    assert!(
        !tela.contains("ASSINAR"),
        "o menu lateral só aparece depois da escolha"
    );
    assert!(mapa.abas.is_empty(), "a abertura não tem coluna de menu");

    let acoes: Vec<Acao> = mapa.acoes.iter().map(|(a, _)| *a).collect();
    assert!(acoes.contains(&Acao::IniciarGerar));
    assert!(acoes.contains(&Acao::IniciarRestaurar));
    assert!(acoes.contains(&Acao::Sobre));

    /* As quatro opções alinham à esquerda na coluna de referência do fluxo, como
    os itens das telas seguintes: rótulos de tamanhos diferentes não pulam de
    coluna. */
    let mut colunas = Vec::new();
    for (acao, area) in &mapa.acoes {
        let rotulo = match acao {
            Acao::IniciarGerar => "GERAR",
            Acao::IniciarRestaurar => "RESTAURAR",
            Acao::Sobre => "SOBRE",
            Acao::Sair => "SAIR",
            _ => continue,
        };
        colunas.push(
            coluna_do_rotulo(&terminal, *area, rotulo)
                .unwrap_or_else(|| panic!("rótulo {rotulo} na linha")),
        );
    }
    assert_eq!(colunas.len(), 4, "as quatro opções da abertura");
    assert!(
        colunas.iter().all(|x| *x == colunas[0]),
        "opções desalinhadas: {colunas:?}"
    );

    /* O foco nasce em gerar. */
    let (_, gerar) = mapa
        .acoes
        .iter()
        .find(|(a, _)| *a == Acao::IniciarGerar)
        .expect("opção gerar");
    assert!(
        texto(&terminal, *gerar).contains('►'),
        "gerar começa em foco"
    );

    /* `sair` fecha o bloco uma linha abaixo de sobre. */
    assert!(tela.contains("SAIR"), "opção sair:\n{tela}");
    let (_, sobre) = mapa
        .acoes
        .iter()
        .find(|(a, _)| *a == Acao::Sobre)
        .expect("opção sobre");
    let (_, sair) = mapa
        .acoes
        .iter()
        .find(|(a, _)| *a == Acao::Sair)
        .expect("opção sair");
    assert_eq!(
        sair.y,
        sobre.y + 2,
        "sair fica uma linha em branco abaixo de sobre"
    );
}

#[test]
fn a_tela_sobre_explica_a_ferramenta_e_volta() {
    let mut app = App::novo();
    app.abrir_sobre();
    let (terminal, mapa) = desenhar(&app);
    let tela = texto(&terminal, corpo_do_card());
    assert!(tela.contains("SOBRE"), "título da tela:\n{tela}");
    assert!(
        tela.contains("Assinador offline"),
        "o que a ferramenta é:\n{tela}"
    );
    assert!(tela.contains("PSBT"), "o que ela assina:\n{tela}");
    assert!(
        !tela.contains("não use") && !tela.contains("[ erro ]"),
        "a tela é descrição, não aviso:\n{tela}"
    );
    assert!(mapa.abas.is_empty(), "sem menu lateral na abertura");

    let (_, voltar) = mapa
        .acoes
        .iter()
        .find(|(a, _)| *a == Acao::FecharSobre)
        .expect("voltar da tela sobre desenhado");
    assert!(
        texto(&terminal, *voltar).contains("VOLTAR"),
        "o rodapé do bloco é o voltar"
    );
    assert!(
        texto(
            &terminal,
            Rect::new(voltar.x.saturating_sub(2), voltar.y, voltar.width + 2, 1)
        )
        .contains('►'),
        "o voltar é selecionável: entra em foco, como os demais botões"
    );
    assert_eq!(
        mapa.acao_em(Position::new(voltar.x + 2, voltar.y)),
        Some(Acao::FecharSobre),
        "o clique no voltar fecha a tela"
    );

    /* O texto inteiro cabe na altura: nenhum parágrafo é cortado. */
    assert!(
        tela.contains("scrollback"),
        "o texto não é cortado:\n{tela}"
    );

    /* Centralizado como o bloco das telas de fluxo: a coluna de leitura fica
    com margens iguais nos dois lados, e as linhas alinham à esquerda dentro
    dela (não começam na borda do card). */
    let mut recuos = Vec::new();
    for linha in tela.lines() {
        if linha.trim().is_empty() {
            continue;
        }
        if linha.contains("Assinador offline")
            || linha.contains("endereços.")
            || linha.contains("scrollback")
        {
            recuos.push((linha.len() - linha.trim_start().len()) as u16);
        }
    }
    assert!(
        !recuos.is_empty(),
        "linhas do texto não encontradas:\n{tela}"
    );
    assert!(
        recuos.iter().all(|r| *r == recuos[0]),
        "a coluna do texto não tem borda reta: {recuos:?}\n{tela}"
    );
    assert!(recuos[0] > 2, "o texto não está centralizado:\n{tela}");

    /* Centralizado na vertical: o bloco (texto, a linha em branco e o voltar)
    fica entre a régua do título e o fim do conteúdo com margens iguais, como
    na tela de idioma. */
    let area = Rect::new(
        ui::RESPIRO_H,
        1 + ui::RESPIRO_V,
        LARGURA - ui::RESPIRO_H * 2,
        (ALTURA - 4) - ui::RESPIRO_V * 2,
    );
    let primeira = tela
        .lines()
        .position(|l| l.contains("Assinador offline"))
        .expect("primeira linha do texto") as u16
        /* `tela` começa na linha 1 do card (a régua do topo é a 0). */
        + 1;
    let acima = primeira - (area.y + 2);
    let abaixo = (area.y + area.height - 1) - voltar.y;
    assert!(
        acima.abs_diff(abaixo) <= 1,
        "bloco centralizado: {acima} linhas acima, {abaixo} abaixo"
    );

    app.fechar_sobre();
    assert!(!app.sobre, "o voltar devolve à tela inicial");
}

#[test]
fn o_texto_do_sobre_nao_pinta_a_regua_do_rodape() {
    /* O `Paragraph` do texto pinta a área toda com `--fg`; se o retângulo
    passar da janela, a régua do rodapé herda a cor do texto. A régua é
    decorativa e fica em `--line` em qualquer tamanho. */
    let mut app = App::novo();
    app.abrir_sobre();
    let linha = tema::escuro().line;
    for (largura, altura) in [(LARGURA, ALTURA), (60, 30), (40, 36)] {
        let (terminal, _) = desenhar_em(&app, largura, altura);
        for x in 0..largura {
            assert_eq!(
                cor_da_celula(&terminal, Position::new(x, altura - 3)),
                linha,
                "a régua do rodapé mantém --line em {largura}x{altura}, coluna {x}"
            );
        }
    }
}

#[test]
fn a_marca_dagua_fica_na_mesma_posicao_em_todas_as_telas() {
    /* A marca ♠ fica no canto inferior direito do conteúdo, no mesmo lugar
    na tela inicial e nas janelas que usam o menu. */
    let mut casos: Vec<(&str, App)> = Vec::new();
    casos.push(("inicial", App::novo()));
    let mut sobre = App::novo();
    sobre.abrir_sobre();
    casos.push(("sobre", sobre));
    let mut chave = App::novo();
    chave.ir_para(Aba::Chave);
    casos.push(("chave", chave));
    let mut assinar = App::novo();
    assinar.ir_para(Aba::Assinar);
    casos.push(("assinar", assinar));

    let mut posicoes = Vec::new();
    for (nome, app) in &casos {
        let (terminal, _) = desenhar(app);
        let buf = terminal.backend().buffer();
        let achadas: Vec<Position> = (0..ALTURA)
            .flat_map(|y| (0..LARGURA).map(move |x| Position::new(x, y)))
            .filter(|pos| buf.cell(*pos).map(|c| c.symbol() == "♠").unwrap_or(false))
            .collect();
        assert_eq!(achadas.len(), 1, "{nome}: uma marca d'água");
        posicoes.push((*nome, achadas[0]));
    }

    let (primeiro, esperada) = posicoes[0];
    for (nome, posicao) in &posicoes[1..] {
        assert_eq!(
            *posicao, esperada,
            "{nome} usa a mesma posição da marca d'água que {primeiro}"
        );
    }
}

/// Todas as telas, para as varreduras de cor abaixo. A do seletor usa uma
/// pasta temporária para a lista não depender do diretório de execução.
fn todas_as_telas() -> Vec<(&'static str, App)> {
    let mut casos: Vec<(&str, App)> = Vec::new();
    casos.push(("inicial", App::novo()));

    let mut sobre = App::novo();
    sobre.abrir_sobre();
    casos.push(("sobre", sobre));

    let mut sair = App::novo();
    sair.inicial = false;
    sair.foco_menu = Aba::TODAS.len();
    casos.push(("sair", sair));

    let mut idioma = App::novo();
    idioma.abrir_idioma();
    casos.push(("idioma", idioma));

    let mut fonte = App::novo();
    fonte.abrir_idioma();
    fonte.escolher_idioma(Idioma::English);
    casos.push(("fonte", fonte));

    let mut coleta = App::novo();
    coleta.escolher_idioma(Idioma::English);
    coleta.iniciar_coleta(Fonte::Dado);
    casos.push(("coleta", coleta));

    let mut passfrase = App::novo();
    passfrase.abrir_passfrase(
        Zeroizing::novo(frase_valida()),
        Idioma::English,
        Fonte::Automatico,
    );
    casos.push(("passfrase", passfrase));

    let mut importar = App::novo();
    importar.abrir_importacao();
    casos.push(("importar", importar));

    let mut chave = App::novo();
    com_chave(&mut chave);
    chave.ir_para(Aba::Chave);
    casos.push(("chave", chave));

    let mut qrcode = App::novo();
    com_chave(&mut qrcode);
    qrcode.ir_para(Aba::Qrcode);
    casos.push(("qrcode", qrcode));

    let mut assinar = App::novo();
    com_chave(&mut assinar);
    assinar.ir_para(Aba::Assinar);
    casos.push(("assinar", assinar));

    let mut arquivo = App::novo();
    arquivo.inicial = false;
    arquivo.aba = Aba::Assinar;
    arquivo.foco_menu = Aba::Assinar.indice();
    arquivo.seletor = Some(Seletor::novo_em(
        pasta_temporaria("reguas-todas-as-telas"),
        IdiomaUi::Pt,
    ));
    casos.push(("arquivo", arquivo));

    let mut lista_foco = App::novo();
    com_chave(&mut lista_foco);
    lista_foco.ir_para(Aba::Assinar);
    lista_foco.entrar_na_lista();
    casos.push(("lista-foco", lista_foco));

    /* Lista e revisão dividem a aba, mas cada uma tem a sua `Tela`: as duas
    entram aqui para as invariantes de layout valerem também nelas. */
    let v = vetores_psbt();
    let dir = pasta_temporaria("reguas-revisao");
    let arquivo_psbt = dir.join("teste.psbt");
    fs::write(
        &arquivo_psbt,
        v["casos"]["p2wpkh"]["psbt"].as_str().expect("psbt"),
    )
    .expect("arquivo");

    let mut revisao = app_com_frase(&v);
    revisao.abrir_psbt(&arquivo_psbt).expect("análise do PSBT");
    casos.push(("revisao", revisao));

    let mut revisao_assinada = app_com_frase(&v);
    revisao_assinada
        .abrir_psbt(&arquivo_psbt)
        .expect("análise do PSBT");
    desenhar_em(&revisao_assinada, 100, 50);
    revisao_assinada.assinar_psbt().expect("assinatura");
    casos.push(("revisao-assinada", revisao_assinada));

    casos
}

#[test]
fn as_reguas_ficam_em_line_em_todas_as_telas() {
    /* O `Paragraph` de cada tela pinta a área toda com `--fg`; nenhuma régua
    (topo, antes do rodapé, embaixo) nem a do título (`=`) herda a cor do
    texto, em qualquer tamanho. */
    let linha = tema::escuro().line;
    for (nome, app) in todas_as_telas() {
        for (largura, altura) in [(LARGURA, ALTURA), (60, 30), (40, 20), (100, 24)] {
            let (terminal, _) = desenhar_em(&app, largura, altura);
            let buf = terminal.backend().buffer();
            for y in [0, altura - 3, altura - 1] {
                for x in 0..largura {
                    assert_eq!(
                        cor_da_celula(&terminal, Position::new(x, y)),
                        linha,
                        "{nome} em {largura}x{altura}: régua y={y} x={x} fora de --line"
                    );
                }
            }
            for y in 0..altura {
                for x in 0..largura {
                    let pos = Position::new(x, y);
                    if buf.cell(pos).map(|c| c.symbol()) == Some("=") {
                        assert_eq!(
                            cor_da_celula(&terminal, pos),
                            linha,
                            "{nome} em {largura}x{altura}: régua do título em ({x}, {y}) fora de --line"
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn a_marca_dagua_mantem_a_cor_em_todas_as_telas() {
    /* O texto de uma tela não troca a cor do ♠: a marca entra depois do
    desenho e continua em `--watermark`. A tela Chave no fim da rolagem e a
    Saída em terminal estreito são os casos em que o texto chega à última
    coluna do conteúdo. */
    let marca = tema::escuro().watermark;
    let mut casos = todas_as_telas();
    let mut chave_fim = App::novo();
    com_chave(&mut chave_fim);
    chave_fim.ir_para(Aba::Chave);
    let _ = desenhar(&chave_fim);
    chave_fim.rolar(1000);
    casos.push(("chave-fim", chave_fim));

    for (nome, app) in &casos {
        for (largura, altura) in [(LARGURA, ALTURA), (60, 30), (40, 20), (100, 24)] {
            let (terminal, _) = desenhar_em(app, largura, altura);
            let buf = terminal.backend().buffer();
            let mut achadas = 0;
            for y in 0..altura {
                for x in 0..largura {
                    let pos = Position::new(x, y);
                    if buf.cell(pos).map(|c| c.symbol()) == Some("♠") {
                        achadas += 1;
                        assert_eq!(
                            cor_da_celula(&terminal, pos),
                            marca,
                            "{nome} em {largura}x{altura}: ♠ em ({x}, {y}) fora de --watermark"
                        );
                    }
                }
            }
            if *nome == "qrcode" {
                assert_eq!(
                    achadas, 0,
                    "{nome} em {largura}x{altura}: a aba QRCode não desenha a marca"
                );
            }
            assert!(
                achadas <= 1,
                "{nome} em {largura}x{altura}: mais de uma marca"
            );
        }
    }

    /* Em terminal alto a marca cabe na tela inicial: a varredura acima está
    de fato exercitando o glifo. */
    let (terminal, _) = desenhar_em(&casos[0].1, LARGURA, ALTURA);
    assert!(
        (0..ALTURA).any(|y| (0..LARGURA).any(|x| {
            terminal
                .backend()
                .buffer()
                .cell(Position::new(x, y))
                .map(|c| c.symbol())
                == Some("♠")
        })),
        "a tela inicial mostra a marca d'água"
    );
}

#[test]
fn a_tela_sobre_rola_e_deixa_o_voltar_no_terminal_minimo() {
    /* No tamanho mínimo aceito o texto não cabe: a tela rola com as setas e
    PgUp/PgDn, e o voltar aparece no fim da rolagem, desenhado e clicável. */
    let mut app = App::novo();
    app.abrir_sobre();
    let (terminal, mapa) = desenhar_em(&app, ui::MINIMO.0, ui::MINIMO.1);
    let tela = texto(&terminal, Rect::new(0, 0, ui::MINIMO.0, ui::MINIMO.1));
    assert!(tela.contains("▼"), "a seta de que há texto abaixo:\n{tela}");
    assert!(
        mapa.acoes.iter().any(|(a, _)| *a == Acao::Rolar(1)),
        "a seta de baixo é clicável"
    );
    assert!(
        !tela.contains("VOLTAR"),
        "o fim não aparece de uma vez:\n{tela}"
    );

    /* Rola até o fim: o voltar entra e continua clicável. */
    app.rolar(1000);
    let (terminal, mapa) = desenhar_em(&app, ui::MINIMO.0, ui::MINIMO.1);
    let tela = texto(&terminal, Rect::new(0, 0, ui::MINIMO.0, ui::MINIMO.1));
    assert!(
        tela.contains("VOLTAR"),
        "o voltar no fim da rolagem:\n{tela}"
    );
    assert!(
        mapa.acoes.iter().any(|(a, _)| *a == Acao::FecharSobre),
        "o voltar continua clicável"
    );
    assert!(
        tela.contains("▲"),
        "no fim da rolagem a seta de cima aparece:\n{tela}"
    );
}

#[test]
fn chave_vazia_usa_o_estado_vazio_do_sistema() {
    let mut app = App::novo();
    app.ir_para(Aba::Chave);
    let (terminal, _) = desenhar(&app);
    let corpo = texto(&terminal, conteudo());
    assert!(
        corpo.contains("[ vazio ] nenhuma chave nesta sessão"),
        "estado vazio:\n{corpo}"
    );
}

#[test]
fn a_tela_chave_mostra_tudo_sem_gesto() {
    let mut app = App::novo();
    com_chave(&mut app);
    assert_eq!(app.aba, Aba::Chave, "guardar leva para a tela Chave");

    /* Na janela alta, tudo cabe de uma vez, no mesmo molde de seção e na
    ordem da derivação: a entropia, a frase, as privadas e as públicas. Sem
    passphrase, a seção dela não aparece. O fingerprint não é seção: fica no
    rodapé, à esquerda do botão de tema. */
    let (terminal, _) = desenhar_em(&app, LARGURA, 70);
    let corpo = texto(
        &terminal,
        Rect::new(ui::LARGURA_MENU, 1, LARGURA - ui::LARGURA_MENU, 70 - 4),
    );
    for trecho in [
        "## mnemonic",
        "abandon",
        "## entropia",
        "## privadas",
        "zprv",
        "## públicas",
        "zpub",
    ] {
        assert!(
            corpo.contains(trecho),
            "a tela Chave perdeu {trecho:?}:\n{corpo}"
        );
    }
    assert!(
        !corpo.contains("## fingerprint") && !corpo.contains("73c5da0a"),
        "o fingerprint saiu das seções:\n{corpo}"
    );
    let rodape = texto(&terminal, Rect::new(0, 70 - 2, LARGURA, 1));
    assert!(
        rodape.contains("73c5da0a"),
        "o fingerprint devia estar no rodapé: {rodape:?}"
    );
    assert!(
        !rodape.contains("fp 73c5da0a"),
        "o fingerprint vai só com os números: {rodape:?}"
    );
    assert!(
        !corpo.contains("## endereços"),
        "a tela Chave não tem mais o bloco de endereços:\n{corpo}"
    );
    /* A entropia de teste é 128 bits zero, tirada dos mesmos bits da frase e
    não de uma cópia guardada à parte. A seção inteira é conferida (não uma
    substring): 128 sinais binários, um por bit. */
    let linhas: Vec<&str> = corpo.lines().collect();
    let secao = |inicio: &str, fim: &str| {
        let i = linhas
            .iter()
            .position(|l| l.contains(inicio))
            .unwrap_or_else(|| panic!("seção {inicio:?} ausente:\n{corpo}"));
        let j = linhas
            .iter()
            .position(|l| l.contains(fim))
            .unwrap_or_else(|| panic!("seção {fim:?} ausente:\n{corpo}"));
        linhas[i + 1..j]
            .iter()
            .map(|l| l.trim())
            .collect::<String>()
    };
    assert_eq!(
        secao("## entropia", "## mnemonic"),
        "0".repeat(128),
        "a entropia não aparece inteira:\n{corpo}"
    );
    /* A chave de teste não tem passphrase: a seção inteira fica oculta, sem
    cabeçalho nem valor. */
    assert!(
        !corpo.contains("## passphrase"),
        "sem passphrase a seção devia sumir:\n{corpo}"
    );
}

#[test]
fn a_tela_chave_mostra_a_passphrase_no_mesmo_molde() {
    let mut app = App::novo();
    com_chave(&mut app);
    /* Mesma frase, outra passphrase: a seed, a impressão digital e as
    quatro contas mudam, então o valor precisa estar à vista como as 24
    palavras. */
    app.chave.as_mut().expect("chave").passphrase = Zeroizing::novo("segredo".to_string());
    let (terminal, _) = desenhar_em(&app, LARGURA, 70);
    let corpo = texto(
        &terminal,
        Rect::new(ui::LARGURA_MENU, 1, LARGURA - ui::LARGURA_MENU, 70 - 4),
    );
    assert!(corpo.contains("## passphrase"), "sem a seção:\n{corpo}");
    let linhas: Vec<&str> = corpo.lines().collect();
    let i = linhas
        .iter()
        .position(|l| l.contains("## passphrase"))
        .expect("seção da passphrase");
    assert_eq!(
        linhas[i + 1].trim(),
        "segredo",
        "a passphrase devia sair logo abaixo do cabeçalho:\n{corpo}"
    );
}

#[test]
fn a_tela_chave_rola_quando_o_conteudo_nao_cabe() {
    let mut app = App::novo();
    com_chave(&mut app);

    let (terminal, _) = desenhar(&app);
    let topo = texto(&terminal, conteudo());
    assert!(topo.contains("## mnemonic"), "o começo aparece:\n{topo}");
    assert!(
        !topo.contains("## públicas"),
        "em 30 linhas o fim não aparece de uma vez:\n{topo}"
    );

    /* PgDn até o fim: o resto da chave fica alcançável, inteiro. */
    app.rolar(100);
    let (terminal, _) = desenhar(&app);
    let fim = texto(&terminal, conteudo());
    assert!(
        fim.contains("## públicas"),
        "o fim da chave aparece depois de rolar:\n{fim}"
    );
    assert!(
        !fim.contains("## mnemonic"),
        "a rolagem desceu a tela de fato:\n{fim}"
    );
    /* A rolagem máxima para exatamente no fim: a última linha útil do conteúdo
    é o fim da última chave, sem uma tela de linhas em branco. */
    let ultima_chave = app
        .chave
        .as_ref()
        .expect("chave")
        .contas
        .last()
        .expect("contas")
        .xpub
        .clone();
    let linhas: Vec<&str> = fim.lines().collect();
    /* A marca d'água divide a última linha útil com o fim da chave. */
    let ultima_util = linhas[linhas.len() - 2].replace('♠', "");
    let ultima_util = ultima_util.trim();
    assert!(
        !ultima_util.is_empty(),
        "a rolagem para antes do fim:\n{fim}"
    );
    assert!(
        ultima_chave.ends_with(ultima_util),
        "a última linha da rolagem não é o fim da chave: {ultima_util:?}\n{fim}"
    );
}

#[test]
fn o_total_da_rolagem_satura_em_u16_em_vez_de_truncar() {
    /* Conteúdo maior que 65535 linhas (um PSBT com dezenas de milhares de
    entradas, por exemplo): o total satura em `u16::MAX` em vez de truncar com
    `as`, que enrolaria a conta da rolagem. A passphrase vira uma palavra só
    de 70000 linhas: sem espaço, a quebra é dentro da palavra, uma linha a
    cada `area.width` colunas. */
    let mut app = App::novo();
    com_chave(&mut app);
    let passphrase = "x".repeat(70000 * 82);
    app.chave.as_mut().expect("chave").passphrase = Zeroizing::novo(passphrase);

    let (_, _) = desenhar(&app);
    assert_eq!(
        app.rolagem_max.get(),
        u16::MAX - app.rolagem_altura.get(),
        "o total de 70000 linhas satura em u16::MAX"
    );

    /* A rolagem chega ao fim saturado, sem zerar nem esconder o começo. */
    app.rolar(i32::from(u16::MAX));
    let (_, _) = desenhar(&app);
    assert_eq!(
        app.rolagem.get(),
        u16::MAX - app.rolagem_altura.get(),
        "a rolagem para no fim saturado do conteúdo"
    );
}

#[test]
fn as_setas_de_rolagem_aparecem_em_todas_as_telas_que_nao_cabem() {
    /* Em terminal curto todo o conteúdo passa da altura: cada tela mostra o ▼
    na última coluna do conteúdo e devolve o alvo de clique da seta. O tamanho
    muda por tela porque a lista de arquivos e a revisão do PSBT têm respiros
    próprios no alto e no fim. */
    let mut casos: Vec<(&str, App, u16)> = Vec::new();
    casos.push(("inicial", App::novo(), 12));

    let mut sobre = App::novo();
    sobre.abrir_sobre();
    casos.push(("sobre", sobre, 12));

    let mut sair = App::novo();
    sair.ir_para(Aba::Assinar);
    sair.mover_foco_menu(1);
    assert!(sair.sair_em_foco());
    casos.push(("sair", sair, 12));

    let mut idioma = App::novo();
    idioma.abrir_idioma();
    casos.push(("idioma", idioma, 12));

    let mut fonte = App::novo();
    fonte.abrir_idioma();
    fonte.escolher_idioma(Idioma::English);
    casos.push(("fonte", fonte, 12));

    let mut coleta = App::novo();
    coleta.escolher_idioma(Idioma::English);
    coleta.iniciar_coleta(Fonte::Dado);
    casos.push(("coleta", coleta, 12));

    let mut passfrase = App::novo();
    passfrase.abrir_passfrase(
        Zeroizing::novo(frase_valida()),
        Idioma::English,
        Fonte::Automatico,
    );
    casos.push(("passfrase", passfrase, 12));

    let mut importar = App::novo();
    importar.abrir_importacao();
    casos.push(("importar", importar, 12));

    let mut chave = App::novo();
    com_chave(&mut chave);
    casos.push(("chave", chave, 12));

    let mut assinar = App::novo();
    com_chave(&mut assinar);
    assinar.ir_para(Aba::Assinar);
    /* A lista precisa de mais entradas que a janela: a pasta do diretório de
    execução pode estar vazia, então ela vem de uma pasta temporária. */
    let dir = pasta_temporaria("setas-seletor");
    for i in 0..24 {
        fs::write(dir.join(format!("{i}.psbt")), "x").expect("arquivo");
    }
    assinar.seletor = Some(Seletor::novo_em(dir.clone(), IdiomaUi::Pt));
    casos.push(("assinar", assinar, 16));

    let mut arquivo = App::novo();
    arquivo.inicial = false;
    arquivo.aba = Aba::Assinar;
    arquivo.foco_menu = Aba::Assinar.indice();
    arquivo.seletor = Some(Seletor::novo_em(dir, IdiomaUi::Pt));
    casos.push(("arquivo", arquivo, 16));

    for (nome, app, altura) in casos {
        let (terminal, mapa) = desenhar_em(&app, LARGURA, altura);
        let tela = texto(&terminal, Rect::new(0, 0, LARGURA, altura));
        assert!(
            tela.contains('▼'),
            "{nome}: falta a seta de que há conteúdo abaixo:\n{tela}"
        );
        let (_, seta) = mapa
            .acoes
            .iter()
            .find(|(a, _)| *a == Acao::Rolar(1))
            .unwrap_or_else(|| panic!("{nome}: sem alvo de clique para o ▼"));
        assert!(
            texto(&terminal, *seta).contains('▼'),
            "{nome}: o alvo do ▼ não cobre a seta"
        );
    }
}

#[test]
fn o_clique_na_seta_manda_na_propria_coluna_e_rola_a_pagina() {
    /* A seta fica no respiro da direita, fora dos retângulos dos itens: no
    ponto dela o mapa devolve a rolagem, nunca o item da mesma linha. */
    let app = App::novo();
    let (terminal, mapa) = desenhar_em(&app, LARGURA, 12);
    let seta = mapa
        .acoes
        .iter()
        .find_map(|(a, r)| (*a == Acao::Rolar(1)).then_some(*r))
        .expect("seta de baixo");
    assert!(texto(&terminal, seta).contains('▼'));
    assert_eq!(
        mapa.acao_em(Position::new(seta.x, seta.y)),
        Some(Acao::Rolar(1)),
        "a coluna da seta não aciona o item da linha"
    );

    /* Na tela Chave a rolagem desce, acende o ▲ e, no fim, apaga o ▼. */
    let mut app = App::novo();
    com_chave(&mut app);
    let (_, mapa) = desenhar(&app);
    let seta = mapa
        .acoes
        .iter()
        .find_map(|(a, r)| (*a == Acao::Rolar(1)).then_some(*r))
        .expect("seta de baixo");
    assert_eq!(
        seta.x,
        LARGURA - 1,
        "a seta fica na coluna final do conteúdo, sem cobrir texto"
    );

    app.rolar_pagina(1);
    let (_, mapa) = desenhar(&app);
    assert!(
        mapa.acoes.iter().any(|(a, _)| *a == Acao::Rolar(-1)),
        "depois de descer, o ▲ aparece"
    );

    for _ in 0..40 {
        app.rolar_pagina(1);
    }
    let (_, mapa) = desenhar(&app);
    assert!(
        mapa.acoes.iter().any(|(a, _)| *a == Acao::Rolar(-1)),
        "no fim, o ▲ continua"
    );
    assert!(
        !mapa.acoes.iter().any(|(a, _)| *a == Acao::Rolar(1)),
        "no fim, o ▼ some"
    );
}

#[test]
fn as_setas_trazem_o_foco_para_dentro_da_janela() {
    /* Idioma: na altura em que a lista não cabe, descer com as setas rola a
    tela até o nome em foco, e o voltar no fim também entra. */
    let mut app = App::novo();
    app.abrir_idioma();
    desenhar_em(&app, LARGURA, 14);
    for _ in 0..6 {
        app.foco_idioma += 1;
    }
    let (terminal, _) = desenhar_em(&app, LARGURA, 14);
    let tela = texto(&terminal, Rect::new(0, 0, LARGURA, 14));
    let em_foco = ui::IDIOMAS[6].1.to_uppercase();
    assert!(
        tela.contains(&em_foco),
        "o nome em foco devia aparecer:\n{tela}"
    );
    assert_eq!(app.rolagem.get(), 1, "a tela rola o mínimo para o foco");
    for _ in 0..4 {
        app.foco_idioma += 1;
    }
    let (terminal, _) = desenhar_em(&app, LARGURA, 14);
    let tela = texto(&terminal, Rect::new(0, 0, LARGURA, 14));
    assert!(tela.contains("VOLTAR"), "o voltar em foco aparece:\n{tela}");
    assert_eq!(app.rolagem.get(), 6, "a rolagem vai ao fim da lista");

    /* PgUp/PgDn e a roda continuam livres: com o foco parado, o desenho não
    puxa a rolagem de volta. */
    let mut app = App::novo();
    app.abrir_idioma();
    desenhar_em(&app, LARGURA, 14);
    app.rolar_pagina(1);
    assert!(app.rolagem.get() > 0);
    let (_, mapa) = desenhar_em(&app, LARGURA, 14);
    assert!(!mapa.acoes.is_empty());
    assert_eq!(
        app.rolagem.get(),
        4,
        "o desenho preserva a rolagem do PgDn enquanto o foco não anda"
    );

    /* Fonte: o voltar, último item, entra com a rolagem. */
    let mut app = App::novo();
    app.abrir_idioma();
    app.escolher_idioma(Idioma::Portuguese);
    desenhar_em(&app, LARGURA, 12);
    app.mover_fonte(-1);
    let (terminal, _) = desenhar_em(&app, LARGURA, 12);
    let tela = texto(&terminal, Rect::new(0, 0, LARGURA, 12));
    assert!(
        tela.contains("VOLTAR"),
        "o voltar da fonte aparece:\n{tela}"
    );
    assert!(app.rolagem.get() > 0);

    /* Coleta: o desfazer, primeiro item depois da grade, entra com a rolagem. */
    let mut app = App::novo();
    app.abrir_idioma();
    app.escolher_idioma(Idioma::Portuguese);
    app.iniciar_coleta(Fonte::Dado);
    desenhar_em(&app, LARGURA, 14);
    for _ in 0..6 {
        app.mover_coleta(1);
    }
    let (terminal, _) = desenhar_em(&app, LARGURA, 14);
    let tela = texto(&terminal, Rect::new(0, 0, LARGURA, 14));
    assert!(
        tela.contains("DESFAZER"),
        "o desfazer da coleta aparece:\n{tela}"
    );
    assert!(app.rolagem.get() > 0);

    /* Tela inicial: o sair, uma linha abaixo dos itens, entra com a rolagem. */
    let mut app = App::novo();
    desenhar_em(&app, LARGURA, 12);
    app.foco_inicial = 3;
    let (terminal, _) = desenhar_em(&app, LARGURA, 12);
    let tela = texto(&terminal, Rect::new(0, 0, LARGURA, 12));
    assert!(tela.contains("SAIR"), "o sair em foco aparece:\n{tela}");
    assert_eq!(app.rolagem.get(), 1);

    /* Passphrase: o cancelar, último campo, entra com a rolagem. */
    let mut app = App::novo();
    app.abrir_passfrase(
        Zeroizing::novo("frase pendente".to_string()),
        Idioma::Portuguese,
        Fonte::Automatico,
    );
    desenhar_em(&app, LARGURA, 12);
    app.mover_passfrase(-1);
    let (terminal, _) = desenhar_em(&app, LARGURA, 12);
    let tela = texto(&terminal, Rect::new(0, 0, LARGURA, 12));
    assert!(
        tela.contains("CANCELAR"),
        "o cancelar da passphrase aparece:\n{tela}"
    );
    assert!(app.rolagem.get() > 0);

    /* Importar: o cancelar, depois da grade e da passphrase, entra com a
    rolagem. */
    let mut app = App::novo();
    app.abrir_importacao();
    desenhar_em(&app, LARGURA, 14);
    app.focar_importacao(CampoImportacao::BotaoCancelar);
    let (terminal, _) = desenhar_em(&app, LARGURA, 14);
    let tela = texto(&terminal, Rect::new(0, 0, LARGURA, 14));
    assert!(
        tela.contains("CANCELAR"),
        "o cancelar em foco aparece:\n{tela}"
    );
    assert!(app.rolagem.get() > 0);
}

#[test]
fn a_legenda_de_rolagem_so_aparece_quando_ha_conteudo_escondido() {
    /* Tela inicial alta: as quatro opções cabem e o atalho de página não
    entra na legenda. */
    let app = App::novo();
    let (terminal, _) = desenhar(&app);
    let rodape = texto(&terminal, Rect::new(0, ALTURA - 2, LARGURA, 1));
    assert!(
        !rodape.contains("pgup/pgdn"),
        "sem o que rolar, o atalho fica fora:\n{rodape}"
    );

    /* A mesma tela no mínimo aceito: o bloco passa da janela e o atalho
    aparece. */
    let (terminal, _) = desenhar_em(&app, LARGURA, ui::MINIMO.1);
    let rodape = texto(&terminal, Rect::new(0, ui::MINIMO.1 - 2, LARGURA, 1));
    assert!(
        rodape.contains("[ pgup/pgdn ] rolar"),
        "com conteúdo escondido, o atalho entra:\n{rodape}"
    );

    /* Fora da tela inicial também: a janela Chave, que rola, anuncia o passo
    de página na própria legenda. */
    let mut app = App::novo();
    com_chave(&mut app);
    let (terminal, _) = desenhar(&app);
    let rodape = texto(&terminal, Rect::new(0, ALTURA - 2, LARGURA, 1));
    assert!(
        rodape.contains("[ pgup/pgdn ] rolar"),
        "a Chave rola e anuncia o atalho:\n{rodape}"
    );
    let (terminal, _) = desenhar_em(&app, LARGURA, 60);
    let rodape = texto(&terminal, Rect::new(0, 58, LARGURA, 1));
    assert!(
        !rodape.contains("pgup/pgdn"),
        "com tudo visível, o atalho sai:\n{rodape}"
    );
}

#[test]
fn a_rolagem_volta_ao_topo_quando_a_tela_muda() {
    let mut app = App::novo();
    app.abrir_sobre();
    let (_, mapa) = desenhar_em(&app, LARGURA, 12);
    assert!(mapa.acoes.iter().any(|(a, _)| *a == Acao::Rolar(1)));
    app.rolar(1000);
    let (_, mapa) = desenhar_em(&app, LARGURA, 12);
    assert!(mapa.acoes.iter().any(|(a, _)| *a == Acao::Rolar(-1)));

    app.fechar_sobre();
    desenhar_em(&app, LARGURA, 12);
    app.abrir_sobre();
    desenhar_em(&app, LARGURA, 12);
    assert_eq!(app.rolagem.get(), 0, "a tela reabre no alto");
}

#[test]
fn a_seta_do_seletor_rola_a_lista_e_leva_o_cursor() {
    let dir = pasta_temporaria("setas-lista");
    for i in 0..6 {
        fs::write(dir.join(format!("{i}.psbt")), "x").expect("arquivo");
    }
    let mut app = App::novo();
    app.inicial = false;
    app.aba = Aba::Assinar;
    app.foco_menu = Aba::Assinar.indice();
    app.seletor = Some(Seletor::novo_em(dir, IdiomaUi::Pt));
    app.entrar_na_lista();

    let (_, mapa) = desenhar_em(&app, LARGURA, 18);
    assert!(mapa.acoes.iter().any(|(a, _)| *a == Acao::Rolar(1)));
    assert_eq!(app.seletor.as_ref().expect("seletor").cursor, 0);

    app.rolar_pagina(1);
    let (_, mapa) = desenhar_em(&app, LARGURA, 18);
    let sel = app.seletor.as_ref().expect("seletor");
    assert!(sel.cursor > 0, "o cursor acompanha a janela");
    assert!(
        mapa.acoes.iter().any(|(a, _)| *a == Acao::Rolar(-1)),
        "depois de descer, o ▲ aparece"
    );
}

#[test]
fn assinar_sem_chave_avisa_e_com_chave_abre_a_lista() {
    let mut app = App::novo();
    app.ir_para(Aba::Assinar);
    let (terminal, _) = desenhar(&app);
    let corpo = texto(&terminal, conteudo());
    assert!(
        corpo.contains("[ erro ]"),
        "sem chave é impedimento, não ação"
    );
    assert!(
        corpo.contains("gere ou importe a chave"),
        "diz o que falta:\n{corpo}"
    );
    assert!(
        !corpo.contains("ESCOLHER ARQUIVO"),
        "não oferece arquivo sem chave"
    );

    com_chave(&mut app);
    app.ir_para(Aba::Assinar);
    let (terminal, mapa) = desenhar(&app);
    let corpo = texto(&terminal, conteudo());
    assert!(
        corpo.contains("ASSINAR"),
        "com chave, a aba abre com a lista de arquivos:\n{corpo}"
    );
    assert!(
        app.seletor.is_some(),
        "a lista da pasta atual abre junto com a aba"
    );
    assert!(!app.foco_na_lista(), "o foco nasce na coluna do menu");
    assert!(mapa.abas.iter().any(|(aba, _)| *aba == Aba::Assinar));
    assert!(mapa
        .acoes
        .iter()
        .any(|(a, _)| matches!(a, Acao::EntradaArquivo(_))));
}

#[test]
fn cada_botao_clicavel_esta_sobre_o_proprio_rotulo() {
    /* A regra: se o desenho devolveu o retângulo como clicável, é ali que o
    rótulo foi impresso. Sem isso, o clique acerta o vazio. */
    let mut app = App::novo();
    let (terminal, mapa) = desenhar(&app);
    assert!(!mapa.acoes.is_empty());
    for (acao, area) in &mapa.acoes {
        let esperado = match acao {
            Acao::IniciarGerar => "GERAR",
            Acao::IniciarRestaurar => "RESTAURAR",
            Acao::Sobre => "SOBRE",
            Acao::Sair => "SAIR",
            Acao::Tema => "○",
            Acao::AbrirIdiomaUi => app.idioma_ui.codigo(),
            outra => panic!("ação inesperada na tela inicial: {outra:?}"),
        };
        assert!(
            texto(&terminal, *area).contains(esperado),
            "o retângulo de {acao:?} não tem {esperado:?}"
        );
    }

    com_chave(&mut app);
    let (terminal, mapa) = desenhar(&app);
    let mut vistos = 0;
    for (acao, area) in &mapa.acoes {
        let esperado = match acao {
            Acao::Sair => "SAIR",
            Acao::Tema => "○",
            Acao::AbrirIdiomaUi => app.idioma_ui.codigo(),
            Acao::Rolar(-1) => "▲",
            Acao::Rolar(1) => "▼",
            outra => panic!("ação inesperada na tela Chave: {outra:?}"),
        };
        assert!(
            texto(&terminal, *area).contains(esperado),
            "o retângulo de {acao:?} não tem {esperado:?}"
        );
        vistos += 1;
    }
    /* Com a chave, o sair, o idioma, o tema e o ▼ da rolagem (o conteúdo não
    cabe). */
    assert_eq!(vistos, 4, "o sair, o idioma, o tema e a seta de baixo");
}

/* --------------------------------------------------- importação e PSBT */

fn vetores_psbt() -> Value {
    serde_json::from_str(include_str!("psbt-vectors.json")).expect("vetores do PSBT")
}

fn pasta_temporaria(nome: &str) -> PathBuf {
    let carimbo = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("relógio")
        .as_nanos();
    let dir =
        std::env::temp_dir().join(format!("cofre-btc-{}-{nome}-{carimbo}", std::process::id()));
    fs::create_dir_all(&dir).expect("pasta temporária");
    dir
}

fn app_com_frase(v: &Value) -> App {
    let mnemonic = v["mnemonic"].as_str().expect("frase").to_string();
    let passphrase = v["passphrase"].as_str().unwrap_or("");
    let (fingerprint, derivadas) =
        contas::derivar_frase_em(&mnemonic, passphrase, IdiomaUi::Pt).expect("derivação");
    let mut app = App::novo();
    app.guardar(
        Zeroizing::novo(mnemonic),
        Zeroizing::novo(passphrase.to_string()),
        fingerprint,
        derivadas,
    );
    app
}

#[test]
fn importar_24_palavras_mostra_os_campos_e_deriva_a_chave() {
    let v = vetores_psbt();
    let frase = v["mnemonic"].as_str().expect("frase");

    let mut app = App::novo();
    app.abrir_importacao();
    let (terminal, mapa) = desenhar(&app);
    let corpo = texto(&terminal, corpo_do_card());
    assert!(corpo.contains("IMPORTAR"), "título da tela em caixa alta");
    assert!(corpo.contains("01"), "um campo numerado por palavra");
    assert!(corpo.contains("24"), "o último campo aparece");
    assert!(corpo.contains("passphrase"), "campo da passphrase");
    assert!(
        corpo.contains("[ 0 de 24 palavras ]"),
        "o contador começa em zero"
    );
    assert!(
        !corpo.contains("[ idioma:"),
        "a legenda do idioma saiu da tela"
    );
    assert!(
        mapa.abas.is_empty(),
        "a importação é uma tela, não uma camada"
    );
    let acoes: Vec<Acao> = mapa.acoes.iter().map(|(a, _)| *a).collect();
    assert!(acoes.contains(&Acao::FocarImportacao(CampoImportacao::Palavra(0))));
    assert!(acoes.contains(&Acao::FocarImportacao(CampoImportacao::Passphrase)));
    assert!(
        !acoes.contains(&Acao::ConfirmarImportacao),
        "importar inativo com 0 palavras"
    );
    assert!(acoes.contains(&Acao::CancelarImportacao));

    /* 23 palavras não liberam o importar; a tela continua aberta. */
    let vinte_tres = frase
        .split_whitespace()
        .take(23)
        .collect::<Vec<_>>()
        .join(" ");
    app.colar_importacao(&vinte_tres);
    app.confirmar_importacao();
    assert!(app.chave.is_none(), "23 palavras não viram chave");
    assert!(app.importacao.is_some(), "a tela continua aberta");
    let (terminal, _) = desenhar(&app);
    assert!(texto(&terminal, corpo_do_card()).contains("[ 23 de 24 palavras ]"));
    app.abrir_importacao();
    app.cancelar_importacao();

    /* A frase inteira, com passphrase, deriva e vai para Chave. */
    app.abrir_importacao();
    app.colar_importacao(frase);
    for c in "TREZOR".chars() {
        app.digitar_importacao(c);
    }
    let (terminal, _) = desenhar(&app);
    let corpo = texto(&terminal, corpo_do_card());
    assert!(corpo.contains("[ 24 de 24 palavras ]"));
    assert!(corpo.contains("TREZOR"));
    app.confirmar_importacao();
    assert!(app.importacao.is_none(), "a importação fecha ao concluir");
    assert_eq!(app.aba, Aba::Chave);
    let chave = app.chave.as_ref().expect("chave importada");
    assert_eq!(chave.passphrase.as_str(), "TREZOR");
    let (esperado, _) =
        contas::derivar_frase_em(frase, "TREZOR", IdiomaUi::Pt).expect("derivação de conferência");
    assert_eq!(
        chave.fingerprint, esperado,
        "a passphrase entra na derivação"
    );
    let (terminal, _) = desenhar(&app);
    let corpo = texto(&terminal, conteudo());
    assert!(corpo.contains("## mnemonic"), "a frase importada aparece");
    assert!(corpo.contains("## entropia"), "e a entropia dela também");
}

#[test]
fn a_24a_palavra_avisa_quando_as_23_primeiras_faltam() {
    let mut app = App::novo();
    app.abrir_importacao();
    let frase = frase_valida();
    let mut palavras: Vec<&str> = frase.split_whitespace().collect();
    palavras[22] = "ar";
    app.colar_importacao(&palavras[..23].join(" "));
    let (terminal, _) = desenhar(&app);
    let corpo = texto(&terminal, corpo_do_card());
    assert!(
        corpo.contains("[ complete as 23 primeiras palavras ]"),
        "aviso no lugar da lista vazia: {corpo}"
    );
}

#[test]
fn a_24a_palavra_avisa_quando_as_23_nao_fecham_numa_lista() {
    let mut app = App::novo();
    app.abrir_importacao();
    {
        let imp = app.importacao.as_mut().expect("aberta");
        for p in imp.palavras.iter_mut().take(22) {
            *p = "abandon".to_string();
        }
        imp.palavras[22] = "abacate".to_string();
        imp.campo = CampoImportacao::Palavra(23);
        imp.atualizar_sugestoes();
    }
    let (terminal, _) = desenhar(&app);
    let corpo = texto(&terminal, corpo_do_card());
    assert!(
        corpo.contains("[ as 23 não fecham numa lista ]"),
        "aviso próprio para listas misturadas: {corpo}"
    );
    assert!(
        !corpo.contains("[ complete as 23 primeiras palavras ]"),
        "não pede para completar o que já está completo: {corpo}"
    );
}

#[test]
fn o_recado_longo_ocupa_duas_linhas_em_vez_de_truncar() {
    let v = vetores_psbt();
    let caso = v["casos"]["p2wpkh"].clone();
    let mut app = app_com_frase(&v);
    let dir = pasta_temporaria("recado-longo");
    let arquivo = dir.join("teste.psbt");
    fs::write(&arquivo, caso["psbt"].as_str().expect("psbt")).expect("arquivo");
    app.abrir_psbt(&arquivo).expect("análise");
    let inicio = "falha ao assinar o psbt com a chave da sessão; ";
    let fim = "detalhe-final-987654";
    app.aviso = Some(format!("{}{fim}", inicio.repeat(2)));
    let (terminal, _) = desenhar(&app);
    let corpo = texto(&terminal, conteudo());
    assert!(corpo.contains("[ erro ]"), "marcador do recado: {corpo}");
    assert!(
        corpo.contains(fim),
        "o fim da mensagem longa não some em duas linhas: {corpo}"
    );
    fs::remove_dir_all(dir).expect("limpeza");
}

#[test]
fn a_revisao_nao_desenha_acoes_fora_da_area_em_janela_baixa() {
    let v = vetores_psbt();
    let caso = v["casos"]["p2wpkh"].clone();
    let mut app = app_com_frase(&v);
    let dir = pasta_temporaria("revisao-baixa");
    let arquivo = dir.join("teste.psbt");
    fs::write(&arquivo, caso["psbt"].as_str().expect("psbt")).expect("arquivo");
    app.abrir_psbt(&arquivo).expect("análise");

    for (largura, altura) in [(ui::MINIMO.0, ui::MINIMO.1), (40, 12)] {
        let (terminal, mapa) = desenhar_em(&app, largura, altura);
        let tela = texto(&terminal, Rect::new(0, 0, largura, altura));
        /* A régua `=` do título fica intacta: nenhum botão a sobrescreve. */
        let regua = texto(
            &terminal,
            Rect::new(
                ui::LARGURA_MENU + ui::RESPIRO_H,
                3,
                largura - ui::LARGURA_MENU - 2 * ui::RESPIRO_H,
                1,
            ),
        );
        assert!(
            regua.chars().all(|c| c == '='),
            "régua do título intacta em {largura}x{altura}: {tela}"
        );
        /* Nenhuma ação da revisão escapa da área (topo do corpo em y=5). */
        for (acao, r) in &mapa.acoes {
            if matches!(acao, Acao::AssinarPsbt | Acao::CancelarAnalise) {
                assert!(
                    r.y >= 5 && r.y + r.height <= altura - 4,
                    "{acao:?} fora da área em {largura}x{altura}: {tela}"
                );
            }
        }
    }
    fs::remove_dir_all(dir).expect("limpeza");
}

#[test]
fn assinar_exige_rolar_a_revisao_ate_o_fim() {
    let v = vetores_psbt();
    let caso = v["casos"]["com_troco"].clone();
    let mut app = app_com_frase(&v);
    let dir = pasta_temporaria("revisao-rolar-fim");
    let arquivo = dir.join("teste.psbt");
    fs::write(&arquivo, caso["psbt"].as_str().expect("psbt")).expect("arquivo");
    app.abrir_psbt(&arquivo).expect("análise do PSBT");

    /* Sem o primeiro desenho, rolagem_max ainda não foi medido: o portão
    falha fechado, mesmo com rolagem e máximo zerados. */
    let erro = app
        .acionar_assinatura()
        .expect_err("não assina antes de o desenho medir a revisão");
    assert!(
        erro.contains("role até o fim"),
        "motivo do bloqueio antes do desenho: {erro}"
    );
    assert!(
        !app.confirmar_assinatura,
        "não arma a confirmação antes de medir"
    );
    let erro = app
        .assinar_psbt()
        .expect_err("o caminho direto também espera a medição");
    assert!(
        erro.contains("role até o fim"),
        "motivo do bloqueio direto antes do desenho: {erro}"
    );

    /* Janela baixa: o conteúdo da revisão passa da altura e a taxa fica
    escondida até rolar. */
    let (terminal, mapa) = desenhar_em(&app, 80, 16);
    assert!(app.rolagem_max.get() > 0, "a revisão precisa rolar");
    assert!(
        !mapa.acoes.iter().any(|(a, _)| *a == Acao::AssinarPsbt),
        "o botão ASSINAR não responde antes do fim da revisão"
    );
    let corpo = texto(&terminal, Rect::new(0, 0, 80, 16));
    assert!(
        corpo.contains("role até o fim"),
        "a tela explica por que a assinatura está bloqueada: {corpo}"
    );
    let erro = app.acionar_assinatura().expect_err("não assina sem rolar");
    assert!(
        erro.contains("role até o fim"),
        "motivo do bloqueio: {erro}"
    );
    assert!(!app.confirmar_assinatura, "não arma a confirmação");
    let erro = app
        .assinar_psbt()
        .expect_err("o caminho direto também exige a revisão até o fim");
    assert!(
        erro.contains("role até o fim"),
        "motivo do bloqueio direto: {erro}"
    );

    /* No fim da rolagem a taxa aparece e o botão volta a responder. */
    app.rolar(i32::MAX);
    let (terminal, mapa) = desenhar_em(&app, 80, 16);
    let corpo = texto(&terminal, Rect::new(0, 0, 80, 16));
    assert!(
        corpo.contains("taxa"),
        "a taxa entra no fim da rolagem: {corpo}"
    );
    assert!(
        mapa.acoes.iter().any(|(a, _)| *a == Acao::AssinarPsbt),
        "no fim da revisão o botão ASSINAR responde"
    );
    app.acionar_assinatura().expect("arma a confirmação");
    assert!(app.confirmar_assinatura);
    /* Sair do fim depois de armar desarma a confirmação. */
    app.rolar(-1);
    assert!(
        !app.confirmar_assinatura,
        "rolar para cima depois de armar desarma a confirmação"
    );
    app.rolar(i32::MAX);
    app.acionar_assinatura().expect("arma de novo");
    assert!(app.confirmar_assinatura);
    app.mover_foco_revisao(1);
    app.mover_foco_revisao(-1);
    app.acionar_assinatura().expect("arma de novo");
    app.definir_assinatura_armada_em(Some(Instant::now() - Duration::from_millis(301)));
    app.ativar_foco_revisao();
    assert!(app.assinado.is_some(), "no fim da revisão a assinatura sai");
    fs::remove_dir_all(dir).expect("limpeza");
}

#[test]
fn revisao_que_cabe_inteira_libera_a_assinatura_sem_rolar() {
    let v = vetores_psbt();
    let caso = v["casos"]["p2wpkh"].clone();
    let mut app = app_com_frase(&v);
    let dir = pasta_temporaria("revisao-cabe-inteira");
    let arquivo = dir.join("teste.psbt");
    fs::write(&arquivo, caso["psbt"].as_str().expect("psbt")).expect("arquivo");
    app.abrir_psbt(&arquivo).expect("análise do PSBT");

    /* Janela alta: o conteúdo todo cabe e rolagem_max fica zero. */
    let (_terminal, mapa) = desenhar_em(&app, 100, 50);
    assert_eq!(app.rolagem_max.get(), 0, "a revisão cabe inteira");
    assert!(
        mapa.acoes.iter().any(|(a, _)| *a == Acao::AssinarPsbt),
        "o botão ASSINAR responde de imediato"
    );
    app.acionar_assinatura().expect("arma a confirmação");
    assert!(app.confirmar_assinatura);
    app.definir_assinatura_armada_em(Some(Instant::now() - Duration::from_millis(301)));
    app.ativar_foco_revisao();
    assert!(
        app.assinado.is_some(),
        "assina sem rolar quando a revisão cabe inteira"
    );
    fs::remove_dir_all(dir).expect("limpeza");
}

#[test]
fn o_painel_de_sugestoes_aparece_sem_nada_digitado() {
    let mut app = App::novo();
    app.abrir_importacao();
    let (terminal, mapa) = desenhar(&app);
    let corpo = texto(&terminal, corpo_do_card());
    assert!(
        corpo.contains("abandon"),
        "a lista do inglês já está visível"
    );
    assert!(
        mapa.acoes
            .iter()
            .any(|(a, _)| matches!(a, Acao::EscolherSugestao(_))),
        "as sugestões são clicáveis sem digitar"
    );
}

#[test]
fn o_autocompletar_segue_o_idioma_das_palavras_anteriores() {
    let mut app = App::novo();
    app.abrir_importacao();
    /* Primeira palavra: as dez listas respondem. */
    app.digitar_importacao('a');
    app.digitar_importacao('b');
    let imp = app.importacao.as_ref().expect("importação");
    assert!(
        imp.sugestoes.contains(&"abandon"),
        "o inglês entra na primeira palavra"
    );
    assert!(
        imp.sugestoes.contains(&"abacate"),
        "o português entra na primeira palavra"
    );
    let (terminal, mapa) = desenhar(&app);
    assert!(
        mapa.acoes
            .iter()
            .any(|(a, _)| matches!(a, Acao::EscolherSugestao(_))),
        "as sugestões são clicáveis"
    );
    assert!(!texto(&terminal, corpo_do_card()).contains("[ idioma:"));

    /* "abacate" só existe no português: o campo seguinte consulta só ele. */
    app.colar_importacao("abacate");
    app.digitar_importacao('a');
    app.digitar_importacao('b');
    let imp = app.importacao.as_ref().expect("importação");
    assert_eq!(imp.listas_anteriores(1), vec![Idioma::Portuguese]);
    assert!(!imp.sugestoes.is_empty());
    assert!(
        imp.sugestoes
            .iter()
            .all(|p| Idioma::Portuguese.posicao(p).is_some()),
        "nenhuma sugestão de fora do português"
    );
    let (terminal, _) = desenhar(&app);
    assert!(!texto(&terminal, corpo_do_card()).contains("[ idioma:"));
}

#[test]
fn a_grade_numerada_desce_em_colunas_e_fica_centralizada() {
    let mut app = App::novo();
    app.abrir_importacao();
    let (terminal, mapa) = desenhar(&app);
    let corpo = texto(&terminal, corpo_do_card());
    let linhas: Vec<&str> = corpo.lines().collect();
    let topo = linhas
        .iter()
        .position(|l| l.contains("► 01"))
        .expect("o primeiro campo aparece");

    /* A numeração desce: 1..8 na primeira coluna, 9..16 na segunda, 17..24 na
    terceira, em vez de 1 2 3 na horizontal. */
    assert!(linhas[topo].contains("09"), "9 abre a segunda coluna");
    assert!(linhas[topo].contains("17"), "17 abre a terceira coluna");
    assert!(linhas[topo + 7].contains("08"), "8 fecha a primeira coluna");
    assert!(linhas[topo + 7].contains("16"), "16 fecha a segunda coluna");
    assert!(
        linhas[topo + 7].contains("24"),
        "24 fecha a terceira coluna"
    );

    /* Os retângulos clicáveis dizem onde cada campo está: as três colunas
    partem do mesmo topo, descem uma linha por palavra e o bloco tem as
    mesmas margens dos dois lados. */
    let campo = |i: usize| {
        mapa.acoes
            .iter()
            .find_map(|(a, r)| match a {
                Acao::FocarImportacao(CampoImportacao::Palavra(n)) if *n == i => Some(*r),
                _ => None,
            })
            .expect("campo clicável")
    };
    let (c0, c1, c8, c16) = (campo(0), campo(1), campo(8), campo(16));
    assert_eq!(c0.y, c8.y, "9 começa no topo da segunda coluna");
    assert_eq!(c8.y, c16.y, "17 começa no topo da terceira coluna");
    assert_eq!(c1.y, c0.y + 1, "2 desce na primeira coluna");
    assert_eq!(c8.x - c0.x, c16.x - c8.x, "as colunas têm o mesmo passo");
    let area = corpo_do_card();
    let esquerda = c0.x - area.x;
    let direita = area.x + area.width - (c16.x + c16.width);
    assert!(
        esquerda.abs_diff(direita) <= 1,
        "grade centralizada: {esquerda} à esquerda, {direita} à direita"
    );
}

#[test]
fn a_passphrase_e_o_contador_ficam_centralizados_em_sequencia() {
    let mut app = App::novo();
    app.abrir_importacao();
    let (terminal, _) = desenhar(&app);
    let corpo = texto(&terminal, corpo_do_card());
    let linhas: Vec<&str> = corpo.lines().collect();
    let pos = |alvo: &str| {
        linhas
            .iter()
            .position(|l| l.contains(alvo))
            .unwrap_or_else(|| panic!("legenda ausente: {alvo}"))
    };

    /* Rótulo a uma linha da grade; valor na linha de baixo; contador depois. */
    let senha = pos("passphrase");
    let valor = pos("[ vazia ]");
    let contador = pos("[ 0 de 24 palavras ]");
    assert!(
        linhas[senha - 1].trim().is_empty(),
        "linha em branco depois da grade"
    );
    assert_eq!(valor, senha + 1, "o valor fica na linha de baixo");
    assert!(
        linhas[valor + 1].trim().is_empty(),
        "linha em branco antes da legenda"
    );
    assert_eq!(
        contador,
        valor + 2,
        "o contador vem depois da linha em branco"
    );
    assert!(
        !linhas[senha].contains("[ vazia ]"),
        "o valor não fica ao lado do rótulo"
    );
    assert!(
        !corpo.contains("[ idioma:"),
        "a legenda do idioma saiu da tela"
    );
    assert!(
        !corpo.contains("[ digite para ver sugestões ]"),
        "a legenda de ajuda saiu da tela"
    );

    /* Margens iguais dos dois lados: centralizado. */
    for alvo in ["passphrase", "[ vazia ]", "[ 0 de 24 palavras ]"] {
        let linha = linhas[pos(alvo)];
        let esquerda = linha.len() - linha.trim_start().len();
        let direita = linha.len() - linha.trim_end().len();
        assert!(
            esquerda.abs_diff(direita) <= 1,
            "{alvo} centralizado: {esquerda} à esquerda, {direita} à direita"
        );
    }
}

#[test]
fn o_bloco_fica_centralizado_verticalmente_em_terminal_alto() {
    let mut app = App::novo();
    app.abrir_importacao();
    let (terminal, mapa) = desenhar_em(&app, 100, 50);
    let buf = terminal.backend().buffer();
    let simbolo = |x: u16, y: u16| {
        buf.cell(Position::new(x, y))
            .map(|c| c.symbol())
            .unwrap_or(" ")
    };

    let regua = (0..50u16)
        .find(|y| (0..100u16).filter(|x| simbolo(*x, *y) == "=").count() > 50)
        .expect("régua do título");
    let marca = (0..50u16)
        .find(|y| (0..100u16).any(|x| simbolo(x, *y) == "♠"))
        .expect("marca d'água");

    let campo = mapa
        .acoes
        .iter()
        .find_map(|(a, r)| match a {
            Acao::FocarImportacao(CampoImportacao::Palavra(0)) => Some(*r),
            _ => None,
        })
        .expect("campo 0");
    /* O último elemento do bloco é o botão cancelar, abaixo do importar. */
    let botao = mapa
        .acoes
        .iter()
        .find_map(|(a, r)| match a {
            Acao::CancelarImportacao => Some(*r),
            _ => None,
        })
        .expect("botão cancelar");

    let acima = campo.y - (regua + 1);
    let abaixo = marca - botao.y - 1;
    assert!(
        acima.abs_diff(abaixo) <= 1,
        "bloco centralizado: {acima} linhas acima, {abaixo} abaixo"
    );
    assert!(acima >= 5, "em terminal alto há respiro de verdade");
}

#[test]
fn botoes_da_importacao_ficam_um_abaixo_do_outro_sem_atalho() {
    let mut app = App::novo();
    app.abrir_importacao();
    app.colar_importacao(&frase_valida());
    let (terminal, mapa) = desenhar(&app);
    let alvo = |acao: Acao| {
        mapa.acoes
            .iter()
            .find_map(|(a, r)| (*a == acao).then_some(*r))
            .expect("ação clicável")
    };
    let importar = alvo(Acao::ConfirmarImportacao);
    let cancelar = alvo(Acao::CancelarImportacao);

    assert_eq!(cancelar.x, importar.x, "mesma coluna");
    assert_eq!(cancelar.y, importar.y + 1, "um abaixo do outro");
    assert!(texto(&terminal, importar).contains("IMPORTAR"));
    assert!(texto(&terminal, cancelar).contains("CANCELAR"));
    assert!(
        !texto(&terminal, importar).contains("enter"),
        "sem o atalho ao lado do botão"
    );
    assert!(
        !texto(&terminal, cancelar).contains("esc"),
        "sem o atalho ao lado do botão"
    );
}

#[test]
fn botoes_da_importacao_ficam_centralizados_e_no_foco_das_setas() {
    let mut app = App::novo();
    app.abrir_importacao();
    app.colar_importacao(&frase_valida());
    let (_, mapa) = desenhar(&app);
    let alvo = |acao: Acao| {
        mapa.acoes
            .iter()
            .find_map(|(a, r)| (*a == acao).then_some(*r))
            .expect("ação clicável")
    };
    let importar = alvo(Acao::ConfirmarImportacao);
    let cancelar = alvo(Acao::CancelarImportacao);
    assert_eq!(
        importar.x + importar.width / 2,
        LARGURA / 2,
        "IMPORTAR centralizado"
    );
    assert_eq!(
        cancelar.x + cancelar.width / 2,
        LARGURA / 2,
        "CANCELAR centralizado"
    );
    assert_eq!(cancelar.y, importar.y + 1, "um abaixo do outro");

    /* Ao chegar pelos botões, o ► marca o item selecionado. */
    app.focar_importacao(CampoImportacao::BotaoImportar);
    let (terminal, _) = desenhar(&app);
    let linha = texto(&terminal, Rect::new(0, importar.y, LARGURA, 1));
    assert!(linha.contains("►"), "o foco aparece: {linha:?}");
    assert!(linha.contains("IMPORTAR"));
}

#[test]
fn o_importar_fica_inativo_ate_a_frase_ficar_completa() {
    let mut app = App::novo();
    app.claro = false;
    app.abrir_importacao();
    let t = tema::escuro();
    let (terminal, mapa) = desenhar(&app);
    let cancelar = mapa
        .acoes
        .iter()
        .find_map(|(a, r)| (*a == Acao::CancelarImportacao).then_some(*r))
        .expect("cancelar sempre ativo");
    assert!(
        !mapa
            .acoes
            .iter()
            .any(|(a, _)| *a == Acao::ConfirmarImportacao),
        "inativo não entra no mapa de cliques"
    );

    /* O rótulo inativo aparece em --dim, na linha acima do cancelar. */
    let linha_y = cancelar.y - 1;
    let linha = texto(&terminal, Rect::new(0, linha_y, LARGURA, 1));
    let x = linha.find("IMPORTAR").expect("rótulo visível") as u16;
    assert_eq!(
        cor_da_celula(&terminal, Position::new(x, linha_y)),
        t.dim,
        "inativo em --dim"
    );

    /* Com o mnemônico completo, o botão fica ativo e clicável. */
    app.colar_importacao(&frase_valida());
    let (terminal, mapa) = desenhar(&app);
    let importar = mapa
        .acoes
        .iter()
        .find_map(|(a, r)| (*a == Acao::ConfirmarImportacao).then_some(*r))
        .expect("ativo entra no mapa");
    assert_eq!(
        cor_da_celula(&terminal, Position::new(importar.x, importar.y)),
        t.accent,
        "ativo em --accent"
    );
}

#[test]
fn o_foco_na_passphrase_nao_move_o_texto() {
    let mut app = App::novo();
    app.abrir_importacao();
    app.colar_importacao(&frase_valida());
    for c in "TREZOR".chars() {
        app.digitar_importacao(c);
    }

    /* Coluna em caracteres (o `►` ocupa 3 bytes em UTF-8). */
    fn coluna(linha: &str, alvo: &str) -> usize {
        let byte = linha.find(alvo).expect("alvo na linha");
        linha[..byte].chars().count()
    }

    /* Sem foco: rótulo e valor já estão na posição final. */
    app.focar_importacao(CampoImportacao::Palavra(0));
    let (terminal, _) = desenhar(&app);
    let corpo = texto(&terminal, corpo_do_card());
    let linhas: Vec<&str> = corpo.lines().collect();
    let linha_rotulo = linhas
        .iter()
        .find(|l| l.contains("passphrase"))
        .expect("rótulo");
    let x_rotulo = coluna(linha_rotulo, "passphrase");
    let linha_valor = linhas.iter().find(|l| l.contains("TREZOR")).expect("valor");
    let x_valor = coluna(linha_valor, "TREZOR");
    assert!(!linha_valor.contains("TREZOR_"), "sem cursor fora do foco");

    /* Com foco: o ► e o cursor aparecem, mas o texto não anda. */
    app.focar_importacao(CampoImportacao::Passphrase);
    let (terminal, _) = desenhar(&app);
    let corpo = texto(&terminal, corpo_do_card());
    let linhas: Vec<&str> = corpo.lines().collect();
    let linha_rotulo = linhas
        .iter()
        .find(|l| l.contains("passphrase"))
        .expect("rótulo");
    assert_eq!(
        coluna(linha_rotulo, "passphrase"),
        x_rotulo,
        "o rótulo fica fixo"
    );
    let linha_valor = linhas.iter().find(|l| l.contains("TREZOR")).expect("valor");
    assert_eq!(coluna(linha_valor, "TREZOR"), x_valor, "o valor fica fixo");
    assert!(linha_valor.contains("TREZOR_"), "cursor depois do valor");
}

#[test]
fn o_valor_da_passphrase_fica_abaixo_e_usa_a_cor_das_palavras() {
    let mut app = App::novo();
    app.claro = false;
    app.abrir_importacao();
    app.colar_importacao(&frase_valida());
    for c in "TREZOR".chars() {
        app.digitar_importacao(c);
    }
    let (terminal, mapa) = desenhar(&app);
    let t = tema::escuro();

    let retangulo = |alvo: Acao| {
        mapa.acoes
            .iter()
            .find_map(|(a, r)| (*a == alvo).then_some(*r))
            .expect("alvo clicável")
    };
    let rotulo = retangulo(Acao::FocarImportacao(CampoImportacao::Passphrase));
    let linha_rotulo = texto(&terminal, rotulo);
    assert!(linha_rotulo.contains("passphrase"));
    assert!(
        !linha_rotulo.contains("TREZOR"),
        "o valor não fica ao lado do rótulo"
    );

    let valor = Rect::new(rotulo.x, rotulo.y + 1, rotulo.width, 1);
    let linha_valor = texto(&terminal, valor);
    assert!(linha_valor.contains("TREZOR_"), "valor na linha de baixo");
    let desloc = linha_valor.len() - linha_valor.trim_start().len();
    let cor_valor = cor_da_celula(&terminal, Position::new(valor.x + desloc as u16, valor.y));

    /* Mesma cor do texto das palavras da grade. */
    let primeiro = retangulo(Acao::FocarImportacao(CampoImportacao::Palavra(0)));
    let cor_palavra = cor_da_celula(&terminal, Position::new(primeiro.x + 5, primeiro.y));
    assert_eq!(cor_valor, cor_palavra, "valor = cor das palavras da lista");
    assert_ne!(cor_valor, t.accent, "o valor não é a cor dos botões");
}

#[test]
fn numeros_e_passphrase_usam_a_cor_das_acoes() {
    let mut app = App::novo();
    app.claro = false;
    app.abrir_importacao();
    let (terminal, mapa) = desenhar(&app);
    let t = tema::escuro();

    let campo = |i: usize| {
        mapa.acoes
            .iter()
            .find_map(|(a, r)| match a {
                Acao::FocarImportacao(CampoImportacao::Palavra(n)) if *n == i => Some(*r),
                _ => None,
            })
            .expect("campo clicável")
    };
    /* Célula: ► 01 — com o campo em foco, o ►, o espaço dele e o número
    ficam em --support, como nos demais itens selecionáveis. */
    let primeiro = campo(0);
    assert_eq!(
        cor_da_celula(&terminal, Position::new(primeiro.x, primeiro.y)),
        t.support,
        "o ► do foco"
    );
    assert_eq!(
        cor_da_celula(&terminal, Position::new(primeiro.x + 1, primeiro.y)),
        t.support,
        "o espaço entre o ► e o número"
    );
    assert_eq!(
        cor_da_celula(&terminal, Position::new(primeiro.x + 2, primeiro.y)),
        t.support,
        "número em foco"
    );
    assert_eq!(
        cor_da_celula(&terminal, Position::new(primeiro.x + 3, primeiro.y)),
        t.support,
        "número em foco"
    );
    let segundo = campo(1);
    assert_eq!(
        cor_da_celula(&terminal, Position::new(segundo.x + 2, segundo.y)),
        t.accent,
        "número sem foco também é --accent"
    );

    /* A mesma cor do botão ativo (cancelar). */
    let botao = |alvo: Acao| {
        mapa.acoes
            .iter()
            .find(|(a, _)| *a == alvo)
            .map(|(_, r)| *r)
            .expect("ação clicável")
    };
    let cancelar = botao(Acao::CancelarImportacao);
    assert_eq!(
        cor_da_celula(&terminal, Position::new(cancelar.x, cancelar.y)),
        t.accent,
        "rótulo de {:?}",
        Acao::CancelarImportacao
    );

    /* O rótulo da passphrase (e o valor digitado) seguem os botões; com o
    campo em foco, o rótulo vai para --support. */
    let senha = botao(Acao::FocarImportacao(CampoImportacao::Passphrase));
    let linha = texto(&terminal, senha);
    let desloc = linha.len() - linha.trim_start().len();
    assert_eq!(
        cor_da_celula(&terminal, Position::new(senha.x + desloc as u16, senha.y)),
        t.accent,
        "rótulo da passphrase sem foco"
    );
    app.colar_importacao(&frase_valida());
    app.focar_importacao(CampoImportacao::Passphrase);
    let (terminal, mapa) = desenhar(&app);
    let senha = mapa
        .acoes
        .iter()
        .find_map(|(a, r)| (*a == Acao::FocarImportacao(CampoImportacao::Passphrase)).then_some(*r))
        .expect("ação clicável");
    let linha = texto(&terminal, senha);
    let byte = linha.find("passphrase").expect("rótulo da passphrase");
    let desloc = linha[..byte].chars().count();
    assert_eq!(
        cor_da_celula(&terminal, Position::new(senha.x + desloc as u16, senha.y)),
        t.support,
        "rótulo da passphrase em foco"
    );
}

#[test]
fn o_seletor_lista_pastas_e_arquivos_e_volta() {
    let dir = pasta_temporaria("seletor");
    fs::create_dir_all(dir.join("sub")).expect("subpasta");
    fs::write(dir.join("a.psbt"), "x").expect("arquivo");

    let mut app = App::novo();
    app.inicial = false;
    app.aba = Aba::Assinar;
    app.foco_menu = Aba::Assinar.indice();
    app.seletor = Some(Seletor::novo_em(dir.clone(), IdiomaUi::Pt));
    let (terminal, mapa) = desenhar(&app);
    let corpo = texto(&terminal, conteudo());
    assert!(corpo.contains("ASSINAR"), "a lista mora na aba Assinar");
    assert!(corpo.contains(".."), "voltar para a pasta de cima");
    assert!(corpo.contains("sub/"), "pasta marcada com barra");
    assert!(corpo.contains("a.psbt"), "arquivo listado");
    assert!(
        !corpo.contains("VOLTAR"),
        "sem o foco na lista, não há o que voltar"
    );
    assert!(!mapa.abas.is_empty(), "o menu continua respondendo");
    assert!(mapa
        .acoes
        .iter()
        .any(|(a, _)| matches!(a, Acao::EntradaArquivo(_))));
    assert!(
        !mapa.acoes.iter().any(|(a, _)| *a == Acao::SairDaLista),
        "o voltar só entra com o foco na lista"
    );

    app.entrar_na_lista();
    app.mover_seletor(1);
    let (terminal, mapa) = desenhar(&app);
    let (_, area_assinar) = mapa.abas[2];
    assert!(
        texto(&terminal, area_assinar).contains('►'),
        "a lista em foco mantém o ► na aba Assinar"
    );
    let foco = mapa
        .acoes
        .iter()
        .find_map(|(a, r)| match a {
            Acao::EntradaArquivo(1) => Some(*r),
            _ => None,
        })
        .expect("segunda entrada");
    assert!(
        texto(&terminal, foco).contains('►'),
        "o foco aparece na linha"
    );
    let sem_foco = mapa
        .acoes
        .iter()
        .find_map(|(a, r)| match a {
            Acao::EntradaArquivo(0) => Some(*r),
            _ => None,
        })
        .expect("primeira entrada");
    assert!(
        !texto(&terminal, sem_foco).contains('►'),
        "só uma linha tem o marcador"
    );
    assert!(
        mapa.acoes.iter().any(|(a, _)| *a == Acao::SairDaLista),
        "o voltar entra com o foco na lista"
    );
    let voltar = mapa
        .acoes
        .iter()
        .find_map(|(a, r)| (*a == Acao::SairDaLista).then_some(*r))
        .expect("alvo do voltar");
    assert!(
        texto(&terminal, voltar).contains("VOLTAR"),
        "o alvo do voltar cobre o próprio rótulo"
    );

    app.sair_da_lista();
    assert!(!app.foco_na_lista(), "← ou Esc devolvem o foco ao menu");
    assert!(app.seletor.is_some(), "sem revisão por baixo, a lista fica");
    fs::remove_dir_all(dir).expect("limpeza");
}

#[test]
fn revisar_e_assinar_grava_assinado_na_pasta_do_original() {
    let v = vetores_psbt();
    let caso = v["casos"]["p2wpkh"].clone();
    let mut app = app_com_frase(&v);
    let dir = pasta_temporaria("psbt");
    let arquivo = dir.join("teste.psbt");
    fs::write(&arquivo, caso["psbt"].as_str().expect("psbt")).expect("arquivo");

    app.abrir_psbt(&arquivo).expect("análise do PSBT");
    let (terminal, mapa) = desenhar(&app);
    let corpo = texto(&terminal, conteudo());
    assert!(corpo.contains("ASSINAR"), "título da tela");
    assert!(corpo.contains("teste.psbt"), "o arquivo importado aparece");
    assert!(
        corpo.contains(&arquivo.display().to_string()),
        "o resumo mostra o caminho completo do arquivo"
    );
    assert!(corpo.contains("saída"), "a saída é revisada");
    assert!(corpo.contains("[ externo ]"), "destino externo marcado");
    assert!(
        posicao_de(&terminal, conteudo(), "[ externo ]").is_some(),
        "a legenda externa fica na linha da saída"
    );
    assert!(corpo.contains("taxa"), "taxa revisada");
    assert!(!corpo.contains("vsize"), "vsize não está dentro do PSBT");
    assert!(
        !corpo.contains("sat/vB"),
        "taxa por vB não está dentro do PSBT"
    );
    assert!(
        corpo.contains("sequência"),
        "a sequência autorizada aparece"
    );
    assert!(
        mapa.acoes.iter().any(|(a, _)| *a == Acao::AssinarPsbt),
        "a revisão tem alvo de clique para assinar"
    );
    assert!(
        mapa.acoes.iter().any(|(a, _)| *a == Acao::CancelarAnalise),
        "a revisão tem alvo de clique para cancelar"
    );
    assert!(
        tudo(&terminal).contains("[ esc ] cancelar"),
        "o Esc descarta o carregamento e devolve a lista"
    );
    let (_, area_assinar) = mapa.abas[2];
    assert!(
        texto(&terminal, area_assinar).contains('►'),
        "o resumo do PSBT mantém o ► na aba Assinar"
    );
    assert!(
        !corpo.contains("txid"),
        "o resumo sem assinatura não exibe o txid estimado"
    );

    app.assinar_psbt().expect("assinatura");
    let assinado_em = app.assinado_em.as_ref().expect("caminho do assinado");
    assert_eq!(
        assinado_em.file_name().and_then(|n| n.to_str()),
        Some("assinado-teste.psbt")
    );
    let gravado = fs::read_to_string(assinado_em).expect("arquivo assinado");
    assert_eq!(
        gravado.trim(),
        caso["assinado"]["psbtBase64"]
            .as_str()
            .expect("base64 do vetor"),
        "o arquivo gravado é o PSBT assinado do vetor"
    );

    let (terminal, mapa) = desenhar(&app);
    let corpo = texto(&terminal, conteudo());
    assert!(corpo.contains("[ ok ]"), "estado de sucesso");
    assert!(corpo.contains("PSBT assinado"), "diz o que aconteceu");
    assert!(corpo.contains("assinado-teste.psbt"), "mostra onde gravou");
    assert!(corpo.contains("txid"), "a confirmação mostra o txid final");
    assert!(
        !corpo.contains("taxa"),
        "a confirmação não repete a taxa já revisada antes de assinar"
    );
    let voltar = mapa
        .acoes
        .iter()
        .find_map(|(a, r)| (*a == Acao::CancelarAnalise).then_some(*r))
        .expect("a tela do assinado tem o botão voltar");
    assert!(
        texto(&terminal, voltar).contains("VOLTAR"),
        "o botão voltar da confirmação"
    );
    assert!(
        texto(&terminal, voltar).contains('►'),
        "o botão voltar é o item em foco"
    );
    let ok = posicao_de(&terminal, conteudo(), "[ ok ]").expect("recado ok no rodapé da tela");
    assert!(
        ok.y > voltar.y,
        "o recado de sucesso fica no fim, abaixo do voltar"
    );
    assert_eq!(
        cor_da_celula(&terminal, ok),
        app.tema().success,
        "o recado ok usa o verde de sucesso, não o de item em vigor"
    );
    assert!(
        !mapa.acoes.iter().any(|(a, _)| !matches!(
            a,
            Acao::Tema | Acao::AbrirIdiomaUi | Acao::Sair | Acao::Rolar(_) | Acao::CancelarAnalise
        )),
        "a tela do assinado só tem o botão voltar"
    );
    assert!(
        !mapa.acoes.iter().any(|(a, _)| *a == Acao::AssinarPsbt),
        "não assina duas vezes"
    );
    /* Depois de assinar, a legenda é a de voltar: nada mais a cancelar. */
    assert!(
        tudo(&terminal).contains("[ esc ] voltar"),
        "a revisão de confirmação pede `[ esc ] voltar`"
    );
    assert!(
        !tudo(&terminal).contains("[ esc ] cancelar"),
        "o assinado não fala mais em cancelar"
    );
    let (_, area_assinar) = mapa.abas[2];
    assert!(
        texto(&terminal, area_assinar).contains('►'),
        "a confirmação do assinado mantém o ► na aba Assinar"
    );
    fs::remove_dir_all(dir).expect("limpeza");
}

#[test]
fn a_revisao_lista_as_entradas_e_marca_o_que_entra_e_o_que_sai() {
    let v = vetores_psbt();
    /* O caso com troco: entrada, pagamento, troco e taxa na mesma revisão. */
    let caso = v["casos"]["com_troco"].clone();
    let mut app = app_com_frase(&v);
    /* O tema do arranque vem do ambiente; o teste fixa o escuro com cor. */
    app.sem_cor = false;
    app.claro = false;
    let dir = pasta_temporaria("psbt-entradas");
    let arquivo = dir.join("teste.psbt");
    fs::write(&arquivo, caso["psbt"].as_str().expect("psbt")).expect("arquivo");
    app.abrir_psbt(&arquivo).expect("análise do PSBT");

    let (terminal, _) = desenhar(&app);
    let corpo = texto(&terminal, conteudo());
    let t = tema::escuro();
    let linhas: Vec<&str> = corpo.lines().collect();

    /* A entrada entra na revisão: valor que entra e endereço, sem o BIP. */
    let entrada = linhas
        .iter()
        .position(|l| l.trim_start().starts_with("entrada"))
        .unwrap_or_else(|| panic!("a entrada aparece na revisão:\n{corpo}"));
    assert!(
        !corpo.contains("bip"),
        "a entrada aparece sem a legenda do BIP:\n{corpo}"
    );
    assert!(
        corpo.contains("+0.00200000"),
        "o valor que entra leva `+`:\n{corpo}"
    );
    assert!(
        !corpo.contains(" sat ") && !corpo.contains("BTC"),
        "o valor aparece sem sats nem a legenda BTC:\n{corpo}"
    );
    assert!(
        linhas[entrada].contains("+0.00200000 · "),
        "valor e endereço na mesma linha, com separador:\n{corpo}"
    );
    assert!(
        !linhas[entrada + 1].trim().is_empty(),
        "sem linha em branco depois da entrada:\n{corpo}"
    );

    let saida = linhas
        .iter()
        .position(|l| l.contains("saída"))
        .expect("a saída é revisada");
    assert!(
        saida > entrada,
        "as saídas ficam depois das entradas:\n{corpo}"
    );
    assert!(
        corpo.contains("-0.00100000 · "),
        "o pagamento leva `-`, com separador:\n{corpo}"
    );
    assert!(
        !linhas[saida + 1].trim().is_empty(),
        "sem linha em branco depois da saída:\n{corpo}"
    );
    let troco = linhas
        .iter()
        .position(|l| l.contains("troco") && l.contains("+0.00090000 · "))
        .unwrap_or_else(|| panic!("o troco volta como `+`, com separador:\n{corpo}"));
    assert!(
        !linhas[troco + 1].trim().is_empty(),
        "sem linha em branco depois do troco:\n{corpo}"
    );
    assert!(
        corpo.contains("m/84'/0'/0'/1/0"),
        "o caminho de derivação do troco aparece na revisão:\n{corpo}"
    );

    /* As cores são as do sistema: --success no que entra, --error no que sai. */
    let mais = posicao_de(&terminal, conteudo(), "+0.00200000").expect("+ na revisão");
    assert_eq!(
        cor_da_celula(&terminal, mais),
        t.success,
        "a entrada usa o verde de sucesso"
    );
    let menos = posicao_de(&terminal, conteudo(), "-0.00100000").expect("- na revisão");
    assert_eq!(
        cor_da_celula(&terminal, menos),
        t.error,
        "a saída usa o vermelho de erro"
    );
    let endereco_externo = linhas[saida]
        .split(" · ")
        .nth(1)
        .and_then(|r| r.split("  [ externo ]").next())
        .expect("endereço externo na linha da saída")
        .trim();
    let p_externo =
        posicao_de(&terminal, conteudo(), endereco_externo).expect("endereço externo na revisão");
    assert_eq!(
        cor_da_celula(&terminal, p_externo),
        t.warning,
        "o endereço externo usa a cor de aviso, além da legenda"
    );
    let volta = posicao_de(&terminal, conteudo(), "+0.00090000").expect("troco na revisão");
    assert_eq!(
        cor_da_celula(&terminal, volta),
        t.success,
        "o troco também entra"
    );
    let taxa = posicao_de(&terminal, conteudo(), "-0.00010000").expect("taxa na revisão");
    assert_eq!(cor_da_celula(&terminal, taxa), t.error, "a taxa também sai");
    assert_ne!(t.success, t.error, "os dois papéis têm tons distintos");

    fs::remove_dir_all(dir).expect("limpeza");
}

#[test]
fn a_assinatura_nao_sobrescreve_o_assinado_anterior() {
    let v = vetores_psbt();
    let caso = v["casos"]["p2wpkh"].clone();
    let dir = pasta_temporaria("psbt-repetido");
    let arquivo = dir.join("teste.psbt");
    fs::write(&arquivo, caso["psbt"].as_str().expect("psbt")).expect("arquivo");

    let mut primeiro = app_com_frase(&v);
    primeiro.abrir_psbt(&arquivo).expect("análise");
    desenhar_em(&primeiro, 100, 50);
    primeiro.assinar_psbt().expect("primeira assinatura");
    let destino = primeiro.assinado_em.clone().expect("caminho do assinado");
    let gravado = fs::read_to_string(&destino).expect("arquivo assinado");

    /* Segunda rodada, como o operador faria depois de conferir: o
    `assinado-` já existe e o arquivo anterior não pode sumir. */
    let mut segundo = app_com_frase(&v);
    segundo.abrir_psbt(&arquivo).expect("análise de novo");
    desenhar_em(&segundo, 100, 50);
    let erro = segundo.assinar_psbt().expect_err("não sobrescreve");
    assert!(
        erro.contains("já existe"),
        "aviso de destino ocupado: {erro}"
    );
    assert!(
        erro.contains("assinado-teste.psbt"),
        "o aviso diz qual arquivo está no caminho: {erro}"
    );
    assert_eq!(
        fs::read_to_string(&destino).expect("assinado preservado"),
        gravado
    );
    assert!(
        segundo.assinado.is_none(),
        "nada assinado na segunda rodada"
    );

    fs::remove_dir_all(dir).expect("limpeza");
}

#[test]
fn a_legenda_da_revisao_nao_anuncia_enter() {
    let v = vetores_psbt();
    let caso = v["casos"]["p2wpkh"].clone();
    let mut app = app_com_frase(&v);
    let dir = pasta_temporaria("psbt-legenda-foco");
    let arquivo = dir.join("teste.psbt");
    fs::write(&arquivo, caso["psbt"].as_str().expect("psbt")).expect("arquivo");

    app.abrir_psbt(&arquivo).expect("análise do PSBT");
    let (terminal, _) = desenhar(&app);
    let rodape = tudo(&terminal);
    assert!(
        !rodape.contains("[ enter ] assinar"),
        "sem legenda de assinar: {rodape}"
    );
    assert!(
        !rodape.contains("[ enter ] cancelar"),
        "sem legenda de cancelar: {rodape}"
    );
    assert!(
        rodape.contains("[ esc ] cancelar"),
        "Esc segue na legenda: {rodape}"
    );
    assert!(
        rodape.contains("[ 9 ] assinar"),
        "o atalho 9 anuncia assinar: {rodape}"
    );
    assert!(
        !rodape.contains("[ 9 ] confirmar"),
        "confirmar só aparece armado: {rodape}"
    );

    app.acionar_assinatura().expect("arma a confirmação");
    let (terminal, _) = desenhar(&app);
    let rodape = tudo(&terminal);
    assert!(
        rodape.contains("[ 9 ] confirmar"),
        "a confirmação anuncia o 9: {rodape}"
    );
    assert!(
        !rodape.contains("[ enter ] confirmar"),
        "a legenda do Enter sai na confirmação: {rodape}"
    );
    app.mover_foco_revisao(1);
    app.mover_foco_revisao(-1);

    app.mover_foco_revisao(1);
    let (terminal, _) = desenhar(&app);
    let rodape = tudo(&terminal);
    assert!(
        !rodape.contains("[ enter ] assinar"),
        "sem legenda de assinar: {rodape}"
    );
    assert!(
        !rodape.contains("[ enter ] cancelar"),
        "sem legenda de cancelar: {rodape}"
    );

    app.mover_foco_revisao(-1);
    let (terminal, _) = desenhar(&app);
    let rodape = tudo(&terminal);
    assert!(
        !rodape.contains("[ enter ] assinar"),
        "sem legenda de assinar: {rodape}"
    );
    assert!(
        !rodape.contains("[ enter ] cancelar"),
        "sem legenda de cancelar: {rodape}"
    );
    fs::remove_dir_all(dir).expect("limpeza");
}

#[test]
fn psbt_ja_assinado_cancela_a_revisao_no_enter() {
    let v = vetores_psbt();
    let caso = v["casos"]["p2wpkh"].clone();
    let mut app = app_com_frase(&v);
    let dir = pasta_temporaria("psbt-ja-assinado");
    let arquivo = dir.join("teste.psbt");
    fs::write(
        &arquivo,
        caso["assinado"]["psbtBase64"]
            .as_str()
            .expect("psbt assinado"),
    )
    .expect("arquivo");

    app.abrir_psbt(&arquivo).expect("análise do PSBT assinado");
    let (terminal, mapa) = desenhar(&app);
    let rodape = tudo(&terminal);
    assert!(rodape.contains("[ esc ] cancelar"), "Esc cancela: {rodape}");
    assert!(
        !rodape.contains("[ enter ]"),
        "Enter não é anunciado como cancelar: {rodape}"
    );
    let cancelar = mapa
        .acoes
        .iter()
        .find_map(|(a, r)| (*a == Acao::CancelarAnalise).then_some(*r))
        .expect("o recado do PSBT assinado tem o botão cancelar");
    let atencao = posicao_de(&terminal, conteudo(), "[ atenção ]").expect("aviso de já assinado");
    assert!(
        atencao.y > cancelar.y,
        "o aviso de já assinado fica no fim, abaixo do cancelar"
    );

    app.ativar_foco_revisao();
    assert!(
        app.analise.is_none(),
        "Enter aciona o único botão, o cancelar"
    );
    assert!(app.seletor.is_some(), "Enter devolve à lista de arquivos");
    assert!(app.aviso.is_none(), "o Enter cancela sem recado de recusa");
    fs::remove_dir_all(dir).expect("limpeza");
}

#[test]
fn assinar_exige_confirmacao_em_dois_acionamentos() {
    let v = vetores_psbt();
    let caso = v["casos"]["p2wpkh"].clone();
    let mut app = app_com_frase(&v);
    let dir = pasta_temporaria("psbt-confirmar");
    let arquivo = dir.join("teste.psbt");
    fs::write(&arquivo, caso["psbt"].as_str().expect("psbt")).expect("arquivo");
    app.abrir_psbt(&arquivo).expect("análise do PSBT");
    desenhar_em(&app, 100, 50);
    assert!(app.revisao_ate_o_fim(), "a revisão cabe na janela do teste");

    app.ativar_foco_revisao();
    assert!(app.assinado.is_none(), "o primeiro acionamento não assina");
    assert!(app.confirmar_assinatura, "o primeiro acionamento arma");
    assert!(
        app.aviso
            .as_deref()
            .is_some_and(|m| m.contains("pressione 9") && m.contains("confirmar")),
        "o recado aponta o atalho 9 e o botão confirmar: {:?}",
        app.aviso
    );
    assert!(
        app.assinado_em.is_none(),
        "nenhum arquivo gravado antes da confirmação"
    );

    // Mover o foco desarma: não basta um Enter perdido.
    app.mover_foco_revisao(1);
    assert!(!app.confirmar_assinatura, "mudar o foco desarma");
    assert!(
        app.aviso.is_none(),
        "mover o foco também apaga o recado da confirmação"
    );
    app.mover_foco_revisao(-1);

    app.ativar_foco_revisao();
    assert!(app.assinado.is_none(), "armou de novo");
    /* A segunda ativação só vale 300 ms depois do armar (anti-auto-repeat):
    o teste move o instante para trás em vez de dormir. */
    app.definir_assinatura_armada_em(Some(Instant::now() - Duration::from_millis(301)));
    app.ativar_foco_revisao();
    assert!(app.assinado.is_some(), "o segundo acionamento assina");
    assert!(app.assinado_em.is_some());
    fs::remove_dir_all(dir).expect("limpeza");
}

#[test]
fn a_aba_qrcode_desenha_um_qr_por_chave_publica() {
    let mut app = App::novo();
    com_chave(&mut app);
    app.ir_para(Aba::Qrcode);
    /* Título, QR com zona de silêncio de 4 módulos (25 linhas), uma linha de
    distância, duas linhas de xpub e os botões: 36 linhas de terminal. */
    const ALTURA_QR: u16 = 36;
    let (terminal, mapa) = desenhar_em(&app, LARGURA, ALTURA_QR);
    assert_eq!(mapa.abas.len(), 3);
    let rodape = texto(&terminal, Rect::new(0, ALTURA_QR - 2, LARGURA, 1));
    assert!(
        rodape.contains("[ ◄ ► ] conta"),
        "a legenda anuncia as setas de conta: {rodape}"
    );
    assert!(
        rodape.contains("73c5da0a") && !rodape.contains("********"),
        "a aba QRCode exibe o fingerprint no rodapé: {rodape}"
    );

    let (indice, conta) = app.conta_qrcode().expect("a chave está na sessão");
    let xpub_bip86 = conta.xpub.clone();
    assert_eq!(indice, 0, "a aba abre na primeira conta");
    let painel = Rect::new(
        ui::LARGURA_MENU,
        1,
        LARGURA - ui::LARGURA_MENU,
        ALTURA_QR - 4,
    );
    let corpo = texto(
        &terminal,
        Rect::new(painel.x, painel.y, painel.width, painel.height),
    );
    assert!(corpo.contains("QRCODE"), "título da janela:\n{corpo}");
    let linha_acima_do_titulo = texto(&terminal, Rect::new(painel.x, painel.y, painel.width, 1));
    assert!(
        linha_acima_do_titulo.trim().is_empty(),
        "o título respeita o respiro vertical como nas demais telas: {linha_acima_do_titulo:?}"
    );
    let linha_do_titulo = texto(
        &terminal,
        Rect::new(painel.x, painel.y + 1, painel.width, 1),
    );
    assert!(
        linha_do_titulo.contains("QRCODE"),
        "o título fica na mesma linha das demais telas: {linha_do_titulo:?}"
    );
    assert!(
        !corpo.contains(conta.path),
        "sem legenda do caminho:\n{corpo}"
    );
    assert!(!corpo.contains("m/86"), "sem legenda do caminho:\n{corpo}");
    assert!(!corpo.contains("1/4"), "sem contador de contas:\n{corpo}");

    /* A xpub da conta em foco fica abaixo do QR, quebrada em duas linhas na
    largura do painel, separada do código por exatamente uma linha. */
    let altura_xpub = 2u16;
    let linha_botoes = painel.y + painel.height - 1;
    let qr = cofre_btc::qr::codificar(conta.xpub.as_bytes()).expect("111 bytes cabem");
    let lado = qr.lado;
    let (qh, qv) = (4usize, 4usize);
    let largura = lado + 2 * qh;
    let linhas = (lado + 2 * qv).div_ceil(2);
    let altura_qr = painel.height - 3 - altura_xpub - 2;
    assert!(linhas as u16 <= altura_qr);
    let topo = painel.y + 3 + (altura_qr - linhas as u16) / 2;
    let y_xpub = topo + linhas as u16 + 1;
    assert_eq!(
        y_xpub,
        topo + linhas as u16 + 1,
        "a xpub fica uma linha abaixo do QR"
    );
    assert_eq!(
        y_xpub + altura_xpub,
        linha_botoes,
        "a xpub termina logo acima dos botões"
    );
    let xpub_na_tela = |terminal: &Terminal<TestBackend>| -> String {
        let mut texto_xpub = String::new();
        for i in 0..altura_xpub {
            let linha = texto(terminal, Rect::new(painel.x, y_xpub + i, painel.width, 1));
            texto_xpub.push_str(linha.trim());
        }
        texto_xpub
    };
    let linha_vao = texto(
        &terminal,
        Rect::new(painel.x, topo + linhas as u16, painel.width, 1),
    );
    assert!(
        linha_vao.trim().is_empty(),
        "nenhuma linha extra entre o QR e a xpub: {linha_vao:?}"
    );
    assert_eq!(
        xpub_na_tela(&terminal),
        conta.xpub,
        "a chave pública da conta aparece logo abaixo do QR:\n{corpo}"
    );

    /* Os botões dos quatro BIPs ficam na última linha do painel, com o `►`
    no que está em foco. */
    let botoes = texto(
        &terminal,
        Rect::new(painel.x, linha_botoes, painel.width, 1),
    );
    for rotulo in ["BIP86", "BIP84", "BIP49", "BIP44"] {
        assert!(botoes.contains(rotulo), "botão {rotulo} ausente: {botoes}");
    }
    assert!(botoes.contains("► BIP86"), "foco no primeiro BIP: {botoes}");
    assert!(
        mapa.acoes
            .iter()
            .any(|(a, _)| matches!(a, Acao::EscolherContaQrcode(0))),
        "o botão do BIP86 é clicável"
    );

    /* Reconstrói o QR a partir das células do buffer: cada par de módulos
    vira o bloco certo (`█`, `▀`, `▄` ou espaço) sobre branco/preto. */
    assert!(
        topo + linhas as u16 - 1 < y_xpub,
        "a xpub fica abaixo do QR"
    );
    let x0 = painel.x + (painel.width - largura as u16) / 2;
    let buf = terminal.backend().buffer();
    let escuro = |mx: isize, my: isize| -> bool {
        mx >= 0
            && my >= 0
            && mx < lado as isize
            && my < lado as isize
            && qr.escuro(mx as usize, my as usize)
    };
    for cy in 0..linhas {
        let cima = 2 * cy as isize - qv as isize;
        let baixo = cima + 1;
        for cx in 0..largura {
            let mx = cx as isize - qh as isize;
            let esperado = match (escuro(mx, cima), escuro(mx, baixo)) {
                (true, true) => "█",
                (true, false) => "▀",
                (false, true) => "▄",
                (false, false) => " ",
            };
            let pos = Position::new(x0 + cx as u16, topo + cy as u16);
            let celula = buf.cell(pos).expect("célula do QR");
            assert_eq!(celula.symbol(), esperado, "símbolo em ({cx}, {cy})");
            assert_eq!(celula.fg, Color::Rgb(0, 0, 0), "módulo escuro do QR");
            assert_eq!(celula.bg, Color::Rgb(255, 255, 255), "fundo claro do QR");
        }
    }

    /* ◄/► giram entre as quatro contas, circulando; o `►` acompanha e a
    xpub embaixo troca com a conta (a fixture repete a mesma xpub nas quatro,
    então o BIP84 recebe outra do mesmo tamanho). */
    let mut xpub_bip84 = xpub_bip86.clone();
    xpub_bip84.replace_range(0..1, "x");
    app.chave.as_mut().expect("chave").contas[1].xpub = xpub_bip84.clone();
    app.mover_conta_qrcode(1);
    assert_eq!(app.conta_qrcode().expect("conta").0, 1);
    let (terminal, _) = desenhar_em(&app, LARGURA, ALTURA_QR);
    let botoes = texto(
        &terminal,
        Rect::new(painel.x, linha_botoes, painel.width, 1),
    );
    assert!(botoes.contains("► BIP84"), "foco no segundo BIP: {botoes}");
    let corpo = texto(
        &terminal,
        Rect::new(painel.x, painel.y, painel.width, painel.height),
    );
    assert_eq!(
        xpub_na_tela(&terminal),
        xpub_bip84,
        "a xpub acompanha a conta escolhida:\n{corpo}"
    );
    assert_ne!(xpub_bip84, xpub_bip86);
    app.mover_conta_qrcode(-2);
    assert_eq!(app.conta_qrcode().expect("conta").0, 3);
    let (terminal, _) = desenhar_em(&app, LARGURA, ALTURA_QR);
    let botoes = texto(
        &terminal,
        Rect::new(painel.x, linha_botoes, painel.width, 1),
    );
    assert!(botoes.contains("► BIP44"), "foco no quarto BIP: {botoes}");

    /* O clique no botão de um BIP também escolhe a conta. */
    app.focar_conta_qrcode(2);
    assert_eq!(app.conta_qrcode().expect("conta").0, 2);

    /* O fingerprint segue no rodapé também nas demais abas. */
    app.ir_para(Aba::Chave);
    let (terminal, _) = desenhar(&app);
    let rodape = texto(&terminal, Rect::new(0, ALTURA - 2, LARGURA, 1));
    assert!(
        rodape.contains("73c5da0a"),
        "o fingerprint segue no rodapé da aba Chave: {rodape}"
    );
}

#[test]
fn a_aba_qrcode_avisa_quando_o_terminal_nao_cabe() {
    let mut app = App::novo();
    com_chave(&mut app);
    app.ir_para(Aba::Qrcode);
    let (terminal, _) = desenhar_em(&app, 80, 24);
    let corpo = texto(
        &terminal,
        Rect::new(ui::LARGURA_MENU, 1, 80 - ui::LARGURA_MENU, 24 - 4),
    );
    assert!(
        corpo.contains("terminal pequeno para o QR"),
        "80x24 não cabe um QR de 41 módulos com zona de silêncio:\n{corpo}"
    );
    assert!(
        !corpo.contains('█'),
        "o aviso não deixa um QR cortado no meio:\n{corpo}"
    );

    /* Sem chave, a aba diz o que falta em vez de desenhar um QR vazio. */
    let mut sem = App::novo();
    sem.ir_para(Aba::Qrcode);
    let (terminal, _) = desenhar(&sem);
    assert!(
        texto(&terminal, conteudo()).contains("nenhuma chave nesta sessão"),
        "estado vazio da aba QRCode"
    );

    /* Em 100x30 e 100x33 o QR e a xpub não cabem juntos com a zona de
    silêncio de 4 módulos: avisa em vez de encolher a margem. */
    let mut app = App::novo();
    com_chave(&mut app);
    app.ir_para(Aba::Qrcode);
    let (terminal, _) = desenhar(&app);
    assert!(
        texto(&terminal, conteudo()).contains("terminal pequeno para o QR"),
        "100x30 não cabe o QR com a xpub embaixo"
    );
    let (terminal, _) = desenhar_em(&app, LARGURA, 33);
    let corpo = texto(
        &terminal,
        Rect::new(ui::LARGURA_MENU, 1, LARGURA - ui::LARGURA_MENU, 33 - 4),
    );
    assert!(
        corpo.contains("terminal pequeno para o QR") && corpo.contains("linhas"),
        "100x33 avisa quantas linhas faltam:\n{corpo}"
    );
    assert!(
        !corpo.contains('█'),
        "o aviso não deixa um QR cortado no meio:\n{corpo}"
    );

    /* O mínimo documentado (67x37 ou 74x36) desenha o QR com a margem
    completa; uma linha abaixo já avisa e aponta o que falta. */
    for (largura, altura) in [(67, 37), (74, 36)] {
        let (terminal, _) = desenhar_em(&app, largura, altura);
        let corpo = texto(
            &terminal,
            Rect::new(ui::LARGURA_MENU, 1, largura - ui::LARGURA_MENU, altura - 4),
        );
        assert!(
            !corpo.contains("terminal pequeno para o QR") && corpo.contains('█'),
            "{largura}x{altura} é o mínimo documentado e desenha o QR:\n{corpo}"
        );
    }
    let (terminal, _) = desenhar_em(&app, 67, 36);
    let corpo = texto(
        &terminal,
        Rect::new(ui::LARGURA_MENU, 1, 67 - ui::LARGURA_MENU, 36 - 4),
    );
    assert!(
        corpo.contains("terminal pequeno para o QR") && corpo.contains("linha"),
        "67x36 avisa a linha que falta:\n{corpo}"
    );

    /* Em janela baixa o aviso não se sobrepõe à xpub (que fica fora do
    desenho no estado de erro) nem aos botões. */
    let (terminal, _) = desenhar_em(&app, 67, 12);
    let corpo = texto(
        &terminal,
        Rect::new(ui::LARGURA_MENU, 1, 67 - ui::LARGURA_MENU, 12 - 4),
    );
    assert!(
        corpo.contains("terminal pequeno para o QR") && !corpo.contains("zpub"),
        "o erro não desenha a xpub por baixo:\n{corpo}"
    );
}

#[test]
fn no_terminal_minimo_o_menu_mostra_as_tres_abas_e_sair() {
    let mut app = App::novo();
    com_chave(&mut app);
    let (terminal, mapa) = desenhar_em(&app, ui::MINIMO.0, ui::MINIMO.1);
    let tela = texto(&terminal, Rect::new(0, 0, ui::MINIMO.0, ui::MINIMO.1));
    assert!(
        !tela.contains("terminal pequeno"),
        "MINIMO desenha o card:\n{tela}"
    );
    let coluna = texto(
        &terminal,
        Rect::new(0, 1, ui::LARGURA_MENU, ui::MINIMO.1 - 4),
    );
    for rotulo in ["CHAVE", "QRCODE", "ASSINAR", "SAIR"] {
        assert!(
            coluna.contains(rotulo),
            "menu mínimo sem {rotulo}:\n{coluna}"
        );
    }
    assert_eq!(mapa.abas.len(), 3, "as três abas são clicáveis");
    assert!(
        mapa.acoes.iter().any(|(a, _)| *a == Acao::Sair),
        "o sair é clicável no terminal mínimo"
    );
}

/* ------------------------------------------------------- idiomas da interface */

#[test]
fn o_rodape_tem_o_botao_de_idioma_a_esquerda_e_o_tema_na_outra_ponta() {
    let mut app = App::novo();
    com_chave(&mut app);
    app.idioma_ui = IdiomaUi::Pt;
    let (terminal, mapa) = desenhar(&app);
    let rodape = Rect::new(0, ALTURA - 2, LARGURA, 1);
    let linha = texto(&terminal, rodape);

    let retangulo = |alvo: Acao| {
        mapa.acoes
            .iter()
            .find_map(|(a, r)| (*a == alvo).then_some(*r))
            .expect("alvo no rodapé")
    };
    let botao = retangulo(Acao::AbrirIdiomaUi);
    let tema = retangulo(Acao::Tema);
    assert_eq!(botao.y, ALTURA - 2);
    assert_eq!(tema.y, ALTURA - 2);
    assert_eq!(texto(&terminal, botao), "PT", "o código do idioma em vigor");
    assert_eq!(
        botao.x,
        ui::RESPIRO_H,
        "o botão de idioma fica no canto esquerdo do rodapé"
    );
    assert_eq!(
        tema.x + tema.width,
        LARGURA - ui::RESPIRO_H,
        "o botão de tema fica no canto direito, na extremidade oposta"
    );
    let pos_idioma = posicao_de(&terminal, rodape, "PT").expect("código do idioma");
    let pos_atalho = posicao_de(&terminal, rodape, "[ + ] idioma").expect("atalho de idioma");
    assert!(
        pos_idioma.x + 2 < pos_atalho.x,
        "o botão de idioma fica antes das legendas dos atalhos"
    );
    assert_eq!(
        texto(&terminal, Rect::new(pos_idioma.x + 3, rodape.y, 1, 1)),
        "·",
        "o separador fica entre o botão de idioma e as legendas"
    );
    assert_eq!(
        texto(&terminal, Rect::new(tema.x - 2, rodape.y, 1, 1)),
        "·",
        "o separador entre fingerprint e tema é o mesmo"
    );

    assert!(
        linha.contains("[ + ] idioma"),
        "atalho de idioma: {linha:?}"
    );
    assert!(linha.contains("[ - ] tema"), "atalho de tema: {linha:?}");
    assert!(!linha.contains("[ t ]"), "o t saiu da legenda: {linha:?}");
}

#[test]
fn a_tela_de_idiomas_da_interface_lista_os_nove_e_aplica_a_escolha() {
    let mut app = App::novo();
    app.idioma_ui = IdiomaUi::Pt;
    app.idioma_ui_auto = true;
    app.abrir_idioma_ui();

    let (terminal, mapa) = desenhar(&app);
    let corpo = texto(&terminal, corpo_do_card());
    assert!(corpo.contains("IDIOMAS"), "título da tela:\n{corpo}");
    assert!(corpo.contains("AUTOMÁTICO"));
    assert!(corpo.contains("VOLTAR"));

    let mut ultima_linha = None;
    for lang in i18n::TODOS {
        let pos = posicao_de(&terminal, corpo_do_card(), &lang.nome().to_uppercase())
            .unwrap_or_else(|| panic!("a tela perdeu {}:\n{corpo}", lang.nome()));
        if let Some(y) = ultima_linha {
            assert!(pos.y > y, "os idiomas não estão em ordem alfabética");
        }
        ultima_linha = Some(pos.y);
    }

    /* Com o automático em vigor, o automático e o idioma efetivo ficam
    marcados, fora do clique; o ► abre no automático em vigor. */
    let automatico =
        posicao_de(&terminal, corpo_do_card(), "AUTOMÁTICO").expect("automático na tela");
    assert_eq!(
        texto(&terminal, Rect::new(automatico.x - 2, automatico.y, 1, 1)),
        "►",
        "o ► marca o automático em vigor ao abrir"
    );
    assert!(!mapa
        .acoes
        .iter()
        .any(|(a, _)| *a == Acao::EscolherIdiomaUiAuto));
    assert!(!mapa
        .acoes
        .iter()
        .any(|(a, _)| *a == Acao::EscolherIdiomaUi(IdiomaUi::Pt)));
    assert_eq!(
        mapa.acoes
            .iter()
            .filter(|(a, _)| matches!(a, Acao::EscolherIdiomaUi(_)))
            .count(),
        8,
        "os outros oito idiomas continuam disponíveis"
    );
    assert!(mapa.acoes.iter().any(|(a, _)| *a == Acao::VoltarIdiomaUi));
    assert!(
        !mapa.acoes.iter().any(|(a, _)| *a == Acao::AbrirIdiomaUi),
        "o botão de idioma é o item em vigor e não age com a tela aberta"
    );

    let rodape = texto(&terminal, Rect::new(0, ALTURA - 2, LARGURA, 1));
    assert!(rodape.contains("PT"), "o código continua no rodapé");
    assert!(
        rodape.contains("[ - ] tema"),
        "o tema ainda troca: {rodape:?}"
    );
    assert!(
        rodape.contains("[ + ] idioma"),
        "a legenda do idioma aparece em todas as telas: {rodape:?}"
    );

    /* Escolher english aplica a tradução na hora e fecha a tela. */
    app.escolher_idioma_ui(IdiomaUi::En);
    assert!(!app.idioma_ui_pendente);
    let (terminal, _) = desenhar(&app);
    let corpo = texto(&terminal, corpo_do_card());
    for palavra in ["GENERATE", "RESTORE", "ABOUT", "EXIT"] {
        assert!(
            corpo.contains(palavra),
            "tela inicial sem {palavra}:\n{corpo}"
        );
    }
    let rodape = texto(&terminal, Rect::new(0, ALTURA - 2, LARGURA, 1));
    assert!(rodape.contains("EN"), "o código acompanha o idioma");
    assert!(rodape.contains("[ + ] language"));
    assert!(rodape.contains("[ - ] theme"));
    assert!(!rodape.contains("[ + ] idioma"));

    /* A tela de idiomas reabre no idioma novo, com o ► no idioma ativo. */
    app.abrir_idioma_ui();
    let (terminal, _) = desenhar(&app);
    let corpo = texto(&terminal, corpo_do_card());
    assert!(corpo.contains("LANGUAGES"));
    assert!(corpo.contains("AUTOMATIC"));
    assert!(corpo.contains("BACK"));
    let english = posicao_de(&terminal, corpo_do_card(), "ENGLISH").expect("english na tela");
    assert_eq!(
        texto(&terminal, Rect::new(english.x - 2, english.y, 1, 1)),
        "►",
        "o ► marca o idioma ativo ao abrir"
    );
}

#[test]
fn os_nove_idiomas_desenham_as_telas_principais() {
    for lang in i18n::TODOS {
        let mut app = App::novo();
        app.idioma_ui = lang;
        let (terminal, _) = desenhar(&app);
        let tela = tudo(&terminal);
        assert!(
            tela.contains(lang.codigo()),
            "o rodapé não mostra o código {lang:?}"
        );
        assert!(tela.contains(&lang.t(Txt::CofreBtc).to_uppercase()));

        app.abrir_sobre();
        let (terminal, _) = desenhar(&app);
        let tela = tudo(&terminal);
        assert!(
            tela.contains(&lang.t(Txt::Sobre).to_uppercase()),
            "a tela Sobre não traduziu {lang:?}"
        );
        assert!(tela.contains(&lang.t(Txt::Voltar).to_uppercase()));

        app.fechar_sobre();
        app.abrir_idioma_ui();
        let (terminal, _) = desenhar(&app);
        let corpo = texto(&terminal, corpo_do_card());
        assert!(corpo.contains(&lang.t(Txt::Idiomas).to_uppercase()));
        assert!(corpo.contains(&lang.t(Txt::Automatico).to_uppercase()));
        assert!(corpo.contains(&lang.t(Txt::Voltar).to_uppercase()));
        for nome in i18n::TODOS {
            assert!(corpo.contains(&nome.nome().to_uppercase()));
        }
    }
}

#[test]
fn a_escolha_de_idioma_vale_so_na_sessao_e_devolve_a_origem() {
    let mut app = App::novo();
    app.idioma_ui = IdiomaUi::Pt;
    app.idioma_ui_auto = true;
    com_chave(&mut app);
    /* A tela de origem (Chave) rola em janela baixa; abrir e fechar os
    idiomas devolve o mesmo ponto, e a escolha manual não grava nada em
    disco. */
    let (_, _) = desenhar_em(&app, LARGURA, 18);
    assert!(app.rolagem_max.get() >= 3, "a tela Chave precisa rolar");
    app.rolagem.set(3);
    app.abrir_idioma_ui();
    let (_, _) = desenhar_em(&app, LARGURA, 18);
    assert_eq!(app.rolagem.get(), 0, "a tela de idiomas abre no alto");
    app.fechar_idioma_ui();
    let (_, _) = desenhar_em(&app, LARGURA, 18);
    assert_eq!(app.rolagem.get(), 3, "o voltar devolve o ponto de leitura");
    assert_eq!(app.idioma_ui, IdiomaUi::Pt);
    assert!(app.idioma_ui_auto);

    app.abrir_idioma_ui();
    app.escolher_idioma_ui(IdiomaUi::Fr);
    assert_eq!(app.idioma_ui, IdiomaUi::Fr);
    assert!(!app.idioma_ui_auto);
    let (_, _) = desenhar_em(&app, LARGURA, 18);
    assert_eq!(app.rolagem.get(), 3);
}

#[test]
fn o_botao_de_idioma_nao_age_nos_campos_de_texto_da_passphrase() {
    let mut app = App::novo();
    app.abrir_passfrase(
        Zeroizing::novo(frase_valida()),
        Idioma::Portuguese,
        Fonte::Automatico,
    );
    app.focar_passfrase(CampoPassfrase::Texto);
    let (_, mapa) = desenhar(&app);
    assert!(
        !mapa.acoes.iter().any(|(a, _)| *a == Acao::AbrirIdiomaUi),
        "no campo de texto da passphrase o botão não registra ação"
    );

    let mut app = App::novo();
    app.abrir_importacao();
    let frase = std::iter::repeat_n("abandon", 23)
        .chain(std::iter::once("art"))
        .collect::<Vec<_>>()
        .join(" ");
    app.colar_importacao(&frase);
    app.focar_importacao(CampoImportacao::Passphrase);
    let (_, mapa) = desenhar(&app);
    assert!(
        !mapa.acoes.iter().any(|(a, _)| *a == Acao::AbrirIdiomaUi),
        "no campo de passphrase da importação o botão não registra ação"
    );
}
