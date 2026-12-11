//! Estado da interface. Nenhuma criptografia aqui: as transições só chamam o
//! núcleo (`entropia` e `contas`) e guardam o resultado para a tela.

use crate::contas::Derivada;
use crate::psbt::{self, Analise, Assinado};
use crate::tema::{self, Tema};
use std::fs;
use std::path::{Path, PathBuf};
use zeroize::Zeroizing;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Aba {
    Chave,
    Assinar,
}

impl Aba {
    pub const TODAS: [Aba; 2] = [Aba::Chave, Aba::Assinar];

    pub fn rotulo(self) -> &'static str {
        match self {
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
    /// Frase secreta do BIP39; vazia quando não houver. Entra no PBKDF2 e
    /// precisa ser guardada para a derivação privada no momento de assinar.
    pub passphrase: Zeroizing<String>,
    pub fingerprint: String,
    pub contas: Vec<Derivada>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CampoImportacao {
    Frase,
    Passphrase,
}

/// Importação da frase de 24 palavras. A lista do BIP39 é deduzida da própria
/// frase; a frase secreta é opcional. Nada é gravado em disco.
pub struct Importacao {
    pub frase: String,
    pub passphrase: String,
    pub campo: CampoImportacao,
    pub aviso: Option<String>,
}

impl Importacao {
    pub fn nova() -> Self {
        Importacao {
            frase: String::new(),
            passphrase: String::new(),
            campo: CampoImportacao::Frase,
            aviso: None,
        }
    }
}

pub struct EntradaArquivo {
    pub nome: String,
    pub caminho: PathBuf,
    pub dir: bool,
}

/// Navegador de arquivos do PSBT. A tela é uma tela no fluxo, como a tela de
/// idioma: o menu perde a marca e o clique enquanto ela está aberta.
pub struct Seletor {
    pub dir: PathBuf,
    pub entradas: Vec<EntradaArquivo>,
    pub cursor: usize,
    pub erro: Option<String>,
}

impl Seletor {
    pub fn novo(dir: PathBuf) -> Self {
        let mut s = Seletor { dir, entradas: Vec::new(), cursor: 0, erro: None };
        s.recarregar();
        s
    }

    pub fn recarregar(&mut self) {
        self.entradas.clear();
        self.cursor = 0;
        self.erro = None;
        if let Some(pai) = self.dir.parent() {
            if pai != self.dir {
                self.entradas.push(EntradaArquivo {
                    nome: "..".to_string(),
                    caminho: pai.to_path_buf(),
                    dir: true,
                });
            }
        }
        let mut dirs = Vec::new();
        let mut arquivos = Vec::new();
        match fs::read_dir(&self.dir) {
            Ok(leitura) => {
                for e in leitura.flatten() {
                    let caminho = e.path();
                    let nome = e.file_name().to_string_lossy().to_string();
                    let dir = fs::metadata(&caminho).map(|m| m.is_dir()).unwrap_or(false);
                    let entrada = EntradaArquivo { nome, caminho, dir };
                    if dir {
                        dirs.push(entrada);
                    } else {
                        arquivos.push(entrada);
                    }
                }
            }
            Err(e) => {
                self.erro = Some(format!("não foi possível ler a pasta: {e}"));
            }
        }
        dirs.sort_by_key(|e| e.nome.to_lowercase());
        arquivos.sort_by_key(|e| e.nome.to_lowercase());
        self.entradas.extend(dirs);
        self.entradas.extend(arquivos);
    }

    pub fn mover(&mut self, delta: isize) {
        if self.entradas.is_empty() {
            return;
        }
        let ultimo = self.entradas.len() as isize - 1;
        self.cursor = (self.cursor as isize + delta).clamp(0, ultimo) as usize;
    }

    pub fn selecionada(&self) -> Option<&EntradaArquivo> {
        self.entradas.get(self.cursor)
    }

    /// Entra na pasta selecionada. Devolve `true` quando era pasta.
    pub fn entrar(&mut self) -> bool {
        let Some(e) = self.selecionada() else { return false };
        if !e.dir {
            return false;
        }
        let dir = e.caminho.clone();
        self.dir = dir;
        self.recarregar();
        true
    }
}

pub struct App {
    /// Primeira tela: só `gerar` e `restaurar`, centralizados. Nada é gravado;
    /// a escolha vive só na memória desta sessão.
    pub inicial: bool,
    /// Item em foco na tela inicial: 0 = gerar, 1 = restaurar.
    pub foco_inicial: usize,
    /// Pedido de saída vindo de um item do menu (`sair`).
    pub sair: bool,
    pub aba: Aba,
    /// Tema do sistema no arranque; a escolha do rodapé vale para a sessão.
    pub claro: bool,
    pub chave: Option<Chave>,
    /// A frase só aparece depois de um gesto explícito (`r`).
    pub revelar_frase: bool,
    /// As chaves privadas estendidas também.
    pub revelar_xprv: bool,
    pub aviso: Option<String>,
    /// Escolha de idioma aberta. Enquanto existe, ela é a tela.
    pub idioma_pendente: bool,
    /// Cursor da lista de idiomas. Transitório: nasce em zero a cada abertura.
    pub foco_idioma: usize,
    /// Importação de frase aberta (tela no fluxo).
    pub importacao: Option<Importacao>,
    /// Navegador de arquivo do PSBT aberto (tela no fluxo).
    pub seletor: Option<Seletor>,
    /// PSBT analisado: a revisão em vigor.
    pub analise: Option<Analise>,
    /// Resultado da assinatura, quando houver.
    pub assinado: Option<Assinado>,
    /// Onde o PSBT assinado foi gravado (mesma pasta do original).
    pub assinado_em: Option<PathBuf>,
    /// Caminho do PSBT importado, para o nome do assinado e a pasta.
    pub psbt_caminho: Option<PathBuf>,
}

impl App {
    pub fn novo() -> Self {
        App {
            inicial: true,
            foco_inicial: 0,
            sair: false,
            aba: Aba::Chave,
            claro: tema::do_ambiente().claro,
            chave: None,
            revelar_frase: false,
            revelar_xprv: false,
            aviso: None,
            idioma_pendente: false,
            foco_idioma: 0,
            importacao: None,
            seletor: None,
            analise: None,
            assinado: None,
            assinado_em: None,
            psbt_caminho: None,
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

    /// Troca de aba; sair da tela inicial é o que entra no menu.
    pub fn ir_para(&mut self, aba: Aba) {
        /* A escolha de idioma é uma tela em fluxo: só Esc, o voltar ou um item
           a fecham. Trocar de aba por baixo dela perderia a entropia pendente. */
        if self.idioma_pendente || self.importacao.is_some() || self.seletor.is_some() {
            return;
        }
        self.inicial = false;
        self.aba = aba;
    }

    /// Abre a escolha de idioma. O cursor começa no primeiro item e a escolha
    /// anterior não é lembrada.
    pub fn abrir_idioma(&mut self) {
        self.idioma_pendente = true;
        self.foco_idioma = 0;
        self.aviso = None;
    }

    /// Fecha a escolha sem gerar; nada fica para trás.
    pub fn cancelar_idioma(&mut self) {
        self.idioma_pendente = false;
    }

    pub fn guardar(
        &mut self,
        frase: Zeroizing<String>,
        passphrase: Zeroizing<String>,
        fingerprint: String,
        contas: Vec<Derivada>,
    ) {
        self.idioma_pendente = false;
        self.importacao = None;
        self.analise = None;
        self.assinado = None;
        self.assinado_em = None;
        self.psbt_caminho = None;
        self.chave = Some(Chave { frase, passphrase, fingerprint, contas });
        self.revelar_frase = false;
        self.revelar_xprv = false;
        self.aviso = None;
        self.inicial = false;
        self.ir_para(Aba::Chave);
    }

    /// Sessão pública/privada para a análise e a assinatura do PSBT.
    pub fn carteira(&self) -> Result<psbt::Carteira, String> {
        let chave = self
            .chave
            .as_ref()
            .ok_or("gere ou importe a chave antes de abrir um PSBT.")?;
        psbt::Carteira::nova(
            chave.frase.as_str(),
            chave.passphrase.as_str(),
            &chave.fingerprint,
            &chave.contas,
        )
    }

    /* ---------------------------------------------------------- importar */

    pub fn abrir_importacao(&mut self) {
        self.importacao = Some(Importacao::nova());
        self.aviso = None;
    }

    pub fn cancelar_importacao(&mut self) {
        self.importacao = None;
    }

    pub fn trocar_campo_importacao(&mut self) {
        if let Some(i) = self.importacao.as_mut() {
            i.campo = match i.campo {
                CampoImportacao::Frase => CampoImportacao::Passphrase,
                CampoImportacao::Passphrase => CampoImportacao::Frase,
            };
        }
    }

    pub fn digitar_importacao(&mut self, c: char) {
        if let Some(i) = self.importacao.as_mut() {
            match i.campo {
                CampoImportacao::Frase => i.frase.push(c),
                CampoImportacao::Passphrase => i.passphrase.push(c),
            }
        }
    }

    pub fn apagar_importacao(&mut self) {
        if let Some(i) = self.importacao.as_mut() {
            match i.campo {
                CampoImportacao::Frase => {
                    i.frase.pop();
                }
                CampoImportacao::Passphrase => {
                    i.passphrase.pop();
                }
            }
        }
    }

    /// Confere e deriva as 24 palavras. A lista sai da própria frase, como no
    /// Cofre; erro fica no aviso da importação.
    pub fn confirmar_importacao(&mut self) {
        let Some((palavras, passphrase)) = self
            .importacao
            .as_ref()
            .map(|i| {
                (
                    i.frase.split_whitespace().map(str::to_string).collect::<Vec<_>>(),
                    i.passphrase.clone(),
                )
            })
        else {
            return;
        };
        if palavras.len() != 24 {
            if let Some(i) = self.importacao.as_mut() {
                i.aviso = Some(format!(
                    "são necessárias 24 palavras; vieram {}.",
                    palavras.len()
                ));
            }
            return;
        }
        let frase = palavras.join(" ");
        match crate::contas::derivar_frase(&frase, &passphrase) {
            Ok((fingerprint, derivadas)) => {
                self.importacao = None;
                self.guardar(
                    Zeroizing::new(frase),
                    Zeroizing::new(passphrase),
                    fingerprint,
                    derivadas,
                );
            }
            Err(e) => {
                if let Some(i) = self.importacao.as_mut() {
                    i.aviso = Some(e);
                }
            }
        }
    }

    /* ------------------------------------------------------------ arquivo */

    pub fn abrir_seletor(&mut self) {
        let dir = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        self.seletor = Some(Seletor::novo(dir));
        self.aviso = None;
    }

    pub fn fechar_seletor(&mut self) {
        self.seletor = None;
    }

    pub fn mover_seletor(&mut self, delta: isize) {
        if let Some(s) = self.seletor.as_mut() {
            s.mover(delta);
        }
    }

    /// Abre a pasta ou lê o arquivo selecionado. Devolve o erro para a própria
    /// tela do seletor, para o operador escolher outro arquivo.
    pub fn escolher_no_seletor(&mut self) {
        let Some(s) = self.seletor.as_mut() else { return };
        if s.entrar() {
            return;
        }
        let Some(e) = s.selecionada() else { return };
        let caminho = e.caminho.clone();
        match self.abrir_psbt(&caminho) {
            Ok(()) => self.seletor = None,
            Err(erro) => {
                if let Some(s) = self.seletor.as_mut() {
                    s.erro = Some(erro);
                }
            }
        }
    }

    pub fn abrir_psbt(&mut self, caminho: &Path) -> Result<(), String> {
        let meta = fs::metadata(caminho).map_err(|e| format!("não foi possível ler o arquivo: {e}"))?;
        if meta.len() > 4 * 1024 * 1024 {
            return Err("arquivo grande demais; escolha um PSBT de até 4 MiB.".into());
        }
        let dados = fs::read(caminho).map_err(|e| format!("não foi possível ler o arquivo: {e}"))?;
        let bytes = psbt::decodificar_arquivo(&dados)?;
        let carteira = self.carteira()?;
        let analise = psbt::analisar(&bytes, &carteira)?;
        self.analise = Some(analise);
        self.assinado = None;
        self.assinado_em = None;
        self.psbt_caminho = Some(caminho.to_path_buf());
        self.aviso = None;
        self.aba = Aba::Assinar;
        Ok(())
    }

    /// Assina o PSBT em revisão e grava `assinado-<nome>` na mesma pasta do
    /// arquivo original, como o `assinado-` do Cofre.
    pub fn assinar_psbt(&mut self) -> Result<(), String> {
        let Some(analise) = self.analise.as_ref() else {
            return Err("nenhum PSBT em revisão.".into());
        };
        if self.assinado.is_some() {
            return Err("este PSBT já foi assinado nesta sessão.".into());
        }
        let bytes = analise.psbt.serialize();
        let carteira = self.carteira()?;
        let mut aux = psbt::aux_do_sistema;
        let assinado = psbt::assinar(&bytes, &carteira, &mut aux)?;
        let nome = self
            .psbt_caminho
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| format!("{}.psbt", &assinado.txid.to_string()[..8]));
        let destino = self
            .psbt_caminho
            .as_ref()
            .and_then(|p| p.parent())
            .unwrap_or_else(|| Path::new("."))
            .join(format!("assinado-{nome}"));
        fs::write(&destino, assinado.psbt_base64.as_bytes())
            .map_err(|e| format!("não foi possível gravar {}: {e}", destino.display()))?;
        self.assinado = Some(assinado);
        self.assinado_em = Some(destino);
        self.aviso = None;
        Ok(())
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn navegacao_do_menu_circula() {
        assert_eq!(Aba::Chave.proxima(), Aba::Assinar);
        assert_eq!(Aba::Assinar.proxima(), Aba::Chave);
        assert_eq!(Aba::Chave.anterior(), Aba::Assinar);
        assert_eq!(Aba::Assinar.indice(), 1);
    }

    #[test]
    fn a_abertura_comeca_nas_duas_opcoes_e_nada_e_gravado() {
        let mut app = App::novo();
        assert!(app.inicial, "a primeira tela é gerar/restaurar");
        assert_eq!(app.foco_inicial, 0, "o foco nasce em gerar");
        assert!(!app.sair);
        assert!(app.chave.is_none(), "a abertura não traz chave de disco");

        /* A escolha entra no menu e a chave só existe em memória. */
        app.ir_para(Aba::Assinar);
        assert!(!app.inicial);
        assert_eq!(app.aba, Aba::Assinar);
    }

    #[test]
    fn a_escolha_de_idioma_e_uma_tela_sem_memoria() {
        let mut app = App::novo();
        app.abrir_idioma();
        assert!(app.idioma_pendente);

        /* Trocar de aba por baixo da escolha perderia a entropia pendente. */
        app.ir_para(Aba::Assinar);
        assert_eq!(app.aba, Aba::Chave, "a tela de idioma segura a navegação");
        assert!(app.inicial, "cancelar também volta à tela inicial");

        app.cancelar_idioma();
        assert!(!app.idioma_pendente, "cancelar descarta a pendência");

        /* A escolha anterior não é lembrada: cada abertura recomeça do zero. */
        app.abrir_idioma();
        app.foco_idioma = 7;
        app.cancelar_idioma();
        app.abrir_idioma();
        assert_eq!(app.foco_idioma, 0, "a abertura seguinte não lembra o cursor");
    }
}
