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
