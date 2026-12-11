/* Telas conferidas no buffer, não no terminal.

   `TestBackend` desenha num buffer de memória: dá para afirmar o que a tela
   mostra, que cada retângulo devolvido como clicável está sobre o rótulo do
   botão e — o que a identidade exige — que a moldura é ASCII e que os sinais
   são só os do sistema (`+ - | = · [ ] ▲ ▼ ◄ ► ♠ ● ○`). */

use cofre_tui::app::{Aba, App, CampoImportacao, Chave, Pendente, Seletor};
use cofre_tui::contas::Derivada;
use cofre_tui::{contas, tema};
use cofre_tui::ui::{self, Acao};
use serde_json::Value;
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};
use ratatui::backend::TestBackend;
use ratatui::layout::{Position, Rect};
use ratatui::style::Color;
use ratatui::Terminal;
use zeroize::Zeroizing;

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

fn tudo(terminal: &Terminal<TestBackend>) -> String {
    texto(terminal, Rect::new(0, 0, LARGURA, ALTURA))
}

fn menu() -> Rect {
    Rect::new(0, 1, ui::LARGURA_MENU, ALTURA - 4)
}

fn conteudo() -> Rect {
    Rect::new(ui::LARGURA_MENU, 1, LARGURA - ui::LARGURA_MENU, ALTURA - 4)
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
    let conta = |id: &'static str, path: &'static str, kind: &'static str, endereco: &str| Derivada {
        id,
        path,
        kind,
        xprv: "zprvAdG4iTXWBoARxkkzNpNh8r6Qag3irQB8PzEMkAFeTRXxHpbF9z4QgEvBRmfvqWvGp42t42nvgGpNgYSJA9iefm1yYNZKEm7z6qUWCroSQnE".to_string(),
        xpub: "zpub6rFR7y4Q2AijBEqTUquhVz398htDFrtymD9xYYfG1m4wAcvPhXNfE3EfH1r1ADqtfSdVCToUG868RvUUkgDKf31mGDtKsAYz2oz2AGutZYs".to_string(),
        recebimento: endereco.to_string(),
        troco: endereco.to_string(),
    };
    Chave {
        frase: Zeroizing::new(
            "abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about"
                .to_string(),
        ),
        passphrase: Zeroizing::new(String::new()),
        fingerprint: "73c5da0a".to_string(),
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
        Zeroizing::new(chave.frase.to_string()),
        Zeroizing::new(chave.passphrase.to_string()),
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
        assert!(!(0x2500..=0x257F).contains(&u), "moldura Unicode: {c:?} U+{u:04X}");
        assert!(!(0x1F000..=0x1FAFF).contains(&u), "emoji: {c:?} U+{u:04X}");
        if (0x2190..=0x27BF).contains(&u) {
            assert!(SINAIS.contains(c), "sinal fora do repertório: {c:?} U+{u:04X}");
        }
    }

    /* O card: régua em cima, régua antes do rodapé, régua embaixo. */
    assert!(tela.lines().next().unwrap_or("").starts_with('+'), "régua no topo");
    assert!(tela.lines().next().unwrap_or("").ends_with('+'), "régua fechada");
    assert!(tela.contains('|'), "régua vertical entre menu e conteúdo");
    assert!(tela.contains("=="), "régua = sob o título da tela");
    assert!(tela.contains('♠'), "a marca do sistema está no card");
}

#[test]
fn o_menu_mostra_os_tres_itens_em_caixa_alta_e_marca_o_atual() {
    let (terminal, mapa) = desenhar(&App::novo());
    let coluna = texto(&terminal, menu());
    for rotulo in ["GERAR", "CHAVE", "ASSINAR"] {
        assert!(coluna.contains(rotulo), "menu sem {rotulo}:\n{coluna}");
    }
    assert_eq!(mapa.abas.len(), 3);

    let (_, area_gerar) = mapa.abas[0];
    let (_, area_chave) = mapa.abas[1];
    assert!(texto(&terminal, area_gerar).contains('►'), "Gerar é o item em vigor");
    assert!(!texto(&terminal, area_chave).contains('►'), "Chave não é");
    assert_eq!(mapa.aba_em(Position::new(2, area_chave.y)), Some(Aba::Chave));
}

#[test]
fn a_cor_segue_o_papel_do_token() {
    let app = App::novo();
    let (terminal, mapa) = desenhar(&app);
    let t = tema::escuro();

    /* Item em vigor em --support; os demais em --accent (VG-BOT-01). */
    let (_, atual) = mapa.abas[0];
    assert_eq!(cor_da_celula(&terminal, Position::new(atual.x + 2, atual.y)), t.support);
    let (_, outro) = mapa.abas[1];
    assert_eq!(cor_da_celula(&terminal, Position::new(outro.x + 2, outro.y)), t.accent);

    /* O marcador de lista é `-` em --support, como a lista do sistema. */
    let tela = tudo(&terminal);
    let (y, linha) = tela
        .lines()
        .enumerate()
        .find(|(_, l)| l.contains("o dado físico"))
        .expect("a lista do Gerar");
    let x = linha.find("- ").expect("marcador da lista");
    assert_eq!(
        cor_da_celula(&terminal, Position::new(x as u16, y as u16)),
        t.support,
        "o marcador de lista usa --support"
    );

    /* A régua é --line: decorativa, nunca --fg. */
    let linha_regua = texto(&terminal, Rect::new(0, 0, LARGURA, 1));
    assert_eq!(cor_da_celula(&terminal, Position::new(5, 0)), t.line);
    assert_ne!(cor_da_celula(&terminal, Position::new(5, 0)), t.fg);
    assert!(linha_regua.starts_with('+'));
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
    assert_eq!(mapa.acao_em(Position::new(botao.x, botao.y)), Some(Acao::Tema));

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
    terminal.draw(|f| {
        ui::desenhar(f, &App::novo());
    })
    .expect("desenho");
    let tela = texto(&terminal, Rect::new(0, 0, 30, 6));
    assert!(tela.contains("[ erro ]"), "aviso de terminal pequeno:\n{tela}");
}

/* ------------------------------------------------------------------- telas */

#[test]
fn gerar_abre_as_dez_listas_oficiais_do_bip39() {
    let mut app = App::novo();
    app.abrir_idioma(Pendente::Sistema);
    let (terminal, mapa) = desenhar(&app);
    let corpo = texto(&terminal, conteudo());
    /* Os nomes não latinos são largos: o buffer de teste põe um espaço de
       célula em cada glifo de duas colunas. A conferência ignora o respiro. */
    let sem_respiro = corpo.replace(' ', "");
    for (_, nome) in ui::IDIOMAS {
        assert!(
            sem_respiro.contains(&nome.to_uppercase()),
            "a lista perdeu {nome}:\n{corpo}"
        );
    }
    assert!(corpo.contains("IDIOMA"), "título da tela em caixa alta");

    /* A tela de idioma é uma tela no fluxo: o menu perde a marca e o clique. */
    assert!(mapa.abas.is_empty(), "o menu não responde por baixo da escolha");
    assert!(!texto(&terminal, menu()).contains('►'), "o menu fica sem marca");

    let acoes: Vec<Acao> = mapa.acoes.iter().map(|(a, _)| *a).collect();
    for (lang, _) in ui::IDIOMAS {
        assert!(acoes.contains(&Acao::EscolherIdioma(lang)), "falta a ação de {lang:?}");
    }
    assert_eq!(
        acoes.iter().filter(|a| matches!(a, Acao::EscolherIdioma(_))).count(),
        10,
        "as dez listas oficiais estão na tela"
    );
    assert_eq!(acoes.iter().filter(|a| **a == Acao::VoltarIdioma).count(), 1);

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
        assert!(!(0x2500..=0x257F).contains(&u), "moldura Unicode: {c:?} U+{u:04X}");
        assert!(!(0x1F000..=0x1FAFF).contains(&u), "emoji: {c:?} U+{u:04X}");
        if (0x2190..=0x27BF).contains(&u) {
            assert!(SINAIS.contains(c), "sinal fora do repertório: {c:?} U+{u:04X}");
        }
    }
}

#[test]
fn gerar_mostra_as_duas_fontes_de_entropia() {
    let (terminal, mapa) = desenhar(&App::novo());
    let corpo = texto(&terminal, conteudo());
    assert!(corpo.contains("GERAR"), "título da tela em caixa alta");
    assert!(corpo.contains("256 bits entram no BIP39"), "prosa de abertura");
    assert!(corpo.contains("dado físico"), "o dado físico é a sugestão");
    assert!(corpo.contains("GERAR COM O CSPRNG DO SISTEMA"), "ação em caixa alta");
    assert!(corpo.contains("[ enter ]"), "atalho como metadado");
    assert!(corpo.contains("[ b ]"), "atalho do segundo botão");

    let acoes: Vec<Acao> = mapa.acoes.iter().map(|(a, _)| *a).collect();
    assert!(acoes.contains(&Acao::GerarDoSistema));
    assert!(acoes.contains(&Acao::DigitarBits));
}

#[test]
fn o_campo_de_bits_usa_a_caixa_com_fio_e_conta_os_bits() {
    let mut app = App::novo();
    app.abrir_bits();
    for _ in 0..8 {
        app.digitar_bit('1');
    }
    let (terminal, mapa) = desenhar(&app);
    let corpo = texto(&terminal, conteudo());
    assert!(corpo.contains("11111111"), "os bits aparecem:\n{corpo}");
    assert!(corpo.contains("[ 8 de 256 bits ]"), "contador como metadado");
    let acoes: Vec<Acao> = mapa.acoes.iter().map(|(a, _)| *a).collect();
    assert!(acoes.contains(&Acao::ConfirmarBits));
    assert!(acoes.contains(&Acao::CancelarBits));

    /* No limite, o contador passa a --warning. */
    while app.bits_digitados().map(str::len).unwrap_or(0) < 256 {
        app.digitar_bit('1');
    }
    let (terminal, _) = desenhar(&app);
    let t = tema::escuro();
    let tela = tudo(&terminal);
    let (y, linha) = tela
        .lines()
        .enumerate()
        .find(|(_, l)| l.contains("256 de 256 bits"))
        .expect("contador no limite");
    let x = linha.find("[ 256 de 256 bits ]").expect("colchetes do contador");
    assert_eq!(
        cor_da_celula(&terminal, Position::new(x as u16, y as u16)),
        t.warning,
        "o contador no limite usa --warning"
    );
}

#[test]
fn chave_vazia_usa_o_estado_vazio_do_sistema() {
    let mut app = App::novo();
    app.ir_para(Aba::Chave);
    let (terminal, _) = desenhar(&app);
    let corpo = texto(&terminal, conteudo());
    assert!(corpo.contains("[ vazio ] nenhuma chave nesta sessão"), "estado vazio:\n{corpo}");
}

#[test]
fn a_frase_nasce_oculta_e_so_aparece_com_gesto() {
    let mut app = App::novo();
    com_chave(&mut app);
    assert_eq!(app.aba, Aba::Chave, "guardar leva para a tela Chave");

    let (terminal, _) = desenhar(&app);
    let oculta = texto(&terminal, conteudo());
    assert!(!oculta.contains("abandon"), "a frase vazou sem gesto:\n{oculta}");
    assert!(!oculta.contains("zprv"), "a xprv vazou sem gesto");
    assert!(oculta.contains("73c5da0a"), "a impressão digital aparece");
    assert!(oculta.contains("bc1qcr8te4kr609gcawutmrza0j4xv80jy8z306fyu"), "os endereços aparecem");
    assert!(oculta.contains("[ oculta ]"), "a frase é metadado, não texto");

    app.revelar_frase = true;
    let (terminal, _) = desenhar(&app);
    assert!(texto(&terminal, conteudo()).contains("abandon"), "com o gesto, a frase aparece");

    /* As chaves privadas não cabem em 30 linhas: o sistema diz isso em vez de
       cortar a chave ao meio. */
    app.revelar_xprv = true;
    let (terminal, _) = desenhar(&app);
    let curto = texto(&terminal, conteudo());
    assert!(curto.contains("[ ... ] as chaves não cabem"), "avisa em vez de cortar:\n{curto}");
    assert!(!curto.contains("zprv"), "não mostra chave pela metade");

    let (terminal, _) = desenhar_em(&app, LARGURA, 48);
    let alto = texto(&terminal, Rect::new(ui::LARGURA_MENU, 1, LARGURA - ui::LARGURA_MENU, 48 - 4));
    assert!(alto.contains("zprv"), "na janela alta, a xprv aparece inteira");
    assert!(alto.contains("zpub"), "e a xpub também");
}

#[test]
fn cada_conta_mostra_tipo_caminho_e_o_endereco_inteiro() {
    let mut app = App::novo();
    com_chave(&mut app);
    let (terminal, _) = desenhar(&app);
    let corpo = texto(&terminal, conteudo());
    for id in ["bip86", "bip84", "bip49", "bip44"] {
        assert!(corpo.contains(id), "a lista perdeu a conta {id}:\n{corpo}");
    }
    /* Endereço cortado não serve para conferir: os quatro aparecem inteiros. */
    for endereco in [
        "bc1p5cyxnuxmeuwuvkwfem96lqzszd02n6xdcjrs20cac6yqjjwudpxqkedrcr",
        "bc1qcr8te4kr609gcawutmrza0j4xv80jy8z306fyu",
        "37VucYSaXLCAsxYyAPfbSi9eh4iEcbShgf",
        "1LqBGSKuX5yYUonjxT5qGfpUsXKYYWeabA",
    ] {
        assert!(corpo.contains(endereco), "endereço truncado: {endereco}");
    }
    assert!(corpo.contains("m/86'/0'/0'"), "o caminho da conta aparece");
    assert!(corpo.contains("p2tr"), "o tipo aparece");
}

#[test]
fn assinar_sem_chave_avisa_e_com_chave_oferece_o_arquivo() {
    let mut app = App::novo();
    app.ir_para(Aba::Assinar);
    let (terminal, _) = desenhar(&app);
    let corpo = texto(&terminal, conteudo());
    assert!(corpo.contains("[ erro ]"), "sem chave é impedimento, não ação");
    assert!(corpo.contains("gere ou importe a chave"), "diz o que falta:\n{corpo}");
    assert!(!corpo.contains("ESCOLHER ARQUIVO"), "não oferece arquivo sem chave");

    com_chave(&mut app);
    app.ir_para(Aba::Assinar);
    let (terminal, mapa) = desenhar(&app);
    let corpo = texto(&terminal, conteudo());
    assert!(corpo.contains("ESCOLHER ARQUIVO"), "com chave, oferece o arquivo:\n{corpo}");
    assert!(mapa.acoes.iter().any(|(a, _)| *a == Acao::AbrirArquivo));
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
            Acao::GerarDoSistema => "CSPRNG",
            Acao::DigitarBits => "DIGITAR",
            Acao::Tema => "○",
            outra => panic!("ação inesperada na tela Gerar: {outra:?}"),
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
            Acao::MostrarFrase => "MOSTRAR FRASE",
            Acao::MostrarChavesPrivadas => "MOSTRAR CHAVES PRIVADAS",
            Acao::ImportarFrase => "IMPORTAR 24 PALAVRAS",
            Acao::Tema => "○",
            outra => panic!("ação inesperada na tela Chave: {outra:?}"),
        };
        assert!(
            texto(&terminal, *area).contains(esperado),
            "o retângulo de {acao:?} não tem {esperado:?}"
        );
        vistos += 1;
    }
    assert_eq!(vistos, 4, "três botões da tela mais o tema");
}

/* --------------------------------------------------- importação e PSBT */

fn vetores_psbt() -> Value {
    serde_json::from_str(include_str!("psbt-vectors.json")).expect("vetores do Cofre")
}

fn pasta_temporaria(nome: &str) -> PathBuf {
    let carimbo = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("relógio")
        .as_nanos();
    let dir = std::env::temp_dir().join(format!(
        "cofre-tui-{}-{nome}-{carimbo}",
        std::process::id()
    ));
    fs::create_dir_all(&dir).expect("pasta temporária");
    dir
}

fn app_com_frase(v: &Value) -> App {
    let mnemonic = v["mnemonic"].as_str().expect("frase").to_string();
    let passphrase = v["passphrase"].as_str().unwrap_or("");
    let (fingerprint, derivadas) = contas::derivar_frase(&mnemonic, passphrase).expect("derivação");
    let mut app = App::novo();
    app.guardar(
        Zeroizing::new(mnemonic),
        Zeroizing::new(passphrase.to_string()),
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
    let corpo = texto(&terminal, conteudo());
    assert!(corpo.contains("IMPORTAR"), "título da tela em caixa alta");
    assert!(corpo.contains("frase"), "campo da frase");
    assert!(corpo.contains("frase secreta"), "campo da frase secreta");
    assert!(corpo.contains("[ 0 de 24 palavras ]"), "contador começa em zero");
    assert!(mapa.abas.is_empty(), "a importação é uma tela, não uma camada");
    assert!(!texto(&terminal, menu()).contains('►'), "o menu fica sem marca");
    let acoes: Vec<Acao> = mapa.acoes.iter().map(|(a, _)| *a).collect();
    assert!(acoes.contains(&Acao::FocarImportacao(CampoImportacao::Frase)));
    assert!(acoes.contains(&Acao::FocarImportacao(CampoImportacao::Passphrase)));
    assert!(acoes.contains(&Acao::ConfirmarImportacao));
    assert!(acoes.contains(&Acao::CancelarImportacao));

    /* 23 palavras não derivam nada; o aviso fica na própria tela. */
    for c in frase.split_whitespace().take(23).collect::<Vec<_>>().join(" ").chars() {
        app.digitar_importacao(c);
    }
    app.confirmar_importacao();
    assert!(app.chave.is_none(), "23 palavras não viram chave");
    app.abrir_importacao();
    app.cancelar_importacao();

    /* A frase inteira, com frase secreta, deriva e vai para Chave. */
    app.abrir_importacao();
    for c in frase.chars() {
        app.digitar_importacao(c);
    }
    app.trocar_campo_importacao();
    for c in "TREZOR".chars() {
        app.digitar_importacao(c);
    }
    let (terminal, _) = desenhar(&app);
    assert!(texto(&terminal, conteudo()).contains("[ 24 de 24 palavras ]"));
    app.confirmar_importacao();
    assert!(app.importacao.is_none(), "a importação fecha ao concluir");
    assert_eq!(app.aba, Aba::Chave);
    let chave = app.chave.as_ref().expect("chave importada");
    assert_eq!(chave.passphrase.as_str(), "TREZOR");
    let (esperado, _) = contas::derivar_frase(frase, "TREZOR").expect("derivação de conferência");
    assert_eq!(chave.fingerprint, esperado, "a frase secreta entra na derivação");
    let (terminal, _) = desenhar(&app);
    assert!(texto(&terminal, conteudo()).contains("as quatro contas do Cofre"));
}

#[test]
fn o_seletor_lista_pastas_e_arquivos_e_volta() {
    let dir = pasta_temporaria("seletor");
    fs::create_dir_all(dir.join("sub")).expect("subpasta");
    fs::write(dir.join("a.psbt"), "x").expect("arquivo");

    let mut app = App::novo();
    app.seletor = Some(Seletor::novo(dir.clone()));
    let (terminal, mapa) = desenhar(&app);
    let corpo = texto(&terminal, conteudo());
    assert!(corpo.contains("ARQUIVO"), "título da tela");
    assert!(corpo.contains(".."), "voltar para a pasta de cima");
    assert!(corpo.contains("sub/"), "pasta marcada com barra");
    assert!(corpo.contains("a.psbt"), "arquivo listado");
    assert!(corpo.contains("VOLTAR"), "ação de voltar");
    assert!(mapa.abas.is_empty(), "o seletor segura a navegação");
    assert!(mapa.acoes.iter().any(|(a, _)| matches!(a, Acao::EntradaArquivo(_))));
    assert!(mapa.acoes.iter().any(|(a, _)| *a == Acao::FecharSeletor));

    app.mover_seletor(1);
    let (terminal, mapa) = desenhar(&app);
    let foco = mapa
        .acoes
        .iter()
        .find_map(|(a, r)| match a {
            Acao::EntradaArquivo(1) => Some(*r),
            _ => None,
        })
        .expect("segunda entrada");
    assert!(texto(&terminal, foco).contains('►'), "o foco aparece na linha");
    let sem_foco = mapa
        .acoes
        .iter()
        .find_map(|(a, r)| match a {
            Acao::EntradaArquivo(0) => Some(*r),
            _ => None,
        })
        .expect("primeira entrada");
    assert!(!texto(&terminal, sem_foco).contains('►'), "só uma linha tem o marcador");
    app.fechar_seletor();
    assert!(app.seletor.is_none());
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
    assert!(corpo.contains("saída"), "a saída é revisada");
    assert!(corpo.contains("[ externo ]"), "destino externo marcado");
    assert!(corpo.contains("taxa"), "taxa revisada");
    assert!(corpo.contains("vsize"), "vsize revisado");
    assert!(corpo.contains("sequência"), "a sequência autorizada aparece");
    assert!(mapa.acoes.iter().any(|(a, _)| *a == Acao::AssinarPsbt));

    app.assinar_psbt().expect("assinatura");
    let assinado_em = app.assinado_em.as_ref().expect("caminho do assinado");
    assert_eq!(
        assinado_em.file_name().and_then(|n| n.to_str()),
        Some("assinado-teste.psbt")
    );
    let gravado = fs::read_to_string(assinado_em).expect("arquivo assinado");
    assert_eq!(
        gravado.trim(),
        caso["assinado"]["psbtBase64"].as_str().expect("base64 do Cofre"),
        "o arquivo gravado é o PSBT assinado do Cofre"
    );

    let (terminal, mapa) = desenhar(&app);
    let corpo = texto(&terminal, conteudo());
    assert!(corpo.contains("[ ok ]"), "estado de sucesso");
    assert!(corpo.contains("PSBT assinado"), "diz o que aconteceu");
    assert!(corpo.contains("assinado-teste.psbt"), "mostra onde gravou");
    assert!(mapa.acoes.iter().any(|(a, _)| *a == Acao::AbrirArquivo));
    assert!(!mapa.acoes.iter().any(|(a, _)| *a == Acao::AssinarPsbt), "não assina duas vezes");
    fs::remove_dir_all(dir).expect("limpeza");
}
