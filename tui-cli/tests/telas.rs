/* Telas conferidas no buffer, não no terminal.

   `TestBackend` desenha num buffer de memória: dá para afirmar o que a tela
   mostra e — mais importante — que cada retângulo devolvido como clicável está
   mesmo sobre o rótulo do botão. Foi assim que a ligação "o que se vê" ↔ "o que
   o clique acerta" deixou de depender de olho no terminal. */

use cofre_tui::app::{Aba, App, Chave};
use cofre_tui::contas::Derivada;
use cofre_tui::ui::{self, Acao};
use ratatui::backend::TestBackend;
use ratatui::layout::{Position, Rect};
use ratatui::Terminal;
use zeroize::Zeroizing;

const LARGURA: u16 = 100;
const ALTURA: u16 = 30;

fn desenhar(app: &App) -> (Terminal<TestBackend>, ui::Mapa) {
    let mut terminal = Terminal::new(TestBackend::new(LARGURA, ALTURA)).expect("terminal de teste");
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

fn coluna_do_menu() -> Rect {
    Rect::new(0, 0, ui::LARGURA_MENU, ALTURA)
}

fn conteudo() -> Rect {
    Rect::new(ui::LARGURA_MENU, 0, LARGURA - ui::LARGURA_MENU, ALTURA)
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
        fingerprint: "73c5da0a".to_string(),
        contas: vec![
            conta("bip86", "m/86'/0'/0'", "p2tr", "bc1p5cyxnuxmeuwuvkwfem96lqzszd02n6xdcjrs20cac6yqjjwudpxqkedrcr"),
            conta("bip84", "m/84'/0'/0'", "p2wpkh", "bc1qcr8te4kr609gcawutmrza0j4xv80jy8z306fyu"),
            conta("bip49", "m/49'/0'/0'", "p2sh-p2wpkh", "37VucYSaXLCAsxYyAPfbSi9eh4iEcbShgf"),
            conta("bip44", "m/44'/0'/0'", "p2pkh", "1LqBGSKuX5yYUonjxT5qGfpUsXKYYWeabA"),
        ],
    }
}

#[test]
fn o_menu_mostra_os_tres_itens_e_marca_o_selecionado() {
    let (terminal, mapa) = desenhar(&App::novo());
    let menu = texto(&terminal, coluna_do_menu());
    for rotulo in ["1. Gerar", "2. Chave", "3. Assinar"] {
        assert!(menu.contains(rotulo), "menu sem o item {rotulo}:\n{menu}");
    }
    assert_eq!(mapa.abas.len(), 3, "três áreas clicáveis");
    assert_eq!(mapa.abas[0].0, Aba::Gerar);

    /* A marca de seleção fica na linha do item da aba atual. */
    let (_, area_gerar) = mapa.abas[0];
    assert!(texto(&terminal, area_gerar).contains('▶'), "Gerar não está marcado");
    let (_, area_chave) = mapa.abas[1];
    assert!(!texto(&terminal, area_chave).contains('▶'), "Chave não deveria estar marcada");

    /* E o clique no retângulo devolvido acerta a aba. */
    assert_eq!(mapa.aba_em(Position::new(2, area_chave.y)), Some(Aba::Chave));
}

#[test]
fn trocar_de_aba_muda_o_conteudo() {
    let mut app = App::novo();
    app.ir_para(Aba::Assinar);
    let (terminal, _) = desenhar(&app);
    let corpo = texto(&terminal, conteudo());
    assert!(corpo.contains("NÃO lê PSBT"), "a tela Assinar tem de avisar:\n{corpo}");
    assert!(corpo.contains("ainda não implementado"));
}

#[test]
fn a_frase_nasce_oculta_e_so_aparece_com_gesto() {
    let mut app = App::novo();
    app.guardar(
        Zeroizing::new(chave_de_teste().frase.to_string()),
        "73c5da0a".to_string(),
        chave_de_teste().contas,
    );
    assert_eq!(app.aba, Aba::Chave, "guardar leva para a tela Chave");

    let (terminal, _) = desenhar(&app);
    let oculta = texto(&terminal, conteudo());
    assert!(!oculta.contains("abandon"), "a frase vazou sem gesto:\n{oculta}");
    assert!(oculta.contains("73c5da0a"), "a impressão digital aparece");
    assert!(oculta.contains("bc1qcr8te4kr609gcawutmrza0j4xv80jy8z306fyu"), "os endereços aparecem");

    app.revelar_frase = true;
    let (terminal, _) = desenhar(&app);
    assert!(
        texto(&terminal, conteudo()).contains("abandon"),
        "com o gesto, a frase aparece"
    );
}

#[test]
fn cada_botao_clicavel_esta_sobre_o_proprio_rotulo() {
    /* A regra: se o desenho devolveu o retângulo como clicável, é ali que o
       rótulo foi impresso. Sem isso, o clique acerta o vazio. */
    let mut app = App::novo();
    let (terminal, mapa) = desenhar(&app);
    assert!(!mapa.acoes.is_empty(), "a tela Gerar tem botões");
    for (acao, area) in &mapa.acoes {
        let esperado = match acao {
            Acao::GerarDoSistema => "CSPRNG",
            Acao::DigitarBits => "digitar",
            _ => panic!("ação inesperada na tela Gerar: {acao:?}"),
        };
        let visto = texto(&terminal, *area);
        assert!(
            visto.contains(esperado),
            "o retângulo de {acao:?} não tem {esperado:?}, tem {visto:?}"
        );
    }

    /* Mesma conferência na tela Chave, que tem dois botões. */
    app.guardar(
        Zeroizing::new(chave_de_teste().frase.to_string()),
        "73c5da0a".to_string(),
        chave_de_teste().contas,
    );
    let (terminal, mapa) = desenhar(&app);
    let mut vistos = 0;
    for (acao, area) in &mapa.acoes {
        let esperado = match acao {
            Acao::MostrarFrase => "frase",
            Acao::MostrarChavesPrivadas => "xprv",
            _ => panic!("ação inesperada na tela Chave: {acao:?}"),
        };
        assert!(
            texto(&terminal, *area).contains(esperado),
            "o retângulo de {acao:?} não tem {esperado:?}"
        );
        vistos += 1;
    }
    assert_eq!(vistos, 2, "a tela Chave devolve os dois botões");
}

#[test]
fn as_quatro_contas_cabem_na_tela_de_chave() {
    let mut app = App::novo();
    app.guardar(
        Zeroizing::new(chave_de_teste().frase.to_string()),
        "73c5da0a".to_string(),
        chave_de_teste().contas,
    );
    let (terminal, _) = desenhar(&app);
    let corpo = texto(&terminal, conteudo());
    for id in ["bip86", "bip84", "bip49", "bip44"] {
        assert!(corpo.contains(id), "a tabela perdeu a conta {id}:\n{corpo}");
    }
    /* As chaves privadas não aparecem sem gesto. */
    assert!(!corpo.contains("zprv"), "xprv vazou sem gesto:\n{corpo}");

    app.revelar_xprv = true;
    let (terminal, _) = desenhar(&app);
    assert!(
        texto(&terminal, conteudo()).contains("zprv"),
        "com o gesto, as xprv aparecem"
    );
}

#[test]
fn o_campo_de_bits_aparece_e_mostra_a_contagem() {
    let mut app = App::novo();
    app.abrir_bits();
    for _ in 0..8 {
        app.digitar_bit('1');
    }
    let (terminal, mapa) = desenhar(&app);
    let corpo = texto(&terminal, conteudo());
    assert!(corpo.contains("8 de 256 bits"), "contagem ausente:\n{corpo}");
    assert!(corpo.contains("11111111"), "os bits aparecem em bloco");
    let acoes: Vec<Acao> = mapa.acoes.iter().map(|(a, _)| *a).collect();
    assert!(acoes.contains(&Acao::ConfirmarBits), "falta o botão de confirmar");
    assert!(acoes.contains(&Acao::CancelarBits), "falta o botão de cancelar");
}
