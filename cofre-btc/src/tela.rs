//! Desenho em memória, sem dependência: o mínimo do `ratatui` que o assinador
//! usa, com a **mesma semântica de quebra de linha**.
//!
//! O desenho da tela é a parte que os testes de `tests/telas.rs` conferem
//! célula por célula: se a quebra de linha divergir em uma coluna, um teste
//! acusa. Por isso o algoritmo de quebra é o mesmo do `ratatui` (palavra a
//! palavra, com `trim` configurável), reimplementado aqui e não reinventado.
//!
//! O que existe: `Rect`, `Position`, `Color`, `Style`, `Modifier`, `Span`,
//! `Line`, `Text`, `Paragraph` (com `wrap` e `scroll`), `Buffer`, `Frame`,
//! `Widget` e um `Terminal` com `TestBackend` em memória. Nada além disso —
//! bloco, lista, tabela e afins não são usados pelo assinador.

use crate::nucleo::segredo::Zeravel;
use std::collections::VecDeque;

/* ------------------------------------------------------------------- cores */

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Color {
    #[default]
    Reset,
    Black,
    Red,
    Green,
    Yellow,
    Blue,
    Magenta,
    Cyan,
    Gray,
    DarkGray,
    LightRed,
    LightGreen,
    LightYellow,
    LightBlue,
    LightMagenta,
    LightCyan,
    White,
    Rgb(u8, u8, u8),
}

impl Color {
    /// Código SGR de primeiro plano.
    pub fn sgr_fg(self) -> String {
        match self {
            Color::Reset => "39".into(),
            Color::Black => "30".into(),
            Color::Red => "31".into(),
            Color::Green => "32".into(),
            Color::Yellow => "33".into(),
            Color::Blue => "34".into(),
            Color::Magenta => "35".into(),
            Color::Cyan => "36".into(),
            Color::Gray => "37".into(),
            Color::DarkGray => "90".into(),
            Color::LightRed => "91".into(),
            Color::LightGreen => "92".into(),
            Color::LightYellow => "93".into(),
            Color::LightBlue => "94".into(),
            Color::LightMagenta => "95".into(),
            Color::LightCyan => "96".into(),
            Color::White => "97".into(),
            Color::Rgb(r, g, b) => format!("38;2;{r};{g};{b}"),
        }
    }

    /// Código SGR de fundo.
    pub fn sgr_bg(self) -> String {
        match self {
            Color::Reset => "49".into(),
            Color::Black => "40".into(),
            Color::Red => "41".into(),
            Color::Green => "42".into(),
            Color::Yellow => "43".into(),
            Color::Blue => "44".into(),
            Color::Magenta => "45".into(),
            Color::Cyan => "46".into(),
            Color::Gray => "47".into(),
            Color::DarkGray => "100".into(),
            Color::LightRed => "101".into(),
            Color::LightGreen => "102".into(),
            Color::LightYellow => "103".into(),
            Color::LightBlue => "104".into(),
            Color::LightMagenta => "105".into(),
            Color::LightCyan => "106".into(),
            Color::White => "107".into(),
            Color::Rgb(r, g, b) => format!("48;2;{r};{g};{b}"),
        }
    }
}

/* -------------------------------------------------------------- modificador */

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Modifier(u16);

impl Modifier {
    pub const BOLD: Modifier = Modifier(1 << 0);
    pub const DIM: Modifier = Modifier(1 << 1);
    pub const ITALIC: Modifier = Modifier(1 << 2);
    pub const UNDERLINED: Modifier = Modifier(1 << 3);
    pub const REVERSED: Modifier = Modifier(1 << 4);
    pub const CROSSED_OUT: Modifier = Modifier(1 << 5);

    pub fn empty() -> Modifier {
        Modifier(0)
    }

    pub fn contains(self, outro: Modifier) -> bool {
        self.0 & outro.0 == outro.0
    }

    pub fn insert(&mut self, outro: Modifier) {
        self.0 |= outro.0;
    }

    pub fn remove(&mut self, outro: Modifier) {
        self.0 &= !outro.0;
    }

    pub fn bits(self) -> u16 {
        self.0
    }

    fn sgr(self) -> Vec<String> {
        let mut saida = Vec::new();
        if self.contains(Modifier::BOLD) {
            saida.push("1".into());
        }
        if self.contains(Modifier::DIM) {
            saida.push("2".into());
        }
        if self.contains(Modifier::ITALIC) {
            saida.push("3".into());
        }
        if self.contains(Modifier::UNDERLINED) {
            saida.push("4".into());
        }
        if self.contains(Modifier::REVERSED) {
            saida.push("7".into());
        }
        if self.contains(Modifier::CROSSED_OUT) {
            saida.push("9".into());
        }
        saida
    }
}

impl std::ops::BitOr for Modifier {
    type Output = Modifier;
    fn bitor(self, outro: Modifier) -> Modifier {
        Modifier(self.0 | outro.0)
    }
}

/* ------------------------------------------------------------------ estilo */

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Style {
    pub fg: Option<Color>,
    pub bg: Option<Color>,
    pub add_modifier: Modifier,
    pub sub_modifier: Modifier,
}

impl Style {
    pub fn new() -> Style {
        Style::default()
    }

    pub fn fg(mut self, cor: Color) -> Style {
        self.fg = Some(cor);
        self
    }

    pub fn bg(mut self, cor: Color) -> Style {
        self.bg = Some(cor);
        self
    }

    pub fn add_modifier(mut self, modificador: Modifier) -> Style {
        self.add_modifier.insert(modificador);
        self.sub_modifier.remove(modificador);
        self
    }

    /// `outro` manda no que ele define; o resto fica como está.
    pub fn patch(self, outro: Style) -> Style {
        Style {
            fg: outro.fg.or(self.fg),
            bg: outro.bg.or(self.bg),
            add_modifier: {
                let mut m = self.add_modifier;
                m.insert(outro.add_modifier);
                m
            },
            sub_modifier: {
                let mut m = self.sub_modifier;
                m.insert(outro.sub_modifier);
                m
            },
        }
    }
}

/* -------------------------------------------------------------- geometria */

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Position {
    pub x: u16,
    pub y: u16,
}

impl Position {
    pub const fn new(x: u16, y: u16) -> Position {
        Position { x, y }
    }
}

impl From<(u16, u16)> for Position {
    fn from((x, y): (u16, u16)) -> Position {
        Position { x, y }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rect {
    pub x: u16,
    pub y: u16,
    pub width: u16,
    pub height: u16,
}

impl Rect {
    pub const fn new(x: u16, y: u16, width: u16, height: u16) -> Rect {
        Rect {
            x,
            y,
            width,
            height,
        }
    }

    pub fn area(self) -> u32 {
        self.width as u32 * self.height as u32
    }

    pub fn right(self) -> u16 {
        self.x.saturating_add(self.width)
    }

    pub fn bottom(self) -> u16 {
        self.y.saturating_add(self.height)
    }

    pub fn is_empty(self) -> bool {
        self.width == 0 || self.height == 0
    }

    pub fn intersection(self, outro: Rect) -> Rect {
        let x = self.x.max(outro.x);
        let y = self.y.max(outro.y);
        let direita = self.right().min(outro.right());
        let fundo = self.bottom().min(outro.bottom());
        Rect {
            x,
            y,
            width: direita.saturating_sub(x),
            height: fundo.saturating_sub(y),
        }
    }

    pub fn contains(self, posicao: Position) -> bool {
        posicao.x >= self.x
            && posicao.x < self.right()
            && posicao.y >= self.y
            && posicao.y < self.bottom()
    }
}

/* ---------------------------------------------------------------- células */

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cell {
    simbolo: String,
    pub fg: Color,
    pub bg: Color,
    pub modifier: Modifier,
}

impl Default for Cell {
    fn default() -> Self {
        Cell {
            simbolo: " ".into(),
            fg: Color::Reset,
            bg: Color::Reset,
            modifier: Modifier::empty(),
        }
    }
}

impl Cell {
    pub fn symbol(&self) -> &str {
        &self.simbolo
    }

    pub fn set_symbol(&mut self, simbolo: &str) -> &mut Cell {
        let mut novo = if simbolo.is_empty() {
            " ".to_string()
        } else {
            simbolo.to_string()
        };
        std::mem::swap(&mut self.simbolo, &mut novo);
        /* O espaço padrão não é segredo: só o símbolo antigo que pode ter
        vindo de uma tela sensível precisa ser apagado. */
        if novo != " " {
            novo.zerar();
        }
        self
    }

    /// Marca a célula como a metade direita de um glifo largo: o terminal já
    /// a preencheu com o sinal da célula da esquerda, e escrever nela apagaria
    /// metade do glifo. `symbol()` devolve vazio.
    pub fn marcar_continuacao(&mut self) -> &mut Cell {
        self.simbolo.zerar();
        self
    }

    /// `true` quando a célula é a metade direita de um glifo largo.
    pub fn e_continuacao(&self) -> bool {
        self.simbolo.is_empty()
    }

    pub fn set_fg(&mut self, cor: Color) -> &mut Cell {
        self.fg = cor;
        self
    }

    pub fn set_style(&mut self, estilo: Style) -> &mut Cell {
        if let Some(cor) = estilo.fg {
            self.fg = cor;
        }
        if let Some(cor) = estilo.bg {
            self.bg = cor;
        }
        self.modifier.insert(estilo.add_modifier);
        self.modifier.remove(estilo.sub_modifier);
        self
    }

    /// Sequência SGR que liga o estilo desta célula.
    pub fn sgr(&self) -> String {
        let mut partes = vec!["0".to_string()];
        partes.extend(self.modifier.sgr());
        partes.push(self.fg.sgr_fg());
        partes.push(self.bg.sgr_bg());
        format!("\x1b[{}m", partes.join(";"))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Buffer {
    pub area: Rect,
    celulas: Vec<Cell>,
    /// `true` quando este quadro pode conter segredo (frase, passphrase ou
    /// chaves privadas): só então as células são zeradas ao cair. O `Drop`
    /// global de cada `Cell` fazia uma escrita volátil por glifo em todo
    /// quadro descartado, inclusive no clone que o terminal guarda para o
    /// diff.
    sensivel: bool,
}

impl Buffer {
    pub fn novo(area: Rect) -> Buffer {
        Buffer {
            area,
            celulas: vec![Cell::default(); area.area() as usize],
            sensivel: false,
        }
    }

    /// Liga ou desliga a limpeza das células ao descartar o quadro. Quem
    /// desenha chama a cada quadro com o estado da tela em vigor.
    pub fn definir_sensivel(&mut self, sensivel: bool) {
        self.sensivel = sensivel;
    }

    fn indice(&self, posicao: Position) -> Option<usize> {
        if !self.area.contains(posicao) {
            return None;
        }
        Some(
            (posicao.y - self.area.y) as usize * self.area.width as usize
                + (posicao.x - self.area.x) as usize,
        )
    }

    pub fn cell(&self, posicao: impl Into<Position>) -> Option<&Cell> {
        self.celulas.get(self.indice(posicao.into())?)
    }

    pub fn cell_mut(&mut self, posicao: impl Into<Position>) -> Option<&mut Cell> {
        let indice = self.indice(posicao.into())?;
        self.celulas.get_mut(indice)
    }

    /// Pinta o estilo em todas as células do retângulo.
    pub fn set_style(&mut self, area: Rect, estilo: Style) {
        let area = area.intersection(self.area);
        for y in area.y..area.bottom() {
            for x in area.x..area.right() {
                if let Some(celula) = self.cell_mut(Position::new(x, y)) {
                    celula.set_style(estilo);
                }
            }
        }
    }

    /// Sequência ANSI que transforma `anterior` neste quadro: move o cursor
    /// só quando precisa e troca o estilo só quando muda.
    pub fn diferenca(&self, anterior: Option<&Buffer>) -> String {
        let mut saida = String::new();
        let mut estilo_atual: Option<String> = None;
        let mut cursor: Option<Position> = None;
        for y in self.area.y..self.area.bottom() {
            for x in self.area.x..self.area.right() {
                let posicao = Position::new(x, y);
                let Some(celula) = self.cell(posicao) else {
                    continue;
                };
                /* A metade direita de um glifo largo não se escreve sozinha: o
                terminal já a preencheu com o sinal da célula da esquerda. Se
                ela deixa de ser metade, o glifo largo saiu da tela e a célula
                precisa ser reescrita. */
                if celula.e_continuacao() {
                    continue;
                }
                let velha = anterior.and_then(|a| a.cell(posicao));
                if velha.is_some_and(|c| !c.e_continuacao() && c == celula) {
                    continue;
                }
                if cursor != Some(posicao) {
                    saida.push_str(&format!("\x1b[{};{}H", y + 1, x + 1));
                }
                let sgr = celula.sgr();
                if estilo_atual.as_deref() != Some(sgr.as_str()) {
                    saida.push_str(&sgr);
                    estilo_atual = Some(sgr);
                }
                saida.push_str(celula.symbol());
                cursor = Some(Position::new(x + 1, y));
            }
        }
        if !saida.is_empty() {
            saida.push_str("\x1b[0m");
        }
        saida
    }

    /// Todas as linhas, como texto (para conferência e teste).
    pub fn texto(&self, area: Rect) -> String {
        let area = area.intersection(self.area);
        let mut linhas = Vec::new();
        for y in area.y..area.bottom() {
            let mut linha = String::new();
            for x in area.x..area.right() {
                if let Some(celula) = self.cell(Position::new(x, y)) {
                    linha.push_str(celula.symbol());
                }
            }
            linhas.push(linha);
        }
        linhas.join("\n")
    }
}

impl Drop for Buffer {
    fn drop(&mut self) {
        if !self.sensivel {
            return;
        }
        for celula in &mut self.celulas {
            celula.simbolo.zerar();
        }
    }
}

impl std::ops::Index<Position> for Buffer {
    type Output = Cell;
    fn index(&self, posicao: Position) -> &Cell {
        self.cell(posicao).expect("posição dentro do buffer")
    }
}

impl std::ops::IndexMut<Position> for Buffer {
    fn index_mut(&mut self, posicao: Position) -> &mut Cell {
        self.cell_mut(posicao).expect("posição dentro do buffer")
    }
}

/* -------------------------------------------------------------- texto */

/// Largura de um caractere em colunas de terminal: o `wcwidth` do sistema.
///
/// `0` para marca combinante e sinal de largura zero, `2` para o repertório
/// largo do Leste Asiático (ideograma, kana, hangul e as formas de largura
/// total) e `1` para todo o resto — inclusive os sinais ambíguos do sistema
/// (`▲ ▼ ◄ ► ♠ ● ○`), que a monoespaçada desenha numa coluna e que o desenho
/// sempre contou assim. É a medida de `Line::width()`: os nomes das listas
/// BIP39 em japonês, chinês e coreano ocupam duas colunas por sinal.
pub fn largura_de(c: char) -> u16 {
    let u = c as u32;
    /* Controle (inclusive ESC) é desenhado como um caractere de substituição
    de uma coluna; nunca sai cru no fluxo do terminal. */
    if c.is_control() {
        return 1;
    }
    /* Marca combinante e sinal que não ocupa coluna. */
    if matches!(u, 0x0300..=0x036F | 0x200B..=0x200F | 0xFE00..=0xFE0F | 0xFEFF) {
        return 0;
    }
    /* Leste Asiático largo ou de largura total. */
    if matches!(
        u,
        0x1100..=0x115F
            | 0x2E80..=0x303E
            | 0x3041..=0x33FF
            | 0x3400..=0x4DBF
            | 0x4E00..=0x9FFF
            | 0xA000..=0xA4CF
            | 0xA960..=0xA97F
            | 0xAC00..=0xD7A3
            | 0xF900..=0xFAFF
            | 0xFE10..=0xFE19
            | 0xFE30..=0xFE6F
            | 0xFF00..=0xFF60
            | 0xFFE0..=0xFFE6
            | 0x1F300..=0x1F64F
            | 0x1F900..=0x1F9FF
            | 0x20000..=0x2FFFD
            | 0x30000..=0x3FFFD
    ) {
        return 2;
    }
    1
}

/// Largura de um texto em colunas de terminal, sem alocar um `Span` só para
/// medir. Útil também para não copiar segredo para um `Span` temporário.
pub fn largura_texto(texto: &str) -> usize {
    // Soma em usize: texto gigante (passphrase sem teto) estouraria u16.
    texto.chars().map(|c| largura_de(c) as usize).sum::<usize>()
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Span {
    pub content: String,
    pub style: Style,
}

impl Span {
    pub fn raw<T: Into<String>>(conteudo: T) -> Span {
        Span {
            content: conteudo.into(),
            style: Style::new(),
        }
    }

    pub fn styled<T: Into<String>>(conteudo: T, estilo: Style) -> Span {
        Span {
            content: conteudo.into(),
            style: estilo,
        }
    }

    pub fn width(&self) -> usize {
        largura_texto(&self.content)
    }

    fn glifos(&self, base: Style) -> Vec<Glifo> {
        let estilo = base.patch(self.style);
        self.content
            .chars()
            .map(|c| Glifo {
                c: if c.is_control() { '\u{FFFD}' } else { c },
                estilo,
            })
            .collect()
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Alignment {
    #[default]
    Left,
    Center,
    Right,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Line {
    pub spans: Vec<Span>,
    pub style: Style,
    pub alignment: Option<Alignment>,
}

impl Line {
    pub fn raw<T: Into<String>>(conteudo: T) -> Line {
        Line {
            spans: vec![Span::raw(conteudo)],
            style: Style::new(),
            alignment: None,
        }
    }

    pub fn styled<T: Into<String>>(conteudo: T, estilo: Style) -> Line {
        Line {
            spans: vec![Span::styled(conteudo, estilo)],
            style: Style::new(),
            alignment: None,
        }
    }

    pub fn width(&self) -> usize {
        self.spans.iter().map(Span::width).sum()
    }

    pub fn style(mut self, estilo: Style) -> Line {
        self.style = estilo;
        self
    }

    pub fn alignment(mut self, alinhamento: Alignment) -> Line {
        self.alignment = Some(alinhamento);
        self
    }

    fn glifos(&self, base: Style) -> Vec<Glifo> {
        let estilo = base.patch(self.style);
        let mut saida = Vec::with_capacity(self.width());
        for span in &self.spans {
            saida.extend(span.glifos(estilo));
        }
        saida
    }
}

impl From<&str> for Line {
    fn from(texto: &str) -> Line {
        Line::raw(texto)
    }
}

impl From<String> for Line {
    fn from(texto: String) -> Line {
        Line::raw(texto)
    }
}

impl From<Span> for Line {
    fn from(span: Span) -> Line {
        Line {
            spans: vec![span],
            style: Style::new(),
            alignment: None,
        }
    }
}

impl From<Vec<Span>> for Line {
    fn from(spans: Vec<Span>) -> Line {
        Line {
            spans,
            style: Style::new(),
            alignment: None,
        }
    }
}

impl From<Vec<&str>> for Line {
    fn from(textos: Vec<&str>) -> Line {
        Line {
            spans: textos.into_iter().map(Span::raw).collect(),
            style: Style::new(),
            alignment: None,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Text {
    pub lines: Vec<Line>,
    pub style: Style,
}

impl Text {
    pub fn raw<T: Into<String>>(conteudo: T) -> Text {
        Text {
            lines: conteudo
                .into()
                .split('\n')
                .map(Line::raw)
                .collect::<Vec<_>>(),
            style: Style::new(),
        }
    }

    pub fn style(mut self, estilo: Style) -> Text {
        self.style = estilo;
        self
    }
}

impl From<&str> for Text {
    fn from(texto: &str) -> Text {
        Text::raw(texto)
    }
}

impl From<String> for Text {
    fn from(texto: String) -> Text {
        Text::raw(texto)
    }
}

impl From<Line> for Text {
    fn from(linha: Line) -> Text {
        Text {
            lines: vec![linha],
            style: Style::new(),
        }
    }
}

impl From<Vec<Line>> for Text {
    fn from(linhas: Vec<Line>) -> Text {
        Text {
            lines: linhas,
            style: Style::new(),
        }
    }
}

/* ----------------------------------------------------------- quebra de linha */

#[derive(Clone, Copy, Debug)]
struct Glifo {
    c: char,
    estilo: Style,
}

impl Glifo {
    fn largura(&self) -> u16 {
        largura_de(self.c)
    }

    fn e_espaco(&self) -> bool {
        self.c.is_whitespace()
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Wrap {
    pub trim: bool,
}

/// Quebrador de palavras com a mesma regra do `ratatui`: uma palavra que não
/// cabe desce inteira, e uma palavra maior que a largura é cortada.
struct Quebrador {
    linhas: std::vec::IntoIter<(Vec<Glifo>, Alignment)>,
    largura_maxima: u16,
    prontas: VecDeque<Vec<Glifo>>,
    alinhamento: Alignment,
    atual: Vec<Glifo>,
    trim: bool,
    palavra: Vec<Glifo>,
    espacos: VecDeque<Glifo>,
}

impl Quebrador {
    fn nova(linhas: Vec<(Vec<Glifo>, Alignment)>, largura: u16, trim: bool) -> Quebrador {
        Quebrador {
            linhas: linhas.into_iter(),
            largura_maxima: largura,
            prontas: VecDeque::new(),
            alinhamento: Alignment::Left,
            atual: Vec::new(),
            trim,
            palavra: Vec::new(),
            espacos: VecDeque::new(),
        }
    }

    fn proxima(&mut self) -> Option<(&[Glifo], Alignment)> {
        if self.largura_maxima == 0 {
            return None;
        }
        loop {
            if let Some(linha) = self.prontas.pop_front() {
                self.atual = linha;
                return Some((&self.atual, self.alinhamento));
            }
            let (glifos, alinhamento) = self.linhas.next()?;
            self.alinhamento = alinhamento;
            self.processar(glifos);
        }
    }

    fn processar(&mut self, simbolos: Vec<Glifo>) {
        let mut pendente: Vec<Glifo> = Vec::new();
        let mut largura_linha = 0u16;
        let mut largura_palavra = 0u16;
        let mut largura_espacos = 0u16;
        let mut anterior_nao_espaco = false;

        self.palavra.clear();
        self.espacos.clear();

        for glifo in simbolos {
            let e_espaco = glifo.e_espaco();
            let w = glifo.largura();

            // Símbolo mais largo que a linha inteira: descartado.
            if w > self.largura_maxima {
                continue;
            }

            let fim_de_palavra = anterior_nao_espaco && e_espaco;
            let transbordo_trim =
                pendente.is_empty() && self.trim && largura_palavra + w > self.largura_maxima;
            let transbordo_espacos =
                pendente.is_empty() && self.trim && largura_espacos + w > self.largura_maxima;
            let transbordo_sem_trim = pendente.is_empty()
                && !self.trim
                && largura_palavra + largura_espacos + w > self.largura_maxima;

            if fim_de_palavra || transbordo_trim || transbordo_espacos || transbordo_sem_trim {
                if !pendente.is_empty() || !self.trim {
                    pendente.extend(self.espacos.drain(..));
                    largura_linha += largura_espacos;
                }
                pendente.append(&mut self.palavra);
                largura_linha += largura_palavra;
                self.espacos.clear();
                largura_espacos = 0;
                largura_palavra = 0;
            }

            let linha_cheia = largura_linha >= self.largura_maxima;
            let palavra_transborda =
                w > 0 && largura_linha + largura_espacos + largura_palavra >= self.largura_maxima;

            if linha_cheia || palavra_transborda {
                let mut restante = self.largura_maxima.saturating_sub(largura_linha);
                self.prontas.push_back(std::mem::take(&mut pendente));
                largura_linha = 0;
                while let Some(primeiro) = self.espacos.front() {
                    let wi = primeiro.largura();
                    if wi > restante {
                        break;
                    }
                    largura_espacos -= wi;
                    restante -= wi;
                    self.espacos.pop_front();
                }
                if e_espaco && self.espacos.is_empty() {
                    continue;
                }
            }

            if e_espaco {
                largura_espacos += w;
                self.espacos.push_back(glifo);
            } else {
                largura_palavra += w;
                self.palavra.push(glifo);
            }
            anterior_nao_espaco = !e_espaco;
        }

        if pendente.is_empty() && self.palavra.is_empty() && !self.espacos.is_empty() && self.trim {
            self.prontas.push_back(Vec::new());
        }
        if !pendente.is_empty() || !self.trim {
            pendente.extend(self.espacos.drain(..));
        }
        pendente.append(&mut self.palavra);
        if !pendente.is_empty() {
            self.prontas.push_back(pendente);
        }
        if self.prontas.is_empty() {
            self.prontas.push_back(Vec::new());
        }
    }
}

/* -------------------------------------------------------------- parágrafo */

pub struct Paragraph<'a> {
    text: Text,
    wrap: Option<Wrap>,
    alignment: Alignment,
    style: Style,
    scroll: (u16, u16),
    _vida: std::marker::PhantomData<&'a ()>,
}

impl<'a> Paragraph<'a> {
    pub fn new<T: Into<Text>>(texto: T) -> Paragraph<'a> {
        Paragraph {
            text: texto.into(),
            wrap: None,
            alignment: Alignment::Left,
            style: Style::new(),
            scroll: (0, 0),
            _vida: std::marker::PhantomData,
        }
    }

    pub fn style(mut self, estilo: Style) -> Paragraph<'a> {
        self.style = estilo;
        self
    }

    pub fn wrap(mut self, quebra: Wrap) -> Paragraph<'a> {
        self.wrap = Some(quebra);
        self
    }

    pub fn alignment(mut self, alinhamento: Alignment) -> Paragraph<'a> {
        self.alignment = alinhamento;
        self
    }

    pub fn scroll(mut self, rolagem: (u16, u16)) -> Paragraph<'a> {
        self.scroll = rolagem;
        self
    }

    fn render(mut self, area: Rect, buf: &mut Buffer) {
        let area = area.intersection(buf.area);
        if !area.is_empty() {
            buf.set_style(area, self.style);
            let base = self.text.style;

            match self.wrap {
                Some(Wrap { trim }) => {
                    let linhas: Vec<(Vec<Glifo>, Alignment)> = self
                        .text
                        .lines
                        .iter()
                        .map(|linha| {
                            (
                                linha.glifos(base),
                                linha.alignment.unwrap_or(self.alignment),
                            )
                        })
                        .collect();
                    let mut quebrador = Quebrador::nova(linhas, area.width, trim);
                    // A tupla de `scroll` é (vertical, horizontal), como no ratatui.
                    let mut esgotou = false;
                    for _ in 0..self.scroll.0 {
                        if quebrador.proxima().is_none() {
                            esgotou = true;
                            break;
                        }
                    }
                    if !esgotou {
                        let mut y = 0u16;
                        while let Some((glifos, alinhamento)) = quebrador.proxima() {
                            let largura: u16 = glifos.iter().map(Glifo::largura).sum();
                            escrever_glifos(glifos, largura, alinhamento, area, buf, y);
                            y += 1;
                            if y >= area.height {
                                break;
                            }
                        }
                    }
                }
                None => {
                    let mut y = 0u16;
                    for linha in self.text.lines.iter().skip(self.scroll.0 as usize) {
                        let alinhamento = linha.alignment.unwrap_or(self.alignment);
                        let glifos = linha.glifos(base);
                        // Rolagem e corte horizontais, em colunas de tela: descarta
                        // o começo e para quando o glifo seguinte não caberia.
                        let mut cortados: Vec<Glifo> = Vec::new();
                        let mut saltado = 0u16;
                        let mut largura = 0u16;
                        for glifo in glifos {
                            let w = glifo.largura();
                            if saltado < self.scroll.1 {
                                saltado = saltado.saturating_add(w);
                                continue;
                            }
                            if largura.saturating_add(w) > area.width {
                                break;
                            }
                            largura = largura.saturating_add(w);
                            cortados.push(glifo);
                        }
                        escrever_glifos(&cortados, largura, alinhamento, area, buf, y);
                        y += 1;
                        if y >= area.height {
                            break;
                        }
                    }
                }
            }
        }
        /* Sem o `Drop` global de `Span`, o texto temporário de um quadro
        sensível é apagado aqui, depois de virar células. */
        if buf.sensivel {
            for linha in &mut self.text.lines {
                for span in &mut linha.spans {
                    span.content.zerar();
                }
            }
        }
    }
}

fn escrever_glifos(
    glifos: &[Glifo],
    largura: u16,
    alinhamento: Alignment,
    area: Rect,
    buf: &mut Buffer,
    y: u16,
) {
    let inicio = match alinhamento {
        Alignment::Left => 0,
        Alignment::Center => area.width.saturating_sub(largura) / 2,
        Alignment::Right => area.width.saturating_sub(largura),
    };
    let mut x = inicio;
    let mut anterior: Option<Position> = None;
    for glifo in glifos {
        let w = glifo.largura();
        /* Marca combinante: entra na célula do glifo anterior, como no
        terminal. */
        if w == 0 {
            if let Some(posicao) = anterior {
                if let Some(celula) = buf.cell_mut(posicao) {
                    let mut simbolo = celula.symbol().to_string();
                    simbolo.push(glifo.c);
                    celula.set_symbol(&simbolo);
                }
            }
            continue;
        }
        /* Glifo largo que só caberia pela metade fica de fora: a última
        coluna da área vira espaço, como no corte de linha. */
        if x.saturating_add(w) > area.width {
            break;
        }
        let posicao = Position::new(area.x.saturating_add(x), area.y.saturating_add(y));
        /* A célula era a metade direita de um glifo largo pintado antes:
        apaga o glifo inteiro para não deixar metade na tela. */
        if buf.cell(posicao).is_some_and(Cell::e_continuacao) {
            let esquerda = Position::new(posicao.x.saturating_sub(1), posicao.y);
            if let Some(celula) = buf.cell_mut(esquerda) {
                celula.set_symbol(" ");
            }
        }
        if let Some(celula) = buf.cell_mut(posicao) {
            let mut simbolo = [0u8; 4];
            celula.set_symbol(glifo.c.encode_utf8(&mut simbolo));
            celula.set_style(glifo.estilo);
        }
        if w == 2 {
            let direita = Position::new(posicao.x.saturating_add(1), posicao.y);
            if let Some(celula) = buf.cell_mut(direita) {
                celula.set_style(glifo.estilo);
                celula.marcar_continuacao();
            }
        }
        anterior = Some(posicao);
        x = x.saturating_add(w);
    }
}

/* ---------------------------------------------------------------- widget */

pub trait Widget {
    fn render(self, area: Rect, buf: &mut Buffer);
}

impl Widget for Paragraph<'_> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        Paragraph::render(self, area, buf);
    }
}

impl Widget for &Paragraph<'_> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        // Reaproveita o render por valor com um clone dos campos que importam.
        let copia = Paragraph {
            text: self.text.clone(),
            wrap: self.wrap,
            alignment: self.alignment,
            style: self.style,
            scroll: self.scroll,
            _vida: std::marker::PhantomData,
        };
        copia.render(area, buf);
    }
}

/// Um retângulo pintado com um estilo (o fundo do card, por exemplo).
pub struct Fill {
    pub estilo: Style,
}

impl Widget for Fill {
    fn render(self, area: Rect, buf: &mut Buffer) {
        buf.set_style(area, self.estilo);
    }
}

/* --------------------------------------------------------------- quadro */

pub struct Frame<'a> {
    area: Rect,
    buffer: &'a mut Buffer,
}

impl<'a> Frame<'a> {
    /// Moldura sobre um buffer já existente (o caso do terminal).
    pub fn sobre(buffer: &'a mut Buffer) -> Frame<'a> {
        Frame {
            area: buffer.area,
            buffer,
        }
    }

    pub fn area(&self) -> Rect {
        self.area
    }

    pub fn buffer_mut(&mut self) -> &mut Buffer {
        self.buffer
    }

    pub fn render_widget<W: Widget>(&mut self, widget: W, area: Rect) {
        widget.render(area, self.buffer);
    }
}

/* -------------------------------------------------------------- terminal */

pub trait Backend {
    fn buffer(&self) -> &Buffer;
    fn buffer_mut(&mut self) -> &mut Buffer;
}

/// Backend de teste: guarda o último quadro em memória.
pub struct TestBackend {
    buffer: Buffer,
}

impl TestBackend {
    pub fn new(largura: u16, altura: u16) -> TestBackend {
        TestBackend {
            buffer: Buffer::novo(Rect::new(0, 0, largura, altura)),
        }
    }

    pub fn buffer(&self) -> &Buffer {
        &self.buffer
    }
}

impl Backend for TestBackend {
    fn buffer(&self) -> &Buffer {
        &self.buffer
    }
    fn buffer_mut(&mut self) -> &mut Buffer {
        &mut self.buffer
    }
}

pub struct Terminal<B: Backend> {
    backend: B,
}

impl<B: Backend> Terminal<B> {
    pub fn new(backend: B) -> Result<Terminal<B>, std::io::Error> {
        Ok(Terminal { backend })
    }

    pub fn draw<F>(&mut self, mut desenhar: F) -> Result<(), std::io::Error>
    where
        F: FnMut(&mut Frame),
    {
        let area = self.backend.buffer().area;
        let mut quadro = Frame {
            area,
            buffer: self.backend.buffer_mut(),
        };
        desenhar(&mut quadro);
        Ok(())
    }

    pub fn backend(&self) -> &B {
        &self.backend
    }

    pub fn area(&self) -> Rect {
        self.backend.buffer().area
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn desenhar(p: Paragraph, largura: u16, altura: u16) -> Buffer {
        let mut buffer = Buffer::novo(Rect::new(0, 0, largura, altura));
        p.render(Rect::new(0, 0, largura, altura), &mut buffer);
        buffer
    }

    #[test]
    fn texto_curto_fica_na_primeira_linha() {
        let buffer = desenhar(Paragraph::new("abc"), 10, 2);
        assert_eq!(
            buffer.texto(Rect::new(0, 0, 10, 2)),
            "abc       \n          "
        );
    }

    #[test]
    fn quebra_por_palavra() {
        let buffer = desenhar(
            Paragraph::new("um dois tres").wrap(Wrap { trim: false }),
            7,
            3,
        );
        assert_eq!(
            buffer.texto(Rect::new(0, 0, 7, 3)),
            "um dois\ntres   \n       "
        );
    }

    #[test]
    fn quebra_do_ratatui_em_caso_estreito() {
        // Mesmo caso do teste do `ratatui`: largura 10.
        let buffer = desenhar(
            Paragraph::new("abc def ghi").wrap(Wrap { trim: false }),
            10,
            3,
        );
        assert_eq!(
            buffer.texto(Rect::new(0, 0, 10, 3)),
            "abc def   \nghi       \n          "
        );
        // Palavra maior que a linha é cortada.
        let buffer = desenhar(
            Paragraph::new("abcdefghij").wrap(Wrap { trim: false }),
            4,
            4,
        );
        assert_eq!(
            buffer.texto(Rect::new(0, 0, 4, 4)),
            "abcd\nefgh\nij  \n    "
        );
    }

    #[test]
    fn alinhamento() {
        let buffer = desenhar(Paragraph::new("abc").alignment(Alignment::Center), 7, 1);
        assert_eq!(buffer.texto(Rect::new(0, 0, 7, 1)), "  abc  ");
        let buffer = desenhar(Paragraph::new("abc").alignment(Alignment::Right), 7, 1);
        assert_eq!(buffer.texto(Rect::new(0, 0, 7, 1)), "    abc");
    }

    #[test]
    fn rolagem_vertical_e_horizontal() {
        let linhas = vec![Line::from("um"), Line::from("dois"), Line::from("tres")];
        let buffer = desenhar(Paragraph::new(linhas.clone()).scroll((1, 0)), 6, 2);
        assert_eq!(buffer.texto(Rect::new(0, 0, 6, 2)), "dois  \ntres  ");
        let buffer = desenhar(Paragraph::new(linhas).scroll((0, 1)), 6, 2);
        assert_eq!(buffer.texto(Rect::new(0, 0, 6, 2)), "m     \nois   ");
    }

    #[test]
    fn estilo_do_paragrafo_atinge_nao_escrito() {
        let mut buffer = Buffer::novo(Rect::new(0, 0, 4, 1));
        Paragraph::new("")
            .style(Style::new().bg(Color::Rgb(1, 2, 3)))
            .render(Rect::new(0, 0, 4, 1), &mut buffer);
        assert_eq!(
            buffer.cell(Position::new(3, 0)).unwrap().bg,
            Color::Rgb(1, 2, 3)
        );
    }

    #[test]
    fn ideograma_ocupa_duas_colunas() {
        assert_eq!(largura_de('a'), 1);
        assert_eq!(largura_de('▲'), 1, "sinal ambíguo do sistema em uma coluna");
        assert_eq!(largura_de('日'), 2);
        assert_eq!(largura_de('한'), 2);
        assert_eq!(
            largura_de('\u{0301}'),
            0,
            "marca combinante não ocupa coluna"
        );
        assert_eq!(Line::from("日本語").width(), 6);
        assert_eq!(Span::raw("日本語").width(), 6);

        /* A metade direita do ideograma fica sem símbolo: o terminal a
        preenche junto com a esquerda. */
        let buffer = desenhar(Paragraph::new("a日b"), 4, 1);
        let simbolo = |x| buffer.cell(Position::new(x, 0)).unwrap().symbol();
        assert_eq!(simbolo(0), "a");
        assert_eq!(simbolo(1), "日");
        assert!(buffer.cell(Position::new(2, 0)).unwrap().e_continuacao());
        assert_eq!(simbolo(3), "b");

        /* Ideograma que só caberia pela metade fica de fora. */
        let buffer = desenhar(Paragraph::new("a日"), 2, 1);
        assert_eq!(buffer.texto(Rect::new(0, 0, 2, 1)), "a ");
    }

    #[test]
    fn texto_muito_largo_nao_estoura_largura() {
        // Passphrase colada não tem teto: 40000 ideogramas de duas colunas
        // somam 80000, acima de u16::MAX, e não podem enrolar nem panificar.
        let texto = "\u{4E00}".repeat(40000);
        assert_eq!(largura_texto(&texto), 80000);
        assert_eq!(Span::raw(texto).width(), 80000);
    }

    #[test]
    fn caractere_de_controle_nao_sai_cru_no_terminal() {
        // Um nome de arquivo ou recado com ESC não pode injetar sequência
        // ANSI no desenho: vira caractere de substituição de uma coluna.
        assert_eq!(largura_de('\x1b'), 1);
        let buffer = desenhar(Paragraph::new("a\x1b[31mb"), 9, 1);
        let texto = buffer.texto(Rect::new(0, 0, 9, 1));
        assert!(!texto.contains('\x1b'), "ESC cru no quadro: {texto:?}");
        assert!(texto.contains('\u{FFFD}'));
    }

    #[test]
    fn glifo_estilo_por_trecho() {
        let linha = Line::from(vec![
            Span::styled("a", Style::new().fg(Color::Red)),
            Span::styled("b", Style::new().fg(Color::Green)),
        ]);
        let buffer = desenhar(Paragraph::new(linha), 2, 1);
        assert_eq!(buffer.cell(Position::new(0, 0)).unwrap().fg, Color::Red);
        assert_eq!(buffer.cell(Position::new(1, 0)).unwrap().fg, Color::Green);
    }

    #[test]
    fn terminal_de_teste_desenha_e_guarda() {
        let mut terminal = Terminal::new(TestBackend::new(5, 2)).unwrap();
        terminal
            .draw(|f| f.render_widget(Paragraph::new("oi"), f.area()))
            .unwrap();
        assert_eq!(
            terminal.backend().buffer().texto(Rect::new(0, 0, 5, 2)),
            "oi   \n     "
        );
    }
}
