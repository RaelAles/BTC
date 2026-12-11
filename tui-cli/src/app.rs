//! Estado da interface. Nenhuma criptografia aqui: as transições só chamam o
//! núcleo (`entropia` e `contas`) e guardam o resultado para a tela.

use crate::contas::Derivada;
use crate::tema::{self, Tema};
use zeroize::Zeroizing;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Aba {
    Gerar,
    Chave,
    Assinar,
}

impl Aba {
    pub const TODAS: [Aba; 3] = [Aba::Gerar, Aba::Chave, Aba::Assinar];

    pub fn rotulo(self) -> &'static str {
        match self {
            Aba::Gerar => "Gerar",
            Aba::Chave => "Chave",
            Aba::Assinar => "Assinar",
        }
    }

    pub fn indice(self) -> usize {
        Aba::TODAS.iter().position(|a| *a == self).unwrap_or(0)
    }

    pub fn proxima(self) -> Aba {
        Aba::TODAS[(self.indice() + 1) % Aba::TODAS.len()]
    }

    pub fn anterior(self) -> Aba {
        Aba::TODAS[(self.indice() + Aba::TODAS.len() - 1) % Aba::TODAS.len()]
    }
}

/// Entropia preparada que espera a escolha da lista de palavras. Os bits do
/// campo manual ficam em `Zeroizing`; nada é gravado e nada sobrevive à
/// geração (ou ao cancelamento).
pub enum Pendente {
    /// Ainda não gerada: sai do CSPRNG do sistema quando o idioma for escolhido.
    Sistema,
    /// Os 256 bits já conferidos do campo manual.
    Bits(Zeroizing<[u8; 32]>),
}

/// Chave aberta nesta sessão: frase, impressão digital e as quatro contas.
pub struct Chave {
    pub frase: Zeroizing<String>,
    pub fingerprint: String,
    pub contas: Vec<Derivada>,
}

pub struct App {
    pub aba: Aba,
    /// Tema do sistema no arranque; a escolha do rodapé vale para a sessão.
    pub claro: bool,
    pub chave: Option<Chave>,
    /// A frase só aparece depois de um gesto explícito (`r`).
    pub revelar_frase: bool,
    /// As chaves privadas estendidas também.
    pub revelar_xprv: bool,
    /// Campo de 256 bits aberto: cada caractere é '0' ou '1'.
    pub entrada_bits: Option<String>,
    pub aviso: Option<String>,
    /// Escolha de idioma aberta. Enquanto existe, ela é a tela.
    pub idioma_pendente: Option<Pendente>,
    /// Cursor da lista de idiomas. Transitório: nasce em zero a cada abertura.
    pub foco_idioma: usize,
}

impl App {
    pub fn novo() -> Self {
        App {
            aba: Aba::Gerar,
            claro: tema::do_ambiente().claro,
            chave: None,
            revelar_frase: false,
            revelar_xprv: false,
            entrada_bits: None,
            aviso: None,
            idioma_pendente: None,
            foco_idioma: 0,
        }
    }

    /// Tokens em vigor. O claro só entra por escolha explícita na sessão.
    pub fn tema(&self) -> Tema {
        if self.claro {
            tema::claro()
        } else {
            tema::escuro()
        }
    }

    /// Troca de aba. Fechar o campo de bits ao sair evita que ele reapareça
    /// com conteúdo velho quando a tela voltar.
    pub fn ir_para(&mut self, aba: Aba) {
        /* A escolha de idioma é uma tela em fluxo: só Esc, o voltar ou um item
           a fecham. Trocar de aba por baixo dela perderia a entropia pendente. */
        if self.idioma_pendente.is_some() {
            return;
        }
        self.aba = aba;
        if aba != Aba::Gerar {
            self.entrada_bits = None;
        }
    }

    pub fn abrir_bits(&mut self) {
        self.entrada_bits = Some(String::new());
        self.aviso = None;
    }

    pub fn cancelar_bits(&mut self) {
        self.entrada_bits = None;
    }

    /// Abre a escolha de idioma com a entropia já preparada. O cursor começa no
    /// primeiro item e a escolha anterior não é lembrada.
    pub fn abrir_idioma(&mut self, pendente: Pendente) {
        self.idioma_pendente = Some(pendente);
        self.foco_idioma = 0;
        self.entrada_bits = None;
        self.aviso = None;
    }

    /// Fecha a escolha sem gerar: os bits pendentes caem com o `Zeroizing`.
    pub fn cancelar_idioma(&mut self) {
        self.idioma_pendente = None;
    }

    /// Guarda os bits digitados: exatamente 256 caracteres, só '0' e '1'.
    /// Devolve o texto para quem chama validar com `entropia::de_bits`.
    pub fn bits_digitados(&self) -> Option<&str> {
        self.entrada_bits.as_deref()
    }

    pub fn digitar_bit(&mut self, c: char) {
        if let Some(bits) = self.entrada_bits.as_mut() {
            if (c == '0' || c == '1') && bits.len() < 256 {
                bits.push(c);
            }
        }
    }

    pub fn apagar_bit(&mut self) {
        if let Some(bits) = self.entrada_bits.as_mut() {
            bits.pop();
        }
    }

    pub fn guardar(&mut self, frase: Zeroizing<String>, fingerprint: String, contas: Vec<Derivada>) {
        self.idioma_pendente = None;
        self.chave = Some(Chave { frase, fingerprint, contas });
        self.revelar_frase = false;
        self.revelar_xprv = false;
        self.entrada_bits = None;
        self.aviso = None;
        self.ir_para(Aba::Chave);
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn navegacao_do_menu_circula() {
        assert_eq!(Aba::Gerar.proxima(), Aba::Chave);
        assert_eq!(Aba::Chave.proxima(), Aba::Assinar);
        assert_eq!(Aba::Assinar.proxima(), Aba::Gerar);
        assert_eq!(Aba::Gerar.anterior(), Aba::Assinar);
        assert_eq!(Aba::Assinar.indice(), 2);
    }

    #[test]
    fn a_escolha_de_idioma_e_uma_tela_sem_memoria() {
        let mut app = App::novo();
        app.abrir_idioma(Pendente::Sistema);
        assert!(app.idioma_pendente.is_some());

        /* Trocar de aba por baixo da escolha perderia a entropia pendente. */
        app.ir_para(Aba::Assinar);
        assert_eq!(app.aba, Aba::Gerar, "a tela de idioma segura a navegação");

        app.cancelar_idioma();
        assert!(app.idioma_pendente.is_none(), "cancelar descarta a pendência");

        /* A escolha anterior não é lembrada: cada abertura recomeça do zero. */
        app.abrir_idioma(Pendente::Sistema);
        app.foco_idioma = 7;
        app.cancelar_idioma();
        app.abrir_idioma(Pendente::Sistema);
        assert_eq!(app.foco_idioma, 0, "a abertura seguinte não lembra o cursor");
    }

    #[test]
    fn campo_de_bits_aceita_so_0_e_1_e_para_em_256() {
        let mut app = App::novo();
        app.abrir_bits();
        app.digitar_bit('1');
        app.digitar_bit('x');
        app.digitar_bit('0');
        assert_eq!(app.bits_digitados(), Some("10"));
        app.apagar_bit();
        assert_eq!(app.bits_digitados(), Some("1"));
        for _ in 0..300 {
            app.digitar_bit('1');
        }
        assert_eq!(app.bits_digitados().map(str::len), Some(256));
        app.ir_para(Aba::Chave);
        assert!(app.bits_digitados().is_none(), "sair da aba fecha o campo");
    }
}
