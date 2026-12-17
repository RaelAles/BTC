//! Tokens de cor do ASCII UI (`estilo.css` da skill), transportados para o
//! terminal. Nenhum hex é inventado aqui: os valores são os do `:root` do CSS,
//! e os tons translúcidos (`--dim`, `--line`, `--watermark`) são compostos
//! sobre o `--panel`, que é o que o navegador faz na pintura.
//!
//! O que não existe no terminal, e por isso não é emulado: grão (canvas),
//! escala tipográfica, espaçamento em rem, movimento e `@media` de contraste.
//! O que existe é transportado: escuro é o padrão, claro é opção da sessão, e
//! `NO_COLOR` desliga a cor sem quebrar a moldura.

use crate::tela::Color;

/// Um conjunto de tokens do sistema.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tema {
    pub claro: bool,
    /// Sem cor (`NO_COLOR`): o brilho e o relevo ficam com o terminal.
    pub mono: bool,
    /// `--panel`: fundo do card.
    pub panel: Color,
    /// `--fg`: texto principal.
    pub fg: Color,
    /// `--dim`: rótulo, nota, estado neutro.
    pub dim: Color,
    /// `--fg-weak`: um degrau acima de `--dim`.
    pub fg_weak: Color,
    /// `--line`: moldura e réguas. Decorativo.
    pub line: Color,
    /// `--sep`: divisor. Decorativo.
    pub sep: Color,
    /// `--accent`: o que responde ao clique.
    pub accent: Color,
    /// `--support`: o que está em vigor.
    pub support: Color,
    /// `--success`: recado positivo e valor que entra. Mesmo tom do
    /// `--support`, em papel separado (o sistema proíbe usar um pelo outro).
    pub success: Color,
    /// `--error`.
    pub error: Color,
    /// `--warning`.
    pub warning: Color,
    /// `--watermark`: a marca ♠ atrás do conteúdo.
    pub watermark: Color,
}

/// `rgba(c, a)` sobre `sobre`: o que o navegador mostra ao compor a camada.
fn compor(c: (u8, u8, u8), a: f32, sobre: (u8, u8, u8)) -> Color {
    let mistura = |x: u8, y: u8| (x as f32 * a + y as f32 * (1.0 - a)).round() as u8;
    Color::Rgb(
        mistura(c.0, sobre.0),
        mistura(c.1, sobre.1),
        mistura(c.2, sobre.2),
    )
}

fn rgb(c: (u8, u8, u8)) -> Color {
    Color::Rgb(c.0, c.1, c.2)
}

/* `:root` do estilo.css (tema escuro). */
const ESCURO_BG: (u8, u8, u8) = (0x2e, 0x2d, 0x2b);
const ESCURO_PANEL: (u8, u8, u8) = (38, 37, 36);
const ESCURO_FG: (u8, u8, u8) = (0xf1, 0xf5, 0xf9);
const ESCURO_ACENTO: (u8, u8, u8) = (0xe8, 0xc0, 0x7d);
const ESCURO_SUPORTE: (u8, u8, u8) = (0x9e, 0xcf, 0x9a);
const ESCURO_ERRO: (u8, u8, u8) = (0xf0, 0xa6, 0xa0);
const ESCURO_AVISO: (u8, u8, u8) = (0xf1, 0xae, 0x7e);

/* `[data-theme="light"]` do estilo.css. */
const CLARO_BG: (u8, u8, u8) = (0xff, 0xff, 0xff);
const CLARO_PANEL: (u8, u8, u8) = (244, 243, 240);
const CLARO_FG: (u8, u8, u8) = (23, 36, 66);
const CLARO_ACENTO: (u8, u8, u8) = (93, 61, 0);
const CLARO_SUPORTE: (u8, u8, u8) = (44, 77, 48);
const CLARO_ERRO: (u8, u8, u8) = (149, 29, 20);
const CLARO_AVISO: (u8, u8, u8) = (97, 68, 47);

pub fn escuro() -> Tema {
    let panel = compor(ESCURO_PANEL, 0.95, ESCURO_BG);
    /* `--dim` e `--line` são o `--fg` (ou branco) com alfa sobre o card. */
    let alfa = |a: f32| compor(ESCURO_FG, a, ESCURO_PANEL);
    Tema {
        claro: false,
        mono: false,
        panel,
        fg: rgb(ESCURO_FG),
        dim: alfa(0.62),
        fg_weak: alfa(0.66),
        line: compor((255, 255, 255), 0.12, ESCURO_PANEL),
        sep: compor((255, 255, 255), 0.22, ESCURO_PANEL),
        accent: rgb(ESCURO_ACENTO),
        support: rgb(ESCURO_SUPORTE),
        success: rgb(ESCURO_SUPORTE),
        error: rgb(ESCURO_ERRO),
        warning: rgb(ESCURO_AVISO),
        watermark: compor(ESCURO_ACENTO, 0.10, ESCURO_PANEL),
    }
}

pub fn claro() -> Tema {
    let panel = compor(CLARO_PANEL, 0.97, CLARO_BG);
    let alfa = |a: f32| compor(CLARO_FG, a, CLARO_PANEL);
    Tema {
        claro: true,
        mono: false,
        panel,
        fg: rgb(CLARO_FG),
        dim: alfa(0.739),
        fg_weak: alfa(0.66),
        line: compor((0, 0, 0), 0.164, CLARO_PANEL),
        sep: compor((0, 0, 0), 0.294, CLARO_PANEL),
        accent: rgb(CLARO_ACENTO),
        support: rgb(CLARO_SUPORTE),
        success: rgb(CLARO_SUPORTE),
        error: rgb(CLARO_ERRO),
        warning: rgb(CLARO_AVISO),
        watermark: compor(CLARO_ACENTO, 0.10, CLARO_PANEL),
    }
}

/// Sem cor (`NO_COLOR`): mesma moldura, mesmos sinais, só o brilho do terminal.
pub fn mono() -> Tema {
    Tema {
        claro: false,
        mono: true,
        panel: Color::Reset,
        fg: Color::Reset,
        dim: Color::DarkGray,
        fg_weak: Color::Gray,
        line: Color::DarkGray,
        sep: Color::DarkGray,
        accent: Color::Reset,
        support: Color::Reset,
        success: Color::Reset,
        error: Color::Reset,
        warning: Color::Reset,
        watermark: Color::DarkGray,
    }
}

/// Tema do arranque. O sistema não é consultado por OSC (a resposta pode não
/// vir e travar a abertura); a convenção `COLORFGBG` resolve o caso comum, e
/// o silêncio vale o padrão do sistema, que é o escuro (VG-FND-04).
pub fn do_ambiente() -> Tema {
    if std::env::var_os("NO_COLOR").is_some() {
        return mono();
    }
    do_colorfgbg(std::env::var("COLORFGBG").ok().as_deref())
}

/// A decisão sem o ambiente: `COLORFGBG` diz se o fundo do terminal é claro.
/// Separada de `do_ambiente` para o teste não depender da ordem das variáveis
/// do processo (os testes rodam em paralelo).
fn do_colorfgbg(colorfgbg: Option<&str>) -> Tema {
    let sistema_claro = colorfgbg
        .and_then(|v| v.rsplit(';').next().map(|s| s.trim().to_string()))
        .and_then(|bg| bg.parse::<u8>().ok())
        .map(|bg| (7..=15).contains(&bg))
        .unwrap_or(false);
    if sistema_claro {
        claro()
    } else {
        escuro()
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn o_escuro_e_o_padrao_do_sistema() {
        let t = escuro();
        assert_eq!(t.panel, Color::Rgb(0x26, 0x25, 0x24), "card sobre o --bg");
        assert_eq!(t.accent, Color::Rgb(0xe8, 0xc0, 0x7d), "--accent do CSS");
        assert_eq!(
            t.success, t.support,
            "--success tem o tom do --support, em papel separado"
        );
        assert!(!t.claro);
    }

    #[test]
    fn o_claro_usa_os_tokens_do_data_theme_light() {
        let t = claro();
        assert_eq!(t.accent, Color::Rgb(93, 61, 0), "--accent do tema claro");
        assert_eq!(t.fg, Color::Rgb(23, 36, 66));
        assert!(t.claro);
    }

    #[test]
    fn todos_os_papeis_tem_tons_diferentes() {
        for t in [escuro(), claro()] {
            /* Os papéis que o CSS separa não podem colapsar num tom só: seria
            cor solta, não token. */
            let papeis = [
                t.fg, t.dim, t.fg_weak, t.line, t.sep, t.accent, t.support, t.error,
            ];
            for (i, a) in papeis.iter().enumerate() {
                for b in &papeis[i + 1..] {
                    assert_ne!(a, b, "dois papéis com o mesmo tom: {a:?}");
                }
            }
        }
    }

    #[test]
    fn sem_cor_a_moldura_continua() {
        let t = mono();
        assert_eq!(t.fg, Color::Reset, "NO_COLOR usa a cor do terminal");
        assert_ne!(t.line, t.fg, "a régua ainda se distingue");
        assert!(t.mono, "o estado sem cor acompanha o tema");
    }

    #[test]
    fn o_fundo_do_terminal_decide_o_tema_do_arranque() {
        /* `COLORFGBG` é "fg;bg": fundo 7–15 é claro. Sem a variável (ou com
        valor que não é número), vale o escuro. */
        assert_eq!(do_colorfgbg(None), escuro());
        assert_eq!(do_colorfgbg(Some("15;0")), escuro());
        assert_eq!(do_colorfgbg(Some("0;15")), claro());
        assert_eq!(do_colorfgbg(Some("nada")), escuro());
        assert!(!escuro().mono && !claro().mono, "cor ligada por padrão");
    }

    #[test]
    fn a_marca_e_o_acento_diluido() {
        /* --watermark é --accent a 10% sobre o card: perto do fundo, nunca
        igual ao acento cheio. */
        let t = escuro();
        assert_ne!(t.watermark, t.accent);
        assert_ne!(t.watermark, t.panel);
        let (Color::Rgb(r, _, _), Color::Rgb(ar, _, _), Color::Rgb(pr, _, _)) =
            (t.watermark, t.accent, t.panel)
        else {
            panic!("esperado RGB");
        };
        assert!(r > pr, "a marca sai do fundo");
        assert!(r < ar / 2, "e fica bem abaixo do acento cheio");
    }
}
