//! Desenho no sistema ASCII UI: um card, moldura de caracteres, uma
//! monoespaçada, sinal só do repertório `+ - | = · [ ] ▲ ▼ ◄ ► ♠ ● ○`.
//!
//! Adaptações ao terminal, e só estas (documentadas em `tui-cli/README.md`):
//! o menu é uma coluna (pedido do produto) e a régua entre menu e conteúdo é
//! vertical (`|`); não há grão, escala tipográfica, movimento nem foco visível
//! por contorno — o foco é implícito, porque o terminal tem um só.
//!
//! Os respiros são a tradução de uma linha de texto para o `--content-pad`,
//! para o padding das barras `.menu`/`.status` e para o vão do título, como no
//! `cofre-btc.html` e no Portfolio: o menu ganha uma linha em branco acima do
//! primeiro item, e o `.content` não encosta na moldura nem na régua vertical.
//!
//! O desenho devolve um `Mapa` com os retângulos clicáveis: o que aparece na
//! tela é o que o clique acerta.

use crate::app::{Aba, App};
use crate::tema::Tema;
use bip39::Language;
use ratatui::prelude::*;
use ratatui::widgets::{Paragraph, Wrap};

/// Coluna do menu. Cabe o rótulo mais longo com o marcador e o respiro.
pub const LARGURA_MENU: u16 = 18;
/// Cada item ocupa a linha do rótulo e a linha de baixo, que também é alvo.
pub const ALTURA_ITEM: u16 = 2;
/// Respiro vertical interno: uma linha em branco no topo e outra no fim do
/// conteúdo (o `--content-pad`); a coluna do menu recebe a mesma linha no topo
/// do primeiro item, como o padding de `.menu`.
pub const RESPIRO_V: u16 = 1;
/// Respiro lateral interno do conteúdo, em colunas (o `--content-pad` na
/// horizontal e o padding lateral de `.menu`/`.status`).
pub const RESPIRO_H: u16 = 2;
/// Abaixo disto não há card: só o recado.
pub const MINIMO: (u16, u16) = (40, 9);

/// As dez listas oficiais do BIP39, no próprio idioma e em ordem alfabética
/// pelo nome exibido (os nomes não latinos vêm no fim). É a única lista: a
/// tela e o teclado leem daqui.
pub const IDIOMAS: [(Language, &str); 10] = [
    (Language::Czech, "čeština"),
    (Language::English, "english"),
    (Language::Spanish, "español"),
    (Language::French, "français"),
    (Language::Italian, "italiano"),
    (Language::Portuguese, "português"),
    (Language::Japanese, "日本語"),
    (Language::SimplifiedChinese, "简体中文"),
    (Language::TraditionalChinese, "繁體中文"),
    (Language::Korean, "한국어"),
];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Acao {
    GerarDoSistema,
    DigitarBits,
    ConfirmarBits,
    CancelarBits,
    MostrarFrase,
    MostrarChavesPrivadas,
    Tema,
    /// Item da lista de idiomas escolhido: gera com aquela palavra BIP39.
    EscolherIdioma(Language),
    /// Fecha a escolha sem gerar; os bits pendentes caem.
    VoltarIdioma,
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

/// Retângulos dos itens do menu dentro da coluna. Puro: é o que o clique
/// consulta e o que o teste exercita, sem passar por terminal nenhum.
pub fn abas_de(area: Rect) -> Vec<(Aba, Rect)> {
    let mut saida = Vec::new();
    let mut y = area.y;
    for aba in Aba::TODAS {
        if y + ALTURA_ITEM > area.y + area.height {
            break;
        }
        saida.push((aba, Rect::new(area.x, y, area.width, ALTURA_ITEM)));
        y += ALTURA_ITEM;
    }
    saida
}

/* ------------------------------------------------------------------ desenho */

pub fn desenhar(f: &mut Frame, app: &App) -> Mapa {
    let t = app.tema();
    let area = f.area();
    /* O card preenche a tela: é o fundo que o `--panel` pinta no navegador. */
    f.render_widget(Paragraph::new("").style(Style::new().bg(t.panel)), area);

    if area.width < MINIMO.0 || area.height < MINIMO.1 {
        let recado = Line::from(vec![
            Span::styled("[ erro ]", Style::new().fg(t.error)),
            Span::styled(
                format!(" terminal pequeno: mínimo {} de largura e {} de altura", MINIMO.0, MINIMO.1),
                Style::new().fg(t.dim),
            ),
        ]);
        f.render_widget(Paragraph::new(recado), Rect::new(area.x, area.y, area.width, 1));
        return Mapa { abas: Vec::new(), acoes: Vec::new() };
    }

    /* Card: régua em cima, régua antes do rodapé e régua embaixo. */
    regua(f, area, area.y, &t);
    regua(f, area, area.y + area.height - 3, &t);
    regua(f, area, area.y + area.height - 1, &t);

    let corpo = Rect::new(area.x, area.y + 1, area.width, area.height - 4);
    let coluna = Rect::new(corpo.x, corpo.y, LARGURA_MENU, corpo.height);
    let conteudo = Rect::new(
        corpo.x + LARGURA_MENU,
        corpo.y,
        corpo.width - LARGURA_MENU,
        corpo.height,
    );
    let status = Rect::new(area.x, area.y + area.height - 2, area.width, 1);

    let abas = desenhar_menu(f, app, coluna, &t);
    if corpo.height > 0 {
        for y in corpo.y..corpo.y + corpo.height {
            f.render_widget(
                Paragraph::new("|").style(Style::new().fg(t.line)),
                Rect::new(coluna.x + coluna.width - 1, y, 1, 1),
            );
        }
    }

    desenhar_marca(f, conteudo, &t);
    /* O respiro interno do `.content`: a tela não encosta na moldura nem na
       régua vertical, como no sistema. */
    let tela = Rect::new(
        conteudo.x + RESPIRO_H,
        conteudo.y + RESPIRO_V,
        conteudo.width.saturating_sub(RESPIRO_H * 2),
        conteudo.height.saturating_sub(RESPIRO_V * 2),
    );
    let mut acoes = if app.idioma_pendente.is_some() {
        tela_idioma(f, app, tela, &t)
    } else {
        match app.aba {
            Aba::Gerar => tela_gerar(f, app, tela, &t),
            Aba::Chave => tela_chave(f, app, tela, &t),
            Aba::Assinar => tela_assinar(f, tela, &t),
        }
    };
    acoes.extend(desenhar_status(f, app, status, &t));

    Mapa { abas, acoes }
}

fn regua(f: &mut Frame, area: Rect, y: u16, t: &Tema) {
    let mut linha = String::with_capacity(area.width as usize);
    linha.push('+');
    linha.push_str(&"-".repeat(area.width.saturating_sub(2) as usize));
    linha.push('+');
    f.render_widget(
        Paragraph::new(linha).style(Style::new().fg(t.line)),
        Rect::new(area.x, y, area.width, 1),
    );
}

/// Título da tela: caixa alta, centralizado, com a régua `=` embaixo.
fn titulo(f: &mut Frame, area: Rect, texto: &str, t: &Tema) {
    f.render_widget(
        Paragraph::new(Line::from(texto.to_uppercase()))
            .alignment(Alignment::Center)
            .style(Style::new().fg(t.fg).add_modifier(Modifier::BOLD)),
        Rect::new(area.x, area.y, area.width, 1),
    );
    f.render_widget(
        Paragraph::new("=".repeat(area.width as usize)).style(Style::new().fg(t.line)),
        Rect::new(area.x, area.y + 1, area.width, 1),
    );
}

/// A marca do sistema: ♠ diluído no canto inferior direito do conteúdo.
fn desenhar_marca(f: &mut Frame, conteudo: Rect, t: &Tema) {
    if conteudo.width > 0 && conteudo.height > 0 {
        f.render_widget(
            Paragraph::new("♠").style(Style::new().fg(t.watermark)),
            Rect::new(conteudo.x + conteudo.width - 1, conteudo.y + conteudo.height - 1, 1, 1),
        );
    }
}

fn desenhar_menu(f: &mut Frame, app: &App, coluna: Rect, t: &Tema) -> Vec<(Aba, Rect)> {
    let interno = Rect::new(
        coluna.x + 1,
        coluna.y + RESPIRO_V,
        coluna.width.saturating_sub(2),
        coluna.height.saturating_sub(RESPIRO_V),
    );
    let abas = abas_de(interno);
    /* Com a escolha de idioma aberta, o menu fica sem marca e sem clique: a
       tela nova é quem responde, como a tela de idiomas do sistema. */
    let modal = app.idioma_pendente.is_some();
    for (aba, r) in &abas {
        let atual = !modal && *aba == app.aba;
        /* Item em vigor: --support e o marcador. Os demais: --accent, como
           todo controle do sistema. Nada de fundo preenchido. */
        let (cor, marcador) = if atual {
            (t.support, "►")
        } else {
            (t.accent, " ")
        };
        f.render_widget(
            Paragraph::new(Line::from(format!("{} {}", marcador, aba.rotulo().to_uppercase())))
                .style(Style::new().fg(cor)),
            Rect::new(r.x, r.y, r.width, 1),
        );
    }
    if modal {
        Vec::new()
    } else {
        abas
    }
}

fn desenhar_status(f: &mut Frame, app: &App, status: Rect, t: &Tema) -> Vec<(Acao, Rect)> {
    let contas = app.chave.as_ref().map(|c| c.contas.len()).unwrap_or(0);
    let esquerda = if contas == 0 {
        "[ vazio ]".to_string()
    } else {
        format!("[ {contas} contas ]")
    };
    f.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled(esquerda, Style::new().fg(t.dim)),
            Span::styled("  ·  sem rede", Style::new().fg(t.dim)),
        ])),
        Rect::new(
            status.x + RESPIRO_H,
            status.y,
            status.width.saturating_sub(RESPIRO_H * 2),
            1,
        ),
    );

    /* Botão de tema: ○ no escuro, ● no claro, como no rodapé do sistema. */
    let glifo = if app.claro { "●" } else { "○" };
    let x = status.x + status.width.saturating_sub(RESPIRO_H + 1);
    f.render_widget(
        Paragraph::new(Line::from(glifo)).style(Style::new().fg(t.accent)),
        Rect::new(x, status.y, 1, 1),
    );
    vec![(Acao::Tema, Rect::new(x, status.y, 1, 1))]
}

/* ------------------------------------------------------------------ idioma */

/// A escolha da lista de palavras: uma tela no fluxo, não uma camada. Os dez
/// nomes ficam no próprio idioma, em caixa alta porque são ação. O ► marca o
/// foco de teclado, como no menu; a escolha anterior não é lembrada.
fn tela_idioma(f: &mut Frame, app: &App, area: Rect, t: &Tema) -> Vec<(Acao, Rect)> {
    titulo(f, area, "Idioma", t);
    let mut acoes = Vec::new();
    let topo = area.y + 3;
    escrever(
        f,
        area,
        topo,
        1,
        vec![metadado(
            "gera a frase na lista escolhida; setas e Enter, ou clique.".to_string(),
            t,
        )],
        t,
    );

    let mut y = topo + 2;
    for (i, (lang, nome)) in IDIOMAS.iter().enumerate() {
        if y >= area.y + area.height {
            break;
        }
        let (cor, marcador) = if i == app.foco_idioma {
            (t.support, "►")
        } else {
            (t.accent, " ")
        };
        f.render_widget(
            Paragraph::new(Line::from(format!("{} {}", marcador, nome.to_uppercase())))
                .style(Style::new().fg(cor)),
            Rect::new(area.x, y, area.width, 1),
        );
        acoes.push((Acao::EscolherIdioma(*lang), Rect::new(area.x, y, area.width, 1)));
        y += 1;
    }

    /* O voltar não age se não couber: retângulo fora da tela viraria clique
       no vazio (ou na barra de status, que tem o próprio botão). */
    if y + 1 < area.y + area.height {
        let voltar = acao(f, area, y + 1, "voltar", "esc", t);
        acoes.push((Acao::VoltarIdioma, voltar));
    }
    acoes
}

/// Rótulo de ação: caixa alta em `--accent`, sem preenchimento, com o atalho
/// como metadado em colchetes ao lado. Devolve o retângulo do rótulo.
fn acao(f: &mut Frame, area: Rect, y: u16, rotulo: &str, atalho: &str, t: &Tema) -> Rect {
    let texto = rotulo.to_uppercase();
    let largura = (texto.chars().count() as u16).min(area.width);
    f.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled(texto, Style::new().fg(t.accent)),
            Span::styled(format!("  [ {atalho} ]"), Style::new().fg(t.dim)),
        ])),
        Rect::new(area.x, y, area.width, 1),
    );
    Rect::new(area.x, y, largura, 1)
}

/// Prosa: lista com marcador `-` em `--support`, como no sistema.
fn lista(linhas: &[&str], t: &Tema) -> Vec<Line<'static>> {
    linhas
        .iter()
        .map(|texto| {
            Line::from(vec![
                Span::styled("- ", Style::new().fg(t.support)),
                Span::styled(texto.to_string(), Style::new().fg(t.fg)),
            ])
        })
        .collect()
}

fn escrever(f: &mut Frame, area: Rect, y: u16, altura: u16, linhas: Vec<Line>, t: &Tema) {
    if altura == 0 || y >= area.y + area.height {
        return;
    }
    let disponivel = (area.y + area.height).saturating_sub(y).min(altura);
    f.render_widget(
        Paragraph::new(linhas)
            .wrap(Wrap { trim: false })
            .style(Style::new().fg(t.fg)),
        Rect::new(area.x, y, area.width, disponivel),
    );
}

fn metadado(texto: String, t: &Tema) -> Line<'static> {
    Line::from(Span::styled(texto, Style::new().fg(t.dim)))
}

/* ------------------------------------------------------------------- gerar */

fn tela_gerar(f: &mut Frame, app: &App, area: Rect, t: &Tema) -> Vec<(Acao, Rect)> {
    titulo(f, area, "Gerar", t);
    let mut acoes = Vec::new();
    let topo = area.y + 3;

    if let Some(bits) = app.bits_digitados() {
        escrever(
            f,
            area,
            topo,
            1,
            vec![metadado(
                "256 bits, só 0 e 1. Enter confirma, Esc cancela.".to_string(),
                t,
            )],
            t,
        );

        /* .field-box: régua em cima, fio nos lados, régua embaixo, e o valor
           dentro. A caixa é o campo; o texto digitado mora nela. */
        let caixa = Rect::new(area.x, topo + 2, area.width, 3);
        regua(f, caixa, caixa.y, t);
        regua(f, caixa, caixa.y + 2, t);
        f.render_widget(
            Paragraph::new("|").style(Style::new().fg(t.accent)),
            Rect::new(caixa.x, caixa.y + 1, 1, 1),
        );
        f.render_widget(
            Paragraph::new("|").style(Style::new().fg(t.accent)),
            Rect::new(caixa.x + caixa.width - 1, caixa.y + 1, 1, 1),
        );

        let mut mostrados = String::new();
        for (i, c) in bits.chars().enumerate() {
            if i > 0 && i % 8 == 0 {
                mostrados.push(' ');
            }
            mostrados.push(c);
        }
        f.render_widget(
            Paragraph::new(Line::from(vec![
                Span::styled(mostrados, Style::new().fg(t.fg)),
                Span::styled("_", Style::new().fg(t.accent)),
            ])),
            Rect::new(caixa.x + 2, caixa.y + 1, caixa.width.saturating_sub(3), 1),
        );

        /* Contador: --warning no limite, --dim no resto. */
        let cor = if bits.len() >= 256 { t.warning } else { t.dim };
        f.render_widget(
            Paragraph::new(Line::from(Span::styled(
                format!("[ {} de 256 bits ]", bits.len()),
                Style::new().fg(cor),
            ))),
            Rect::new(caixa.x, caixa.y + 3, caixa.width, 1),
        );

        let y = caixa.y + 5;
        acoes.push((Acao::ConfirmarBits, acao(f, area, y, "confirmar", "enter", t)));
        acoes.push((Acao::CancelarBits, acao(f, area, y + 1, "cancelar", "esc", t)));
        return acoes;
    }

    let mut linhas = vec![Line::from("256 bits entram no BIP39 e viram a frase de 24 palavras."), Line::from("")];
    linhas.extend(lista(&[
        "o dado físico não depende de gerador: 1, 2 ou 3 valem 0 e 4, 5 ou 6 valem 1;",
        "o CSPRNG do sistema serve quando você não tem 256 lançamentos.",
    ], t));
    let mut altura = linhas.len() as u16;
    if let Some(aviso) = &app.aviso {
        linhas.push(Line::from(""));
        linhas.push(Line::from(vec![
            Span::styled("[ erro ] ", Style::new().fg(t.error)),
            Span::styled(aviso.clone(), Style::new().fg(t.error)),
        ]));
        altura += 2;
    }
    escrever(f, area, topo, altura, linhas, t);

    /* As ações vêm logo depois do texto, como o envio do formulário no
       sistema: nada de buraco entre a prosa e o botão. */
    let y = topo + altura + 1;
    acoes.push((
        Acao::GerarDoSistema,
        acao(f, area, y, "gerar com o CSPRNG do sistema", "enter", t),
    ));
    acoes.push((Acao::DigitarBits, acao(f, area, y + 1, "digitar 256 bits", "b", t)));
    acoes
}

/* ------------------------------------------------------------------- chave */

fn tela_chave(f: &mut Frame, app: &App, area: Rect, t: &Tema) -> Vec<(Acao, Rect)> {
    titulo(f, area, "Chave", t);
    let mut acoes = Vec::new();
    let topo = area.y + 3;

    let Some(chave) = &app.chave else {
        escrever(
            f,
            area,
            topo,
            4,
            vec![
                metadado("[ vazio ] nenhuma chave nesta sessão".to_string(), t),
                Line::from(""),
                Line::from("Use Gerar. A frase nunca é gravada em disco por este binário."),
            ],
            t,
        );
        return acoes;
    };

    let frase = if app.revelar_frase {
        chave.frase.to_string()
    } else {
        "[ oculta ]".to_string()
    };
    let cor_frase = if app.revelar_frase { t.warning } else { t.dim };
    escrever(
        f,
        area,
        topo,
        4,
        vec![
            Line::from(vec![
                Span::styled("impressão digital  ", Style::new().fg(t.dim)),
                Span::styled(chave.fingerprint.clone(), Style::new().fg(t.fg).add_modifier(Modifier::BOLD)),
            ]),
            Line::from(vec![
                Span::styled("frase              ", Style::new().fg(t.dim)),
                Span::styled(frase, Style::new().fg(cor_frase)),
            ]),
            Line::from(""),
            metadado("as quatro contas do Cofre: mesmos caminhos, mesmos endereços.".to_string(), t),
        ],
        t,
    );

    /* Contas como itens: uma linha de título (id, tipo, caminho) e o endereço
       inteiro embaixo. Endereço truncado não serve para conferir. */
    let mut linhas = Vec::new();
    for c in &chave.contas {
        linhas.push(Line::from(vec![
            Span::styled(
                c.id.to_string(),
                Style::new().fg(t.fg).add_modifier(Modifier::BOLD),
            ),
            Span::styled(format!("  {}", c.kind), Style::new().fg(t.fg_weak)),
            Span::styled(format!("  {}", c.path), Style::new().fg(t.dim)),
        ]));
        linhas.push(Line::from(Span::styled(
            c.recebimento.clone(),
            Style::new().fg(t.fg),
        )));
    }

    let corpo_y = topo + 5;
    let disponivel = (area.y + area.height).saturating_sub(corpo_y + 3);
    if app.revelar_xprv {
        let mut chaves = Vec::new();
        for c in &chave.contas {
            chaves.push(Line::from(vec![
                Span::styled(format!("{}  xprv", c.id), Style::new().fg(t.dim)),
                Span::styled("   (111 caracteres, quebram conforme a largura)", Style::new().fg(t.dim)),
            ]));
            chaves.push(Line::from(Span::styled(c.xprv.clone(), Style::new().fg(t.warning))));
            chaves.push(Line::from(Span::styled(c.xpub.clone(), Style::new().fg(t.fg))));
        }
        /* Não corta chave ao meio em silêncio: ou cabe, ou diz que não cabe. */
        let precisa = (chaves.len() as u16) * 2;
        if precisa <= disponivel {
            escrever(f, area, corpo_y, disponivel, chaves, t);
        } else {
            escrever(
                f,
                area,
                corpo_y,
                disponivel,
                vec![
                    metadado("[ ... ] as chaves não cabem na altura do terminal".to_string(), t),
                    Line::from(""),
                    Line::from("Aumente a janela e use x de novo."),
                ],
                t,
            );
        }
    } else {
        escrever(f, area, corpo_y, disponivel, linhas, t);
    }

    let y = area.y + area.height.saturating_sub(3);
    acoes.push((Acao::MostrarFrase, acao(f, area, y, "mostrar frase", "r", t)));
    acoes.push((
        Acao::MostrarChavesPrivadas,
        acao(f, area, y + 1, "mostrar chaves privadas", "x", t),
    ));
    acoes
}

/* ---------------------------------------------------------------- assinar */

fn tela_assinar(f: &mut Frame, area: Rect, t: &Tema) -> Vec<(Acao, Rect)> {
    titulo(f, area, "Assinar", t);
    let topo = area.y + 3;

    f.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled("[ em breve ] ", Style::new().fg(t.dim)),
            Span::styled("este binário ainda não lê PSBT e não assina.", Style::new().fg(t.dim)),
        ])),
        Rect::new(area.x, topo, area.width, 1),
    );

    let mut linhas = vec![Line::from("O que falta, na ordem do tui-cli/README.md:"), Line::from("")];
    linhas.extend(lista(&[
        "ler PSBT v0 e mostrar valor, destino, troco, taxa e avisos, como o analyzePsbt do Cofre;",
        "assinar ECDSA RFC 6979 e Schnorr BIP340;",
        "conferir a assinatura no Bitcoin Core antes de publicar.",
    ], t));
    linhas.push(Line::from(""));
    linhas.push(Line::from("Enquanto isso, use o cofre-btc.html: ele já revisa e assina PSBT v0."));
    escrever(f, area, topo + 2, area.height.saturating_sub(9), linhas, t);

    let y = area.y + area.height.saturating_sub(3);
    f.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled("[ erro ] ", Style::new().fg(t.error)),
            Span::styled(
                "não use este binário para transações reais",
                Style::new().fg(t.error).add_modifier(Modifier::BOLD),
            ),
        ])),
        Rect::new(area.x, y, area.width, 1),
    );
    Vec::new()
}

#[cfg(test)]
mod testes {
    use super::*;

    fn area() -> Rect {
        Rect::new(0, 0, 18, 20)
    }

    #[test]
    fn os_tres_itens_ficam_empilhados_e_nao_se_sobrepoem() {
        let abas = abas_de(area());
        assert_eq!(abas.len(), 3);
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
        assert_eq!(mapa.aba_em(Position::new(40, gerar.y)), None);
        assert_eq!(mapa.aba_em(Position::new(1, chave.y + 2 + 2)), None, "fora da lista");
    }

    #[test]
    fn coluna_curta_mostra_so_o_que_cabe() {
        assert_eq!(abas_de(Rect::new(0, 0, 18, 3)).len(), 1);
        assert_eq!(abas_de(Rect::new(0, 0, 18, 4)).len(), 2);
        assert_eq!(abas_de(Rect::new(0, 0, 18, 6)).len(), 3);
        assert_eq!(abas_de(Rect::new(0, 0, 18, 0)).len(), 0);
    }
}
