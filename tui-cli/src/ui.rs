//! Desenho e áreas clicáveis. O desenho devolve um `Mapa`: o que estava na tela
//! vira alvo de clique na mesma posição. Sem estado escondido de geometria.

use crate::app::{Aba, App};
use ratatui::prelude::*;
use ratatui::widgets::{Block, Borders, Paragraph, Row, Table, Wrap};

pub const LARGURA_MENU: u16 = 22;
/// Cada item do menu ocupa duas linhas; a linha seguinte separa.
pub const ALTURA_ITEM: u16 = 2;

/// O que o clique (ou a tecla) pode acionar numa tela.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Acao {
    GerarDoSistema,
    DigitarBits,
    ConfirmarBits,
    CancelarBits,
    MostrarFrase,
    MostrarChavesPrivadas,
}

pub struct Mapa {
    pub abas: Vec<(Aba, Rect)>,
    pub acoes: Vec<(Acao, Rect)>,
}

impl Mapa {
    pub fn aba_em(&self, pos: Position) -> Option<Aba> {
        self.abas
            .iter()
            .find(|(_, r)| dentro(*r, pos))
            .map(|(a, _)| *a)
    }

    pub fn acao_em(&self, pos: Position) -> Option<Acao> {
        self.acoes
            .iter()
            .find(|(_, r)| dentro(*r, pos))
            .map(|(a, _)| *a)
    }
}

fn dentro(r: Rect, pos: Position) -> bool {
    pos.x >= r.x && pos.x < r.x + r.width && pos.y >= r.y && pos.y < r.y + r.height
}

/// Retângulos dos itens do menu dentro de `area` (a área interna da coluna).
/// Puro e determinístico: é o que o clique consulta e o que o teste exercita.
pub fn abas_de(area: Rect) -> Vec<(Aba, Rect)> {
    let mut saida = Vec::new();
    let mut y = area.y;
    for aba in Aba::TODAS {
        if y + ALTURA_ITEM > area.y + area.height {
            break;
        }
        saida.push((aba, Rect::new(area.x, y, area.width, ALTURA_ITEM)));
        y += ALTURA_ITEM + 1;
    }
    saida
}

/* ------------------------------------------------------------------ desenho */

pub fn desenhar(f: &mut Frame, app: &App) -> Mapa {
    let colunas = Layout::horizontal([Constraint::Length(LARGURA_MENU), Constraint::Min(20)])
        .split(f.area());

    let abas = desenhar_menu(f, app, colunas[0]);
    let acoes = match app.aba {
        Aba::Gerar => tela_gerar(f, app, colunas[1]),
        Aba::Chave => tela_chave(f, app, colunas[1]),
        Aba::Assinar => tela_assinar(f, app, colunas[1]),
    };

    Mapa { abas, acoes }
}

fn desenhar_menu(f: &mut Frame, app: &App, area: Rect) -> Vec<(Aba, Rect)> {
    let bloco = Block::new()
        .borders(Borders::RIGHT)
        .border_style(Style::new().fg(Color::DarkGray))
        .title(Line::from(" cofre ").style(Style::new().fg(Color::Cyan).add_modifier(Modifier::BOLD)));
    let interno = bloco.inner(area);
    f.render_widget(bloco, area);

    let abas = abas_de(interno);
    for (aba, r) in &abas {
        let selecionada = *aba == app.aba;
        let estilo = if selecionada {
            Style::new().fg(Color::Black).bg(Color::Cyan).add_modifier(Modifier::BOLD)
        } else {
            Style::new().fg(Color::Gray)
        };
        let marcador = if selecionada { "▶" } else { " " };
        let texto = format!("{} {}. {}", marcador, aba.indice() + 1, aba.rotulo());
        f.render_widget(Paragraph::new(Line::from(texto)).style(estilo), *r);
    }

    /* Rodapé da coluna: o que o teclado faz. */
    if interno.height > 10 {
        let dica = Rect::new(interno.x, interno.y + interno.height - 4, interno.width, 4);
        f.render_widget(
            Paragraph::new(vec![
                Line::from("q  sair"),
                Line::from("↑↓ mover"),
                Line::from("⏎  abrir"),
                Line::from("ou clique"),
            ])
            .style(Style::new().fg(Color::DarkGray)),
            dica,
        );
    }
    abas
}

fn titulo(f: &mut Frame, area: Rect, texto: &str) -> Rect {
    let bloco = Block::new().borders(Borders::TOP).border_style(Style::new().fg(Color::DarkGray));
    let linha = Rect::new(area.x, area.y, area.width, 1);
    f.render_widget(
        Paragraph::new(Line::from(format!(" {texto} "))
            .style(Style::new().fg(Color::Cyan).add_modifier(Modifier::BOLD))),
        linha,
    );
    let corpo = bloco.inner(Rect::new(area.x, area.y + 1, area.width, area.height.saturating_sub(1)));
    corpo
}

/// Desenha um "botão" de uma linha e devolve o retângulo clicável.
fn botao(f: &mut Frame, area: Rect, y: u16, rotulo: &str) -> Rect {
    let largura = (rotulo.chars().count() as u16 + 4).min(area.width.saturating_sub(2));
    let r = Rect::new(area.x + 1, y, largura, 1);
    f.render_widget(
        Paragraph::new(Line::from(format!(" {rotulo} ")).alignment(Alignment::Center))
            .style(Style::new().fg(Color::Black).bg(Color::Cyan)),
        r,
    );
    r
}

fn paragrafo(f: &mut Frame, area: Rect, y: u16, altura: u16, linhas: Vec<Line>) {
    if altura == 0 {
        return;
    }
    let r = Rect::new(area.x + 1, y, area.width.saturating_sub(2), altura);
    f.render_widget(Paragraph::new(linhas).wrap(Wrap { trim: false }), r);
}

/* ------------------------------------------------------------------- gerar */

fn tela_gerar(f: &mut Frame, app: &App, area: Rect) -> Vec<(Acao, Rect)> {
    let corpo = titulo(f, area, "Gerar — 256 bits de entropia");
    let mut acoes = Vec::new();

    let mut linhas = vec![
        Line::from("256 bits entram no BIP39 e viram a frase de 24 palavras."),
        Line::from(""),
        Line::from(Span::styled(
            "O dado físico é a fonte que não depende de gerador: 1, 2 ou 3 valem 0 e 4, 5 ou 6 valem 1.",
            Style::new().fg(Color::Gray),
        )),
        Line::from(Span::styled(
            "O CSPRNG do sistema é a alternativa quando você não tem 256 lançamentos.",
            Style::new().fg(Color::Gray),
        )),
        Line::from(""),
    ];

    if let Some(bits) = app.bits_digitados() {
        linhas.push(Line::from(Span::styled(
            "Digite os 256 bits (só 0 e 1). Enter confirma, Esc cancela.",
            Style::new().fg(Color::Yellow),
        )));
        linhas.push(Line::from(""));
        /* Os bits aparecem em blocos de 8, para a conferência a olho. */
        let mut mostrados = String::new();
        for (i, c) in bits.chars().enumerate() {
            if i > 0 && i % 8 == 0 {
                mostrados.push(' ');
            }
            mostrados.push(c);
        }
        linhas.push(Line::from(format!("{mostrados}_")));
        linhas.push(Line::from(format!("{} de 256 bits", bits.len())));
    } else if let Some(aviso) = &app.aviso {
        linhas.push(Line::from(Span::styled(aviso.clone(), Style::new().fg(Color::Red))));
    }

    paragrafo(f, corpo, corpo.y, corpo.height.saturating_sub(4), linhas);

    let y = corpo.y + corpo.height.saturating_sub(3);
    if app.entrada_bits.is_some() {
        acoes.push((Acao::ConfirmarBits, botao(f, corpo, y, "confirmar (Enter)")));
        acoes.push((Acao::CancelarBits, botao(f, corpo, y + 2, "cancelar (Esc)")));
    } else {
        acoes.push((Acao::GerarDoSistema, botao(f, corpo, y, "gerar com o CSPRNG do sistema")));
        acoes.push((Acao::DigitarBits, botao(f, corpo, y + 2, "digitar 256 bits")));
    }
    acoes
}

/* ------------------------------------------------------------------- chave */

fn tela_chave(f: &mut Frame, app: &App, area: Rect) -> Vec<(Acao, Rect)> {
    let corpo = titulo(f, area, "Chave — contas desta sessão");
    let mut acoes = Vec::new();

    let Some(chave) = &app.chave else {
        paragrafo(
            f,
            corpo,
            corpo.y,
            corpo.height,
            vec![
                Line::from("Nenhuma chave aberta nesta sessão."),
                Line::from(""),
                Line::from(Span::styled(
                    "Use Gerar. A frase nunca é gravada em disco por este binário.",
                    Style::new().fg(Color::Gray),
                )),
            ],
        );
        return acoes;
    };

    let frase = if app.revelar_frase {
        chave.frase.to_string()
    } else {
        "•••• •••• •••• •••• •••• ••••    (r para mostrar)".to_string()
    };

    let linhas = vec![
        Line::from(vec![
            Span::styled("impressão digital  ", Style::new().fg(Color::DarkGray)),
            Span::styled(chave.fingerprint.clone(), Style::new().add_modifier(Modifier::BOLD)),
        ]),
        Line::from(vec![
            Span::styled("frase             ", Style::new().fg(Color::DarkGray)),
            Span::styled(frase, Style::new().fg(Color::Yellow)),
        ]),
        Line::from(""),
        Line::from(Span::styled(
            "Estas quatro contas são as do Cofre: os mesmos caminhos, os mesmos endereços.",
            Style::new().fg(Color::Gray),
        )),
        Line::from(""),
    ];

    paragrafo(f, corpo, corpo.y, 6.min(corpo.height), linhas);

    let tabela_y = corpo.y + 8;
    let resta = corpo.height.saturating_sub(10);
    if resta >= 6 {
        let cabecalho = Row::new(vec!["id", "caminho", "tipo", "endereço 0/0"])
            .style(Style::new().fg(Color::Cyan).add_modifier(Modifier::BOLD));
        let linhas_tabela: Vec<Row> = chave
            .contas
            .iter()
            .map(|c| {
                Row::new(vec![
                    c.id.to_string(),
                    c.path.to_string(),
                    c.kind.to_string(),
                    c.recebimento.clone(),
                ])
            })
            .collect();
        let tabela = Table::new(
            linhas_tabela,
            [
                Constraint::Length(6),
                Constraint::Length(13),
                Constraint::Length(12),
                Constraint::Min(10),
            ],
        )
        .header(cabecalho);
        f.render_widget(
            tabela,
            Rect::new(corpo.x + 1, tabela_y, corpo.width.saturating_sub(2), 6.min(resta)),
        );
    }

    if app.revelar_xprv && tabela_y + 6 < corpo.y + corpo.height {
        let y = tabela_y + 6;
        let mut linhas_chave = Vec::new();
        for c in &chave.contas {
            linhas_chave.push(Line::from(Span::styled(
                format!("{}  xprv", c.id),
                Style::new().fg(Color::DarkGray),
            )));
            linhas_chave.push(Line::from(c.xprv.clone()));
            linhas_chave.push(Line::from(Span::styled(
                format!("{}  xpub", c.id),
                Style::new().fg(Color::DarkGray),
            )));
            linhas_chave.push(Line::from(c.xpub.clone()));
        }
        /* Para antes dos botões do rodapé: nada é desenhado por cima deles. */
        let altura = corpo.height.saturating_sub((y - corpo.y) + 3);
        paragrafo(f, corpo, y, altura, linhas_chave);
    }

    let y = corpo.y + corpo.height.saturating_sub(2);
    acoes.push((Acao::MostrarFrase, botao(f, corpo, y, "mostrar/ocultar frase (r)")));
    acoes.push((Acao::MostrarChavesPrivadas, botao(f, corpo, y + 1, "mostrar/ocultar xprv (x)")));
    acoes
}

/* ---------------------------------------------------------------- assinar */

fn tela_assinar(f: &mut Frame, app: &App, area: Rect) -> Vec<(Acao, Rect)> {
    let corpo = titulo(f, area, "Assinar — ainda não implementado");
    let _ = app;
    paragrafo(
        f,
        corpo,
        corpo.y,
        corpo.height,
        vec![
            Line::from(Span::styled(
                "Este binário NÃO lê PSBT e NÃO assina nada.",
                Style::new().fg(Color::Red).add_modifier(Modifier::BOLD),
            )),
            Line::from(""),
            Line::from("O que falta, na ordem do tui-cli/README.md:"),
            Line::from(""),
            Line::from("  1. ler PSBT v0 e mostrar valor, destino, troco, taxa e avisos"),
            Line::from("     (tela igual à do analyzePsbt do Cofre);"),
            Line::from("  2. assinar ECDSA RFC 6979 e Schnorr BIP340;"),
            Line::from("  3. conferir a assinatura no Bitcoin Core antes de publicar."),
            Line::from(""),
            Line::from(Span::styled(
                "Enquanto isso, use o cofre-btc.html: ele já revisa e assina PSBT v0.",
                Style::new().fg(Color::Gray),
            )),
        ],
    );
    Vec::new()
}

#[cfg(test)]
mod testes {
    use super::*;

    fn area() -> Rect {
        Rect::new(0, 0, 22, 20)
    }

    #[test]
    fn os_tres_itens_ficam_empilhados_e_nao_se_sobrepoem() {
        let abas = abas_de(area());
        assert_eq!(abas.len(), 3, "três itens cabem numa coluna de 20 linhas");
        assert_eq!(abas[0].0, Aba::Gerar);
        assert_eq!(abas[1].0, Aba::Chave);
        assert_eq!(abas[2].0, Aba::Assinar);
        for par in abas.windows(2) {
            let (_, a) = par[0];
            let (_, b) = par[1];
            assert!(a.y + a.height <= b.y, "itens não se sobrepõem");
        }
    }

    #[test]
    fn o_clique_cai_no_item_certo_e_fora_nao_cai_em_nada() {
        let mapa = Mapa { abas: abas_de(area()), acoes: Vec::new() };
        let (_, gerar) = mapa.abas[0];
        let (_, chave) = mapa.abas[1];
        let (_, assinar) = mapa.abas[2];
        assert_eq!(mapa.aba_em(Position::new(1, gerar.y)), Some(Aba::Gerar));
        assert_eq!(mapa.aba_em(Position::new(1, chave.y + 1)), Some(Aba::Chave));
        assert_eq!(mapa.aba_em(Position::new(1, assinar.y)), Some(Aba::Assinar));
        /* A linha de separação entre dois itens não é de ninguém. */
        assert_eq!(mapa.aba_em(Position::new(1, gerar.y + gerar.height)), None);
        /* Fora da coluna. */
        assert_eq!(mapa.aba_em(Position::new(40, gerar.y)), None);
    }

    #[test]
    fn coluna_curta_mostra_so_o_que_cabe() {
        /* Dois itens de 2 linhas com 1 de separação precisam de 5 linhas. */
        assert_eq!(abas_de(Rect::new(0, 0, 22, 4)).len(), 1, "4 linhas cabem um item");
        assert_eq!(abas_de(Rect::new(0, 0, 22, 5)).len(), 2, "5 linhas cabem dois");
        assert_eq!(abas_de(Rect::new(0, 0, 22, 0)).len(), 0, "sem altura, sem item");
    }

    #[test]
    fn acao_tambem_e_clicavel() {
        let mapa = Mapa {
            abas: abas_de(area()),
            acoes: vec![(Acao::GerarDoSistema, Rect::new(30, 10, 20, 1))],
        };
        assert_eq!(mapa.acao_em(Position::new(35, 10)), Some(Acao::GerarDoSistema));
        assert_eq!(mapa.acao_em(Position::new(35, 11)), None);
    }
}
