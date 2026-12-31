//! Desenho no sistema ASCII UI: um card, moldura de caracteres, uma
//! monoespaçada, sinal só do repertório `+ - | = · [ ] ▲ ▼ ◄ ► ♠ ● ○`.
//!
//! Adaptações ao terminal, e só estas (documentadas em `cofre-btc/README.md`):
//! o menu é uma coluna (pedido do produto) e a régua entre menu e conteúdo é
//! vertical (`|`); não há grão, escala tipográfica, movimento nem foco visível
//! por contorno — o foco é implícito, porque o terminal tem um só. O hover do
//! sistema chega sem a transição: o rótulo sob o ponteiro troca de `--accent`
//! para `--fg` (VG-EFE-08).
//!
//! O conteúdo que passa da altura rola em todas as telas com `PgUp`/`PgDn` e
//! com as setas ▲/▼ do sistema (VG-BOT-03), na última coluna do conteúdo e só
//! do lado em que ainda há conteúdo; o clique na seta rola uma página.
//!
//! Os respiros são a tradução de uma linha de texto para o `--content-pad`,
//! para o padding das barras `.menu`/`.status` e para o vão do título, como no
//! Monitor BTC: o menu ganha uma linha em branco acima do primeiro item, e o
//! `.content` não encosta na moldura nem na régua vertical.
//!
//! O desenho devolve um `Mapa` com os retângulos clicáveis: o que aparece na
//! tela é o que o clique acerta.

use crate::app::{
    Aba, AcaoRevisao, App, CampoImportacao, CampoPassfrase, Contexto, Fonte, Tela, ITENS_IDIOMA_UI,
    LANCAMENTOS, PALAVRAS,
};
use crate::i18n::{Chave as Txt, IdiomaUi, TODOS as IDIOMAS_UI};
use crate::nucleo::bip39::Idioma;
use crate::nucleo::segredo::Zeravel;
use crate::qr;
use crate::tela::{
    largura_texto, Alignment, Color, Frame, Line, Modifier, Paragraph, Position, Rect, Span, Style,
    Wrap,
};
use crate::tema::Tema;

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
/// Abaixo disto não há card: só o recado. A altura comporta as três abas e o
/// `sair` na coluna do menu.
pub const MINIMO: (u16, u16) = (40, 12);
/// Medida de leitura do texto corrido (`--measure: 72ch` no sistema): a
/// coluna da prosa para aqui e se centraliza no card.
pub const LARGURA_TEXTO: u16 = 72;

/// Cores fixas do QR: o código precisa de contraste preto/branco para o
/// leitor óptico, independente do tema da sessão (inclusive `NO_COLOR`).
const QR_ESCURO: Color = Color::Rgb(0, 0, 0);
const QR_CLARO: Color = Color::Rgb(255, 255, 255);

/// As dez listas oficiais do BIP39, no próprio idioma. O português abre a
/// lista; as outras seguem em ordem alfabética pelo nome exibido (os nomes não
/// latinos vêm no fim). É a única lista: a tela e o teclado leem daqui.
pub const IDIOMAS: [(Idioma, &str); 10] = [
    (Idioma::Portuguese, "português"),
    (Idioma::Czech, "čeština"),
    (Idioma::English, "english"),
    (Idioma::Spanish, "español"),
    (Idioma::French, "français"),
    (Idioma::Italian, "italiano"),
    (Idioma::Japanese, "日本語"),
    (Idioma::ChineseSimplified, "简体中文"),
    (Idioma::ChineseTraditional, "繁體中文"),
    (Idioma::Korean, "한국어"),
];

/// Itens da tela da lista BIP39: os dez nomes e o voltar, que fecha a lista.
pub const ITENS_IDIOMA: usize = IDIOMAS.len() + 1;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Acao {
    /// Tela inicial: abre a escolha de idioma e gera com o CSPRNG.
    IniciarGerar,
    /// Tela inicial: abre a importação das 24 palavras.
    IniciarRestaurar,
    /// Tela inicial: abre a explicação do que é a ferramenta.
    Sobre,
    /// Fecha a tela `Sobre` e devolve à tela inicial.
    FecharSobre,
    /// Encerra a sessão; nada é gravado.
    Sair,
    Tema,
    /// Item da lista de idiomas escolhido: abre a fonte de entropia.
    EscolherIdioma(Idioma),
    /// Fecha a escolha sem gerar; os lançamentos pendentes caem.
    VoltarIdioma,
    /// Fecha a escolha da fonte e volta à lista de idiomas.
    VoltarFonte,
    /// Fonte de entropia escolhida depois do idioma.
    EscolherFonte(Fonte),
    /// Lançamento registrado pelo clique em moeda ou dado.
    RegistrarLancamento(usize),
    /// Fecha a coleta sem gerar; os lançamentos pendentes caem.
    CancelarColeta,
    /// Desfaz o último lançamento da coleta (o botão `desfazer`).
    DesfazerColeta,
    /// Foca um campo da janela da passphrase do keygen.
    FocarPassfrase(CampoPassfrase),
    /// Gera a chave com a passphrase em vigor.
    ConfirmarPassfrase,
    /// Fecha a passphrase e devolve à fonte de entropia.
    VoltarPassfrase,
    /// Foca um campo da importação.
    FocarImportacao(CampoImportacao),
    /// Sugestão do autocompletar escolhida pelo clique.
    EscolherSugestao(usize),
    ConfirmarImportacao,
    CancelarImportacao,
    /// Entrada do navegador; o índice é o da lista em vigor.
    EntradaArquivo(usize),
    /// Sai do foco da lista: volta ao menu. A revisão não fica por baixo
    /// dela — quando há PSBT carregado, a lista fecha.
    SairDaLista,
    /// Assina o PSBT em revisão e grava na pasta do original.
    AssinarPsbt,
    /// Descarta o PSBT em revisão e devolve a lista da pasta dele.
    CancelarAnalise,
    /// Seta de rolagem: sobe (`-1`) ou desce (`1`) uma página, como as setas
    /// ▲/▼ do sistema (VG-BOT-03 e VG-EFE-04).
    Rolar(i32),
    /// Botão de um BIP na aba QRCode: mostra o QR daquela conta.
    EscolherContaQrcode(usize),
    /// Botão de idioma do rodapé: abre a tela de idiomas da interface.
    AbrirIdiomaUi,
    /// Tela de idiomas: escolhe o automático e fecha.
    EscolherIdiomaUiAuto,
    /// Tela de idiomas: escolhe um dos nove idiomas e fecha.
    EscolherIdiomaUi(IdiomaUi),
    /// Tela de idiomas: fecha sem trocar.
    VoltarIdiomaUi,
}

/// Retângulo clicável de um item do menu: a aba e a área que responde a ela.
pub type AlvoAba = (Aba, Rect);

/// Retângulo clicável de uma ação da tela.
pub type AlvoAcao = (Acao, Rect);

#[derive(Default)]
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

/// O retângulo que o ponteiro acende. A precedência é a do clique: a aba do
/// menu antes das ações, e as setas ▲/▼ já vêm primeiro no mapa (VG-BOT-03).
fn alvo_apontado(mapa: &Mapa, ponteiro: Option<(u16, u16)>) -> Option<Rect> {
    let pos = Position::new(ponteiro?.0, ponteiro?.1);
    mapa.abas
        .iter()
        .map(|(_, r)| *r)
        .chain(mapa.acoes.iter().map(|(_, r)| *r))
        .find(|r| dentro(*r, pos))
}

/// Hover (VG-EFE-08) no terminal, onde não há transição: o rótulo sob o
/// ponteiro troca de `--accent` para `--fg` no mesmo desenho. Só as células em
/// `--accent` trocam, como o `:hover` do CSS, que não pinta o item em vigor
/// (`--support`, sem hover) nem o que está fora de alcance (`--dim`, VG-BOT-09);
/// o `►` do foco continua em `--support`, porque marca a posição, não a cor de
/// estado.
fn acender_apontado(f: &mut Frame, alvo: Rect, t: &Tema) {
    let buf = f.buffer_mut();
    for y in alvo.y..alvo.y.saturating_add(alvo.height) {
        for x in alvo.x..alvo.x.saturating_add(alvo.width) {
            if let Some(celula) = buf.cell_mut((x, y)) {
                if celula.fg == t.accent {
                    celula.set_fg(t.fg);
                }
            }
        }
    }
}

/// Retângulos dos itens do menu dentro da coluna. Puro: é o que o clique
/// consulta e o que o teste exercita, sem passar por terminal nenhum.
pub fn abas_de(area: Rect) -> Vec<AlvoAba> {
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
    /* Só os quadros que podem mostrar segredo (palavras da importação,
    passphrase e tela Chave com a chave aberta) são marcados para o `Buffer`
    zerar as células ao cair; as demais telas não pagam escrita volátil por
    glifo. */
    let sensivel = matches!(app.contexto(), Contexto::Importacao | Contexto::Passfrase)
        || (app.contexto() == Contexto::Chave && app.chave.is_some());
    f.buffer_mut().definir_sensivel(sensivel);
    /* O card preenche a tela: é o fundo que o `--panel` pinta no navegador. */
    f.render_widget(Paragraph::new("").style(Style::new().bg(t.panel)), area);

    if area.width < MINIMO.0 || area.height < MINIMO.1 {
        let lang = app.idioma_ui;
        let recado = Line::from(vec![
            Span::styled(
                format!("[ {} ]", lang.t(Txt::Erro)),
                Style::new().fg(t.error),
            ),
            Span::styled(
                format!(
                    " {}",
                    lang.fmt(
                        Txt::TerminalPequeno,
                        &[&MINIMO.0.to_string(), &MINIMO.1.to_string()]
                    )
                ),
                Style::new().fg(t.dim),
            ),
        ]);
        f.render_widget(
            Paragraph::new(recado),
            Rect::new(area.x, area.y, area.width, 1),
        );
        return Mapa {
            abas: Vec::new(),
            acoes: Vec::new(),
        };
    }

    /* Card: régua em cima, régua antes do rodapé e régua embaixo. */
    regua(f, area, area.y, &t);
    regua(f, area, area.y + area.height - 3, &t);
    regua(f, area, area.y + area.height - 1, &t);

    /* A tela inicial não tem coluna de menu: as duas opções ficam no centro
    do card, empilhadas, e o clique acerta o rótulo. */
    let corpo = Rect::new(area.x, area.y + 1, area.width, area.height - 4);
    let status = Rect::new(area.x, area.y + area.height - 2, area.width, 1);

    let (tela, borda, abas, mut acoes) = if app.inicial {
        let borda = corpo;
        let corpo = Rect::new(
            corpo.x + RESPIRO_H,
            corpo.y + RESPIRO_V,
            corpo.width.saturating_sub(RESPIRO_H * 2),
            corpo.height.saturating_sub(RESPIRO_V * 2),
        );
        (corpo, borda, Vec::new(), Vec::new())
    } else {
        let coluna = Rect::new(corpo.x, corpo.y, LARGURA_MENU, corpo.height);
        let conteudo = Rect::new(
            corpo.x + LARGURA_MENU,
            corpo.y,
            corpo.width.saturating_sub(LARGURA_MENU),
            corpo.height,
        );
        let (abas, sair) = desenhar_menu(f, app, coluna, &t);
        if corpo.height > 0 {
            for y in corpo.y..corpo.y + corpo.height {
                f.render_widget(
                    Paragraph::new("|").style(Style::new().fg(t.line)),
                    Rect::new(coluna.x + coluna.width - 1, y, 1, 1),
                );
            }
        }
        /* O respiro interno do `.content`: a tela não encosta na moldura nem na
        régua vertical, como no sistema. */
        let tela = Rect::new(
            conteudo.x + RESPIRO_H,
            conteudo.y + RESPIRO_V,
            conteudo.width.saturating_sub(RESPIRO_H * 2),
            conteudo.height.saturating_sub(RESPIRO_V * 2),
        );
        let acoes = sair.into_iter().collect();
        (tela, conteudo, abas, acoes)
    };

    /* A rolagem pertence à tela em vigor: trocar de tela volta ao topo, e o
    desenho de cada tela mede o que sobra para as setas ▲/▼. */
    app.preparar_rolagem(tela_em_vigor(app));
    app.rolagem_max.set(0);
    app.rolagem_topo.set(tela.y);
    app.rolagem_altura.set(tela.height);

    match app.contexto() {
        Contexto::Importacao => acoes.extend(tela_importar(f, app, tela, &t)),
        Contexto::Coleta => acoes.extend(tela_coleta(f, app, tela, &t)),
        Contexto::Passfrase => acoes.extend(tela_passfrase(f, app, tela, &t)),
        Contexto::IdiomaEscolhido => acoes.extend(tela_fonte(f, app, tela, &t)),
        Contexto::IdiomaPendente => acoes.extend(tela_idioma(f, app, tela, &t)),
        Contexto::IdiomaUi => acoes.extend(tela_idioma_ui(f, app, tela, &t)),
        Contexto::Sobre => acoes.extend(tela_sobre(f, app, tela, &t)),
        Contexto::Inicial => acoes.extend(tela_inicial(f, app, tela, &t)),
        Contexto::Sair => acoes.extend(tela_sair(f, app, tela, &t)),
        Contexto::Chave => acoes.extend(tela_chave(f, app, tela, &t)),
        /* O QR usa a altura inteira do painel de conteúdo, mas o título
        respeita o mesmo respiro das demais telas. A zona de silêncio de 4
        módulos nos quatro lados é exigida também na vertical; em janela que
        não comporta o código com ela a aba mostra o aviso, sem cortar o QR. */
        Contexto::Qrcode => acoes.extend(tela_qrcode(f, app, tela, borda, &t)),
        Contexto::Lista
        | Contexto::ListaSemFoco
        | Contexto::Revisao
        | Contexto::RevisaoAssinada
        | Contexto::RevisaoSemAssinar
        | Contexto::Assinar => acoes.extend(tela_assinar(f, app, tela, &t)),
    }
    /* A marca entra depois das telas: o `Paragraph` de cada uma pinta a área
    toda com `--fg` e trocaria a cor do glifo se ele viesse antes. No QRCode
    ela fica de fora: a zona de silêncio branca precisa ficar limpa. */
    if app.contexto() != Contexto::Qrcode {
        desenhar_marca(f, tela, &t);
    }
    acoes.extend(desenhar_status(f, app, status, &t));

    /* As setas entram por último no desenho (ficam sobre a borda do conteúdo)
    e primeiro no mapa de clique: elas mandam na própria coluna. A coluna é a
    última do conteúdo, no respiro da direita, onde nenhum texto é escrito. */
    let mut setas = desenhar_setas(f, borda, &t, app);
    setas.extend(acoes);
    let mapa = Mapa { abas, acoes: setas };
    /* O hover é a última pincelada, sobre o retângulo do próprio mapa: o
    ponteiro acende exatamente o que o clique acertaria. */
    if let Some(alvo) = alvo_apontado(&mapa, app.ponteiro) {
        acender_apontado(f, alvo, &t);
    }
    mapa
}

/// A tela que o desenho vai mostrar, na mesma ordem da escolha em `desenhar`.
fn tela_em_vigor(app: &App) -> Tela {
    match app.contexto() {
        Contexto::Importacao => Tela::Importar,
        Contexto::Coleta => Tela::Coleta,
        Contexto::Passfrase => Tela::Passfrase,
        Contexto::IdiomaEscolhido => Tela::Fonte,
        Contexto::IdiomaPendente => Tela::Idioma,
        Contexto::IdiomaUi => Tela::IdiomaUi,
        Contexto::Sobre => Tela::Sobre,
        Contexto::Inicial => Tela::Inicial,
        Contexto::Sair => Tela::Sair,
        Contexto::Chave => Tela::Chave,
        Contexto::Qrcode => Tela::Qrcode,
        /* Lista e revisão têm rolagens de unidades diferentes (itens e
        linhas): cada uma tem a sua `Tela`, e a troca entre elas zera a
        rolagem sem depender de reset manual. */
        Contexto::Lista | Contexto::ListaSemFoco => Tela::Lista,
        Contexto::Revisao
        | Contexto::RevisaoAssinada
        | Contexto::RevisaoSemAssinar
        | Contexto::Assinar => Tela::Revisao,
    }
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

/// A marca do sistema: ♠ diluído no canto inferior direito do conteúdo, só
/// onde a tela não escreveu nada. Se o conteúdo ocupa a célula, a marca não
/// aparece: ela fica atrás do texto, como no sistema.
fn desenhar_marca(f: &mut Frame, conteudo: Rect, t: &Tema) {
    if conteudo.width == 0 || conteudo.height == 0 {
        return;
    }
    let pos = Position::new(
        conteudo.x + conteudo.width - 1,
        conteudo.y + conteudo.height - 1,
    );
    if let Some(celula) = f.buffer_mut().cell_mut(pos) {
        if celula.symbol() == " " {
            celula.set_symbol("♠");
            celula.set_fg(t.watermark);
        }
    }
}

fn desenhar_menu(
    f: &mut Frame,
    app: &App,
    coluna: Rect,
    t: &Tema,
) -> (Vec<AlvoAba>, Option<AlvoAcao>) {
    let interno = Rect::new(
        coluna.x + 1,
        coluna.y + RESPIRO_V,
        coluna.width.saturating_sub(2),
        coluna.height.saturating_sub(RESPIRO_V),
    );
    let abas = abas_de(interno);
    /* Com uma tela em fluxo aberta (idioma, coleta, passphrase, importação ou
    sobre), o menu fica sem marca e sem clique: a tela nova é quem responde.
    A lista de arquivos não é uma delas: ela mora dentro da aba Assinar, e o
    menu continua alcançável. */
    let modal = app.idioma_ui_pendente
        || app.idioma_pendente
        || app.idioma_escolhido.is_some()
        || app.coleta.is_some()
        || app.passfrase.is_some()
        || app.importacao.is_some()
        || app.sobre;
    /* A revisão do PSBT e a lista de arquivos moram dentro da aba Assinar:
    o ► da coluna continua marcando a aba em vigor enquanto o foco está na
    janela, como no QRCode. Só o `sair` deixa de receber o ► quando o foco
    está fora da coluna. */
    let foco_fora_do_menu = app.foco_na_lista() || app.em_revisao();
    for (aba, r) in &abas {
        /* Um só item da coluna fica verde: o que está em foco. A aba em vigor
        continua em --support com o ►, mesmo quando a lista ou a revisão está
        com o teclado; os demais são --accent. Nada de fundo preenchido. */
        let atual = Aba::TODAS.iter().position(|a| a == aba) == Some(app.foco_menu);
        let em_foco = !modal && atual;
        let cor = if !modal && atual { t.support } else { t.accent };
        let marcador = if em_foco { "►" } else { " " };
        f.render_widget(
            Paragraph::new(Line::from(format!(
                "{} {}",
                marcador,
                rotulo_aba(*aba, app.idioma_ui).to_uppercase()
            )))
            .style(Style::new().fg(cor)),
            Rect::new(r.x, r.y, r.width, 1),
        );
    }
    /* `sair` fecha a lista, na mesma coluna e no mesmo passo dos itens. Não é
    uma aba: o foco das setas chega nele e só o Enter, o `Esc` ou o clique o
    acionam. */
    let y = interno.y + (abas.len() as u16) * ALTURA_ITEM;
    let sair = if !modal && y < interno.y + interno.height {
        /* Em foco, o `sair` recebe o mesmo tratamento dos demais botões:
        rótulo em --support, como o item selecionado de qualquer tela. */
        let em_foco = !foco_fora_do_menu && app.sair_em_foco();
        let marcador = if em_foco { "►" } else { " " };
        let cor = if em_foco { t.support } else { t.accent };
        f.render_widget(
            Paragraph::new(Line::from(format!(
                "{marcador} {}",
                app.idioma_ui.t(Txt::Sair).to_uppercase()
            )))
            .style(Style::new().fg(cor)),
            Rect::new(interno.x, y, interno.width, 1),
        );
        Some((Acao::Sair, Rect::new(interno.x, y, interno.width, 1)))
    } else {
        None
    };
    if modal {
        (Vec::new(), None)
    } else {
        (abas, sair)
    }
}

/// Rótulo da aba do menu no idioma em vigor.
fn rotulo_aba(aba: Aba, lang: IdiomaUi) -> &'static str {
    match aba {
        Aba::Chave => lang.t(Txt::Chave),
        Aba::Qrcode => lang.t(Txt::Qrcode),
        Aba::Assinar => lang.t(Txt::Assinar),
    }
}

/// Rótulo da fonte de entropia no idioma em vigor.
fn rotulo_fonte(fonte: Fonte, lang: IdiomaUi) -> &'static str {
    match fonte {
        Fonte::Automatico => lang.t(Txt::Automatico),
        Fonte::Moeda => lang.t(Txt::Moeda),
        Fonte::Dado => lang.t(Txt::Dado),
    }
}

/// Opções de lançamento da fonte no idioma em vigor (`cara`/`coroa` mudam;
/// as faces do dado são dígitos).
fn opcoes_fonte(fonte: Fonte, lang: IdiomaUi) -> Vec<&'static str> {
    match fonte {
        Fonte::Automatico => Vec::new(),
        Fonte::Moeda => vec![lang.t(Txt::Cara), lang.t(Txt::Coroa)],
        Fonte::Dado => fonte.opcoes().to_vec(),
    }
}

/// Os atalhos globais valem neste contexto? Ficam fora dos campos de texto
/// da passphrase (do keygen e da importação), onde os sinais são texto.
fn globais_visiveis(app: &App) -> bool {
    match app.contexto() {
        Contexto::Passfrase => !app
            .passfrase
            .as_ref()
            .is_some_and(|p| p.campo == CampoPassfrase::Texto),
        Contexto::Importacao => !app
            .importacao
            .as_ref()
            .is_some_and(|i| i.campo == CampoImportacao::Passphrase),
        _ => true,
    }
}

/// Atalhos da tela em vigor, com os globais do rodapé primeiro (`+` abre os
/// idiomas e `-` troca o tema), exibidos em todas as telas, exceto quando o
/// foco está num campo de texto da passphrase ou da importação: ali os sinais
/// entram como texto e os atalhos globais não funcionam, então a legenda não
/// os anuncia. A legenda é metadado: caixa normal, colchetes e `--dim`.
fn atalhos(app: &App) -> Vec<String> {
    let lang = app.idioma_ui;
    let mut lista = Vec::new();
    if globais_visiveis(app) {
        lista.push(format!("[ + ] {}", lang.t(Txt::Idioma)));
        lista.push(format!("[ - ] {}", lang.t(Txt::Tema)));
    }
    let globais = lista.len();
    lista.extend(atalhos_da_tela(app));
    /* O passo de página só entra quando o desenho da tela em vigor mediu
    conteúdo além da janela (`rolagem_max`); fica logo depois dos atalhos
    globais. */
    if app.rolagem_max.get() > 0 {
        let posicao = if globais == 0 {
            usize::from(!lista.is_empty())
        } else {
            globais
        };
        lista.insert(posicao, format!("[ pgup/pgdn ] {}", lang.t(Txt::Rolar)));
    }
    lista
}

/// Atalhos próprios de cada tela, sem os globais e sem o de rolagem, que
/// depende do desenho.
fn atalhos_da_tela(app: &App) -> Vec<String> {
    let lang = app.idioma_ui;
    let mover = || format!("[ ▲ ▼ ] {}", lang.t(Txt::Mover));
    let voltar = || format!("[ esc ] {}", lang.t(Txt::Voltar));
    let cancelar = || format!("[ esc ] {}", lang.t(Txt::Cancelar));
    let sair = || format!("[ esc ] {}", lang.t(Txt::Sair));
    match app.contexto() {
        Contexto::Importacao => {
            let mut lista = Vec::new();
            match app.importacao.as_ref() {
                /* Nas palavras, as setas percorrem as sugestões. */
                Some(imp) if matches!(imp.campo, CampoImportacao::Palavra(_)) => {
                    lista.push(format!("[ ▲ ▼ ] {}", lang.t(Txt::Sugestoes)));
                }
                /* Fora das palavras, as setas percorrem as opções do menu,
                mesmo quando o `importar` está inativo (passphrase e cancelar
                continuam alcançáveis). */
                Some(_) => lista.push(mover()),
                None => {}
            }
            lista.push(format!("[ ◄ ► ] {}", lang.t(Txt::Palavras)));
            /* A legenda do Enter aparece só quando o Enter confirma de fato a
            importação: mnemônico válido, palavras confirmadas e foco na
            passphrase ou no botão `importar` (no `cancelar`, o Enter cancela;
            na lista de palavras, confirma a palavra/sugestão). */
            if app
                .importacao
                .as_ref()
                .is_some_and(|i| i.enter_confirma_importacao())
            {
                lista.push(format!("[ enter ] {}", lang.t(Txt::Importar)));
            }
            lista.push(cancelar());
            lista
        }
        Contexto::Coleta => {
            let mut lista = if app.coleta.as_ref().is_some_and(|c| c.fonte == Fonte::Dado) {
                vec![
                    format!("[ ▲ ▼ ◄ ► ] {}", lang.t(Txt::Mover)),
                    format!("[ 1-6 ] {}", lang.t(Txt::Registrar)),
                ]
            } else {
                vec![
                    mover(),
                    format!("[ 1 ] {}", lang.t(Txt::Cara)),
                    format!("[ 2 ] {}", lang.t(Txt::Coroa)),
                ]
            };
            /* O atalho só aparece quando o botão `desfazer` está ativo. */
            if app.coleta.as_ref().is_some_and(|c| c.pode_desfazer()) {
                lista.push(format!("[ backspace ] {}", lang.t(Txt::Desfazer)));
            }
            lista.push(cancelar());
            lista
        }
        Contexto::Passfrase => {
            let mut lista = vec![mover()];
            /* No `cancelar`, o Enter fecha a janela em vez de criar a chave. */
            if app.passfrase.as_ref().is_some_and(|p| {
                matches!(p.campo, CampoPassfrase::Texto | CampoPassfrase::BotaoCriar)
            }) {
                lista.push(format!("[ enter ] {}", lang.t(Txt::Criar)));
            }
            lista.push(cancelar());
            lista
        }
        Contexto::IdiomaEscolhido => vec![
            mover(),
            format!("[ 1 ] {}", lang.t(Txt::Automatico)),
            format!("[ 2 ] {}", lang.t(Txt::Moeda)),
            format!("[ 3 ] {}", lang.t(Txt::Dado)),
            voltar(),
        ],
        Contexto::IdiomaPendente => vec![
            mover(),
            format!("[ 0-9 ] {}", lang.t(Txt::Escolher)),
            voltar(),
        ],
        Contexto::IdiomaUi => vec![mover(), voltar()],
        Contexto::Sobre => vec![voltar()],
        Contexto::Sair => vec![
            mover(),
            format!("[ 1 ] {}", lang.t(Txt::Chave)),
            format!("[ 2 ] {}", lang.t(Txt::Qrcode).to_lowercase()),
            format!("[ 3 ] {}", lang.t(Txt::Assinar)),
            sair(),
        ],
        Contexto::Inicial => vec![
            mover(),
            format!("[ 1 ] {}", lang.t(Txt::Gerar)),
            format!("[ 2 ] {}", lang.t(Txt::Restaurar)),
            format!("[ 3 ] {}", lang.t(Txt::Sobre)),
            sair(),
        ],
        /* A janela Chave só aparece com uma chave na sessão: a lista de
        atalhos é uma só, sem a importação (que vive na tela inicial). */
        Contexto::Chave => vec![
            mover(),
            format!("[ 1 ] {}", lang.t(Txt::Chave)),
            format!("[ 2 ] {}", lang.t(Txt::Qrcode).to_lowercase()),
            format!("[ 3 ] {}", lang.t(Txt::Assinar)),
            sair(),
        ],
        Contexto::Qrcode => vec![
            mover(),
            format!("[ ◄ ► ] {}", lang.t(Txt::Conta)),
            format!("[ 1 ] {}", lang.t(Txt::Chave)),
            format!("[ 2 ] {}", lang.t(Txt::Qrcode).to_lowercase()),
            format!("[ 3 ] {}", lang.t(Txt::Assinar)),
            sair(),
        ],
        Contexto::Lista => vec![mover(), voltar()],
        /* A lista está à vista, mas o foco ainda é do menu: o Enter volta a
        entrar nela (sem legenda antes de o operador entrar na lista), e o
        Esc encerra a sessão como nos menus Chave e Sair. */
        Contexto::ListaSemFoco => vec![
            mover(),
            format!("[ 1 ] {}", lang.t(Txt::Chave)),
            format!("[ 2 ] {}", lang.t(Txt::Qrcode).to_lowercase()),
            format!("[ 3 ] {}", lang.t(Txt::Assinar)),
            sair(),
        ],
        Contexto::Revisao => {
            let mut lista = vec![mover()];
            if app.revisao_ate_o_fim() {
                if app.confirmacao_armada() {
                    lista.push(format!("[ 9 ] {}", lang.t(Txt::Confirmar)));
                } else {
                    lista.push(format!("[ 9 ] {}", lang.t(Txt::Assinar)));
                }
            }
            lista.push(cancelar());
            lista
        }
        /* Revisão de confirmação, depois de assinar: o `voltar` é o único
        botão e fica fora de `acoes_revisao()`, sem navegação de ações; a
        legenda anuncia o Esc (o Enter também volta à lista de arquivos). */
        Contexto::RevisaoAssinada => vec![voltar()],
        /* Revisão sem o que assinar (PSBT já assinado antes desta sessão): o
        Enter aciona o único botão, o `cancelar`, como o Esc ou o clique. */
        Contexto::RevisaoSemAssinar => vec![cancelar()],
        Contexto::Assinar => vec![
            mover(),
            format!("[ 1 ] {}", lang.t(Txt::Chave)),
            format!("[ 2 ] {}", lang.t(Txt::Qrcode).to_lowercase()),
            format!("[ 3 ] {}", lang.t(Txt::Assinar)),
            sair(),
        ],
    }
}

/// Legenda que cabe na largura: o item seguinte só entra se couber inteiro,
/// para nenhum atalho aparecer cortado ao meio. A medida é a da tela (colunas),
/// a mesma de `Line::width()`: `▲` e `►` ocupam uma coluna cada, não três.
fn legenda(app: &App, largura: u16) -> String {
    let mut saida = String::new();
    let mut usado = 0usize;
    for item in atalhos(app) {
        let largura_item = Line::from(item.as_str()).width();
        let extra = if saida.is_empty() {
            largura_item
        } else {
            largura_item + 3
        };
        if usado + extra > largura as usize {
            break;
        }
        if !saida.is_empty() {
            saida.push_str(" · ");
        }
        saida.push_str(&item);
        usado += extra;
    }
    saida
}

/// Rodapé: o botão de idioma à esquerda, antes da legenda dos atalhos, e, à
/// direita, a impressão digital (quando há chave) e o botão de tema — o tema
/// ocupa o canto oposto ao idioma. O botão de idioma mostra o código do idioma
/// em vigor; enquanto a tela de idiomas está aberta ele é o item em vigor
/// (`--support`) e não age.
fn desenhar_status(f: &mut Frame, app: &App, status: Rect, t: &Tema) -> Vec<AlvoAcao> {
    let lang = app.idioma_ui;
    let mut acoes = Vec::new();
    let largura_idioma = 2u16;

    /* Botão de idioma: ocupa o canto esquerdo do rodapé, antes dos atalhos. */
    let x_idioma = status.x + RESPIRO_H;
    /* Separador entre o botão de idioma e a legenda dos atalhos, o mesmo
    ponto decorativo (`·` em `--sep`) usado entre a impressão digital e o
    botão de tema. */
    let x_sep_idioma = x_idioma + largura_idioma + 1;

    /* Botão de tema: ○ no escuro, ● no claro, como no rodapé do sistema,
    no canto direito, na extremidade oposta ao botão de idioma. */
    let glifo = if app.claro { "●" } else { "○" };
    let x_tema = status.x + status.width.saturating_sub(RESPIRO_H + 1);
    let cor_idioma = if app.idioma_ui_pendente {
        t.support
    } else {
        t.accent
    };
    f.render_widget(
        Paragraph::new(Line::from(lang.codigo())).style(Style::new().fg(cor_idioma)),
        Rect::new(x_idioma, status.y, largura_idioma, 1),
    );
    f.render_widget(
        Paragraph::new(Line::from("·")).style(Style::new().fg(t.sep)),
        Rect::new(x_sep_idioma, status.y, 1, 1),
    );
    if !app.idioma_ui_pendente && globais_visiveis(app) {
        acoes.push((
            Acao::AbrirIdiomaUi,
            Rect::new(x_idioma, status.y, largura_idioma, 1),
        ));
    }

    /* A impressão digital da chave aberta, à esquerda do botão de tema, só
    com os 8 hex em `--fg-weak`: sem chave não há o que mostrar. */
    let impressao = app.chave.as_ref().map(|chave| {
        Line::from(Span::styled(
            chave.fingerprint.clone(),
            Style::new().fg(t.fg_weak),
        ))
    });
    let largura_impressao = impressao.as_ref().map_or(0, |linha| linha.width() as u16);
    let x_antes_impressao = if let Some(linha) = impressao {
        /* Separador entre a impressão digital e o botão de tema, com uma
        coluna de respiro de cada lado. */
        let x_sep_fp = x_tema.saturating_sub(2);
        f.render_widget(
            Paragraph::new(Line::from("·")).style(Style::new().fg(t.sep)),
            Rect::new(x_sep_fp, status.y, 1, 1),
        );
        let x = x_sep_fp.saturating_sub(largura_impressao + 2);
        f.render_widget(
            Paragraph::new(linha),
            Rect::new(x, status.y, largura_impressao, 1),
        );
        x
    } else {
        x_tema
    };

    /* A legenda começa depois do botão de idioma e do separador e termina
    antes do que vem à direita (impressão digital e tema), para nenhum
    atalho ficar sob eles. */
    let x_legenda = x_sep_idioma + 2;
    let x_fim = x_antes_impressao.saturating_sub(1);
    let largura = x_fim.saturating_sub(x_legenda);
    f.render_widget(
        Paragraph::new(Line::from(legenda(app, largura))).style(Style::new().fg(t.dim)),
        Rect::new(x_legenda, status.y, largura, 1),
    );

    f.render_widget(
        Paragraph::new(Line::from(glifo)).style(Style::new().fg(t.accent)),
        Rect::new(x_tema, status.y, 1, 1),
    );
    acoes.push((Acao::Tema, Rect::new(x_tema, status.y, 1, 1)));
    acoes
}

/* ------------------------------------------------- blocos do fluxo (menu) */

/// Largura de referência dos blocos das telas do fluxo (idioma, entropia,
/// coleta e idiomas da interface): o maior rótulo que qualquer uma delas
/// mostra, as ações incluídas. O bloco é centralizado com essa largura em
/// todas, então a coluna do menu não pula de uma tela para outra; os itens
/// alinham à esquerda dentro dele.
fn largura_bloco_fluxo(lang: IdiomaUi) -> u16 {
    let idiomas = IDIOMAS.iter().map(|(_, nome)| *nome);
    let idiomas_ui = IDIOMAS_UI.iter().map(|l| l.nome());
    let fontes = Fonte::TODAS.iter().map(|fonte| rotulo_fonte(*fonte, lang));
    let lancamentos: Vec<&'static str> = Fonte::TODAS
        .iter()
        .flat_map(|fonte| opcoes_fonte(*fonte, lang))
        .collect();
    idiomas
        .chain(idiomas_ui)
        .chain(fontes)
        .chain(lancamentos)
        .chain([
            lang.t(Txt::Automatico),
            lang.t(Txt::Cancelar),
            lang.t(Txt::Voltar),
        ])
        .map(|rotulo| Line::from(rotulo.to_uppercase()).width() as u16)
        .max()
        .unwrap_or(0)
}

/// Coluna em que o bloco das telas do fluxo começa: a mesma em todas, porque a
/// largura de referência também é.
fn coluna_do_fluxo(area: Rect, lang: IdiomaUi) -> u16 {
    area.x
        + area
            .width
            .saturating_sub(largura_bloco_fluxo(lang))
            .div_ceil(2)
}

/* ------------------------------------------------------------------ idioma */

/// A escolha da lista de palavras: uma tela no fluxo, não uma camada. Os dez
/// nomes ficam no próprio idioma, em caixa alta porque são ação, numa coluna
/// só. O bloco tem a largura de referência do fluxo, fica centralizado no card
/// e alinha todos os nomes à esquerda: nomes de tamanhos diferentes não pulam
/// de coluna, nem a coluna pula de uma tela para outra. O voltar fecha a lista
/// e é o último item dela, uma linha em branco
/// depois dos nomes: setas, Tab, Enter e clique o alcançam como a um idioma. Os
/// dígitos escolhem direto pela posição 1-based, como o resto da TUI: `1`–`9`
/// são o primeiro ao nono idioma e `0` é o décimo. O ► marca o foco de
/// teclado, como no menu; a escolha anterior não é lembrada.
fn tela_idioma(f: &mut Frame, app: &App, area: Rect, t: &Tema) -> Vec<AlvoAcao> {
    let lang = app.idioma_ui;
    titulo(f, area, lang.t(Txt::ListaBip39), t);
    let mut acoes = Vec::new();

    /* Título e régua ocupam as duas primeiras linhas; o bloco (a lista, a
    linha em branco e o voltar) é centralizado no que sobra. */
    let inicio = area.y + 2;
    let disponivel = area.height.saturating_sub(2);
    let altura_bloco = ITENS_IDIOMA as u16 + 1;
    ajustar_rolagem(app, inicio, disponivel, altura_bloco);
    /* As setas andam pelos nomes e pelo voltar, que fica uma linha depois do
    último: a linha em foco manda na rolagem. */
    let linha_foco = if app.foco_idioma >= IDIOMAS.len() {
        IDIOMAS.len() as u16 + 1
    } else {
        app.foco_idioma as u16
    };
    let rolagem = rolar_ate_foco(app, disponivel, linha_foco, app.foco_idioma);
    let bloco = (inicio + disponivel.saturating_sub(altura_bloco) / 2) as i32 - rolagem as i32;

    /* Largura do bloco: a de referência do fluxo, a mesma da entropia e da
    coleta (o voltar cabe nela). O bloco inteiro é centralizado e os itens
    começam todos na mesma coluna. */
    let largura_bloco = largura_bloco_fluxo(lang);
    let x_bloco = coluna_do_fluxo(area, lang);

    for (i, (lang_bip39, nome)) in IDIOMAS.iter().enumerate() {
        let y = bloco + i as i32;
        if !na_janela(y, inicio, disponivel) {
            continue;
        }
        let y = y as u16;
        let focado = i == app.foco_idioma;
        let cor = if focado { t.support } else { t.accent };
        f.render_widget(
            Paragraph::new(nome.to_uppercase()).style(Style::new().fg(cor)),
            Rect::new(x_bloco, y, largura_bloco, 1),
        );
        if focado && x_bloco > area.x + 1 {
            f.render_widget(
                Paragraph::new("►").style(Style::new().fg(t.support)),
                Rect::new(x_bloco - 2, y, 1, 1),
            );
        }
        acoes.push((
            Acao::EscolherIdioma(*lang_bip39),
            Rect::new(area.x, y, area.width, 1),
        ));
    }

    /* O voltar não age se não couber: retângulo fora da tela viraria clique
    no vazio (ou na barra de status, que tem o próprio botão). Uma linha em
    branco separa o último nome do voltar. */
    let y = bloco + IDIOMAS.len() as i32 + 1;
    if na_janela(y, inicio, disponivel) {
        let y = y as u16;
        let focado = app.foco_idioma == IDIOMAS.len();
        let cor = if focado { t.support } else { t.accent };
        f.render_widget(
            Paragraph::new(lang.t(Txt::Voltar).to_uppercase()).style(Style::new().fg(cor)),
            Rect::new(x_bloco, y, largura_bloco, 1),
        );
        if focado && x_bloco > area.x + 1 {
            f.render_widget(
                Paragraph::new("►").style(Style::new().fg(t.support)),
                Rect::new(x_bloco - 2, y, 1, 1),
            );
        }
        acoes.push((Acao::VoltarIdioma, Rect::new(area.x, y, area.width, 1)));
    }
    acoes
}

/// Tela de idiomas da interface (`VG-IDI-01`): uma tela modal sobre a tela em
/// vigor, não uma camada. `automático` primeiro, os nove idiomas em ordem
/// alfabética pelo nome exibido e `voltar` por último, com a mesma largura de
/// referência do fluxo. O item em vigor (o automático, quando em vigor, e o
/// idioma efetivo) fica em `--support` e sai do clique, como no sistema; o
/// `►` abre no item em vigor (o automático, quando em vigor) e acompanha o
/// foco do teclado entre os disponíveis.
fn tela_idioma_ui(f: &mut Frame, app: &App, area: Rect, t: &Tema) -> Vec<AlvoAcao> {
    let lang = app.idioma_ui;
    titulo(f, area, lang.t(Txt::Idiomas), t);
    let mut acoes = Vec::new();

    let inicio = area.y + 2;
    let disponivel = area.height.saturating_sub(2);
    let antes_do_voltar = 1 + IDIOMAS_UI.len();
    let altura_bloco = ITENS_IDIOMA_UI as u16 + 1;
    ajustar_rolagem(app, inicio, disponivel, altura_bloco);
    let linha_foco = if app.foco_idioma_ui >= antes_do_voltar {
        antes_do_voltar as u16 + 1
    } else {
        app.foco_idioma_ui as u16
    };
    let rolagem = rolar_ate_foco(app, disponivel, linha_foco, app.foco_idioma_ui);
    let bloco = (inicio + disponivel.saturating_sub(altura_bloco) / 2) as i32 - rolagem as i32;

    let largura_bloco = largura_bloco_fluxo(lang);
    let x_bloco = coluna_do_fluxo(area, lang);

    for i in 0..antes_do_voltar {
        let y = bloco + i as i32;
        if !na_janela(y, inicio, disponivel) {
            continue;
        }
        let y = y as u16;
        let texto = if i == 0 {
            lang.t(Txt::Automatico).to_uppercase()
        } else {
            IDIOMAS_UI[i - 1].nome().to_uppercase()
        };
        let focado = app.foco_idioma_ui == i;
        let marcado = app.item_idioma_ui_marcado(i);
        let cor = if marcado || focado {
            t.support
        } else {
            t.accent
        };
        f.render_widget(
            Paragraph::new(texto).style(Style::new().fg(cor)),
            Rect::new(x_bloco, y, largura_bloco, 1),
        );
        if focado && x_bloco > area.x + 1 {
            f.render_widget(
                Paragraph::new("►").style(Style::new().fg(t.support)),
                Rect::new(x_bloco - 2, y, 1, 1),
            );
        }
        if !marcado {
            let acao = if i == 0 {
                Acao::EscolherIdiomaUiAuto
            } else {
                Acao::EscolherIdiomaUi(IDIOMAS_UI[i - 1])
            };
            acoes.push((acao, Rect::new(area.x, y, area.width, 1)));
        }
    }

    let y = bloco + antes_do_voltar as i32 + 1;
    if na_janela(y, inicio, disponivel) {
        let y = y as u16;
        let focado = app.foco_idioma_ui >= antes_do_voltar;
        let cor = if focado { t.support } else { t.accent };
        f.render_widget(
            Paragraph::new(lang.t(Txt::Voltar).to_uppercase()).style(Style::new().fg(cor)),
            Rect::new(x_bloco, y, largura_bloco, 1),
        );
        if focado && x_bloco > area.x + 1 {
            f.render_widget(
                Paragraph::new("►").style(Style::new().fg(t.support)),
                Rect::new(x_bloco - 2, y, 1, 1),
            );
        }
        acoes.push((Acao::VoltarIdiomaUi, Rect::new(area.x, y, area.width, 1)));
    }
    acoes
}

/* ------------------------------------------------------------------ fonte */

/// A fonte de entropia, depois do idioma: `automático` usa o CSPRNG do
/// sistema; `moeda` e `dado` abrem a coleta de 256 lançamentos. Os itens ficam
/// numa coluna só, com o rótulo em caixa alta; os rótulos começam todos na
/// mesma coluna. O voltar fecha a tela e volta à lista de idiomas: uma linha
/// em branco depois da última fonte, como nas demais telas.
fn tela_fonte(f: &mut Frame, app: &App, area: Rect, t: &Tema) -> Vec<AlvoAcao> {
    let lang = app.idioma_ui;
    titulo(f, area, lang.t(Txt::Entropia), t);
    let mut acoes = Vec::new();

    let inicio = area.y + 2;
    let disponivel = area.height.saturating_sub(2);
    /* As fontes, a linha em branco e o voltar. */
    let altura_bloco = Fonte::TODAS.len() as u16 + 2;
    ajustar_rolagem(app, inicio, disponivel, altura_bloco);
    /* O foco das setas percorre as fontes e o voltar, uma linha depois da
    última: a linha em foco manda na rolagem. */
    let linha_foco = if app.foco_fonte >= Fonte::TODAS.len() {
        Fonte::TODAS.len() as u16 + 1
    } else {
        app.foco_fonte as u16
    };
    let rolagem = rolar_ate_foco(app, disponivel, linha_foco, app.foco_fonte);
    let bloco = (inicio + disponivel.saturating_sub(altura_bloco) / 2) as i32 - rolagem as i32;

    let largura_bloco = largura_bloco_fluxo(lang);
    let x_bloco = coluna_do_fluxo(area, lang);

    for (i, fonte) in Fonte::TODAS.iter().enumerate() {
        let y = bloco + i as i32;
        if !na_janela(y, inicio, disponivel) {
            continue;
        }
        let y = y as u16;
        let focado = i == app.foco_fonte;
        let cor = if focado { t.support } else { t.accent };
        f.render_widget(
            Paragraph::new(rotulo_fonte(*fonte, lang).to_uppercase()).style(Style::new().fg(cor)),
            Rect::new(x_bloco, y, area.width.saturating_sub(x_bloco - area.x), 1),
        );
        if focado && x_bloco > area.x + 1 {
            f.render_widget(
                Paragraph::new("►").style(Style::new().fg(t.support)),
                Rect::new(x_bloco - 2, y, 1, 1),
            );
        }
        acoes.push((
            Acao::EscolherFonte(*fonte),
            Rect::new(area.x, y, area.width, 1),
        ));
    }

    /* O voltar não age se não couber: retângulo fora da tela viraria clique no
    vazio (ou na barra de status, que tem o próprio botão). Uma linha em
    branco separa a última fonte do voltar. */
    let y = bloco + Fonte::TODAS.len() as i32 + 1;
    if na_janela(y, inicio, disponivel) {
        let y = y as u16;
        let focado = app.fonte_no_voltar();
        let cor = if focado { t.support } else { t.accent };
        f.render_widget(
            Paragraph::new(lang.t(Txt::Voltar).to_uppercase()).style(Style::new().fg(cor)),
            Rect::new(x_bloco, y, largura_bloco, 1),
        );
        if focado && x_bloco > area.x + 1 {
            f.render_widget(
                Paragraph::new("►").style(Style::new().fg(t.support)),
                Rect::new(x_bloco - 2, y, 1, 1),
            );
        }
        acoes.push((Acao::VoltarFonte, Rect::new(area.x, y, area.width, 1)));
    }
    acoes
}

/* ----------------------------------------------------------------- coleta */

/// A coleta manual: o contador, a barra de 256 lançamentos e as opções, com o
/// `►` do foco. A moeda fica numa coluna (cara/coroa); o dado, em duas
/// (1 2 3 / 4 5 6), e `◄►` transita entre elas. Na moeda cada escolha registra
/// um bit; no dado, a face `1`–`6` entra na sequência ASCII do SHA-256. Aos 256
/// a frase nasce. `desfazer` desfaz o último lançamento (só age com pelo menos
/// um lançamento registrado) e `cancelar` fecha a tela; as duas vêm uma linha
/// em branco depois da última opção, na coluna da esquerda, como no idioma.
fn tela_coleta(f: &mut Frame, app: &App, area: Rect, t: &Tema) -> Vec<AlvoAcao> {
    let Some(coleta) = &app.coleta else {
        return Vec::new();
    };
    let lang = app.idioma_ui;
    titulo(f, area, rotulo_fonte(coleta.fonte, lang), t);
    let mut acoes = Vec::new();

    let opcoes = opcoes_fonte(coleta.fonte, lang);
    let colunas = coleta.colunas();
    let linhas = coleta.linhas();
    let inicio = area.y + 2;
    let disponivel = area.height.saturating_sub(2);
    /* Contador, barra, uma linha em branco, as opções, outra linha em branco
    e as duas ações (`desfazer` e `cancelar`). */
    let altura_bloco = 3 + linhas as u16 + 3;
    ajustar_rolagem(app, inicio, disponivel, altura_bloco);
    /* A grade começa na quarta linha do bloco e desce pelas colunas; as ações
    ficam uma linha depois da última. A linha em foco manda na rolagem. */
    let linha_foco = if coleta.no_cancelar() {
        linhas as u16 + 5
    } else if coleta.no_desfazer() {
        linhas as u16 + 4
    } else {
        3 + (coleta.foco % linhas) as u16
    };
    let rolagem = rolar_ate_foco(app, disponivel, linha_foco, coleta.foco);
    let bloco = (inicio + disponivel.saturating_sub(altura_bloco) / 2) as i32 - rolagem as i32;

    /* Contador: "LANÇAMENTOS  n / 256", o número em destaque. */
    let contador = Line::from(vec![
        Span::styled(
            format!("{}  ", lang.t(Txt::Lancamentos).to_uppercase()),
            Style::new().fg(t.dim),
        ),
        Span::styled(
            format!("{:03} / {LANCAMENTOS}", coleta.n),
            Style::new().fg(t.fg).add_modifier(Modifier::BOLD),
        ),
    ]);
    let largura_contador = contador.width() as u16;
    if na_janela(bloco, inicio, disponivel) {
        f.render_widget(
            Paragraph::new(contador),
            Rect::new(
                area.x + area.width.saturating_sub(largura_contador) / 2,
                bloco as u16,
                largura_contador,
                1,
            ),
        );
    }

    /* Barra: 32 células, uma por grupo de 8 lançamentos. */
    const CELULAS: u16 = (LANCAMENTOS / 8) as u16;
    if area.width >= CELULAS + 2 && na_janela(bloco + 1, inicio, disponivel) {
        let cheios = (coleta.n * CELULAS as usize / LANCAMENTOS) as u16;
        let barra = format!(
            "[{}{}]",
            "=".repeat(cheios as usize),
            "-".repeat((CELULAS - cheios) as usize)
        );
        f.render_widget(
            Paragraph::new(barra).style(Style::new().fg(t.accent)),
            Rect::new(
                area.x + area.width.saturating_sub(CELULAS + 2) / 2,
                (bloco + 1) as u16,
                CELULAS + 2,
                1,
            ),
        );
    }

    /* Largura de cada coluna: o maior rótulo dela (COROA, na moeda). As opções
    descem pela coluna (1 2 3) e só então passam para a seguinte (4 5 6). */
    let larguras: Vec<u16> = (0..colunas)
        .map(|c| {
            let de = c * linhas;
            let ate = opcoes.len().min(de + linhas);
            opcoes[de..ate]
                .iter()
                .map(|rotulo| Line::from(rotulo.to_uppercase()).width() as u16)
                .max()
                .unwrap_or(0)
        })
        .collect();
    /* Vão entre colunas: o marcador de uma não encosta no rótulo da outra. */
    const VAO_COLUNA: u16 = 4;
    /* A grade começa na coluna de referência do fluxo, a mesma do idioma e da
    entropia: a coluna do menu não pula de uma tela para outra. */
    let x_inicio = coluna_do_fluxo(area, lang);
    let topo = bloco + 3;
    for (i, rotulo) in opcoes.iter().enumerate() {
        let coluna = i / linhas;
        let y = topo + (i % linhas) as i32;
        if !na_janela(y, inicio, disponivel) {
            continue;
        }
        let y = y as u16;
        let x = x_inicio + larguras[..coluna].iter().sum::<u16>() + VAO_COLUNA * coluna as u16;
        let focado = i == coleta.foco;
        let cor = if focado { t.support } else { t.accent };
        f.render_widget(
            Paragraph::new(rotulo.to_uppercase()).style(Style::new().fg(cor)),
            Rect::new(x, y, larguras[coluna], 1),
        );
        if focado && x > area.x + 1 {
            f.render_widget(
                Paragraph::new("►").style(Style::new().fg(t.support)),
                Rect::new(x - 2, y, 1, 1),
            );
        }
        /* O retângulo cobre o marcador e o rótulo daquele item: o clique na
        coluna registra o lançamento dela, sem alcançar a vizinha. */
        let x_alvo = x.saturating_sub(2).max(area.x);
        acoes.push((
            Acao::RegistrarLancamento(i),
            Rect::new(x_alvo, y, x + larguras[coluna] - x_alvo, 1),
        ));
    }

    /* As ações ficam uma linha em branco depois da última opção, na coluna da
    esquerda da grade, em caixa alta e sem atalho ao lado: `desfazer` desfaz o
    último lançamento (inativo com zero lançamentos, como o `importar` sem
    frase válida) e `cancelar` fecha a tela sem gerar. O ► continua marcando o
    foco mesmo quando o `desfazer` está inativo; o rótulo fica em `--dim` e a
    ação não entra no mapa de cliques. Não agem se não couberem: retângulo
    fora da tela viraria clique no vazio. */
    let pode_desfazer = coleta.pode_desfazer();
    let acoes_coleta = [
        (
            lang.t(Txt::Desfazer),
            pode_desfazer,
            coleta.no_desfazer(),
            Acao::DesfazerColeta,
        ),
        (
            lang.t(Txt::Cancelar),
            true,
            coleta.no_cancelar(),
            Acao::CancelarColeta,
        ),
    ];
    for (i, (rotulo, ativo, focado, acao)) in acoes_coleta.iter().enumerate() {
        let y = topo + linhas as i32 + 1 + i as i32;
        if !na_janela(y, inicio, disponivel) {
            continue;
        }
        let y = y as u16;
        let cor = if !*ativo {
            t.dim
        } else if *focado {
            t.support
        } else {
            t.accent
        };
        f.render_widget(
            Paragraph::new(rotulo.to_uppercase()).style(Style::new().fg(cor)),
            Rect::new(x_inicio, y, area.width.saturating_sub(x_inicio - area.x), 1),
        );
        if *focado && x_inicio > area.x + 1 {
            f.render_widget(
                Paragraph::new("►").style(Style::new().fg(t.support)),
                Rect::new(x_inicio - 2, y, 1, 1),
            );
        }
        /* Inativo: o clique não faz nada e a ação não entra no mapa. */
        if *ativo {
            acoes.push((*acao, Rect::new(area.x, y, area.width, 1)));
        }
    }

    acoes
}

/// Janela da passphrase do keygen, aberta com a frase já gerada: o texto entra
/// no PBKDF2 junto com ela, e `criar` gera a chave. Vazia é o mesmo que
/// não haver passphrase. O rótulo e o valor ficam centralizados, como a
/// passphrase da importação; a legenda do vazio vem embaixo e as duas ações na
/// coluna de referência do fluxo, alinhadas ao `GERAR` da abertura e ao
/// `CANCELAR` da coleta, para a margem esquerda não pular de uma tela para a
/// outra. `cancelar` fecha a janela e devolve à fonte de entropia.
fn tela_passfrase(f: &mut Frame, app: &App, area: Rect, t: &Tema) -> Vec<AlvoAcao> {
    let lang = app.idioma_ui;
    titulo(f, area, lang.t(Txt::Passphrase), t);
    let mut acoes = Vec::new();
    let Some(passfrase) = app.passfrase.as_ref() else {
        return acoes;
    };

    /* O bloco (rótulo, valor, legenda, linha em branco e os dois botões) tem
    altura fixa e fica centralizado no que sobra abaixo da régua do título: a
    tela não pula enquanto se digita. */
    const ALTURA_BLOCO: u16 = 6;
    let janela_topo = area.y + 2;
    let altura = area.height.saturating_sub(2);
    ajustar_rolagem(app, janela_topo, altura, ALTURA_BLOCO);
    /* O rótulo abre o bloco, o `criar` vem quatro linhas depois e o `cancelar`
    logo abaixo: o campo em foco manda na rolagem. */
    let linha_foco = match passfrase.campo {
        CampoPassfrase::Texto => 0,
        CampoPassfrase::BotaoCriar => 4,
        CampoPassfrase::BotaoVoltar => 5,
    };
    let rolagem = rolar_ate_foco(app, altura, linha_foco, passfrase.campo.indice());
    let y = (janela_topo + altura.saturating_sub(ALTURA_BLOCO) / 2) as i32 - rolagem as i32;
    let visivel = |y: i32| na_janela(y, janela_topo, altura);

    let no_texto = passfrase.no_texto();

    /* O foco não desloca o texto: o rótulo é centralizado sozinho, o `►` entra
    à esquerda dele e o cursor é desenhado depois do valor. */
    if visivel(y) {
        let rotulo = lang.t(Txt::Passphrase);
        let largura = Line::from(rotulo).width() as u16;
        let x = area.x + area.width.saturating_sub(largura) / 2;
        let cor_rotulo = if no_texto { t.support } else { t.accent };
        f.render_widget(
            Paragraph::new(Line::from(Span::styled(
                rotulo,
                Style::new().fg(cor_rotulo),
            ))),
            Rect::new(x, y as u16, largura, 1),
        );
        if no_texto && x > area.x + 1 {
            f.render_widget(
                Paragraph::new("►").style(Style::new().fg(t.support)),
                Rect::new(x - 2, y as u16, 1, 1),
            );
        }
        acoes.push((
            Acao::FocarPassfrase(CampoPassfrase::Texto),
            Rect::new(area.x, y as u16, area.width, 1),
        ));
    }
    if visivel(y + 1) {
        let placeholder = !no_texto && passfrase.texto.is_empty();
        let mut valor = if placeholder {
            format!("[ {} ]", lang.t(Txt::Vazia))
        } else {
            passfrase.texto.as_str().to_string()
        };
        /* Reserva sempre a coluna do cursor, para o valor não andar ao focar. */
        valor = encurtar_inicio(&valor, area.width.saturating_sub(1) as usize);
        let largura = largura_texto(&valor) as u16;
        let x = area.x + area.width.saturating_sub(largura) / 2;
        f.render_widget(
            Paragraph::new(Line::from(Span::styled(
                valor,
                Style::new().fg(if placeholder { t.dim } else { t.fg }),
            ))),
            Rect::new(x, (y + 1) as u16, largura.max(1).min(area.width), 1),
        );
        if no_texto && x.saturating_add(largura) < area.x + area.width {
            f.render_widget(
                Paragraph::new("_").style(Style::new().fg(t.fg)),
                Rect::new(x + largura, (y + 1) as u16, 1, 1),
            );
        }
        acoes.push((
            Acao::FocarPassfrase(CampoPassfrase::Texto),
            Rect::new(area.x, (y + 1) as u16, area.width, 1),
        ));
    }

    /* Legenda do vazio: explica, sem gesto, que seguir com o campo vazio gera
    a carteira sem passphrase. */
    if visivel(y + 2) {
        f.render_widget(
            Paragraph::new(Line::from(Span::styled(
                format!("[ {} ]", lang.t(Txt::VazioGeraSemPassphrase)),
                Style::new().fg(t.dim),
            )))
            .alignment(Alignment::Center),
            Rect::new(area.x, (y + 2) as u16, area.width, 1),
        );
    }

    /* Recado do descarte: um caractere invisível foi ignorado e a chave
    derivada pode diferir da digitada. Ocupa a linha em branco entre a
    legenda e as ações, para o bloco não mudar de altura enquanto se digita. */
    if visivel(y + 3) {
        if let Some(aviso) = &passfrase.aviso {
            f.render_widget(
                Paragraph::new(Line::from(Span::styled(
                    format!("[ ! ] {aviso}"),
                    Style::new().fg(t.dim),
                )))
                .alignment(Alignment::Center),
                Rect::new(area.x, (y + 3) as u16, area.width, 1),
            );
        }
    }

    /* As duas ações ficam na coluna de referência do fluxo, com o `►` do foco,
    como os itens da abertura, do idioma, das fontes e da coleta: o olho segue
    a mesma margem esquerda de uma tela para a outra. Uma linha em branco
    separa a legenda das ações; quando um invisível foi descartado, o recado a
    ocupa. */
    let y_acoes = y + 4;
    let x_acoes = coluna_do_fluxo(area, lang);
    let itens = [
        (
            lang.t(Txt::Criar),
            CampoPassfrase::BotaoCriar,
            Acao::ConfirmarPassfrase,
        ),
        (
            lang.t(Txt::Cancelar),
            CampoPassfrase::BotaoVoltar,
            Acao::VoltarPassfrase,
        ),
    ];
    for (i, (rotulo, campo, acao)) in itens.iter().enumerate() {
        let y = y_acoes + i as i32;
        if !visivel(y) {
            continue;
        }
        let y = y as u16;
        let focado = passfrase.campo == *campo;
        let cor = if focado { t.support } else { t.accent };
        f.render_widget(
            Paragraph::new(rotulo.to_uppercase()).style(Style::new().fg(cor)),
            Rect::new(x_acoes, y, area.width.saturating_sub(x_acoes - area.x), 1),
        );
        if focado && x_acoes >= area.x + 2 {
            f.render_widget(
                Paragraph::new("►").style(Style::new().fg(t.support)),
                Rect::new(x_acoes - 2, y, 1, 1),
            );
        }
        acoes.push((*acao, Rect::new(area.x, y, area.width, 1)));
    }
    acoes
}

/// Rótulo de ação: caixa alta em `--accent`, sem preenchimento e sem o
/// atalho ao lado (os atalhos ficam na legenda do rodapé). Quando o foco do
/// teclado passa por ele, o `►` ocupa a coluna reservada à esquerda e o
/// rótulo vai para `--support`, como nos demais itens selecionáveis. Devolve
/// a linha inteira como alvo de clique, inclusive a coluna do `►`.
fn acao(f: &mut Frame, area: Rect, y: u16, rotulo: &str, focado: bool, t: &Tema) -> Rect {
    let texto = rotulo.to_uppercase();
    let cor = if focado { t.support } else { t.accent };
    let marcador = if focado { "► " } else { "  " };
    f.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled(marcador, Style::new().fg(t.support)),
            Span::styled(texto, Style::new().fg(cor)),
        ])),
        Rect::new(area.x, y, area.width, 1),
    );
    Rect::new(area.x, y, area.width, 1)
}

/// Rótulo de ação inativa, na mesma coluna de `acao`: fica em `--dim`, sem
/// `►` e sem alvo de clique, como o botão desabilitado das demais telas.
fn acao_inativa(f: &mut Frame, area: Rect, y: u16, rotulo: &str, t: &Tema) {
    f.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled("  ", Style::new().fg(t.support)),
            Span::styled(rotulo.to_uppercase(), Style::new().fg(t.dim)),
        ])),
        Rect::new(area.x, y, area.width, 1),
    );
}

/// Rótulo de ação sem o atalho ao lado, centralizado na área. O `►` marca o
/// foco de teclado, como nos demais itens selecionáveis, e o rótulo em foco
/// vai para `--support`; inativo fica em `--dim` e não recebe foco.
fn botao(
    f: &mut Frame,
    area: Rect,
    y: u16,
    rotulo: &str,
    ativo: bool,
    focado: bool,
    t: &Tema,
) -> Rect {
    let texto = rotulo.to_uppercase();
    let largura = (texto.chars().count() as u16).min(area.width);
    let x = area.x + area.width.saturating_sub(largura) / 2;
    if ativo && focado && x > area.x + 1 {
        f.render_widget(
            Paragraph::new("►").style(Style::new().fg(t.support)),
            Rect::new(x - 2, y, 1, 1),
        );
    }
    let cor = if !ativo {
        t.dim
    } else if focado {
        t.support
    } else {
        t.accent
    };
    f.render_widget(
        Paragraph::new(Line::from(Span::styled(texto, Style::new().fg(cor)))),
        Rect::new(x, y, largura, 1),
    );
    Rect::new(x, y, largura, 1)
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

fn metadado(texto: String, t: &Tema) -> Line {
    Line::from(Span::styled(texto, Style::new().fg(t.dim)))
}

/// Recado da tela (o `.status-msg` do sistema): marcador entre colchetes e
/// texto na mesma cor, alinhados à esquerda na coluna do conteúdo, nas duas
/// linhas reservadas no fim da tela — abaixo das ações e acima do respiro da
/// marca — para o corpo não pular quando o recado aparece e para o texto
/// longo quebrar em vez de sumir. O `ok` usa o `--success`, a atenção o
/// `--warning` e a falha o `--error`.
fn recado(f: &mut Frame, area: Rect, y: u16, prefixo: &str, texto: &str, cor: Color, t: &Tema) {
    escrever(
        f,
        area,
        y,
        2,
        vec![Line::from(vec![
            Span::styled(format!("{prefixo} "), Style::new().fg(cor)),
            Span::styled(texto.to_string(), Style::new().fg(cor)),
        ])],
        t,
    );
}

/// Como `escrever`, mas mostra a partir da linha `rolagem` do texto já
/// quebrado por `quebrar_estilos`: é o que deixa a tela Chave rolar sem cortar
/// chave ao meio e sem um segundo modelo de quebra. As linhas chegam na
/// largura da tela, então o desenho não envelopa de novo.
fn escrever_rolado(
    f: &mut Frame,
    area: Rect,
    y: u16,
    altura: u16,
    linhas: Vec<Line>,
    rolagem: u16,
    t: &Tema,
) {
    if altura == 0 || y >= area.y + area.height {
        return;
    }
    let disponivel = (area.y + area.height).saturating_sub(y).min(altura);
    f.render_widget(
        Paragraph::new(linhas)
            .scroll((rolagem, 0))
            .style(Style::new().fg(t.fg)),
        Rect::new(area.x, y, area.width, disponivel),
    );
}

/// Limita a rolagem da tela em vigor ao conteúdo e guarda a medida que as
/// setas e o PgUp/PgDn usam. O efeito fica em `app.rolagem` (e nas demais
/// células de medida); quem desenha lê o valor depois da chamada.
fn ajustar_rolagem(app: &App, topo: u16, altura: u16, total: u16) {
    let max = total.saturating_sub(altura);
    let rolagem = app.rolagem.get().min(max);
    app.rolagem.set(rolagem);
    app.rolagem_max.set(max);
    app.rolagem_topo.set(topo);
    app.rolagem_altura.set(altura);
    if app.em_revisao() {
        app.marcar_revisao_medida();
    }
    /* Fechar o portão no meio do desenho (redimensionamento, conteúdo novo)
    desarma a confirmação: sem isso, ela sobreviveria à perda da condição. */
    if app.em_revisao() && !app.revisao_ate_o_fim() {
        app.pedir_desarme_confirmacao();
    }
}

/// Rola o mínimo para a linha em foco ficar dentro da janela: as setas nunca
/// deixam o item focado fora da tela. O ajuste só acontece quando o foco (ou a
/// altura da janela) muda em relação ao último desenho, para o PgUp/PgDn e a
/// roda continuarem rolando livremente. Com tudo à vista (`rolagem_max` zero)
/// a rolagem fica onde está.
fn rolar_ate_foco(app: &App, altura: u16, linha_foco: u16, indice_foco: usize) -> u16 {
    let marca = (app.rolagem_tela.get(), indice_foco, linha_foco, altura);
    let atual = app.rolagem.get().min(app.rolagem_max.get());
    if app.rolagem_foco.get() == marca {
        return atual;
    }
    app.rolagem_foco.set(marca);
    let max = app.rolagem_max.get();
    if max == 0 || altura == 0 {
        return atual;
    }
    let mut nova = atual;
    if linha_foco < atual {
        nova = linha_foco;
    } else if linha_foco >= atual.saturating_add(altura) {
        nova = linha_foco + 1 - altura;
    }
    nova = nova.min(max);
    app.rolagem.set(nova);
    nova
}

/// Linha do bloco da importação em que o foco é desenhado. A conta é a do
/// desenho (grade, passphrase, contador e o painel de sugestões, que empurra
/// os botões), para mexer em `MAX_SUGESTOES` ou no `fixo` não desalinhar o
/// foco da rolagem.
fn linha_foco_importacao(campo: CampoImportacao, linhas: u16, altura_sug: u16) -> u16 {
    match campo {
        CampoImportacao::Palavra(i) => (i % linhas as usize) as u16,
        CampoImportacao::Passphrase => linhas + 1,
        CampoImportacao::BotaoImportar => linhas + 5 + altura_sug,
        CampoImportacao::BotaoCancelar => linhas + 6 + altura_sug,
    }
}

/// `y` está dentro da área que rola (o título e a régua ficam fixos). A
/// coordenada é assinada porque o bloco pode subir além do topo do terminal
/// antes de ser recortado.
fn na_janela(y: i32, topo: u16, altura: u16) -> bool {
    y >= topo as i32 && y < topo as i32 + altura as i32
}

/// Setas ▲/▼ na última coluna da área do conteúdo, só do lado em que ainda há
/// conteúdo (VG-BOT-03): `▲` acima e `▼` abaixo. Devolve os alvos de clique.
fn desenhar_setas(f: &mut Frame, area: Rect, t: &Tema, app: &App) -> Vec<AlvoAcao> {
    let mut acoes = Vec::new();
    let topo = app.rolagem_topo.get();
    let altura = app.rolagem_altura.get();
    let rolagem = app.rolagem.get();
    let max = app.rolagem_max.get();
    if area.width == 0 || altura == 0 {
        return acoes;
    }
    let x = area.x + area.width - 1;
    let acima = rolagem > 0;
    let abaixo = rolagem < max;
    /* Com uma linha visível as duas setas cairiam na mesma célula: o ▼ (há
    mais adiante) tem a vez, e no fim da rolagem sobra o ▲. */
    if altura == 1 {
        let (glifo, acao) = if abaixo {
            ("▼", Acao::Rolar(1))
        } else {
            ("▲", Acao::Rolar(-1))
        };
        if acima || abaixo {
            f.render_widget(
                Paragraph::new(glifo).style(Style::new().fg(t.accent)),
                Rect::new(x, topo, 1, 1),
            );
            acoes.push((acao, Rect::new(x, topo, 1, 1)));
        }
        return acoes;
    }
    if acima {
        f.render_widget(
            Paragraph::new("▲").style(Style::new().fg(t.accent)),
            Rect::new(x, topo, 1, 1),
        );
        acoes.push((Acao::Rolar(-1), Rect::new(x, topo, 1, 1)));
    }
    if abaixo {
        let y = topo + altura - 1;
        f.render_widget(
            Paragraph::new("▼").style(Style::new().fg(t.accent)),
            Rect::new(x, y, 1, 1),
        );
        acoes.push((Acao::Rolar(1), Rect::new(x, y, 1, 1)));
    }
    acoes
}

/* ---------------------------------------------------------------- inicial */

/// Primeira tela: `gerar`, `restaurar` e `sobre`, empilhados na coluna de
/// referência do fluxo, e `sair` uma linha abaixo. É a mesma coluna do idioma,
/// da entropia e da coleta, então o menu não pula de uma tela para outra. Nada
/// é lido nem gravado: o estado nasce vazio a cada execução.
fn tela_inicial(f: &mut Frame, app: &App, area: Rect, t: &Tema) -> Vec<AlvoAcao> {
    let lang = app.idioma_ui;
    titulo(f, area, lang.t(Txt::CofreBtc), t);
    let itens = [
        (lang.t(Txt::Gerar), Acao::IniciarGerar),
        (lang.t(Txt::Restaurar), Acao::IniciarRestaurar),
        (lang.t(Txt::Sobre), Acao::Sobre),
        (lang.t(Txt::Sair), Acao::Sair),
    ];
    let mut acoes = Vec::new();
    /* Título e régua ocupam as duas primeiras linhas; o bloco é centralizado
    no que sobra, como no da tela de idiomas. A linha em branco antes do
    `sair` separa a saída das duas ações do assinador. */
    let inicio = area.y + 2;
    let disponivel = area.height.saturating_sub(2);
    let linhas = itens.len() as u16 + 1;
    ajustar_rolagem(app, inicio, disponivel, linhas);
    /* As setas percorrem os itens; o `sair` fica uma linha abaixo do `sobre`,
    separado por uma em branco. A linha em foco manda na rolagem. */
    let linha_foco = if app.foco_inicial + 1 == itens.len() {
        app.foco_inicial as u16 + 1
    } else {
        app.foco_inicial as u16
    };
    let rolagem = rolar_ate_foco(app, disponivel, linha_foco, app.foco_inicial);
    let topo = (inicio + disponivel.saturating_sub(linhas) / 2) as i32 - rolagem as i32;
    /* Os itens alinham à esquerda na coluna de referência do fluxo, como os
    nomes do idioma e as fontes: rótulos de tamanhos diferentes não pulam de
    coluna. O `►` do foco fica na coluna à esquerda do rótulo. */
    let x = coluna_do_fluxo(area, lang);
    for (i, (rotulo, acao)) in itens.iter().enumerate() {
        let linha = if i + 1 == itens.len() {
            i as i32 + 1
        } else {
            i as i32
        };
        let y = topo + linha;
        if !na_janela(y, inicio, disponivel) {
            continue;
        }
        let y = y as u16;
        let (cor, marcador) = if i == app.foco_inicial {
            (t.support, Some("►"))
        } else {
            (t.accent, None)
        };
        let texto = rotulo.to_uppercase();
        let largura = texto.chars().count() as u16;
        f.render_widget(
            Paragraph::new(texto).style(Style::new().fg(cor)),
            Rect::new(x, y, largura, 1),
        );
        if let Some(marcador) = marcador {
            if x >= area.x + 2 {
                f.render_widget(
                    Paragraph::new(marcador).style(Style::new().fg(t.support)),
                    Rect::new(x - 2, y, 1, 1),
                );
            }
        }
        acoes.push((*acao, Rect::new(area.x, y, area.width, 1)));
    }
    acoes
}

/* ------------------------------------------------------------------ sobre */

/// O que a ferramenta é, em texto de conteúdo (caixa normal, quebrado pela
/// largura), numa coluna com a medida de leitura do sistema (72 colunas),
/// centralizada na horizontal como o bloco das telas de idioma e entropia e
/// centralizada na vertical no espaço abaixo do título; o `voltar` fica logo
/// abaixo do texto, centralizado e selecionável. Nada é lido nem gravado;
/// `Esc`, `Enter` e o clique no voltar devolvem à tela inicial. O texto diz
/// onde a frase vive: na memória da sessão e no scrollback do terminal,
/// porque é o que o desenho deixa no terminal.
fn tela_sobre(f: &mut Frame, app: &App, area: Rect, t: &Tema) -> Vec<AlvoAcao> {
    let lang = app.idioma_ui;
    titulo(f, area, lang.t(Txt::Sobre), t);
    let mut acoes = Vec::new();

    /* Três parágrafos separados por uma linha em branco. */
    let texto = [
        lang.t(Txt::SobreP1),
        lang.t(Txt::SobreP2),
        lang.t(Txt::SobreP3),
    ];
    let mut linhas: Vec<Line> = Vec::new();
    /* A coluna de leitura (`--measure: 72ch` no sistema) centralizada no
    card: as margens ficam iguais dos dois lados e as linhas alinham à
    esquerda dentro dela, como os itens do menu. */
    let largura = area.width.min(LARGURA_TEXTO);
    let x = area.x + area.width.saturating_sub(largura) / 2;
    for (i, paragrafo) in texto.iter().enumerate() {
        if i > 0 {
            linhas.push(Line::from(""));
        }
        for linha in quebrar(paragrafo, largura) {
            linhas.push(Line::from(linha));
        }
    }

    /* Título e régua ocupam as duas primeiras linhas; o bloco (texto, a linha
    em branco e o voltar) é centralizado no que sobra e rola dentro da janela
    quando não cabe, com as setas ▲/▼ do lado em que ainda há conteúdo. O
    voltar é o único item selecionável e fica no fim do bloco. */
    let inicio = area.y + 2;
    let disponivel = area.height.saturating_sub(2);
    let altura_texto = linhas.len() as u16;
    let total = altura_texto + 2;
    ajustar_rolagem(app, inicio, disponivel, total);
    let rolagem = app.rolagem.get();
    let topo = inicio + disponivel.saturating_sub(total) / 2;
    /* O texto rola dentro da janela fixa, sem passar por cima do título nem
    da régua: o `Paragraph` pinta a área toda com `--fg`, então o retângulo
    para onde a janela para, senão a régua do rodapé herda a cor do texto. */
    if disponivel > 0 {
        let altura = (inicio + disponivel).saturating_sub(topo);
        f.render_widget(
            Paragraph::new(linhas)
                .scroll((rolagem, 0))
                .style(Style::new().fg(t.fg)),
            Rect::new(x, topo, largura, altura),
        );
    }
    /* O voltar vem depois do texto e da linha em branco: no fim da rolagem,
    ele cai na última linha da janela. */
    let y_voltar = (topo + altura_texto + 1).saturating_sub(rolagem);
    if na_janela(y_voltar as i32, inicio, disponivel) {
        acoes.push((
            Acao::FecharSobre,
            botao(f, area, y_voltar, lang.t(Txt::Voltar), true, true, t),
        ));
    }
    acoes
}

/// Janela com o foco no `sair`: diz o que a ferramenta faz com os dados da
/// sessão — nada é gravado e tudo é apagado ao fechar. O texto começa no topo
/// e na margem esquerda, como nas telas Chave e Assinar; nenhuma ação nova
/// nasce aqui, porque o próprio `sair` do menu responde ao Enter, ao `Esc` e ao
/// clique.
fn tela_sair(f: &mut Frame, app: &App, area: Rect, t: &Tema) -> Vec<AlvoAcao> {
    let lang = app.idioma_ui;
    titulo(f, area, lang.t(Txt::Sair), t);
    let texto = [
        lang.t(Txt::SairP1),
        lang.t(Txt::SairP2),
        lang.t(Txt::SairP3),
    ];
    /* O texto começa na terceira linha, abaixo do título e da régua, e usa a
    largura toda da tela, à esquerda: o mesmo molde das telas Chave e Assinar.
    A quebra é feita antes do desenho, para a rolagem e as setas ▲/▼ medirem a
    mesma altura que o `Paragraph` escreve. */
    let topo = area.y + 3;
    let mut linhas: Vec<Line> = Vec::new();
    for (i, paragrafo) in texto.iter().enumerate() {
        if i > 0 {
            linhas.push(Line::from(""));
        }
        linhas.push(Line::from((*paragrafo).to_string()));
    }
    let altura = (area.y + area.height).saturating_sub(topo);
    let linhas = quebrar_estilos(linhas, area.width);
    let total = linhas.len().min(u16::MAX as usize) as u16;
    ajustar_rolagem(app, topo, altura, total);
    escrever_rolado(f, area, topo, altura, linhas, app.rolagem.get(), t);
    Vec::new()
}

/// Quebra o texto em linhas de no máximo `largura` colunas, entre palavras,
/// para o desenho saber a altura exata do bloco (é o que separa o texto do
/// `voltar` sem sobreposição). É a mesma quebra da tela Chave
/// (`quebrar_estilos`), para não haver um segundo modelo divergente.
fn quebrar(texto: &str, largura: u16) -> Vec<String> {
    quebrar_estilos(vec![Line::from(texto.to_string())], largura)
        .into_iter()
        .map(|linha| linha.spans.iter().map(|s| s.content.as_str()).collect())
        .collect()
}

/* ------------------------------------------------------------------- qrcode */

/// Aba QRCode: um QR por chave pública estendida (`xpub`), uma conta por vez,
/// com as setas ◄/► girando entre as quatro e os botões dos BIPs (um por
/// conta) na última linha do painel. Logo abaixo do QR, a uma linha de
/// distância, fica a `xpub` da conta em foco, quebrada na largura do painel.
/// O QR é desenhado com blocos (`█`,
/// `▀`, `▄`) e duas linhas de módulo por linha de terminal, o que dá módulos
/// quadrados de verdade. A zona de silêncio é de 4 módulos nos quatro lados
/// (2 linhas em cima e embaixo); em terminal que não comporta o código com
/// ela a aba explica o que falta em vez de cortar o código ou encostar a
/// margem no fundo escuro do painel.
fn tela_qrcode(f: &mut Frame, app: &App, tela: Rect, area: Rect, t: &Tema) -> Vec<AlvoAcao> {
    let lang = app.idioma_ui;
    titulo(f, tela, lang.t(Txt::Qrcode), t);
    let prefixo_erro = format!("[ {} ]", lang.t(Txt::Erro));
    let erro = |f: &mut Frame, msg: &str| {
        recado(f, tela, tela.y + 3, &prefixo_erro, msg, t.error, t);
    };
    let Some(chave) = &app.chave else {
        f.render_widget(
            Paragraph::new(metadado(
                format!("[ {} ] {}", lang.t(Txt::Vazio), lang.t(Txt::NenhumaChave)),
                t,
            )),
            Rect::new(tela.x, tela.y + 3, tela.width, 1),
        );
        return Vec::new();
    };
    let Some((indice, conta)) = app.conta_qrcode() else {
        return Vec::new();
    };
    /* O QR começa logo abaixo do título e da régua (o respiro vertical do
    painel já fica acima do título). */
    let inicio_qr = tela.y + 2;
    /* A chave pública da conta em foco fica abaixo do QR, quebrada na
    largura do painel (são 111 caracteres, mais do que uma linha em 100
    colunas), centralizada como o código. */
    let linhas_xpub = quebrar_estilos(
        vec![Line::from(Span::styled(
            conta.xpub.clone(),
            Style::new().fg(t.fg),
        ))],
        area.width,
    );
    let altura_xpub = linhas_xpub.len() as u16;
    /* Os botões dos BIPs ficam na última linha do painel, abaixo do QR e da
    xpub, na mesma coluna centralizada: um por conta, em caixa alta, com o
    `►` à esquerda do que está em foco (o clique também escolhe a conta). */
    const VAO_BOTAO: u16 = 3;
    let y_botoes = area.y + area.height.saturating_sub(1);
    let largura_botao = |id: &str| 2 + Line::from(id.to_uppercase()).width() as u16;
    let largura_total: u16 = chave
        .contas
        .iter()
        .map(|c| largura_botao(c.id))
        .sum::<u16>()
        + VAO_BOTAO * chave.contas.len().saturating_sub(1) as u16;
    let mut x = area.x + area.width.saturating_sub(largura_total) / 2;
    let mut acoes = Vec::new();
    for (i, c) in chave.contas.iter().enumerate() {
        let rotulo = c.id.to_uppercase();
        let largura = largura_botao(c.id);
        let focado = i == indice;
        let cor = if focado { t.support } else { t.accent };
        let marcador = if focado { "► " } else { "  " };
        f.render_widget(
            Paragraph::new(Line::from(vec![
                Span::styled(marcador, Style::new().fg(t.support)),
                Span::styled(rotulo, Style::new().fg(cor)),
            ])),
            Rect::new(x, y_botoes, largura, 1),
        );
        acoes.push((
            Acao::EscolherContaQrcode(i),
            Rect::new(x, y_botoes, largura, 1),
        ));
        x += largura + VAO_BOTAO;
    }
    let Some(qr) = qr::codificar(conta.xpub.as_bytes()) else {
        erro(f, lang.t(Txt::ChavePublicaNaoCabe));
        return acoes;
    };
    const QUIET_H: usize = 4;
    const QUIET_V: usize = 4;
    let lado = qr.lado;
    let largura = lado + 2 * QUIET_H;
    let linhas = (lado + 2 * QUIET_V).div_ceil(2);
    /* O QR fica entre o título (duas linhas, com a régua) e as linhas da
    xpub e dos botões dos BIPs, com uma linha de distância até a xpub. */
    let altura_qr = area
        .height
        .saturating_sub((inicio_qr - area.y) + altura_xpub + 2) as usize;
    if largura > area.width as usize || linhas > altura_qr {
        let faltam_colunas = (largura as u16).saturating_sub(area.width);
        let altura_necessaria = (inicio_qr - area.y)
            .saturating_add(linhas as u16)
            .saturating_add(altura_xpub)
            .saturating_add(2);
        let faltam_linhas = altura_necessaria.saturating_sub(area.height);
        let mut falta = String::new();
        if faltam_colunas > 0 {
            let unidade = if faltam_colunas == 1 {
                lang.t(Txt::Coluna)
            } else {
                lang.t(Txt::Colunas)
            };
            falta.push_str(&lang.fmt(Txt::Faltam, &[&faltam_colunas.to_string(), unidade]));
        }
        if faltam_linhas > 0 {
            if !falta.is_empty() {
                falta.push_str(lang.t(Txt::E));
            }
            let unidade = if faltam_linhas == 1 {
                lang.t(Txt::Linha)
            } else {
                lang.t(Txt::Linhas)
            };
            falta.push_str(&lang.fmt(Txt::Faltam, &[&faltam_linhas.to_string(), unidade]));
        }
        let aviso = lang.fmt(Txt::TerminalPequenoQr, &[&falta]);
        erro(f, &aviso);
        return acoes;
    }
    let topo = inicio_qr + (altura_qr.saturating_sub(linhas) / 2) as u16;
    /* A xpub fica logo abaixo do QR, separada por exatamente uma linha. */
    let y_xpub = topo + linhas as u16 + 1;
    f.render_widget(
        Paragraph::new(linhas_xpub).alignment(Alignment::Center),
        Rect::new(area.x, y_xpub, area.width, altura_xpub),
    );
    let x0 = area.x + area.width.saturating_sub(largura as u16) / 2;
    let estilo = Style::new().fg(QR_ESCURO).bg(QR_CLARO);
    let escuro = |mx: isize, my: isize| -> bool {
        if mx < 0 || my < 0 || mx >= lado as isize || my >= lado as isize {
            return false;
        }
        qr.escuro(mx as usize, my as usize)
    };
    let buf = f.buffer_mut();
    for cy in 0..linhas {
        let y = topo + cy as u16;
        let cima = 2 * cy as isize - QUIET_V as isize;
        let baixo = cima + 1;
        for cx in 0..largura {
            let mx = cx as isize - QUIET_H as isize;
            let (acima, abaixo) = (escuro(mx, cima), escuro(mx, baixo));
            let simbolo = match (acima, abaixo) {
                (true, true) => "█",
                (true, false) => "▀",
                (false, true) => "▄",
                (false, false) => " ",
            };
            if let Some(celula) = buf.cell_mut(Position::new(x0 + cx as u16, y)) {
                celula.set_symbol(simbolo);
                celula.set_style(estilo);
            }
        }
    }
    acoes
}

/* ------------------------------------------------------------------- chave */

fn tela_chave(f: &mut Frame, app: &App, area: Rect, t: &Tema) -> Vec<AlvoAcao> {
    let lang = app.idioma_ui;
    titulo(f, area, lang.t(Txt::Chave), t);
    let topo = area.y + 3;

    /* A janela Chave só existe depois de uma chave entrar na sessão (é o que
    `guardar()` garante); sem ela, a tela diz o que falta em vez de ficar em
    branco com título e rodapé. */
    let Some(chave) = &app.chave else {
        f.render_widget(
            Paragraph::new(metadado(
                format!("[ {} ] {}", lang.t(Txt::Vazio), lang.t(Txt::NenhumaChave)),
                t,
            )),
            Rect::new(area.x, topo, area.width, 1),
        );
        return Vec::new();
    };

    /* Tudo o que a chave tem fica à vista, no mesmo molde das seções e na
    ordem da derivação: a entropia, a frase, a passphrase e as chaves privadas
    e públicas das quatro contas. O fingerprint, derivado da raiz, fica no
    rodapé, à esquerda do botão de tema. Nada aqui depende de gesto; quando o
    conteúdo passa da altura, a tela rola com PgUp/PgDn em vez de cortar. */
    let mut linhas: Vec<Line> = Vec::new();
    secao(&mut linhas, lang.t(Txt::Entropia), t);
    linhas.push(Line::from(Span::styled(
        bits_da_entropia(&chave.entropia),
        Style::new().fg(t.fg),
    )));
    linhas.push(Line::from(""));
    secao(&mut linhas, lang.t(Txt::Mnemonic), t);
    linhas.push(Line::from(Span::styled(
        chave.frase.to_string(),
        Style::new().fg(t.warning),
    )));
    /* A passphrase entra no PBKDF2 e, quando existe, muda a impressão
    digital e as quatro contas, então é tão necessária para recuperar a chave
    quanto as 24 palavras. Sem passphrase não há informação a mostrar: a
    seção inteira sai da tela. */
    if !chave.passphrase.is_empty() {
        linhas.push(Line::from(""));
        secao(&mut linhas, lang.t(Txt::Passphrase), t);
        linhas.push(Line::from(Span::styled(
            chave.passphrase.to_string(),
            Style::new().fg(t.warning),
        )));
    }
    linhas.push(Line::from(""));
    secao(&mut linhas, lang.t(Txt::Privadas), t);
    for c in &chave.contas {
        linhas.push(chave_da_conta(c.id, &c.xprv, t, t.warning));
    }
    linhas.push(Line::from(""));
    secao(&mut linhas, lang.t(Txt::Publicas), t);
    for c in &chave.contas {
        linhas.push(chave_da_conta(c.id, &c.xpub, t, t.fg));
    }

    /* Sem a linha de ações, o texto usa toda a altura da tela. As linhas são
    quebradas na largura antes do desenho, preservando os estilos: a altura
    total é `linhas.len()`, a mesma que a rolagem e o desenho usam, sem um
    segundo modelo de quebra para divergir do `Paragraph`. */
    let altura = (area.y + area.height).saturating_sub(topo);
    let linhas = quebrar_estilos(linhas, area.width);
    let total = linhas.len().min(u16::MAX as usize) as u16;
    ajustar_rolagem(app, topo, altura, total);
    escrever_rolado(f, area, topo, altura, linhas, app.rolagem.get(), t);

    Vec::new()
}

/// Cabeçalho de seção da tela Chave, no desenho da tela “chave” do Monitor:
/// `##` em `--dim` e o título em `--fg-weak`.
fn secao(linhas: &mut Vec<Line>, titulo: &str, t: &Tema) {
    linhas.push(Line::from(vec![
        Span::styled("## ", Style::new().fg(t.dim)),
        Span::styled(titulo.to_string(), Style::new().fg(t.fg_weak)),
    ]));
}

/// `bip86  <chave>`: o rótulo curto em `--dim` e a chave na cor da seção. A
/// chave estendida quebra na largura da janela, nunca no meio de uma linha
/// escondida.
fn chave_da_conta(rotulo: &str, valor: &str, t: &Tema, cor: Color) -> Line {
    Line::from(vec![
        Span::styled(format!("{rotulo:<6}"), Style::new().fg(t.dim)),
        Span::styled(valor.to_string(), Style::new().fg(cor)),
    ])
}

/// A entropia da frase em 0/1, bit mais significativo primeiro dentro de cada
/// byte.
fn bits_da_entropia(entropia: &[u8]) -> String {
    let mut texto = String::with_capacity(entropia.len() * 8);
    for byte in entropia {
        for bit in (0..8).rev() {
            texto.push(if byte >> bit & 1 == 1 { '1' } else { '0' });
        }
    }
    texto
}

/// Transforma as células (sinal + estilo) de uma linha em `Line`, juntando os
/// sinais vizinhos de mesmo estilo num `Span`.
fn linha_das_celulas(celulas: Vec<(char, Style)>) -> Line {
    let mut spans: Vec<Span> = Vec::new();
    let mut texto = String::new();
    let mut estilo = Style::new();
    for (c, s) in celulas {
        if s != estilo && !texto.is_empty() {
            spans.push(Span::styled(std::mem::take(&mut texto), estilo));
        }
        estilo = s;
        texto.push(c);
    }
    if !texto.is_empty() {
        spans.push(Span::styled(texto, estilo));
    }
    if spans.is_empty() {
        return Line::from("");
    }
    Line::from(spans)
}

/// Quebra as linhas na largura da tela preservando os estilos, entre palavras
/// e — quando uma palavra sozinha passa da largura — dentro dela. A tela Chave
/// desenha estas linhas já quebradas, sem `.wrap()`: a altura que a rolagem usa
/// é `linhas.len()`, exatamente a mesma que o desenho escreve.
fn quebrar_estilos(linhas: Vec<Line>, largura: u16) -> Vec<Line> {
    let largura = largura.max(1) as usize;
    let mut saida = Vec::new();
    for linha in linhas {
        let mut atual: Vec<(char, Style)> = Vec::new();
        let mut usado = 0usize;
        for mut span in linha.spans {
            for c in span.content.chars() {
                let medida = crate::tela::largura_de(c) as usize;
                if usado + medida > largura && !atual.is_empty() {
                    /* Quebra no último espaço da linha; sem espaço (palavra
                    maior que a coluna), quebra dentro da palavra. */
                    match atual.iter().rposition(|(c, _)| *c == ' ') {
                        Some(i) => {
                            let resto = atual.split_off(i + 1);
                            saida.push(linha_das_celulas(atual));
                            atual = resto;
                        }
                        None => saida.push(linha_das_celulas(std::mem::take(&mut atual))),
                    }
                    usado = atual
                        .iter()
                        .map(|(c, _)| crate::tela::largura_de(*c) as usize)
                        .sum();
                }
                atual.push((c, span.style));
                usado += medida;
            }
            /* O texto de origem da tela Chave pode ser a frase ou uma chave
            privada: apaga antes de o `Span` cair (sem `Drop` global). */
            span.content.zerar();
        }
        saida.push(linha_das_celulas(atual));
    }
    saida
}

/* --------------------------------------------------------------- importar */

fn linha_rotulo(rotulo: &str, valor: String, t: &Tema) -> Line {
    Line::from(vec![
        Span::styled(format!("{rotulo:<10}"), Style::new().fg(t.dim)),
        Span::styled(valor, Style::new().fg(t.fg)),
    ])
}

/// Valor com o sinal do resumo do Monitor (`.value-in`/`.value-out`): `+` no
/// que entra (entrada e troco), `-` no que sai (pagamento e taxa), com o
/// `--success` e o `--error` do sistema no valor em BTC.
fn valor_com_sinal(sats: u64, entra: bool, t: &Tema) -> Vec<Span> {
    vec![Span::styled(
        format!("{}{}", if entra { '+' } else { '-' }, btc(sats)),
        Style::new().fg(if entra { t.success } else { t.error }),
    )]
}

fn btc(sats: u64) -> String {
    format!("{}.{:08}", sats / 100_000_000, sats % 100_000_000)
}

/// Percentual da taxa sobre as saídas sem troco, com a mesma regra de
/// `feePctText` em `public/app.js`: uma casa a partir de 10%, duas a partir
/// de 1% e três abaixo disso; abaixo de 0.001% o piso `<0.001%` evita fingir
/// precisão. Sem taxa ou sem base (só troco), não há percentual.
fn pct_taxa(fee: u64, base: u64) -> Option<String> {
    if fee == 0 || base == 0 {
        return None;
    }
    let pct = fee as f64 * 100.0 / base as f64;
    if !pct.is_finite() || pct <= 0.0 {
        return None;
    }
    let texto = if pct >= 10.0 {
        format!("{pct:.1}")
    } else if pct >= 1.0 {
        format!("{pct:.2}")
    } else {
        format!("{pct:.3}")
    };
    if texto == "0.000" {
        Some("<0.001".to_string())
    } else {
        Some(texto)
    }
}

/// Corta pelo início até caber em `largura` colunas de tela (não em
/// caracteres: coreano e japonês ocupam duas colunas por sinal).
fn encurtar_inicio(texto: &str, largura: usize) -> String {
    if largura < 4 || largura_texto(texto) <= largura {
        return texto.to_string();
    }
    let mut s = String::from("...");
    let mut usado = 3;
    let mut inicio = texto.chars().count();
    let chars: Vec<char> = texto.chars().collect();
    while inicio > 0 {
        let c = chars[inicio - 1];
        let w = crate::tela::largura_de(c) as usize;
        if usado + w > largura {
            break;
        }
        usado += w;
        inicio -= 1;
    }
    s.extend(&chars[inicio..]);
    s
}

/// Importação: 24 campos, um por palavra, em três colunas centralizadas (na
/// ordem da frase), a passphrase e o contador centralizados, e um painel de
/// sugestões embaixo. O bloco todo é centralizado
/// verticalmente e o painel reserva até oito linhas, para a tela não pular
/// enquanto se digita. O painel consulta só as listas BIP39 em que as palavras
/// anteriores cabem e, com o campo vazio, mostra as palavras dessas listas; a
/// primeira palavra consulta as dez. Enter aceita a
/// sugestão em destaque (também no campo vazio) e avança; na passphrase,
/// Enter confirma. ↑/↓
/// percorrem as sugestões e, no fim delas, as opções do menu (passphrase →
/// importar → cancelar); ◄/► andam entre as palavras preenchidas e a última
/// não preenchida. Com prefixo incompleto, ◄ não sai; na primeira palavra, ◄
/// vai ao cancelar.
fn tela_importar(f: &mut Frame, app: &App, area: Rect, t: &Tema) -> Vec<AlvoAcao> {
    let lang = app.idioma_ui;
    titulo(f, area, lang.t(Txt::Importar), t);
    let mut acoes = Vec::new();
    let Some(imp) = app.importacao.as_ref() else {
        return acoes;
    };

    /* Grade compacta: 1..8 descem a primeira coluna, 9..16 a segunda e
    17..24 a terceira. O bloco tem só o vão entre colunas e é centralizado;
    as palavras não ficam espalhadas pela largura toda. */
    const COLUNAS: usize = 3;
    const PREFIXO: u16 = 5; // "► 01 "
    const TEXTO_IDEAL: u16 = 12;
    const VAO_IDEAL: u16 = 2;
    let linhas = PALAVRAS.div_ceil(COLUNAS) as u16;
    let ideal = COLUNAS as u16 * (PREFIXO + TEXTO_IDEAL) + (COLUNAS as u16 - 1) * VAO_IDEAL;
    let (coluna, vao) = if area.width >= ideal {
        (PREFIXO + TEXTO_IDEAL, VAO_IDEAL)
    } else {
        /* Terminal estreito: encolhe o vão e a área do texto, sem cortar
        colunas. */
        let vao = if area.width >= COLUNAS as u16 * (PREFIXO + 4) + 2 {
            1
        } else {
            0
        };
        let coluna = area.width.saturating_sub((COLUNAS as u16 - 1) * vao) / COLUNAS as u16;
        (coluna.max(1), vao)
    };
    let passo = coluna + vao;
    let largura_grade = COLUNAS as u16 * coluna + (COLUNAS as u16 - 1) * vao;
    let x0 = area.x + area.width.saturating_sub(largura_grade) / 2;
    /* O `►` do foco (e o espaço dele) só entra quando a coluna da palavra
    comporta. Num terminal estreito a grade aparece sem marcador — o foco
    continua na cor do texto — em vez de sumir com os 24 campos. */
    let com_marca = coluna > PREFIXO;

    /* Centralização vertical: o bloco todo (grade, passphrase, legendas,
    sugestões até oito linhas e botões) fica entre a régua do título e a
    linha da marca, com margens iguais. O painel tem altura fixa para a
    tela não pular enquanto se digita. */
    const MAX_SUGESTOES: u16 = 8;
    let altura_util = area.height.saturating_sub(3);
    let fixo = linhas
        + 1 /* respiro */
        + 2 /* passphrase: rótulo e valor */
        + 1 /* respiro */
        + 1 /* contador de palavras */
        + 2 /* botões, um abaixo do outro */;
    let altura_sug = MAX_SUGESTOES.min(altura_util.saturating_sub(fixo));
    let altura_bloco = fixo + altura_sug;
    /* O bloco rola dentro da janela entre a régua do título e a linha da
    marca; as setas ▲/▼ aparecem do lado em que ainda há conteúdo. */
    let janela_topo = area.y + 2;
    ajustar_rolagem(app, janela_topo, altura_util, altura_bloco);
    /* A grade ocupa as primeiras linhas, uma por linha da coluna; a
    passphrase vem logo depois da grade e as ações, depois do contador. A
    linha do bloco com o foco manda na rolagem. */
    let indice_foco = match imp.campo {
        CampoImportacao::Palavra(i) => i,
        CampoImportacao::Passphrase => PALAVRAS,
        CampoImportacao::BotaoImportar => PALAVRAS + 1,
        CampoImportacao::BotaoCancelar => PALAVRAS + 2,
    };
    let linha_foco = linha_foco_importacao(imp.campo, linhas, altura_sug);
    let rolagem = rolar_ate_foco(app, altura_util, linha_foco, indice_foco);
    let mut y =
        (janela_topo + altura_util.saturating_sub(altura_bloco) / 2) as i32 - rolagem as i32;
    let janela_fim = janela_topo + altura_util;
    let visivel = |y: i32| y >= janela_topo as i32 && y < janela_fim as i32;
    for i in 0..PALAVRAS {
        let linha = y + (i % linhas as usize) as i32;
        if !visivel(linha) {
            continue;
        }
        let linha = linha as u16;
        let x = x0 + (i / linhas as usize) as u16 * passo;
        let largura = coluna;
        let focado = imp.campo == CampoImportacao::Palavra(i);
        /* Com espaço para a marca, toda linha reserva a coluna dela (o `►`
        do foco ou dois espaços): as palavras ficam alinhadas e a seta respira
        do número como nos outros menus. */
        let (cor_marca, marcador) = if !com_marca {
            (t.dim, "")
        } else if focado {
            (t.support, "► ")
        } else {
            (t.dim, "  ")
        };
        let numero = format!("{:02} ", i + 1);
        /* O número segue o rótulo do campo: em foco vai para `--support`,
        como nos demais itens selecionáveis. */
        let cor_numero = if focado { t.support } else { t.accent };
        let disponivel =
            (largura as usize).saturating_sub(marcador.chars().count() + numero.chars().count());
        let mut texto = imp.palavras[i].clone();
        if focado {
            texto.push('_');
        }
        let texto = encurtar_inicio(&texto, disponivel.max(1));
        let cor = if focado {
            t.fg
        } else if imp.palavras[i].trim().is_empty() {
            t.dim
        } else {
            t.fg
        };
        f.render_widget(
            Paragraph::new(Line::from(vec![
                Span::styled(marcador.to_string(), Style::new().fg(cor_marca)),
                Span::styled(numero, Style::new().fg(cor_numero)),
                Span::styled(texto, Style::new().fg(cor)),
            ])),
            Rect::new(x, linha, largura, 1),
        );
        acoes.push((
            Acao::FocarImportacao(CampoImportacao::Palavra(i)),
            Rect::new(x, linha, largura, 1),
        ));
    }
    y += linhas as i32;

    /* Uma linha em branco separa a grade da passphrase; o rótulo e o
    valor ficam em linhas separadas, centralizados. O valor usa a mesma cor
    das palavras da lista. */
    let y_senha = y + 1;
    let y_valor = y_senha + 1;
    let focado_senha = imp.campo == CampoImportacao::Passphrase;
    /* O foco não desloca o texto: o rótulo é centralizado sozinho, o `►`
    entra à esquerda dele e o cursor é desenhado depois do valor. */
    if visivel(y_senha) {
        let rotulo = lang.t(Txt::Passphrase);
        let largura = Line::from(rotulo).width() as u16;
        let x = area.x + area.width.saturating_sub(largura) / 2;
        let cor_rotulo = if focado_senha { t.support } else { t.accent };
        f.render_widget(
            Paragraph::new(Line::from(Span::styled(
                rotulo,
                Style::new().fg(cor_rotulo),
            ))),
            Rect::new(x, y_senha as u16, largura, 1),
        );
        if focado_senha && x > area.x + 1 {
            f.render_widget(
                Paragraph::new("►").style(Style::new().fg(t.support)),
                Rect::new(x - 2, y_senha as u16, 1, 1),
            );
        }
        acoes.push((
            Acao::FocarImportacao(CampoImportacao::Passphrase),
            Rect::new(area.x, y_senha as u16, area.width, 1),
        ));
    }
    if visivel(y_valor) {
        let placeholder = !focado_senha && imp.passphrase.is_empty();
        let mut valor = if placeholder {
            format!("[ {} ]", lang.t(Txt::Vazia))
        } else {
            imp.passphrase.clone()
        };
        /* Reserva sempre a coluna do cursor, para o valor não andar ao focar. */
        valor = encurtar_inicio(&valor, area.width.saturating_sub(1) as usize);
        let largura = largura_texto(&valor) as u16;
        let x = area.x + area.width.saturating_sub(largura) / 2;
        f.render_widget(
            Paragraph::new(Line::from(Span::styled(
                valor,
                Style::new().fg(if placeholder { t.dim } else { t.fg }),
            ))),
            Rect::new(x, y_valor as u16, largura.max(1).min(area.width), 1),
        );
        if focado_senha && x.saturating_add(largura) < area.x + area.width {
            f.render_widget(
                Paragraph::new("_").style(Style::new().fg(t.fg)),
                Rect::new(x + largura, y_valor as u16, 1, 1),
            );
        }
        acoes.push((
            Acao::FocarImportacao(CampoImportacao::Passphrase),
            Rect::new(area.x, y_valor as u16, area.width, 1),
        ));
    }

    /* Recado do descarte: um caractere invisível foi ignorado na passphrase
    e a carteira derivada pode diferir da digitada. Ocupa a linha em branco
    entre o valor e o contador, para o bloco não mudar de altura enquanto se
    digita. */
    if let Some(aviso) = &imp.aviso {
        if visivel(y_valor + 1) {
            f.render_widget(
                Paragraph::new(Line::from(Span::styled(
                    format!("[ ! ] {aviso}"),
                    Style::new().fg(t.dim),
                )))
                .alignment(Alignment::Center),
                Rect::new(area.x, (y_valor + 1) as u16, area.width, 1),
            );
        }
    }

    /* Contador de palavras preenchidas, centralizado abaixo do valor. */
    let y_contador = y_valor + 2;
    let preenchidas = imp.palavras.iter().filter(|p| !p.trim().is_empty()).count();
    if visivel(y_contador) {
        let cor = if preenchidas == PALAVRAS {
            t.support
        } else {
            t.dim
        };
        f.render_widget(
            Paragraph::new(Line::from(Span::styled(
                lang.fmt(
                    Txt::ContadorImportacao,
                    &[&preenchidas.to_string(), &PALAVRAS.to_string()],
                ),
                Style::new().fg(cor),
            )))
            .alignment(Alignment::Center),
            Rect::new(area.x, y_contador as u16, area.width, 1),
        );
    }

    /* O painel de sugestões tem a altura reservada acima; os botões vêm
    logo depois dele. */
    let inicio_sug = y_contador + 1;
    let y_acoes = inicio_sug + altura_sug as i32;
    let largura_conteudo = largura_grade.max(1);

    if let CampoImportacao::Palavra(indice) = imp.campo {
        if altura_sug > 0 {
            if imp.sugestoes.is_empty() {
                let aviso = if imp.fechamento_sem_lista_comum() {
                    Some(lang.t(Txt::As23NaoFecham))
                } else if imp.fechamento_pendente() {
                    Some(lang.t(Txt::CompleteAs23))
                } else if !imp.palavras[indice].trim().is_empty() {
                    Some(if indice == PALAVRAS - 1 {
                        lang.t(Txt::SemSugestoesValidas)
                    } else {
                        lang.t(Txt::SemSugestoes)
                    })
                } else {
                    None
                };
                if let Some(aviso) = aviso {
                    if visivel(inicio_sug) {
                        f.render_widget(
                            Paragraph::new(Line::from(Span::styled(
                                aviso,
                                Style::new().fg(t.warning),
                            ))),
                            Rect::new(x0, inicio_sug as u16, largura_conteudo, 1),
                        );
                    }
                }
            } else {
                let total = imp.sugestoes.len();
                let altura = altura_sug as usize;
                let (inicio, visiveis) = if total <= altura {
                    (0, total)
                } else {
                    let visiveis = altura.saturating_sub(1).max(1);
                    let inicio = imp
                        .destaque
                        .saturating_sub(visiveis - 1)
                        .min(total.saturating_sub(visiveis));
                    (inicio, visiveis)
                };
                let fim = (inicio + visiveis).min(total);
                for (pos, alvo) in (inicio..fim).enumerate() {
                    let ly = inicio_sug + pos as i32;
                    if !visivel(ly) {
                        continue;
                    }
                    let ly = ly as u16;
                    let focado = alvo == imp.destaque;
                    let (cor, marcador) = if focado {
                        (t.support, "►")
                    } else {
                        (t.accent, " ")
                    };
                    f.render_widget(
                        Paragraph::new(Line::from(vec![
                            Span::styled(format!("{marcador} "), Style::new().fg(cor)),
                            Span::styled(imp.sugestoes[alvo], Style::new().fg(cor)),
                        ])),
                        Rect::new(x0, ly, largura_conteudo, 1),
                    );
                    acoes.push((
                        Acao::EscolherSugestao(alvo),
                        Rect::new(x0, ly, largura_conteudo, 1),
                    ));
                }
                if fim < total {
                    let ly = inicio_sug + (fim - inicio) as i32;
                    if ly < y_acoes && visivel(ly) {
                        f.render_widget(
                            Paragraph::new(Line::from(Span::styled(
                                lang.fmt(Txt::MaisSugestoes, &[&(total - fim).to_string()]),
                                Style::new().fg(t.dim),
                            ))),
                            Rect::new(x0, ly as u16, largura_conteudo, 1),
                        );
                    }
                }
            }
        }
    }

    let importar_ativo = imp.importar_ativo();
    if visivel(y_acoes) {
        let importar = botao(
            f,
            area,
            y_acoes as u16,
            lang.t(Txt::Importar),
            importar_ativo,
            importar_ativo && imp.campo == CampoImportacao::BotaoImportar,
            t,
        );
        /* Inativo: o clique não faz nada e a ação não entra no mapa. */
        if importar_ativo {
            acoes.push((Acao::ConfirmarImportacao, importar));
        }
    }
    if visivel(y_acoes + 1) {
        let cancelar = botao(
            f,
            area,
            (y_acoes + 1) as u16,
            lang.t(Txt::Cancelar),
            true,
            imp.campo == CampoImportacao::BotaoCancelar,
            t,
        );
        acoes.push((Acao::CancelarImportacao, cancelar));
    }
    acoes
}

/* ---------------------------------------------------------------- arquivo */

/// A lista de arquivos da aba Assinar. Fica à vista assim que a aba abre e
/// recebe o foco pelo `3`, pelo clique na aba/entrada ou pelo Enter no menu;
/// aí o item em foco também recebe o `►`, sem tirar o da coluna, e Esc/Tab
/// devolvem o foco ao menu sem fechar a lista. Com o foco nela, os atalhos
/// `1`, `2` e `3` ficam desativados; as setas ▲/▼ percorrem as entradas e o
/// `voltar` no fim.
fn lista_de_arquivos(f: &mut Frame, app: &App, area: Rect, t: &Tema) -> Vec<AlvoAcao> {
    let lang = app.idioma_ui;
    let mut acoes = Vec::new();
    let topo = area.y + 3;
    let Some(sel) = app.seletor.as_ref() else {
        return acoes;
    };
    let em_foco = sel.em_foco();

    escrever(
        f,
        area,
        topo,
        1,
        vec![metadado(
            encurtar_inicio(&sel.dir.display().to_string(), area.width as usize),
            t,
        )],
        t,
    );

    /* O recado ocupa as duas linhas do fim (acima do respiro da marca); a
    última ação e o fim da lista ficam logo acima dela. */
    let y_recado = area.y + area.height.saturating_sub(3);
    let y_voltar = y_recado.saturating_sub(1);
    let inicio_lista = topo + 2;
    let altura = y_voltar.saturating_sub(inicio_lista);
    /* Na lista a rolagem conta itens, não linhas: a janela anda e o cursor
    acompanha, como nas setas ▲/▼ do sistema. O cálculo é puro em
    `App::janela_da_lista`; o desenho só grava o início em `rolagem`. */
    ajustar_rolagem(
        app,
        inicio_lista,
        altura,
        u16::try_from(sel.entradas.len()).unwrap_or(u16::MAX),
    );
    let (inicio, disponivel) = app.janela_da_lista(altura);
    app.rolagem.set(inicio as u16);

    for (i, e) in sel
        .entradas
        .iter()
        .enumerate()
        .skip(inicio)
        .take(disponivel)
    {
        let y = inicio_lista + (i - inicio) as u16;
        let (cor, marcador) = if em_foco && !app.lista_no_voltar() && i == sel.cursor {
            (t.support, "►")
        } else {
            (t.accent, " ")
        };
        let nome = if e.dir && e.nome != ".." {
            format!("{}/", e.nome)
        } else {
            e.nome.clone()
        };
        f.render_widget(
            Paragraph::new(Line::from(format!("{marcador} {nome}"))).style(Style::new().fg(cor)),
            Rect::new(area.x, y, area.width, 1),
        );
        acoes.push((Acao::EntradaArquivo(i), Rect::new(area.x, y, area.width, 1)));
    }
    if sel.entradas.is_empty() {
        escrever(
            f,
            area,
            inicio_lista,
            1,
            vec![metadado(
                format!("[ {} ] {}", lang.t(Txt::Vazio), lang.t(Txt::NenhumArquivo)),
                t,
            )],
            t,
        );
    }

    if let Some(erro) = &sel.erro {
        /* A falha ao abrir o arquivo escolhido é o recado da tela, nas duas
        linhas do fim, abaixo do `voltar` e acima do respiro da marca
        (VG-FRM-06). */
        if y_recado >= inicio_lista {
            recado(
                f,
                area,
                y_recado,
                &format!("[ {} ]", lang.t(Txt::Erro)),
                erro,
                t.error,
                t,
            );
        }
    }
    /* O voltar só existe com o foco na lista: sem ele, quem responde ao Esc
    e às setas é a coluna do menu. Em janela baixa fica de fora em vez de
    sobrescrever o título. */
    if em_foco && y_voltar > topo {
        acoes.push((
            Acao::SairDaLista,
            acao(
                f,
                area,
                y_voltar,
                lang.t(Txt::Voltar),
                app.lista_no_voltar(),
                t,
            ),
        ));
    }
    acoes
}

/* ---------------------------------------------------------------- assinar */

fn tela_assinar(f: &mut Frame, app: &App, area: Rect, t: &Tema) -> Vec<AlvoAcao> {
    let lang = app.idioma_ui;
    titulo(f, area, lang.t(Txt::Assinar), t);
    let mut acoes = Vec::new();
    let topo = area.y + 3;
    /* A última linha de ação e as duas linhas reservadas do recado, logo
    abaixo dela e acima do respiro da marca: o `status-msg` fica no fim da
    tela, depois das ações, alinhado à esquerda, como no sistema (VG-FRM-06 e
    VG-ABS-07). */
    let y_acoes = area.y + area.height.saturating_sub(4);
    let y_recado = area.y + area.height.saturating_sub(3);

    /* A lista de arquivos é a tela da aba enquanto não há PSBT em revisão:
    ela entra já no primeiro desenho, antes da revisão. */
    if app.seletor.is_some() {
        return lista_de_arquivos(f, app, area, t);
    }

    /* O texto da revisão é quebrado na largura antes do desenho, como na tela
    Chave, para a rolagem saber a altura exata e as setas ▲/▼ aparecerem só
    quando há conteúdo escondido. */
    let escrever_tela = |f: &mut Frame, linhas: Vec<Line>, altura: u16| {
        let linhas = quebrar_estilos(linhas, area.width);
        let total = linhas.len().min(u16::MAX as usize) as u16;
        ajustar_rolagem(app, topo, altura, total);
        escrever_rolado(f, area, topo, altura, linhas, app.rolagem.get(), t);
    };

    /* Como na janela Chave, a de Assinar só existe com a chave na sessão;
    sem ela, a tela diz o que falta em vez de ficar em branco. */
    if app.chave.is_none() {
        if y_recado >= topo {
            recado(
                f,
                area,
                y_recado,
                &format!("[ {} ]", lang.t(Txt::Erro)),
                lang.t(Txt::GereImporteChave),
                t.error,
                t,
            );
        }
        return acoes;
    }

    /* Depois de assinar: só o resultado e o que identifica o arquivo gerado
    (caminho e txid final). A taxa já foi revisada antes de assinar. */
    if let Some(a) = &app.assinado {
        let mut linhas = Vec::new();
        if let Some(p) = &app.assinado_em {
            linhas.push(linha_rotulo(
                lang.t(Txt::Arquivo),
                p.display().to_string(),
                t,
            ));
        }
        linhas.push(linha_rotulo(lang.t(Txt::Txid), a.txid.to_string(), t));
        escrever_tela(f, linhas, y_acoes.saturating_sub(topo));
        if y_acoes >= topo {
            acoes.push((
                Acao::CancelarAnalise,
                acao(f, area, y_acoes, lang.t(Txt::Voltar), true, t),
            ));
        }
        if y_recado >= topo {
            recado(
                f,
                area,
                y_recado,
                &format!("[ {} ]", lang.t(Txt::Ok)),
                lang.t(Txt::PsbtAssinado),
                t.success,
                t,
            );
        }
        return acoes;
    }

    if let Some(a) = &app.analise {
        let mut linhas = Vec::new();
        let caminho = app
            .psbt_caminho
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "—".to_string());
        linhas.push(linha_rotulo(lang.t(Txt::Arquivo), caminho, t));
        linhas.push(Line::from(""));
        let seqs = a
            .sequencias
            .iter()
            .map(|s| format!("0x{s:08x}"))
            .collect::<Vec<_>>()
            .join(" ");
        let mut seq = vec![
            Span::styled(
                format!("{:<10}", lang.t(Txt::Sequencia)),
                Style::new().fg(t.dim),
            ),
            Span::styled(seqs, Style::new().fg(t.fg)),
        ];
        if a.rbf {
            seq.push(Span::styled(
                format!("  [ {} ]", lang.t(Txt::Rbf)),
                Style::new().fg(t.warning),
            ));
        }
        linhas.push(Line::from(seq));
        linhas.push(linha_rotulo(
            lang.t(Txt::Locktime),
            a.locktime.to_string(),
            t,
        ));
        linhas.push(Line::from(""));
        /* Entradas: de onde vem o dinheiro. O valor leva o `+` do que entra
        e o endereço vem na mesma linha, depois do separador. */
        for e in &a.entradas {
            let mut valor = vec![Span::styled(
                format!("{:<10}", lang.t(Txt::Entrada)),
                Style::new().fg(t.dim),
            )];
            valor.extend(valor_com_sinal(e.valor, true, t));
            valor.push(Span::styled(" · ", Style::new().fg(t.dim)));
            valor.push(Span::styled(e.endereco.clone(), Style::new().fg(t.fg)));
            linhas.push(Line::from(valor));
        }
        for s in &a.saidas {
            /* Troco volta para a carteira: entra, como no resumo do Monitor. */
            let entra = s.destino == crate::psbt::Destino::Troco;
            let (rotulo, cor) = match s.destino {
                crate::psbt::Destino::Troco => (lang.t(Txt::Troco), t.support),
                _ => (lang.t(Txt::Saida), t.error),
            };
            let externo = s.destino == crate::psbt::Destino::Externo;
            let mut valor = vec![Span::styled(format!("{rotulo:<10}"), Style::new().fg(cor))];
            valor.extend(valor_com_sinal(s.valor, entra, t));
            valor.push(Span::styled(" · ", Style::new().fg(t.dim)));
            valor.push(Span::styled(
                s.endereco.clone(),
                Style::new().fg(if externo { t.warning } else { t.fg }),
            ));
            if let Some(caminho) = &s.path {
                valor.push(Span::styled(
                    format!(" · {} {caminho}", lang.t(Txt::Caminho)),
                    Style::new().fg(t.dim),
                ));
            }
            if externo {
                valor.push(Span::styled(
                    format!(" [ {} ]", lang.t(Txt::Externo)),
                    Style::new().fg(t.warning),
                ));
            }
            linhas.push(Line::from(valor));
        }
        /* O percentual é sobre as saídas que não são troco (inclui envio
        para endereço de recebimento da própria carteira; só o troco volta),
        não sobre o total das saídas. Regra canônica: ver `feePctText` em
        `public/app.js`. */
        let mut taxa = vec![Span::styled(
            format!("{:<10}", lang.t(Txt::Taxa)),
            Style::new().fg(t.dim),
        )];
        taxa.extend(valor_com_sinal(a.fee, false, t));
        if let Some(pct) = pct_taxa(a.fee, a.total_enviado) {
            taxa.push(Span::styled(format!(" · {pct}%"), Style::new().fg(t.fg)));
        }
        if a.fee_acima_500 {
            taxa.push(Span::styled(
                format!("  [ {} ]", lang.t(Txt::Acima500)),
                Style::new().fg(t.warning),
            ));
        }
        linhas.push(Line::from(taxa));
        /* Com dois botões, o `assinar` sobe uma linha para o `cancelar` ficar
        logo acima do recado, como o `voltar` das demais janelas. Em janela
        baixa o `assinar` não sobe para fora da área/título: o par só cabe
        quando `y_acoes` fica abaixo do topo do corpo. */
        let y_assinar = if a.ja_assinado || y_acoes <= topo {
            y_acoes
        } else {
            y_acoes - 1
        };
        escrever_tela(f, linhas, y_assinar.saturating_sub(topo));
        /* O botão fixo só responde depois de a revisão ser vista até o fim:
        com conteúdo escondido ele aparece inativo e sem alvo de clique, e a
        taxa só entra na tela quando a rolagem chega ao fim. */
        let revisao_lida = app.revisao_ate_o_fim();

        if !a.ja_assinado {
            if y_assinar >= topo && y_assinar < y_acoes {
                let rotulo = if app.confirmacao_armada() && revisao_lida {
                    lang.t(Txt::Confirmar)
                } else {
                    lang.t(Txt::Assinar)
                };
                if revisao_lida {
                    acoes.push((
                        Acao::AssinarPsbt,
                        acao(
                            f,
                            area,
                            y_assinar,
                            rotulo,
                            app.revisao_em_foco(AcaoRevisao::Assinar),
                            t,
                        ),
                    ));
                } else {
                    acao_inativa(f, area, y_assinar, rotulo, t);
                }
            }
            if y_acoes >= topo {
                acoes.push((
                    Acao::CancelarAnalise,
                    acao(
                        f,
                        area,
                        y_acoes,
                        lang.t(Txt::Cancelar),
                        app.revisao_em_foco(AcaoRevisao::Cancelar),
                        t,
                    ),
                ));
            }
        } else if y_acoes >= topo {
            acoes.push((
                Acao::CancelarAnalise,
                acao(
                    f,
                    area,
                    y_acoes,
                    lang.t(Txt::Cancelar),
                    app.revisao_em_foco(AcaoRevisao::Cancelar),
                    t,
                ),
            ));
        }
        /* O recado fica no fim, abaixo das ações: a falha ou recusa em vigor
        vence o aviso estático do PSBT já assinado. */
        if y_recado >= topo {
            if let Some(aviso) = &app.aviso {
                if app.aviso_e_atencao() {
                    recado(
                        f,
                        area,
                        y_recado,
                        &format!("[ {} ]", lang.t(Txt::Atencao)),
                        aviso,
                        t.warning,
                        t,
                    );
                } else {
                    recado(
                        f,
                        area,
                        y_recado,
                        &format!("[ {} ]", lang.t(Txt::Erro)),
                        aviso,
                        t.error,
                        t,
                    );
                }
            } else if a.ja_assinado {
                recado(
                    f,
                    area,
                    y_recado,
                    &format!("[ {} ]", lang.t(Txt::Atencao)),
                    lang.t(Txt::PsbtJaTemAssinatura),
                    t.warning,
                    t,
                );
            } else if !revisao_lida {
                recado(
                    f,
                    area,
                    y_recado,
                    &format!("[ {} ]", lang.t(Txt::Atencao)),
                    lang.t(Txt::RoleAteOFim),
                    t.warning,
                    t,
                );
            }
        }
        return acoes;
    }

    acoes
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::app::Seletor;
    use crate::nucleo::segredo::Segredo as Zeroizing;
    use std::path::PathBuf;

    fn area() -> Rect {
        Rect::new(0, 0, 18, 20)
    }

    #[test]
    fn o_percentual_da_taxa_segue_a_regra_do_web_app() {
        assert_eq!(pct_taxa(0, 100_000), None, "sem taxa não há percentual");
        assert_eq!(pct_taxa(1_000, 0), None, "sem base não há percentual");
        assert_eq!(pct_taxa(12_500, 100_000).as_deref(), Some("12.5"));
        assert_eq!(pct_taxa(2_500, 100_000).as_deref(), Some("2.50"));
        assert_eq!(pct_taxa(500, 100_000).as_deref(), Some("0.500"));
        assert_eq!(pct_taxa(1, 100_000_000).as_deref(), Some("<0.001"));
    }

    #[test]
    fn os_itens_ficam_empilhados_e_nao_se_sobrepoem() {
        let abas = abas_de(area());
        assert_eq!(abas.len(), 3);
        assert_eq!(abas[0].0, Aba::Chave);
        assert_eq!(abas[1].0, Aba::Qrcode);
        assert_eq!(abas[2].0, Aba::Assinar);
        for par in abas.windows(2) {
            let (_, a) = par[0];
            let (_, b) = par[1];
            assert!(a.y + a.height <= b.y, "itens não se sobrepõem");
        }
    }

    #[test]
    fn o_clique_cai_no_item_certo_e_fora_nao_cai_em_nada() {
        let mapa = Mapa {
            abas: abas_de(area()),
            acoes: Vec::new(),
        };
        let (_, chave) = mapa.abas[0];
        let (_, qrcode) = mapa.abas[1];
        let (_, assinar) = mapa.abas[2];
        assert_eq!(mapa.aba_em(Position::new(1, chave.y)), Some(Aba::Chave));
        assert_eq!(mapa.aba_em(Position::new(1, qrcode.y)), Some(Aba::Qrcode));
        assert_eq!(
            mapa.aba_em(Position::new(1, assinar.y + 1)),
            Some(Aba::Assinar)
        );
        assert_eq!(mapa.aba_em(Position::new(40, chave.y)), None);
        assert_eq!(
            mapa.aba_em(Position::new(1, qrcode.y + 2 + 2)),
            None,
            "fora da lista"
        );
    }

    #[test]
    fn a_legenda_do_rodape_segue_a_tela_e_nao_corta_atalho() {
        let mut app = App::novo();
        assert_eq!(
            legenda(&app, 80),
            "[ + ] idioma · [ - ] tema · [ ▲ ▼ ] mover · [ 1 ] gerar · [ 2 ] restaurar"
        );

        app.abrir_sobre();
        assert_eq!(
            legenda(&app, 80),
            "[ + ] idioma · [ - ] tema · [ esc ] voltar"
        );

        app.fechar_sobre();
        app.inicial = false;
        /* Sem conteúdo além da janela, o atalho de rolagem não aparece. */
        assert_eq!(
            legenda(&app, 80),
            "[ + ] idioma · [ - ] tema · [ ▲ ▼ ] mover · [ 1 ] chave · [ 2 ] qrcode"
        );
        /* Com conteúdo medido pelo último desenho, ele entra depois do
        primeiro item. */
        app.rolagem_max.set(3);
        assert_eq!(
            legenda(&app, 100),
            "[ + ] idioma · [ - ] tema · [ pgup/pgdn ] rolar · [ ▲ ▼ ] mover · [ 1 ] chave · [ 2 ] qrcode"
        );
        /* Largura curta: o item que não cabe fica de fora inteiro. */
        assert_eq!(legenda(&app, 20), "[ + ] idioma");
        app.rolagem_max.set(0);

        app.aba = Aba::Assinar;
        assert_eq!(
            legenda(&app, 80),
            "[ + ] idioma · [ - ] tema · [ ▲ ▼ ] mover · [ 1 ] chave · [ 2 ] qrcode"
        );

        /* Foco no sair: a janela central é a do sair, e a legenda diz como
        voltar e como fechar. */
        app.ir_para(Aba::Chave);
        app.mover_foco_menu(1);
        assert_eq!(app.aba, Aba::Qrcode);
        assert_eq!(
            legenda(&app, 100),
            "[ + ] idioma · [ - ] tema · [ ▲ ▼ ] mover · [ ◄ ► ] conta · [ 1 ] chave · [ 2 ] qrcode"
        );
        app.mover_foco_menu(1);
        assert_eq!(app.aba, Aba::Assinar);
        app.mover_foco_menu(1);
        assert!(app.sair_em_foco());
        assert_eq!(
            legenda(&app, 80),
            "[ + ] idioma · [ - ] tema · [ ▲ ▼ ] mover · [ 1 ] chave · [ 2 ] qrcode"
        );
    }

    #[test]
    fn a_legenda_da_lista_com_foco_anuncia_as_setas_de_navegacao() {
        let mut app = App::novo();
        app.inicial = false;
        app.aba = Aba::Assinar;
        app.foco_menu = Aba::Assinar.indice();
        app.seletor = Some(Seletor::novo_em(
            PathBuf::from("."),
            crate::i18n::IdiomaUi::Pt,
        ));
        app.entrar_na_lista();
        assert_eq!(app.contexto(), Contexto::Lista);
        assert_eq!(
            legenda(&app, 100),
            "[ + ] idioma · [ - ] tema · [ ▲ ▼ ] mover · [ esc ] voltar"
        );
    }

    #[test]
    fn a_legenda_da_lista_sem_foco_nao_anuncia_enter() {
        let mut app = App::novo();
        app.inicial = false;
        app.aba = Aba::Assinar;
        app.foco_menu = Aba::Assinar.indice();
        app.seletor = Some(Seletor::novo_em(
            PathBuf::from("."),
            crate::i18n::IdiomaUi::Pt,
        ));
        assert_eq!(app.contexto(), Contexto::ListaSemFoco);
        assert_eq!(
            legenda(&app, 100),
            "[ + ] idioma · [ - ] tema · [ ▲ ▼ ] mover · [ 1 ] chave · [ 2 ] qrcode · [ 3 ] assinar"
        );
    }

    #[test]
    fn a_legenda_da_escolha_de_idioma_anuncia_os_digitos() {
        let mut app = App::novo();
        app.abrir_idioma();
        assert_eq!(
            legenda(&app, 100),
            "[ + ] idioma · [ - ] tema · [ ▲ ▼ ] mover · [ 0-9 ] escolher · [ esc ] voltar"
        );
    }

    #[test]
    fn a_legenda_mostra_o_enter_do_importar_quando_ativo() {
        let mut app = App::novo();
        app.abrir_importacao();
        assert_eq!(
            legenda(&app, 100),
            "[ + ] idioma · [ - ] tema · [ ▲ ▼ ] sugestões · [ ◄ ► ] palavras · [ esc ] cancelar"
        );

        let frase = std::iter::repeat_n("abandon", 23)
            .chain(std::iter::once("art"))
            .collect::<Vec<_>>()
            .join(" ");
        app.colar_importacao(&frase);
        assert!(app.importacao.as_ref().expect("aberta").pode_importar());
        assert_eq!(
            app.importacao.as_ref().expect("aberta").campo,
            CampoImportacao::Passphrase
        );
        /* No campo da passphrase os atalhos globais não funcionam: a legenda
        não os anuncia. Nos campos de palavra e nos botões eles funcionam. */
        let com_enter = "[ ▲ ▼ ] mover · [ ◄ ► ] palavras · [ enter ] importar · [ esc ] cancelar";
        assert_eq!(legenda(&app, 100), com_enter);

        app.focar_importacao(CampoImportacao::Passphrase);
        assert_eq!(legenda(&app, 100), com_enter, "foco na passphrase");

        /* Nos botões a legenda global volta a aparecer. */
        app.focar_importacao(CampoImportacao::BotaoImportar);
        assert_eq!(
            legenda(&app, 100),
            "[ + ] idioma · [ - ] tema · [ ▲ ▼ ] mover · [ ◄ ► ] palavras · [ enter ] importar · [ esc ] cancelar",
            "foco em importar"
        );

        /* No `cancelar`, o Enter cancela: o rodapé não pode mandar importar. */
        app.focar_importacao(CampoImportacao::BotaoCancelar);
        assert_eq!(
            legenda(&app, 100),
            "[ + ] idioma · [ - ] tema · [ ▲ ▼ ] mover · [ ◄ ► ] palavras · [ esc ] cancelar",
            "foco no cancelar"
        );

        let sem_enter_sugestoes =
            "[ + ] idioma · [ - ] tema · [ ▲ ▼ ] sugestões · [ ◄ ► ] palavras · [ esc ] cancelar";
        for campo in [
            CampoImportacao::Palavra(0),
            CampoImportacao::Palavra(PALAVRAS - 1),
        ] {
            app.focar_importacao(campo);
            assert_eq!(
                legenda(&app, 100),
                sem_enter_sugestoes,
                "foco na lista em {campo:?}"
            );
        }

        /* Mesmo com `importar` inativo, fora das palavras as setas são o
        movimento das opções do menu e a legenda anuncia `mover`. */
        let mut app = App::novo();
        app.abrir_importacao();
        app.focar_importacao(CampoImportacao::BotaoCancelar);
        assert!(!app.importacao.as_ref().expect("aberta").pode_importar());
        assert_eq!(
            legenda(&app, 100),
            "[ + ] idioma · [ - ] tema · [ ▲ ▼ ] mover · [ ◄ ► ] palavras · [ esc ] cancelar",
            "opções sem importar ativo"
        );
    }

    #[test]
    fn a_legenda_da_passfrase_so_anuncia_criar_quando_o_enter_cria() {
        let mut app = App::novo();
        app.abrir_passfrase(
            Zeroizing::novo("frase pendente".to_string()),
            Idioma::Portuguese,
            Fonte::Automatico,
        );
        let com_criar = "[ ▲ ▼ ] mover · [ enter ] criar · [ esc ] cancelar";
        let globais_com_criar =
            "[ + ] idioma · [ - ] tema · [ ▲ ▼ ] mover · [ enter ] criar · [ esc ] cancelar";
        let globais_sem_criar = "[ + ] idioma · [ - ] tema · [ ▲ ▼ ] mover · [ esc ] cancelar";
        /* No campo de texto os atalhos globais não funcionam: sem legenda. */
        app.focar_passfrase(CampoPassfrase::Texto);
        assert_eq!(legenda(&app, 100), com_criar, "foco no texto");
        app.focar_passfrase(CampoPassfrase::BotaoCriar);
        assert_eq!(legenda(&app, 100), globais_com_criar, "foco em criar");
        app.focar_passfrase(CampoPassfrase::BotaoVoltar);
        assert_eq!(legenda(&app, 100), globais_sem_criar, "foco em cancelar");
    }

    #[test]
    fn a_legenda_da_coleta_anuncia_cancelar_e_desfazer() {
        let mut app = App::novo();
        app.escolher_idioma(Idioma::English);
        app.iniciar_coleta(Fonte::Moeda);
        assert_eq!(
            legenda(&app, 100),
            "[ + ] idioma · [ - ] tema · [ ▲ ▼ ] mover · [ 1 ] cara · [ 2 ] coroa · [ esc ] cancelar"
        );
        app.registrar_lancamento(0);
        assert_eq!(
            legenda(&app, 100),
            "[ + ] idioma · [ - ] tema · [ ▲ ▼ ] mover · [ 1 ] cara · [ 2 ] coroa · [ backspace ] desfazer"
        );

        app.cancelar_coleta();
        app.iniciar_coleta(Fonte::Dado);
        assert_eq!(
            legenda(&app, 100),
            "[ + ] idioma · [ - ] tema · [ ▲ ▼ ◄ ► ] mover · [ 1-6 ] registrar · [ esc ] cancelar"
        );
        app.registrar_lancamento(0);
        assert_eq!(
            legenda(&app, 100),
            "[ + ] idioma · [ - ] tema · [ ▲ ▼ ◄ ► ] mover · [ 1-6 ] registrar · [ backspace ] desfazer"
        );
    }

    #[test]
    fn coluna_curta_mostra_so_o_que_cabe() {
        assert_eq!(abas_de(Rect::new(0, 0, 18, 3)).len(), 1);
        assert_eq!(abas_de(Rect::new(0, 0, 18, 4)).len(), 2);
        assert_eq!(abas_de(Rect::new(0, 0, 18, 0)).len(), 0);
    }

    #[test]
    fn a_linha_do_foco_na_importacao_conta_o_painel_de_sugestoes() {
        let linhas = PALAVRAS.div_ceil(3) as u16;
        assert_eq!(
            linha_foco_importacao(CampoImportacao::Palavra(4), linhas, 0),
            (4 % linhas as usize) as u16
        );
        assert_eq!(
            linha_foco_importacao(CampoImportacao::Passphrase, linhas, 0),
            linhas + 1
        );
        for altura_sug in [0, 1, 8] {
            assert_eq!(
                linha_foco_importacao(CampoImportacao::BotaoImportar, linhas, altura_sug),
                linhas + 5 + altura_sug,
                "o importar vem depois do painel de sugestões"
            );
            assert_eq!(
                linha_foco_importacao(CampoImportacao::BotaoCancelar, linhas, altura_sug),
                linhas + 6 + altura_sug,
                "o cancelar fica uma linha abaixo do importar"
            );
        }
    }
}
