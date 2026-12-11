//! Esqueleto do assinador em TUI. Não gera chave, não lê PSBT e não assina
//! nada: sai com código 2 para que ninguém confunda este binário com o
//! assinador pronto.
//!
//! Escopo, política de dependências e critérios de pronto (os cinco testes que
//! precisam passar antes de o binário assinar qualquer coisa) estão em
//! `tui-cli/README.md`. A ordem é: núcleo sem UI (fase 2), revisão de PSBT
//! contra `analyzePsbt` do Cofre (fase 3), assinatura (fase 4) e só então a
//! interface (fase 5).

fn main() {
    eprintln!("cofre-tui: esqueleto, sem criptografia.");
    eprintln!("Nada é gerado nem assinado aqui. Ver tui-cli/README.md.");
    std::process::exit(2);
}
