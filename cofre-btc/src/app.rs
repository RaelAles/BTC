//! Estado da interface. Nenhuma criptografia aqui: as transições só chamam o
//! núcleo (`entropia` e `contas`) e guardam o resultado para a tela.

use crate::i18n::{Chave as Txt, IdiomaUi, TODOS as IDIOMAS_UI};
use crate::nucleo::bip39::{self, Idioma as Language};
use crate::nucleo::contas::Derivada;
use crate::nucleo::segredo::{Segredo as Zeroizing, Zeravel};
use crate::psbt::{self, Analise, Assinado};
use crate::tema::{self, Tema};
use std::cell::Cell;
use std::collections::HashSet;
use std::fs;
use std::io::{Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::time::Instant;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Aba {
    Chave,
    Assinar,
    Qrcode,
}

impl Aba {
    pub const TODAS: [Aba; 3] = [Aba::Chave, Aba::Qrcode, Aba::Assinar];

    pub fn rotulo(self) -> &'static str {
        match self {
            Aba::Chave => "Chave",
            Aba::Assinar => "Assinar",
            Aba::Qrcode => "QRCode",
        }
    }

    pub fn indice(self) -> usize {
        Aba::TODAS.iter().position(|a| *a == self).unwrap_or(0)
    }
}

/// Tela em vigor para a rolagem. Trocar de tela devolve a rolagem ao topo,
/// como a tela nova do sistema abre no alto.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tela {
    Inicial,
    Sobre,
    Sair,
    Idioma,
    Fonte,
    Coleta,
    Passfrase,
    Importar,
    Chave,
    /// Lista de arquivos da aba Assinar: a rolagem conta itens, não linhas.
    Lista,
    /// Revisão do PSBT na aba Assinar: a rolagem conta linhas.
    Revisao,
    /// Aba QRCode: um QR por chave pública estendida, sem rolagem.
    Qrcode,
    /// Tela de idiomas da interface (modal sobre a tela em vigor).
    IdiomaUi,
}

/// Contexto de interação da tela em vigor: quem responde ao teclado, à
/// legenda e à escolha de `Tela`. Derivado do estado em um só lugar para o
/// teclado, a legenda, a rolagem e o desenho do menu não redizerem a mesma
/// condição em cada arquivo.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Contexto {
    Importacao,
    Coleta,
    Passfrase,
    IdiomaEscolhido,
    IdiomaPendente,
    Sobre,
    Inicial,
    Sair,
    Chave,
    /// Lista de arquivos com o foco do teclado nela.
    Lista,
    /// Lista de arquivos à vista, mas o foco ainda é do menu.
    ListaSemFoco,
    /// Revisão do PSBT que ainda pode ser assinada.
    Revisao,
    /// Revisão depois de assinar: só o `voltar` (Esc).
    RevisaoAssinada,
    /// Revisão de um PSBT que já chegou assinado: só o `cancelar` (Esc ou Enter).
    RevisaoSemAssinar,
    /// Aba Assinar sem lista e sem revisão (estado vazio).
    Assinar,
    /// Aba QRCode: o QR da chave pública da conta escolhida.
    Qrcode,
    /// Tela de idiomas da interface aberta.
    IdiomaUi,
}

/// Ações do resumo do PSBT na ordem das setas e do Tab. O foco do teclado
/// percorre os botões como nas demais telas; o atalho (Enter/Esc) continua
/// valendo como caminho direto.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AcaoRevisao {
    Assinar,
    Cancelar,
}

impl AcaoRevisao {
    pub const TODAS: [AcaoRevisao; 2] = [AcaoRevisao::Assinar, AcaoRevisao::Cancelar];

    pub fn indice(self) -> usize {
        AcaoRevisao::TODAS
            .iter()
            .position(|a| *a == self)
            .unwrap_or(0)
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
    /// Os bits que a frase codifica (BIP39), para a tela mostrar a entropia,
    /// inclusive quando a frase foi importada.
    pub entropia: Zeroizing<Vec<u8>>,
}

/// Entropia que a frase codifica (os bits do BIP39, já validados na
/// derivação). Serve para a tela Chave mostrar a entropia, inclusive de uma
/// frase importada. Devolve `None` se a frase não reparsear: quem guarda a
/// chave já validou a frase, então a falha aqui é erro de programação, não um
/// estado a desenhar vazio.
fn entropia_da_frase(frase: &str) -> Option<Zeroizing<Vec<u8>>> {
    let idioma = bip39::idioma_da_frase(frase)?;
    bip39::frase_para_entropia(frase, idioma).map(Zeroizing::novo)
}

/// As dez listas do BIP39, na ordem do núcleo.
const TODAS: &[Language] = &bip39::IDIOMAS;

/// Uma frase BIP39 de 256 bits tem 24 palavras.
pub const PALAVRAS: usize = 24;

/// Itens da tela de idiomas da interface: automático, os nove idiomas e o
/// voltar.
pub const ITENS_IDIOMA_UI: usize = IDIOMAS_UI.len() + 2;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CampoImportacao {
    /// Índice da palavra na frase (0 a 23).
    Palavra(usize),
    Passphrase,
    /// Ação de confirmar, alcançável pelas setas como os campos.
    BotaoImportar,
    /// Ação de cancelar, alcançável pelas setas como os campos.
    BotaoCancelar,
}

/// Importação da frase de 24 palavras: um campo por palavra. O autocompletar
/// só oferece palavras da lista (ou listas) em que as palavras anteriores
/// cabem; a primeira palavra consulta todas as listas. A passphrase é
/// opcional. Nada é gravado em disco.
pub struct Importacao {
    pub palavras: [String; PALAVRAS],
    pub campo: CampoImportacao,
    pub passphrase: String,
    /// Recado do rodapé: um caractere invisível foi descartado da passphrase
    /// e a carteira derivada pode diferir da digitada. Some quando um
    /// caractere válido entra ou a janela fecha.
    pub aviso: Option<String>,
    /// Sugestões do campo em foco, na ordem oficial de cada lista, sem
    /// repetição; a palavra digitada inteira vem primeiro. No campo vazio
    /// entram todas as palavras das listas candidatas. Vazio nas frases
    /// secreta e nos botões.
    pub sugestoes: Vec<&'static str>,
    /// Sugestão em destaque (Enter aceita esta).
    pub destaque: usize,
    /// Última palavra que recebeu o foco: para onde ◄/► voltam quando o foco
    /// está nas opções do menu.
    ultima_palavra: usize,
    /// Campos cuja palavra já foi confirmada com Enter/espaço (ou colagem).
    /// Editar o campo o deixa pendente de novo até a próxima confirmação.
    confirmadas: [bool; PALAVRAS],
    /// O 24º campo está sem sugestões porque as 23 primeiras palavras ainda
    /// não permitem calcular o fechamento do checksum.
    sem_fechamento_checksum: bool,
    /// O 24º campo está sem sugestões mesmo com as 23 palavras inteiras:
    /// elas não pertencem todas à mesma lista candidata.
    sem_lista_comum_24: bool,
}

/// Situação das 24 palavras calculada de uma vez (ver `Importacao::progresso`).
struct Progresso {
    /// Campo por campo, a palavra já existe inteira em alguma lista candidata.
    completa: [bool; PALAVRAS],
    /// Primeiro campo ainda não completo: a fronteira da digitação. É o único
    /// campo incompleto que recebe navegação.
    fronteira: Option<usize>,
}

impl Progresso {
    /// O campo de palavra `j` pode receber o foco: os já preenchidos e o
    /// último não preenchido (a fronteira).
    fn alcancavel(&self, j: usize) -> bool {
        self.completa[j] || self.fronteira == Some(j)
    }

    /// As 24 palavras estão inteiras? Só então a passphrase entra.
    fn lista_completa(&self) -> bool {
        self.fronteira.is_none()
    }
}

impl Drop for Importacao {
    fn drop(&mut self) {
        for palavra in &mut self.palavras {
            palavra.zerar();
        }
        self.passphrase.zerar();
    }
}

fn substituir_texto(alvo: &mut String, novo: String) {
    let mut velho = std::mem::replace(alvo, novo);
    velho.zerar();
}

/// A forma das listas do BIP39 é NFKD minúscula: normalizar aqui é o que faz
/// "é" digitado (NFC) encontrar "e" + acento combinante da lista francesa.
fn normalizar(texto: &str) -> String {
    crate::nucleo::nfkd::nfkd(texto).to_lowercase()
}

/// Listas em que todas as palavras anteriores a `indice` cabem. Uma palavra
/// já completa decide pelo idioma em que ela existe de fato; uma palavra ainda
/// incompleta vale como começo. Sem nenhuma palavra anterior, são as dez
/// listas; se nada casar, também, para o campo não ficar sem ajuda.
fn listas_para(palavras: &[String], indice: usize) -> Vec<Language> {
    let mut anteriores: Vec<String> = palavras[..indice]
        .iter()
        .map(|p| normalizar(p.trim()))
        .filter(|p| !p.is_empty())
        .collect();
    let mut listas: Vec<Language> = TODAS.to_vec();
    let mut vazio = false;
    for palavra in &anteriores {
        let exatas: Vec<Language> = listas
            .iter()
            .copied()
            .filter(|lang| lang.posicao(palavra).is_some())
            .collect();
        if exatas.is_empty() {
            /* "about" é palavra do inglês e só começo de "aboutir" no
            francês: a palavra inteira não deve manter o francês. */
            listas.retain(|lang| !lang.com_prefixo(palavra, 1).is_empty());
        } else {
            listas = exatas;
        }
        if listas.is_empty() {
            vazio = true;
            break;
        }
    }
    for palavra in &mut anteriores {
        palavra.zerar();
    }
    if vazio {
        TODAS.to_vec()
    } else {
        listas
    }
}

/// `prefixo` é começo de alguma palavra de alguma lista candidata? É a regra
/// que barra o caractere no momento em que ele é digitado.
fn prefixo_aceito(palavras: &[String], indice: usize, prefixo: &str) -> bool {
    !prefixo.is_empty()
        && listas_para(palavras, indice)
            .iter()
            .any(|lang| !lang.com_prefixo(prefixo, 1).is_empty())
}

impl Importacao {
    pub fn nova() -> Self {
        let mut importacao = Importacao {
            palavras: std::array::from_fn(|_| String::new()),
            campo: CampoImportacao::Palavra(0),
            passphrase: String::new(),
            aviso: None,
            sugestoes: Vec::new(),
            destaque: 0,
            ultima_palavra: 0,
            confirmadas: [false; PALAVRAS],
            sem_fechamento_checksum: false,
            sem_lista_comum_24: false,
        };
        /* O campo já nasce com a lista das palavras candidatas à vista. */
        importacao.atualizar_sugestoes();
        importacao
    }

    /// O botão `importar` só fica ativo com o mnemônico válido e confirmado
    /// e fora da lista de palavras: com o foco numa palavra, Enter confirma a
    /// palavra/sugestão, não a importação.
    pub fn importar_ativo(&self) -> bool {
        self.pode_importar() && !matches!(self.campo, CampoImportacao::Palavra(_))
    }

    /// O Enter confirma a importação no campo em foco? Só na passphrase e no
    /// botão `importar`; no `cancelar` o Enter cancela e numa palavra ele
    /// confirma a palavra/sugestão.
    pub fn enter_confirma_importacao(&self) -> bool {
        self.pode_importar()
            && matches!(
                self.campo,
                CampoImportacao::Passphrase | CampoImportacao::BotaoImportar
            )
    }

    /// As 24 palavras formam um mnemônico BIP39 válido (palavras conhecidas e
    /// checksum correto) e já foram confirmadas com Enter/espaço?
    pub fn pode_importar(&self) -> bool {
        if self.confirmadas.iter().any(|c| !c) {
            return false;
        }
        if self.palavras.iter().any(|p| p.trim().is_empty()) {
            return false;
        }
        let mut frase = self
            .palavras
            .iter()
            .map(|p| normalizar(p.trim()))
            .collect::<Vec<_>>()
            .join(" ");
        let valida = bip39::idioma_da_frase(&frase)
            .map(|idioma| bip39::validar(&frase, idioma))
            .unwrap_or(false);
        frase.zerar();
        valida
    }

    pub fn listas_anteriores(&self, indice: usize) -> Vec<Language> {
        listas_para(&self.palavras, indice)
    }

    /// Situação das 24 palavras numa varredura só: as listas candidatas de um
    /// campo são as do anterior filtradas pela palavra dele, então uma tecla
    /// não refaz `listas_para` por campo.
    fn progresso(&self) -> Progresso {
        let mut completa = [false; PALAVRAS];
        let mut listas: Vec<Language> = TODAS.to_vec();
        /* Uma palavra fora de todas as listas candidatas faz `listas_para`
        devolver as dez listas de novo; daí em diante todo campo consulta
        todas. */
        let mut todas = false;
        for i in 0..PALAVRAS {
            let mut palavra = normalizar(self.palavras[i].trim());
            let candidatas: &[Language] = if todas { TODAS } else { listas.as_slice() };
            completa[i] = !palavra.is_empty()
                && candidatas
                    .iter()
                    .any(|lang| lang.posicao(&palavra).is_some());
            /* Campo vazio não estreita as listas, como em `listas_para`. */
            if palavra.is_empty() || todas {
                palavra.zerar();
                continue;
            }
            let exatas: Vec<Language> = listas
                .iter()
                .copied()
                .filter(|lang| lang.posicao(&palavra).is_some())
                .collect();
            if exatas.is_empty() {
                listas.retain(|lang| !lang.com_prefixo(&palavra, 1).is_empty());
                todas = listas.is_empty();
            } else {
                listas = exatas;
            }
            palavra.zerar();
        }
        Progresso {
            fronteira: (0..PALAVRAS).find(|i| !completa[*i]),
            completa,
        }
    }

    /// Alvos do clique: as palavras alcançáveis e, com a lista inteira, a
    /// passphrase.
    fn pode_focar(&self, campo: CampoImportacao) -> bool {
        let progresso = self.progresso();
        match campo {
            CampoImportacao::Palavra(j) => progresso.alcancavel(j),
            CampoImportacao::Passphrase => progresso.lista_completa(),
            CampoImportacao::BotaoImportar | CampoImportacao::BotaoCancelar => true,
        }
    }

    /// Primeira opção do menu abaixo das sugestões: a passphrase só existe
    /// com as 24 palavras completas; sem ela, o cancelar. O importar só entra
    /// depois da passphrase e quando a frase fecha.
    fn opcao_abaixo(&self, progresso: &Progresso) -> CampoImportacao {
        if progresso.lista_completa() {
            CampoImportacao::Passphrase
        } else {
            CampoImportacao::BotaoCancelar
        }
    }

    /// ◄/► só voltam à última palavra em foco quando a passphrase ainda não
    /// entrou na sequência (lista incompleta).
    fn palavra_do_menu(&self) -> CampoImportacao {
        CampoImportacao::Palavra(self.ultima_palavra.min(PALAVRAS - 1))
    }

    /// Depois das opções do menu, ► fecha o ciclo voltando ao campo em que a
    /// digitação continua: a primeira palavra não preenchida (a fronteira,
    /// única incompleta que recebe foco) e, com as 24 inteiras, a passphrase —
    /// a 25ª palavra da sequência.
    fn campo_de_continuacao(&self, progresso: &Progresso) -> CampoImportacao {
        match progresso.fronteira {
            Some(i) => CampoImportacao::Palavra(i),
            None => CampoImportacao::Passphrase,
        }
    }

    /// O 24º campo está com a lista vazia porque as 23 primeiras palavras
    /// ainda não completam uma lista onde o checksum possa ser calculado?
    pub fn fechamento_pendente(&self) -> bool {
        self.sem_fechamento_checksum
    }

    /// O 24º campo está com a lista vazia porque as 23 palavras já estão
    /// inteiras, mas não fecham numa única lista?
    pub fn fechamento_sem_lista_comum(&self) -> bool {
        self.sem_lista_comum_24
    }

    pub fn atualizar_sugestoes(&mut self) {
        self.sem_fechamento_checksum = false;
        self.sem_lista_comum_24 = false;
        self.sugestoes = match self.campo {
            CampoImportacao::Palavra(i) => {
                let mut prefixo = normalizar(self.palavras[i].trim());
                let mut saida: Vec<&'static str> = Vec::new();
                /* Sem prefixo a lista não fica vazia: entram todas as
                palavras candidatas (na primeira, as dez listas). */
                let mut vistos: HashSet<&'static str> = HashSet::new();
                if i == PALAVRAS - 1 {
                    /* No 24º campo só entram as oito palavras que fecham o
                    checksum das 23 primeiras, por idioma candidato. */
                    let mut normalizadas: Vec<String> = self.palavras[..i]
                        .iter()
                        .map(|p| normalizar(p.trim()))
                        .collect();
                    let primeiras: Vec<&str> = normalizadas.iter().map(String::as_str).collect();
                    let mut algum_fechamento = false;
                    for lang in self.listas_anteriores(i) {
                        if let Some(mut validas) = bip39::fechamento_24(&primeiras, lang) {
                            algum_fechamento = true;
                            validas.sort_unstable();
                            for palavra in validas {
                                if palavra.starts_with(&prefixo) && vistos.insert(palavra) {
                                    saida.push(palavra);
                                }
                            }
                        }
                    }
                    self.sem_fechamento_checksum = !algum_fechamento;
                    if !algum_fechamento {
                        /* Todas as 23 são palavras inteiras de alguma lista,
                        mas não de uma mesma lista: o aviso não pode pedir
                        para completar o que já está completo. */
                        self.sem_lista_comum_24 = normalizadas.iter().all(|palavra| {
                            !palavra.is_empty()
                                && TODAS.iter().any(|lang| lang.posicao(palavra).is_some())
                        });
                    }
                    for palavra in &mut normalizadas {
                        palavra.zerar();
                    }
                } else {
                    for lang in self.listas_anteriores(i) {
                        for palavra in lang.com_prefixo(&prefixo, 2048) {
                            if vistos.insert(palavra) {
                                saida.push(palavra);
                            }
                        }
                    }
                }
                /* A palavra já completa fica no topo: Enter a confirma
                sem trocá-la pela primeira da lista. */
                if let Some(pos) = saida.iter().position(|p| *p == prefixo) {
                    let exata = saida.remove(pos);
                    saida.insert(0, exata);
                }
                prefixo.zerar();
                saida
            }
            _ => Vec::new(),
        };
        /* A última palavra em foco é o destino de ◄/► vindos do menu quando a
        passphrase não está na sequência. */
        if let CampoImportacao::Palavra(i) = self.campo {
            self.ultima_palavra = i;
        }
        self.destaque = 0;
    }

    /// Confirma a palavra do campo em foco quando o foco sai dele: uma
    /// palavra já inteira não pode ficar pendente só porque o operador
    /// navegou com as setas em vez de apertar Enter/espaço.
    fn confirmar_campo_atual(&mut self, progresso: &Progresso) {
        if let CampoImportacao::Palavra(i) = self.campo {
            if progresso.completa[i] {
                self.confirmadas[i] = true;
            }
        }
    }

    /// ►: anda entre as palavras preenchidas e a fronteira (a última não
    /// preenchida) e, depois da 24ª, desce à passphrase — a 25ª palavra da
    /// sequência. Na palavra incompleta, sai para o cancelar; depois da
    /// passphrase, desce para as opções do menu (como ↓ no fim das sugestões)
    /// e, no fim delas, volta ao campo de continuação (◄ faz o mesmo caminho
    /// ao contrário): a seta dá a volta no lugar de parar.
    pub fn avancar(&mut self) {
        let progresso = self.progresso();
        self.confirmar_campo_atual(&progresso);
        self.campo = match self.campo {
            CampoImportacao::Palavra(i) if !progresso.completa[i] => CampoImportacao::BotaoCancelar,
            CampoImportacao::Palavra(i) if i == PALAVRAS - 1 => self.opcao_abaixo(&progresso),
            CampoImportacao::Palavra(i) if progresso.alcancavel(i + 1) => {
                CampoImportacao::Palavra(i + 1)
            }
            CampoImportacao::Palavra(i) => CampoImportacao::Palavra(i),
            /* Não há 26ª palavra: o que vem depois da passphrase são as
            opções do menu, na mesma ordem de ↓. */
            CampoImportacao::Passphrase if self.pode_importar() => CampoImportacao::BotaoImportar,
            CampoImportacao::Passphrase => CampoImportacao::BotaoCancelar,
            CampoImportacao::BotaoImportar => CampoImportacao::BotaoCancelar,
            /* No fim do caminho, ► dá a volta como ◄ na primeira palavra. */
            CampoImportacao::BotaoCancelar => self.campo_de_continuacao(&progresso),
        };
        self.atualizar_sugestoes();
    }

    /// ◄: volta à palavra preenchida anterior (pulando buracos); com prefixo
    /// incompleto, fica (não deixa palavra inválida para trás); na primeira
    /// palavra, vai ao cancelar. A passphrase é a 25ª palavra: ◄ nela volta à
    /// 24ª. Nas opções do menu, ◄ desfaz o caminho: com o `importar` ativo,
    /// cancelar → importar → passphrase → 24ª; sem ele, cancelar volta à 1ª
    /// palavra — o mesmo "limite" de onde ◄ entra no cancelar.
    pub fn retroceder(&mut self) {
        let progresso = self.progresso();
        self.confirmar_campo_atual(&progresso);
        self.campo = match self.campo {
            CampoImportacao::Palavra(i)
                if !self.palavras[i].trim().is_empty() && !progresso.completa[i] =>
            {
                CampoImportacao::Palavra(i)
            }
            CampoImportacao::Palavra(0) => CampoImportacao::BotaoCancelar,
            CampoImportacao::Palavra(i) => (0..i)
                .rev()
                .find(|j| progresso.alcancavel(*j))
                .map_or(CampoImportacao::Palavra(i), CampoImportacao::Palavra),
            CampoImportacao::Passphrase if progresso.alcancavel(PALAVRAS - 1) => {
                CampoImportacao::Palavra(PALAVRAS - 1)
            }
            CampoImportacao::Passphrase => self.palavra_do_menu(),
            CampoImportacao::BotaoImportar => CampoImportacao::Passphrase,
            CampoImportacao::BotaoCancelar if self.pode_importar() => {
                CampoImportacao::BotaoImportar
            }
            /* Importar inativo com as 24 palavras completas: ◄ sai do menu
            pela 1ª palavra, e não pela passphrase — a volta fecha o ciclo do
            "limite" esquerdo, de onde ◄ leva ao cancelar. */
            CampoImportacao::BotaoCancelar if progresso.lista_completa() => {
                CampoImportacao::Palavra(0)
            }
            /* Sem a passphrase na sequência, ◄ volta à palavra de onde se
            saiu (o cancelar é alcançável desde o começo). */
            CampoImportacao::BotaoCancelar => self.palavra_do_menu(),
        };
        self.atualizar_sugestoes();
    }

    /// ↓/Tab: percorre as sugestões. No fim delas, com a palavra preenchida,
    /// desce às opções do menu: passphrase (lista completa) → importar
    /// (frase válida) → cancelar. Com a palavra incompleta, fica na lista.
    pub fn seguinte(&mut self) {
        let progresso = self.progresso();
        if let CampoImportacao::Palavra(i) = self.campo {
            if self.destaque + 1 < self.sugestoes.len() {
                self.destaque += 1;
            } else if progresso.completa[i] {
                self.confirmar_campo_atual(&progresso);
                self.campo = self.opcao_abaixo(&progresso);
                self.atualizar_sugestoes();
            }
            return;
        }
        let proximo = match self.campo {
            CampoImportacao::Passphrase if self.pode_importar() => CampoImportacao::BotaoImportar,
            CampoImportacao::Passphrase => CampoImportacao::BotaoCancelar,
            CampoImportacao::BotaoImportar => CampoImportacao::BotaoCancelar,
            CampoImportacao::BotaoCancelar => CampoImportacao::BotaoCancelar,
            CampoImportacao::Palavra(_) => return,
        };
        self.campo = proximo;
        self.atualizar_sugestoes();
    }

    /// ↑/Shift+Tab: volta nas sugestões; no topo, fica. Nas opções do menu,
    /// sobe na ordem inversa (cancelar → importar → passphrase).
    pub fn anterior(&mut self) {
        if let CampoImportacao::Palavra(_) = self.campo {
            if self.destaque > 0 {
                self.destaque -= 1;
            }
            return;
        }
        let progresso = self.progresso();
        let anterior = match self.campo {
            CampoImportacao::BotaoCancelar if self.pode_importar() => {
                CampoImportacao::BotaoImportar
            }
            CampoImportacao::BotaoCancelar if progresso.lista_completa() => {
                CampoImportacao::Passphrase
            }
            CampoImportacao::BotaoCancelar => return,
            CampoImportacao::BotaoImportar => CampoImportacao::Passphrase,
            CampoImportacao::Passphrase => return,
            CampoImportacao::Palavra(_) => return,
        };
        self.campo = anterior;
        self.atualizar_sugestoes();
    }

    /// Grava no campo em foco a sugestão em destaque, se houver.
    fn escolher_destaque(&mut self) {
        if let CampoImportacao::Palavra(i) = self.campo {
            if let Some(palavra) = self.sugestoes.get(self.destaque) {
                substituir_texto(&mut self.palavras[i], (*palavra).to_string());
            }
        }
    }

    /// Espaço: fixa a sugestão em destaque e vai para o próximo. Campo vazio
    /// não aceita sugestão: só avança, sem gravar palavra que o operador não
    /// escolheu.
    pub fn aceitar_e_avancar(&mut self) {
        if let CampoImportacao::Palavra(i) = self.campo {
            if !self.palavras[i].trim().is_empty() {
                self.escolher_destaque();
                self.confirmadas[i] = true;
            }
        }
        self.avancar();
    }

    /// Enter na palavra: fixa a sugestão em destaque e vai para o próximo.
    /// Diferente do espaço, o campo vazio escolhe a palavra marcada na lista.
    pub fn escolher_e_avancar(&mut self) {
        self.escolher_destaque();
        if let CampoImportacao::Palavra(i) = self.campo {
            if !self.palavras[i].trim().is_empty() {
                self.confirmadas[i] = true;
            }
        }
        self.avancar();
    }
}

/// Os 256 lançamentos manuais do keygen: a moeda vira 256 bits na ordem do
/// `entropia::de_bits`; o dado, 256 faces `1`–`6` viram uma string ASCII e o
/// SHA-256 dela é a entropia de 256 bits.
pub const LANCAMENTOS: usize = 256;

/// Fonte de entropia oferecida depois do idioma.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fonte {
    /// CSPRNG do sistema, sem lançamento manual.
    Automatico,
    Moeda,
    Dado,
}

impl Fonte {
    pub const TODAS: [Fonte; 3] = [Fonte::Automatico, Fonte::Moeda, Fonte::Dado];

    pub fn rotulo(self) -> &'static str {
        match self {
            Fonte::Automatico => "automático",
            Fonte::Moeda => "moeda",
            Fonte::Dado => "dado",
        }
    }

    pub fn indice(self) -> usize {
        Fonte::TODAS.iter().position(|f| *f == self).unwrap_or(0)
    }

    /// Rótulos dos lançamentos desta fonte; vazio no automático.
    pub fn opcoes(self) -> &'static [&'static str] {
        match self {
            Fonte::Automatico => &[],
            Fonte::Moeda => &["cara", "coroa"],
            Fonte::Dado => &["1", "2", "3", "4", "5", "6"],
        }
    }

    /// Colunas da grade de lançamentos: o dado em duas (1 2 3 / 4 5 6), a
    /// moeda numa só.
    pub fn colunas(self) -> usize {
        match self {
            Fonte::Automatico | Fonte::Moeda => 1,
            Fonte::Dado => 2,
        }
    }

    /// Bit registrado pelo lançamento `indice` na moeda: cara = 0,
    /// coroa = 1. O dado não registra bit, e sim o dígito da face.
    pub fn bit(self, indice: usize) -> Option<u8> {
        match self {
            Fonte::Moeda if indice < 2 => Some(indice as u8),
            _ => None,
        }
    }

    /// Dígito ASCII da face do dado no índice `indice`: 0..5 → `1`..`6`.
    pub fn digito(self, indice: usize) -> Option<u8> {
        match self {
            Fonte::Dado if indice < 6 => Some(b'1' + indice as u8),
            _ => None,
        }
    }

    /// O índice é uma opção válida desta fonte?
    pub fn opcao_valida(self, indice: usize) -> bool {
        indice < self.opcoes().len()
    }
}

/// Coleta manual: 256 lançamentos que formam a entropia do keygen. Na moeda,
/// cada lançamento preenche um bit; no dado, cada face `1`–`6` é guardada como
/// dígito ASCII para o SHA-256 no fim. Os lançamentos pendentes são zerados
/// no `Zeroizing` ao fechar a tela.
pub struct Coleta {
    pub idioma: Language,
    pub fonte: Fonte,
    /// Bits da moeda (256 lançamentos); no dado fica zerado.
    pub bits: Zeroizing<[u8; 32]>,
    /// Faces do dado como dígitos ASCII `1`–`6`, na ordem dos lançamentos.
    pub rolagens: Zeroizing<Vec<u8>>,
    /// Lançamentos registrados (0 a `LANCAMENTOS`).
    pub n: usize,
    /// Opção em foco nesta tela.
    pub foco: usize,
}

impl Coleta {
    pub fn nova(idioma: Language, fonte: Fonte) -> Self {
        Coleta {
            idioma,
            fonte,
            bits: Zeroizing::novo([0u8; 32]),
            rolagens: Zeroizing::novo(vec![0u8; LANCAMENTOS]),
            n: 0,
            foco: 0,
        }
    }

    pub fn opcoes(&self) -> &'static [&'static str] {
        self.fonte.opcoes()
    }

    pub fn colunas(&self) -> usize {
        self.fonte.colunas()
    }

    /// Linhas da grade: as opções descem pela coluna e só então passam para a
    /// seguinte. Com a moeda é o mesmo que o número de opções.
    pub fn linhas(&self) -> usize {
        self.opcoes().len().div_ceil(self.colunas())
    }

    /// Índice do item `desfazer`, uma posição depois da última opção.
    pub fn desfazer(&self) -> usize {
        self.opcoes().len()
    }

    /// Índice do item `cancelar`, logo abaixo do `desfazer`.
    pub fn cancelar(&self) -> usize {
        self.desfazer() + 1
    }

    /// O foco está no `desfazer`, não numa opção.
    pub fn no_desfazer(&self) -> bool {
        self.foco == self.desfazer()
    }

    /// O foco está no `cancelar`, não numa opção.
    pub fn no_cancelar(&self) -> bool {
        self.foco == self.cancelar()
    }

    /// O foco está numa das ações abaixo da grade (`desfazer` ou `cancelar`).
    pub fn em_acao(&self) -> bool {
        self.foco >= self.desfazer()
    }

    /// Quantas opções cabem na coluna `coluna` (a última pode ser mais curta).
    fn na_coluna(&self, coluna: usize) -> usize {
        let linhas = self.linhas();
        self.opcoes()
            .len()
            .saturating_sub(coluna * linhas)
            .min(linhas)
    }

    /// Registra o lançamento `indice`. Fora da faixa ou com os 256
    /// lançamentos completos, nada muda e devolve `false`.
    pub fn registrar(&mut self, indice: usize) -> bool {
        if self.n >= LANCAMENTOS {
            return false;
        }
        match self.fonte {
            Fonte::Moeda => {
                let Some(bit) = self.fonte.bit(indice) else {
                    return false;
                };
                if bit == 1 {
                    self.bits[self.n / 8] |= 0x80 >> (self.n % 8);
                }
            }
            Fonte::Dado => {
                let Some(digito) = self.fonte.digito(indice) else {
                    return false;
                };
                self.rolagens[self.n] = digito;
            }
            Fonte::Automatico => return false,
        }
        self.n += 1;
        true
    }

    /// Há lançamento a desfazer? É o que libera o botão `desfazer`.
    pub fn pode_desfazer(&self) -> bool {
        self.n > 0
    }

    /// Desfaz o último lançamento (o bit da moeda ou a face do dado volta a
    /// zero).
    pub fn desfazer_lancamento(&mut self) {
        if self.n == 0 {
            return;
        }
        self.n -= 1;
        match self.fonte {
            Fonte::Moeda => self.bits[self.n / 8] &= !(0x80 >> (self.n % 8)),
            Fonte::Dado => self.rolagens[self.n] = 0,
            Fonte::Automatico => {}
        }
    }

    pub fn completa(&self) -> bool {
        self.n == LANCAMENTOS
    }

    /// ↑/↓: o item seguinte da lista — as opções na ordem da grade e, no fim,
    /// o desfazer e o cancelar —, circulando do último ao primeiro.
    pub fn mover(&mut self, delta: isize) {
        let total = self.cancelar() + 1;
        self.foco = (self.foco as isize + delta).rem_euclid(total as isize) as usize;
    }

    /// ←/→: a mesma linha da coluna vizinha, circulando entre as colunas. A
    /// moeda, que tem uma coluna só, não se move, e as ações ficam fora da
    /// grade.
    pub fn mover_coluna(&mut self, delta: isize) {
        let colunas = self.colunas();
        let linhas = self.linhas();
        if colunas <= 1 || linhas == 0 || self.em_acao() {
            return;
        }
        let coluna = ((self.foco / linhas) as isize + delta).rem_euclid(colunas as isize) as usize;
        let nesta = self.na_coluna(coluna);
        if nesta == 0 {
            return;
        }
        let linha = (self.foco % linhas).min(nesta - 1);
        self.foco = coluna * linhas + linha;
    }
}

/// Campos da janela da passphrase do keygen: o texto e as duas ações.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CampoPassfrase {
    /// O campo de texto.
    Texto,
    /// Ação de criar a chave com o texto em vigor: a tela Chave abre.
    BotaoCriar,
    /// Ação de voltar à fonte de entropia; a frase pendente cai.
    BotaoVoltar,
}

impl CampoPassfrase {
    /// Os três campos na ordem das setas e do Tab: o texto e, depois, as ações.
    pub const TODOS: [CampoPassfrase; 3] = [
        CampoPassfrase::Texto,
        CampoPassfrase::BotaoCriar,
        CampoPassfrase::BotaoVoltar,
    ];

    pub fn indice(self) -> usize {
        CampoPassfrase::TODOS
            .iter()
            .position(|c| *c == self)
            .unwrap_or(0)
    }
}

/// Janela da passphrase do keygen, aberta com a frase já gerada: o texto entra
/// no PBKDF2 junto com ela e a chave só nasce no `criar`. Vazia é o mesmo que
/// não haver passphrase. O texto é zerado ao cair, como os demais segredos.
pub struct Passfrase {
    pub texto: Zeroizing<String>,
    /// Campo em foco.
    pub campo: CampoPassfrase,
    /// Idioma da frase pendente: o cancelar devolve à fonte de entropia com ele
    /// em vigor.
    pub idioma: Language,
    /// Fonte de entropia em que a frase nasceu: o foco volta nela.
    pub fonte: Fonte,
    /// Recado do rodapé: um caractere invisível foi descartado do texto e a
    /// chave derivada pode diferir da digitada. Some quando um caractere
    /// válido entra ou a janela fecha.
    pub aviso: Option<String>,
}

impl Passfrase {
    pub fn nova(idioma: Language, fonte: Fonte) -> Self {
        Passfrase {
            texto: Zeroizing::novo(String::new()),
            campo: CampoPassfrase::Texto,
            idioma,
            fonte,
            aviso: None,
        }
    }

    /// ↑/↓ e Tab: o campo seguinte, circulando do último ao texto.
    pub fn mover(&mut self, delta: isize) {
        let total = CampoPassfrase::TODOS.len() as isize;
        let i = (self.campo.indice() as isize + delta).rem_euclid(total) as usize;
        self.campo = CampoPassfrase::TODOS[i];
    }

    /// O campo em foco recebe texto? Só o campo de texto; nas ações, a tecla
    /// é ignorada.
    pub fn no_texto(&self) -> bool {
        self.campo == CampoPassfrase::Texto
    }
}

pub struct EntradaArquivo {
    pub nome: String,
    pub caminho: PathBuf,
    pub dir: bool,
}

/// Navegador de arquivos do PSBT: a lista mora dentro da aba Assinar, e o menu
/// continua ativo enquanto ela está aberta. O `►` marca o item selecionado,
/// ao lado do `►` que continua na aba Assinar.
pub struct Seletor {
    pub dir: PathBuf,
    pub entradas: Vec<EntradaArquivo>,
    pub cursor: usize,
    pub erro: Option<String>,
    /// O foco do teclado está na lista. Falso enquanto quem responde às
    /// setas é a coluna do menu: a lista já aparece, sem o cursor em foco.
    em_foco: bool,
}

impl Seletor {
    /// O foco do teclado está na lista.
    pub fn em_foco(&self) -> bool {
        self.em_foco
    }

    /// O foco do teclado entra na lista.
    pub fn focar(&mut self) {
        self.em_foco = true;
    }

    /// O foco do teclado devolve-se à coluna do menu.
    pub fn desfocar(&mut self) {
        self.em_foco = false;
    }

    pub fn novo_em(dir: PathBuf, idioma: IdiomaUi) -> Self {
        let mut s = Seletor {
            dir,
            entradas: Vec::new(),
            cursor: 0,
            erro: None,
            em_foco: false,
        };
        s.recarregar_em(idioma);
        s
    }

    pub fn recarregar_em(&mut self, idioma: IdiomaUi) {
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
                    /* Só pastas e arquivos comuns entram na lista: um FIFO,
                    socket ou dispositivo bloquearia o `File::open` do PSBT
                    sem Ctrl+C (o modo bruto desliga o ISIG) — não listado,
                    não pode ser escolhido. */
                    let Some(tipo) = fs::metadata(&caminho).ok().map(|m| m.file_type()) else {
                        continue;
                    };
                    if !tipo.is_dir() && !tipo.is_file() {
                        continue;
                    }
                    let entrada = EntradaArquivo {
                        nome,
                        caminho,
                        dir: tipo.is_dir(),
                    };
                    if tipo.is_dir() {
                        dirs.push(entrada);
                    } else {
                        arquivos.push(entrada);
                    }
                }
            }
            Err(e) => {
                self.erro = Some(idioma.fmt(Txt::NaoFoiPossivelLerPasta, &[&e.to_string()]));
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
    pub fn entrar_em(&mut self, idioma: IdiomaUi) -> bool {
        let Some(e) = self.selecionada() else {
            return false;
        };
        if !e.dir {
            return false;
        }
        let dir = e.caminho.clone();
        self.dir = dir;
        self.recarregar_em(idioma);
        true
    }
}

/// Pasta atual com fallback para `.` quando o sistema não a informa.
fn pasta_atual() -> PathBuf {
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

/// Mnemônico de 256 bits zero: 23 × "abandon" + "art" (inglês, válido).
/// Público (fora de `#[cfg(test)]`) porque os testes de integração e do
/// binário linkam a biblioteca sem `cfg(test)`; fora dos testes ninguém a
/// chama.
#[doc(hidden)]
pub fn frase_de_teste() -> String {
    std::iter::repeat_n("abandon", 23)
        .chain(["art"])
        .collect::<Vec<_>>()
        .join(" ")
}

/// Recados estáticos que acompanham o idioma em vigor: o texto é derivado da
/// chave sempre que o aviso é definido ou retraduzido, em vez de reconstruído
/// comparando strings traduzidas.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum AvisoId {
    ConfirmarAssinatura,
    RoleAteOFim,
}

impl AvisoId {
    fn chave(self) -> Txt {
        match self {
            AvisoId::ConfirmarAssinatura => Txt::Pressione9Confirmar,
            AvisoId::RoleAteOFim => Txt::RoleAteOFim,
        }
    }
}

/// A passphrase é uma linha: só entram caracteres visíveis. Além dos
/// controles (`is_control`, inclusive o C1 que o decodificador entrega como
/// `Caractere`), ficam de fora os invisíveis do Unicode, numa tabela gerada
/// das categorias Cf e dos separadores de linha/parágrafo (Zl/Zp) do
/// UnicodeData 15.1, mais os `Default_Ignorable_Code_Point` do
/// DerivedCoreProperties 15.1. Ela cobre as faixas inteiras — U+00AD (soft
/// hyphen), ZWSP/ZWJ (U+200B–U+200F), marcas de direção bidi
/// (U+202A–U+202E), U+2060–U+206F, U+FEFF, os fillers Hangul e Khmer
/// (U+115F/U+1160/U+17B4/U+17B5/U+3164/U+FFA0), os variation selectors
/// (U+FE00–U+FE0F e U+E0100–U+E01EF), os tags (U+E0000–U+E007F), os
/// controles egípcios (U+13430–U+1343F) e os de shorthand (U+1BCA0–U+1BCA3)
/// — em vez de uma denylist enumerada e incompleta. Qualquer um deles é
/// invisível na tela e mudaria a seed e o fingerprint sem o operador ver — o
/// descarte acende o recado do rodapé da janela.
fn passfrase_permitido(c: char) -> bool {
    if c.is_control() {
        return false;
    }
    !matches!(
        c as u32,
        0x00AD
            | 0x034F
            | 0x0600..=0x0605
            | 0x061C
            | 0x06DD
            | 0x070F
            | 0x0890..=0x0891
            | 0x08E2
            | 0x115F..=0x1160
            | 0x17B4..=0x17B5
            | 0x180B..=0x180F
            | 0x200B..=0x200F
            | 0x2028..=0x202E
            | 0x2060..=0x206F
            | 0x3164
            | 0xFE00..=0xFE0F
            | 0xFEFF
            | 0xFFA0
            | 0xFFF0..=0xFFFB
            | 0x110BD
            | 0x110CD
            | 0x13430..=0x1343F
            | 0x1BCA0..=0x1BCA3
            | 0x1D173..=0x1D17A
            | 0xE0000..=0xE0FFF
    )
}

pub struct App {
    /// Primeira tela: `gerar`, `restaurar` e `sobre`, centralizados, e `sair`
    /// uma linha abaixo. Nada é gravado; a escolha vive só na memória desta
    /// sessão.
    pub inicial: bool,
    /// Item em foco na tela inicial: 0 = gerar, 1 = restaurar, 2 = sobre,
    /// 3 = sair.
    pub foco_inicial: usize,
    /// A tela `Sobre` está aberta sobre a tela inicial.
    pub sobre: bool,
    /// Pedido de saída vindo de um item do menu (`sair`).
    pub sair: bool,
    pub aba: Aba,
    /// Tema do sistema no arranque; a escolha do rodapé vale para a sessão.
    pub claro: bool,
    /// `NO_COLOR` no ambiente: a moldura fica, a cor sai. Vale para a sessão
    /// inteira, inclusive depois de trocar o tema.
    pub sem_cor: bool,
    pub chave: Option<Chave>,
    /// Rolagem vertical da tela em vigor, em linhas (na lista de arquivos, em
    /// itens). A tela em desenho limita ao conteúdo e grava o máximo.
    pub rolagem: Cell<u16>,
    /// Máximo que a tela em vigor aceita no último desenho; zero quando tudo
    /// cabe e as setas ▲/▼ não aparecem.
    pub rolagem_max: Cell<u16>,
    /// Altura da área que rola, para o passo de PgUp/PgDn e das setas.
    pub rolagem_altura: Cell<u16>,
    /// Topo da área que rola, onde a seta ▲ é desenhada.
    pub rolagem_topo: Cell<u16>,
    /// Tela dona da rolagem: trocar de tela volta ao topo.
    pub rolagem_tela: Cell<Tela>,
    /// Foco (tela, índice, linha e altura da janela) do último desenho: a
    /// rolagem só segue o foco quando ele anda ou a linha/janela muda, para o
    /// PgUp/PgDn e a roda continuarem rolando livres. É escrita *durante* o
    /// desenho, por `rolar_ate_foco`.
    pub rolagem_foco: Cell<(Tela, usize, u16, u16)>,
    /// Item em foco na coluna do menu: 0 = Chave, 1 = QRCode, 2 = Assinar e,
    /// no fim da lista, 3 = Sair. As setas percorrem os quatro; as três abas
    /// abrem na hora, o `sair` só se aciona com Enter, `Esc` ou clique.
    pub foco_menu: usize,
    /// Conta escolhida na aba QRCode (índice em `chave.contas`). As setas
    /// ◄/► giram entre as quatro contas; cada uma mostra uma `xpub` por vez.
    pub foco_qrcode: usize,
    pub aviso: Option<String>,
    /// Identificador do recado estático, quando o aviso atual veio de um dos
    /// textos que acompanham a troca de idioma.
    aviso_id: Option<AvisoId>,
    /// Escolha de idioma aberta. Enquanto existe, ela é a tela.
    pub idioma_pendente: bool,
    /// Cursor da tela de idioma: os dez nomes e, no fim, o voltar.
    pub foco_idioma: usize,
    /// Idioma já escolhido: a tela de fonte de entropia está aberta.
    pub idioma_escolhido: Option<Language>,
    /// Idioma da interface em vigor (resolvido no arranque ou escolhido na
    /// sessão) e se ele é o automático do ambiente.
    pub idioma_ui: IdiomaUi,
    pub idioma_ui_auto: bool,
    /// Tela de idiomas da interface aberta. É modal sobre qualquer tela, como
    /// a tela de idiomas do sistema web.
    pub idioma_ui_pendente: bool,
    /// Cursor da tela de idiomas: automático, os nove idiomas e o voltar.
    pub foco_idioma_ui: usize,
    /// Item em foco na tela de fonte: 0 = automático, 1 = moeda, 2 = dado e,
    /// no fim da lista, o voltar.
    pub foco_fonte: usize,
    /// Coleta manual dos 256 lançamentos aberta (tela no fluxo).
    pub coleta: Option<Coleta>,
    /// Janela da passphrase do keygen aberta (tela no fluxo).
    pub passfrase: Option<Passfrase>,
    /// Frase já gerada, à espera da passphrase: entra na derivação no
    /// `criar` e é zerada ao voltar para a fonte de entropia.
    pub frase_pendente: Option<Zeroizing<String>>,
    /// Importação de frase aberta (tela no fluxo).
    pub importacao: Option<Importacao>,
    /// Lista de arquivos da aba Assinar, aberta junto com a aba.
    pub seletor: Option<Seletor>,
    /// PSBT analisado: a revisão em vigor.
    pub analise: Option<Analise>,
    /// Resultado da assinatura, quando houver.
    pub assinado: Option<Assinado>,
    /// Ponto de leitura da tela de origem, devolvido ao fechar a tela de
    /// idiomas (VG-IDI-05).
    rolagem_idioma_ui: u16,
    tela_idioma_ui: Tela,
    /// Onde o PSBT assinado foi gravado (mesma pasta do original).
    pub assinado_em: Option<PathBuf>,
    /// Caminho do PSBT importado, para o nome do assinado e a pasta.
    pub psbt_caminho: Option<PathBuf>,
    /// Ação em foco na revisão do PSBT (assinar ou cancelar). O estado só
    /// vale enquanto a revisão está na tela; o padrão é `Assinar`, para o
    /// Enter continuar assinando sem precisar descer até o botão. Use
    /// `foco_revisao_em_vigor`/`revisao_em_foco`, que respeitam `acoes_revisao()`.
    foco_revisao: AcaoRevisao,
    /// Primeiro acionamento do `assinar`: exige um segundo acionamento
    /// explícito (Enter/clique) antes de abrir a chave e gravar o arquivo.
    /// Qualquer mudança de foco ou cancelamento desarma.
    pub confirmar_assinatura: bool,
    /// Instante em que a confirmação foi armada: a segunda ativação só vale
    /// 300 ms depois, para o auto-repeat do teclado (um `9` ou `Enter`
    /// segurado) não armar e confirmar em milissegundos. Cada tentativa antes
    /// do prazo reinicia a janela: um toque segurado nunca assina.
    assinatura_armada_em: Option<Instant>,
    /// O desenho fechou o portão de revisão (redimensionamento, conteúdo
    /// novo) e pediu o desarme da confirmação. O desenho recebe `&App` e só
    /// tem `Cell`; o desarme em si acontece no próximo evento (rolagem ou
    /// acionamento), antes de qualquer assinatura.
    desarmar_confirmacao_pendente: Cell<bool>,
    /// O desenho da revisão em vigor já mediu o conteúdo (`rolagem_max`
    /// real). Antes do primeiro desenho o portão de assinatura falha
    /// fechado, em vez de aceitar `0 >= 0`.
    revisao_medida: Cell<bool>,
    /// O `voltar` da lista está em foco, depois da última entrada. Use
    /// `lista_no_voltar`; só vale com o foco na lista.
    foco_lista_voltar: bool,
    /// Última posição do ponteiro (coluna, linha), quando o terminal informa
    /// o movimento do mouse. O desenho acende o alvo que o clique acertaria
    /// (VG-EFE-08); sai do mesmo `Mapa`, para hover e clique coincidirem.
    pub ponteiro: Option<(u16, u16)>,
}

impl App {
    pub fn novo() -> Self {
        Self::nova_em(IdiomaUi::Pt)
    }

    /// Estado inicial com o idioma de interface indicado. O binário resolve o
    /// ambiente em `main::laco`; os testes e o estado padrão nascem em `Pt`.
    pub fn nova_em(idioma_ui: IdiomaUi) -> Self {
        let ambiente = tema::do_ambiente();
        App {
            inicial: true,
            foco_inicial: 0,
            sobre: false,
            sair: false,
            aba: Aba::Chave,
            claro: ambiente.claro,
            sem_cor: ambiente.mono,
            chave: None,
            rolagem: Cell::new(0),
            rolagem_max: Cell::new(0),
            rolagem_altura: Cell::new(0),
            rolagem_topo: Cell::new(0),
            rolagem_tela: Cell::new(Tela::Inicial),
            rolagem_foco: Cell::new((Tela::Inicial, usize::MAX, u16::MAX, 0)),
            foco_menu: 0,
            foco_qrcode: 0,
            aviso: None,
            aviso_id: None,
            idioma_pendente: false,
            foco_idioma: 0,
            idioma_escolhido: None,
            idioma_ui,
            idioma_ui_auto: true,
            idioma_ui_pendente: false,
            foco_idioma_ui: 0,
            foco_fonte: 0,
            coleta: None,
            passfrase: None,
            frase_pendente: None,
            importacao: None,
            seletor: None,
            analise: None,
            assinado: None,
            rolagem_idioma_ui: 0,
            tela_idioma_ui: Tela::Inicial,
            assinado_em: None,
            psbt_caminho: None,
            foco_revisao: AcaoRevisao::Assinar,
            confirmar_assinatura: false,
            assinatura_armada_em: None,
            desarmar_confirmacao_pendente: Cell::new(false),
            revisao_medida: Cell::new(false),
            foco_lista_voltar: false,
            ponteiro: None,
        }
    }

    /// Tokens em vigor. O claro só entra por escolha explícita na sessão, e
    /// `NO_COLOR` desliga a cor mantendo a moldura (`tema::mono()`).
    pub fn tema(&self) -> Tema {
        if self.sem_cor {
            tema::mono()
        } else if self.claro {
            tema::claro()
        } else {
            tema::escuro()
        }
    }

    /// Texto da interface no idioma em vigor.
    pub fn texto(&self, chave: Txt) -> &'static str {
        self.idioma_ui.t(chave)
    }

    /// Texto com `{}` trocados, no idioma em vigor.
    pub fn fmt_texto(&self, chave: Txt, args: &[&str]) -> String {
        self.idioma_ui.fmt(chave, args)
    }

    /// Mostra um recado estático que acompanha a troca de idioma.
    fn avisar_id(&mut self, id: AvisoId) {
        self.aviso = Some(self.texto(id.chave()).to_string());
        self.aviso_id = Some(id);
    }

    /// Mostra um recado já montado no idioma em vigor.
    pub fn avisar(&mut self, mensagem: String) {
        self.aviso = Some(mensagem);
        self.aviso_id = None;
    }

    /// Recado de recusa da assinatura: a orientação para rolar até o fim é
    /// aviso (não erro) e acompanha o idioma pelo identificador, como o
    /// texto desenhado pelo próprio portão.
    pub fn avisar_recusa_assinatura(&mut self, mensagem: String) {
        if mensagem == self.texto(Txt::RoleAteOFim) {
            self.avisar_id(AvisoId::RoleAteOFim);
        } else {
            self.avisar(mensagem);
        }
    }

    /// O recado em vigor é orientação (tom de atenção), não falha.
    pub fn aviso_e_atencao(&self) -> bool {
        self.confirmacao_armada() || self.aviso_id == Some(AvisoId::RoleAteOFim)
    }

    /// A confirmação em dois passos está armada e continua válida (o desenho
    /// não fechou o portão desde o último evento).
    pub fn confirmacao_armada(&self) -> bool {
        self.confirmar_assinatura && !self.desarmar_confirmacao_pendente.get()
    }

    /// Marca, durante o desenho, que o portão fechou e a confirmação precisa
    /// ser desarmada antes do próximo acionamento.
    pub(crate) fn pedir_desarme_confirmacao(&self) {
        self.desarmar_confirmacao_pendente.set(true);
    }

    /// Aplica o desarme pedido pelo desenho, se houver.
    fn aplicar_desarme_pendente(&mut self) {
        if self.desarmar_confirmacao_pendente.replace(false) {
            self.desarmar_confirmacao();
        }
    }

    /// Apaga o recado em vigor, seja estático ou montado.
    pub fn limpar_aviso(&mut self) {
        self.aviso = None;
        self.aviso_id = None;
    }

    /// Troca de aba; sair da tela inicial é o que entra no menu.
    pub fn ir_para(&mut self, aba: Aba) {
        /* A revisão do PSBT é modal: com ela na tela, as setas do menu não
        trocam de aba nem alcançam o `sair` — o Esc é o cancelar. */
        if self.em_revisao()
            || self.idioma_ui_pendente
            || self.idioma_pendente
            || self.idioma_escolhido.is_some()
            || self.coleta.is_some()
            || self.passfrase.is_some()
            || self.importacao.is_some()
            || self.sobre
        {
            return;
        }
        self.inicial = false;
        if aba == Aba::Assinar {
            /* Pressionar 3 na própria aba não recarrega a lista nem volta a
            rolagem ao topo; a aba só prepara a lista quando troca de tela
            (ou quando ela ainda não existe no estado vazio). */
            if self.aba != Aba::Assinar {
                self.entrar_aba_assinar();
                self.preparar_lista();
            } else {
                self.foco_menu = Aba::Assinar.indice();
                if self.seletor.is_none() {
                    self.preparar_lista();
                }
            }
        } else {
            if self.aba != aba {
                self.rolagem.set(0);
            }
            self.aba = aba;
            self.foco_menu = aba.indice();
            if let Some(seletor) = self.seletor.as_mut() {
                /* A lista só responde na aba Assinar; nas outras o menu volta a
                ser o dono das setas. */
                seletor.desfocar();
            }
        }
    }

    /// Atalho `3`: vai para a aba Assinar e entra direto na seleção de
    /// arquivos, quando a lista está disponível.
    pub fn ir_para_assinar(&mut self) {
        self.ir_para(Aba::Assinar);
        if self.aba == Aba::Assinar && self.seletor.is_some() {
            self.entrar_na_lista();
        }
    }

    /// Coloca a sessão na aba Assinar, com o foco da coluna nela e a rolagem
    /// no topo. Não mexe na lista nem na revisão.
    fn entrar_aba_assinar(&mut self) {
        self.rolagem.set(0);
        self.rolagem_max.set(0);
        /* Ainda não medido: o portão de revisão falha fechado até o primeiro
        desenho (`ajustar_rolagem`) gravar o máximo real. */
        self.revisao_medida.set(false);
        self.aba = Aba::Assinar;
        self.foco_menu = Aba::Assinar.indice();
    }

    /// A revisão do PSBT ocupa a aba Assinar (é modal).
    pub fn em_revisao(&self) -> bool {
        self.aba == Aba::Assinar && self.analise.is_some()
    }

    /// Contexto de interação em vigor: a fonte única para teclado, legenda,
    /// rolagem e desenho do menu.
    pub fn contexto(&self) -> Contexto {
        if self.idioma_ui_pendente {
            Contexto::IdiomaUi
        } else if self.importacao.is_some() {
            Contexto::Importacao
        } else if self.coleta.is_some() {
            Contexto::Coleta
        } else if self.passfrase.is_some() {
            Contexto::Passfrase
        } else if self.idioma_escolhido.is_some() {
            Contexto::IdiomaEscolhido
        } else if self.idioma_pendente {
            Contexto::IdiomaPendente
        } else if self.sobre {
            Contexto::Sobre
        } else if self.inicial {
            Contexto::Inicial
        } else if self.sair_em_foco() {
            Contexto::Sair
        } else {
            match self.aba {
                Aba::Chave => Contexto::Chave,
                Aba::Qrcode => Contexto::Qrcode,
                Aba::Assinar => {
                    if self.foco_na_lista() {
                        Contexto::Lista
                    } else if self.seletor.is_some() {
                        Contexto::ListaSemFoco
                    } else if self.assinado.is_none()
                        && self.analise.as_ref().is_some_and(|a| !a.ja_assinado)
                    {
                        Contexto::Revisao
                    } else if self.assinado.is_some() {
                        Contexto::RevisaoAssinada
                    } else if self.analise.is_some() {
                        Contexto::RevisaoSemAssinar
                    } else {
                        Contexto::Assinar
                    }
                }
            }
        }
    }

    /// Deixa a aba Assinar com a lista de arquivos à vista. Sem PSBT em
    /// revisão nem assinado, a lista da pasta atual abre já na entrada da
    /// aba — com a listagem relida, para não mostrar a pasta anterior — e o
    /// foco continua na coluna do menu até o operador entrar nela com o
    /// atalho `3`, com o clique na aba, com Enter ou com o clique numa
    /// entrada. Com revisão (ou
    /// assinado) por baixo, a lista fecha e a revisão volta a ser a tela.
    fn preparar_lista(&mut self) {
        self.foco_lista_voltar = false;
        if self.analise.is_some() || self.assinado.is_some() {
            self.seletor = None;
            return;
        }
        if self.chave.is_none() {
            return;
        }
        if let Some(seletor) = self.seletor.as_mut() {
            seletor.recarregar_em(self.idioma_ui);
            seletor.desfocar();
        } else {
            self.seletor = Some(Seletor::novo_em(pasta_atual(), self.idioma_ui));
        }
        self.rolagem.set(0);
    }

    /// Garante a lista de arquivos da aba Assinar no estado vazio.
    pub fn abrir_lista(&mut self) {
        self.preparar_lista();
    }

    /// O foco do teclado está na lista de arquivos da aba Assinar.
    pub fn foco_na_lista(&self) -> bool {
        self.aba == Aba::Assinar && self.seletor.as_ref().is_some_and(|s| s.em_foco())
    }

    /// Ações do resumo do PSBT que respondem ao teclado nesta revisão. O
    /// PSBT já assinado antes da sessão só oferece cancelar; depois de
    /// assinar aqui o resumo só mostra o botão `voltar`, que fica fora de
    /// `acoes_revisao()` (Esc e Enter voltam à lista).
    pub fn acoes_revisao(&self) -> &'static [AcaoRevisao] {
        if self.assinado.is_some() {
            &[]
        } else if self.analise.as_ref().is_some_and(|a| a.ja_assinado) {
            &[AcaoRevisao::Cancelar]
        } else if self.analise.is_some() {
            &[AcaoRevisao::Assinar, AcaoRevisao::Cancelar]
        } else {
            &[]
        }
    }

    /// Ação em foco na revisão, caindo na primeira disponível quando o
    /// estado mudou (por exemplo, ao assinar).
    pub fn foco_revisao_em_vigor(&self) -> Option<AcaoRevisao> {
        let acoes = self.acoes_revisao();
        if acoes.contains(&self.foco_revisao) {
            Some(self.foco_revisao)
        } else {
            acoes.first().copied()
        }
    }

    /// O botão `acao` está em foco na revisão?
    pub fn revisao_em_foco(&self, acao: AcaoRevisao) -> bool {
        self.foco_revisao_em_vigor() == Some(acao)
    }

    /// Desarma a confirmação e apaga o recado dela (sem tocar em outros
    /// avisos, como uma falha de assinatura).
    pub(crate) fn desarmar_confirmacao(&mut self) {
        self.confirmar_assinatura = false;
        self.assinatura_armada_em = None;
        self.desarmar_confirmacao_pendente.set(false);
        if self.aviso_id == Some(AvisoId::ConfirmarAssinatura) {
            self.limpar_aviso();
        }
    }

    /// Instante em que a confirmação foi armada, quando está armada. O par
    /// getter/setter existe para os testes do binário simularem o tempo
    /// decorrido sem dormir.
    #[doc(hidden)]
    pub fn assinatura_armada_em(&self) -> Option<Instant> {
        self.assinatura_armada_em
    }

    /// Substitui o instante do armar (mesmo contrato do getter: testes).
    #[doc(hidden)]
    pub fn definir_assinatura_armada_em(&mut self, instante: Option<Instant>) {
        self.assinatura_armada_em = instante;
    }

    /// Marca o botão `acao` como foco da revisão. O atalho `9` e o clique no
    /// `assinar`/`confirmar` marcam o botão antes de acioná-lo, como nos
    /// demais atalhos numéricos; por isso só `Assinar` preserva a confirmação
    /// armada. Trocar o foco para qualquer outro botão — em especial
    /// `Cancelar` — desarma, para um `Enter` seguinte não confirmar no lugar
    /// de cancelar.
    pub fn focar_revisao(&mut self, acao: AcaoRevisao) {
        if self.acoes_revisao().contains(&acao) {
            if acao != AcaoRevisao::Assinar {
                self.desarmar_confirmacao();
            }
            self.foco_revisao = acao;
        }
    }

    /// ▲▼/Tab: percorre os botões da revisão, circulando. O índice é o da
    /// fatia `acoes_revisao()` em vigor, não o da ordem global.
    pub fn mover_foco_revisao(&mut self, delta: isize) {
        let acoes = self.acoes_revisao();
        let Some(atual) = self.foco_revisao_em_vigor() else {
            return;
        };
        let total = acoes.len() as isize;
        let posicao = acoes.iter().position(|a| *a == atual).unwrap_or(0) as isize;
        let i = (posicao + delta).rem_euclid(total) as usize;
        if delta != 0 {
            self.desarmar_confirmacao();
        }
        self.foco_revisao = acoes[i];
    }

    /// Aciona o botão `assinar` com confirmação em dois passos: o primeiro
    /// Enter/clique arma a confirmação e mostra o recado; o segundo assina de
    /// verdade. Cancelar, mover o foco ou abrir outro PSBT desarma. Um Enter
    /// repetido por acidente depois de abrir o arquivo não grava a assinatura
    /// no primeiro toque.
    pub fn acionar_assinatura(&mut self) -> Result<(), String> {
        self.aplicar_desarme_pendente();
        /* A assinatura só é liberada depois que o operador viu a revisão
        inteira, até a taxa, rolando o conteúdo até o fim. Sem isso, nem arma
        a confirmação: devolve o motivo e não grava nada. */
        if !self.revisao_ate_o_fim() {
            self.desarmar_confirmacao();
            return Err(self.texto(Txt::RoleAteOFim).to_string());
        }
        /* Anti-auto-repeat: o segundo acionamento só vale 300 ms depois do
        armar. Um `9` (ou Enter) segurado repete a tecla a cada ~30 ms; cada
        repetição dentro da janela é ignorada e reinicia a contagem, então
        segurar a tecla nunca arma e confirma em milissegundos. */
        const PAUSA_ANTI_REPETICAO: std::time::Duration = std::time::Duration::from_millis(300);
        let agora = Instant::now();
        if !self.confirmar_assinatura {
            self.confirmar_assinatura = true;
            self.assinatura_armada_em = Some(agora);
            self.avisar_id(AvisoId::ConfirmarAssinatura);
            return Ok(());
        }
        if self
            .assinatura_armada_em
            .is_none_or(|t| agora.duration_since(t) < PAUSA_ANTI_REPETICAO)
        {
            self.assinatura_armada_em = Some(agora);
            return Ok(());
        }
        self.assinatura_armada_em = None;
        self.assinar_psbt()
    }

    /// Enter na revisão: aciona o botão em foco. Sem botões (resumo do
    /// assinado), não faz nada. No PSBT que já chegou assinado, o único botão
    /// é o `cancelar`, então o Enter cancela a revisão como o Esc.
    pub fn ativar_foco_revisao(&mut self) {
        match self.foco_revisao_em_vigor() {
            Some(AcaoRevisao::Assinar) => {
                if let Err(e) = self.acionar_assinatura() {
                    self.avisar_recusa_assinatura(e);
                }
            }
            Some(AcaoRevisao::Cancelar) => self.cancelar_analise(),
            None => {}
        }
    }

    /// O `voltar` da lista está em foco? Ele vem depois da última entrada.
    pub fn lista_no_voltar(&self) -> bool {
        self.foco_lista_voltar
    }

    /// Dá o foco à lista de arquivos: o `►` do item e o `VOLTAR` aparecem.
    pub fn entrar_na_lista(&mut self) {
        self.foco_lista_voltar = false;
        if let Some(seletor) = self.seletor.as_mut() {
            seletor.focar();
        }
    }

    /// Esc na lista: devolve o foco ao menu. A lista continua à vista; a
    /// revisão (ou o assinado) nunca coexiste com ela — `preparar_lista`
    /// fecha o seletor nesse caso, então quem responde ali é a revisão.
    pub fn sair_da_lista(&mut self) {
        self.foco_lista_voltar = false;
        if let Some(seletor) = self.seletor.as_mut() {
            seletor.desfocar();
        }
    }

    /// Janela visível da lista de arquivos para uma altura em itens: devolve
    /// `(início, quantidade)` sem escrever no `App`. Quem desenha grava o
    /// início em `rolagem` depois, e o cursor manda quando sai da janela.
    pub fn janela_da_lista(&self, altura: u16) -> (usize, usize) {
        let Some(sel) = self.seletor.as_ref() else {
            return (0, 0);
        };
        let disponivel = altura as usize;
        let total = u16::try_from(sel.entradas.len()).unwrap_or(u16::MAX);
        let max = total.saturating_sub(altura) as usize;
        let mut inicio = self.rolagem.get().min(max as u16) as usize;
        if sel.em_foco() && !self.foco_lista_voltar {
            if sel.cursor < inicio {
                inicio = sel.cursor;
            } else if disponivel > 0 && sel.cursor >= inicio + disponivel {
                inicio = sel.cursor + 1 - disponivel;
            }
        }
        (inicio.min(max), disponivel)
    }

    /// Conta escolhida na aba QRCode, quando há chave na sessão.
    pub fn conta_qrcode(&self) -> Option<(usize, &Derivada)> {
        let chave = self.chave.as_ref()?;
        let indice = self.foco_qrcode.min(chave.contas.len().saturating_sub(1));
        chave.contas.get(indice).map(|conta| (indice, conta))
    }

    /// Setas ◄/► na aba QRCode: giram entre as contas, circulando.
    pub fn mover_conta_qrcode(&mut self, passo: i32) {
        let total = self.chave.as_ref().map_or(0, |chave| chave.contas.len());
        if total == 0 {
            return;
        }
        self.foco_qrcode =
            (self.foco_qrcode.min(total - 1) as i32 + passo).rem_euclid(total as i32) as usize;
    }

    /// Clique no botão de um BIP na aba QRCode: mostra o QR daquela conta.
    pub fn focar_conta_qrcode(&mut self, indice: usize) {
        let total = self.chave.as_ref().map_or(0, |chave| chave.contas.len());
        if indice < total {
            self.foco_qrcode = indice;
        }
    }

    /// O item em foco na coluna do menu é o `sair`, o último da lista.
    pub fn sair_em_foco(&self) -> bool {
        self.foco_menu >= Aba::TODAS.len()
    }

    /// Setas e Tab na coluna do menu: percorrem Chave, QRCode, Assinar e o
    /// `sair` no fim, circulando. Chegar numa aba já a abre; o `sair` só
    /// recebe o foco, porque sair é ação, não aba.
    pub fn mover_foco_menu(&mut self, passo: i32) {
        /* A revisão do PSBT é modal: enquanto ela ocupa a aba Assinar, as
        setas não levam o foco ao `sair` nem trocam de aba. */
        if self.em_revisao() {
            return;
        }
        let itens = Aba::TODAS.len() + 1;
        let novo = (self.foco_menu.min(itens - 1) as i32 + passo).rem_euclid(itens as i32);
        match Aba::TODAS.get(novo as usize) {
            Some(aba) => self.ir_para(*aba),
            None => self.foco_menu = novo as usize,
        }
    }

    /// A revisão do PSBT já foi vista até o fim? Quando o conteúdo passa da
    /// janela, a última linha (a taxa, depois das entradas e saídas) só fica
    /// à vista no fim da rolagem; com tudo à vista (`rolagem_max` zero) não
    /// há nada escondido. Assinar exige esta condição.
    pub fn revisao_ate_o_fim(&self) -> bool {
        self.revisao_medida.get() && self.rolagem.get() >= self.rolagem_max.get()
    }

    /// O desenho da revisão gravou a medida de rolagem em vigor.
    pub(crate) fn marcar_revisao_medida(&self) {
        self.revisao_medida.set(true);
    }

    /// Zera a rolagem quando a tela muda; o desenho chama antes de cada tela.
    pub fn preparar_rolagem(&self, tela: Tela) {
        if self.rolagem_tela.get() != tela {
            self.rolagem_tela.set(tela);
            self.rolagem.set(0);
        }
    }

    /// Rola a tela em vigor `delta` linhas (PgUp/PgDn e as setas), limitado ao
    /// máximo que o último desenho mediu.
    pub fn rolar(&mut self, delta: i32) {
        self.aplicar_desarme_pendente();
        let atual = self.rolagem.get();
        let novo = if delta < 0 {
            atual.saturating_sub(delta.unsigned_abs().min(u16::MAX as u32) as u16)
        } else {
            atual.saturating_add(delta.min(u16::MAX as i32) as u16)
        };
        self.rolagem.set(novo.min(self.rolagem_max.get()));
        /* Sair do fim da revisão desarma a confirmação: o segundo toque só
        vale enquanto destinos e taxa estão à vista. */
        if self.em_revisao() && !self.revisao_ate_o_fim() {
            self.desarmar_confirmacao();
        }
    }

    /// Rola uma página: 80% da área visível, como as setas do sistema
    /// (VG-EFE-04). Na lista de arquivos, o cursor acompanha a janela, que é
    /// quem rola ali.
    pub fn rolar_pagina(&mut self, direcao: i32) {
        let passo = (self.rolagem_altura.get() as u32 * 4 / 5).max(1) as i32;
        self.rolar(direcao * passo);
        let visivel = self.rolagem_altura.get() as usize;
        let inicio = self.rolagem.get() as usize;
        if visivel > 0 && !self.foco_lista_voltar {
            if let Some(sel) = self.seletor.as_mut() {
                if sel.cursor < inicio {
                    sel.cursor = inicio;
                } else if sel.cursor >= inicio + visivel {
                    sel.cursor = inicio + visivel - 1;
                }
            }
        }
    }

    /// Abre a explicação do que é a ferramenta. Nada é lido nem gravado.
    pub fn abrir_sobre(&mut self) {
        self.sobre = true;
        self.limpar_aviso();
    }

    /// Fecha a explicação e devolve a tela inicial, com o foco onde estava.
    pub fn fechar_sobre(&mut self) {
        self.sobre = false;
    }

    /// O item da tela de idiomas da interface está marcado como escolha em
    /// vigor: automático quando o automático está em vigor, e o idioma atual
    /// (o escolhido ou o resolvido pelo automático). Os marcados saem do
    /// clique, como no sistema; o foco abre no item em vigor e as setas pulam
    /// os marcados.
    pub fn item_idioma_ui_marcado(&self, indice: usize) -> bool {
        if indice == 0 {
            self.idioma_ui_auto
        } else if indice <= IDIOMAS_UI.len() {
            IDIOMAS_UI[indice - 1] == self.idioma_ui
        } else {
            false
        }
    }

    fn item_idioma_ui_focavel(&self, indice: usize) -> bool {
        indice < ITENS_IDIOMA_UI
            && (indice == ITENS_IDIOMA_UI - 1 || !self.item_idioma_ui_marcado(indice))
    }

    /// Foco ao abrir a tela de idiomas: o item em vigor, o automático quando
    /// em vigor e o idioma escolhido quando manual.
    fn foco_inicial_idioma_ui(&self) -> usize {
        if self.idioma_ui_auto {
            0
        } else {
            IDIOMAS_UI
                .iter()
                .position(|l| *l == self.idioma_ui)
                .map_or(0, |i| i + 1)
        }
    }

    /// Abre a tela de idiomas da interface sobre a tela em vigor, guardando o
    /// ponto de leitura e pondo o foco no item em vigor. Enquanto está aberta,
    /// o botão do rodapé é o item em vigor e não age.
    pub fn abrir_idioma_ui(&mut self) {
        if self.idioma_ui_pendente {
            return;
        }
        self.rolagem_idioma_ui = self.rolagem.get();
        self.tela_idioma_ui = self.rolagem_tela.get();
        self.idioma_ui_pendente = true;
        self.foco_idioma_ui = self.foco_inicial_idioma_ui();
    }

    /// Fecha a tela de idiomas devolvendo a origem ao mesmo ponto de leitura.
    pub fn fechar_idioma_ui(&mut self) {
        if !self.idioma_ui_pendente {
            return;
        }
        self.idioma_ui_pendente = false;
        self.rolagem.set(self.rolagem_idioma_ui);
        self.rolagem_tela.set(self.tela_idioma_ui);
    }

    /// Setas/Tab na tela de idiomas: circula só pelos itens focáveis (os
    /// marcados e o automático quando em vigor ficam fora, como o Tab do
    /// sistema); o voltar é sempre alcançável.
    pub fn mover_foco_idioma_ui(&mut self, delta: isize) {
        let total = ITENS_IDIOMA_UI as isize;
        let mut i = self.foco_idioma_ui as isize;
        for _ in 0..ITENS_IDIOMA_UI {
            i = (i + delta).rem_euclid(total);
            if self.item_idioma_ui_focavel(i as usize) {
                self.foco_idioma_ui = i as usize;
                return;
            }
        }
    }

    /// Escolha do automático: resolve de novo pelo locale do ambiente e fecha
    /// a tela. Nada é gravado.
    pub fn escolher_idioma_ui_auto(&mut self) {
        self.idioma_ui_auto = true;
        self.idioma_ui = IdiomaUi::do_ambiente();
        self.retraduzir_avisos();
        self.fechar_idioma_ui();
    }

    /// Escolha manual de um idioma: vale só para a sessão e fecha a tela.
    pub fn escolher_idioma_ui(&mut self, idioma: IdiomaUi) {
        self.idioma_ui_auto = false;
        self.idioma_ui = idioma;
        self.retraduzir_avisos();
        self.fechar_idioma_ui();
    }

    /// Recados estáticos (confirmação armada e PSBT já assinado) acompanham
    /// o idioma novo pelo identificador; os avisos de caractere invisível
    /// das janelas de passphrase/importação abertas são retraduzidos aqui. Os
    /// demais erros ficam como foram gerados no idioma de origem.
    fn retraduzir_avisos(&mut self) {
        if let Some(id) = self.aviso_id {
            self.avisar_id(id);
        }
        let invisivel = self.texto(Txt::CaractereInvisivelIgnorado).to_string();
        if let Some(p) = self.passfrase.as_mut() {
            if p.aviso.is_some() {
                p.aviso = Some(invisivel.clone());
            }
        }
        if let Some(i) = self.importacao.as_mut() {
            if i.aviso.is_some() {
                i.aviso = Some(invisivel);
            }
        }
    }

    /// Abre a escolha de idioma. O cursor começa no primeiro item e a escolha
    /// anterior não é lembrada.
    pub fn abrir_idioma(&mut self) {
        self.idioma_pendente = true;
        self.foco_idioma = 0;
        self.idioma_escolhido = None;
        self.passfrase = None;
        self.frase_pendente = None;
        self.limpar_aviso();
    }

    /// Fecha a escolha sem gerar; nada fica para trás.
    pub fn cancelar_idioma(&mut self) {
        self.idioma_pendente = false;
    }

    /// Idioma escolhido: abre a escolha da fonte de entropia.
    pub fn escolher_idioma(&mut self, lang: Language) {
        self.idioma_pendente = false;
        self.idioma_escolhido = Some(lang);
        self.foco_fonte = 0;
        self.limpar_aviso();
    }

    /// Volta da fonte de entropia para a lista de idiomas. Os bits pendentes
    /// caem (e são zerados) junto com a coleta.
    pub fn voltar_idioma(&mut self) {
        self.coleta = None;
        self.idioma_escolhido = None;
        self.foco_fonte = 0;
        self.idioma_pendente = true;
    }

    /// Move o foco na tela de fonte, circulando. O último item é o voltar,
    /// uma posição depois das fontes.
    pub fn mover_fonte(&mut self, delta: isize) {
        let total = Fonte::TODAS.len() as isize + 1;
        self.foco_fonte = (self.foco_fonte as isize + delta).rem_euclid(total) as usize;
    }

    /// O foco da tela de fonte está no item `voltar` (Enter volta ao idioma).
    pub fn fonte_no_voltar(&self) -> bool {
        self.foco_fonte >= Fonte::TODAS.len()
    }

    /// Abre a coleta manual na fonte escolhida, com o idioma já escolhido.
    pub fn iniciar_coleta(&mut self, fonte: Fonte) {
        let Some(idioma) = self.idioma_escolhido else {
            return;
        };
        self.idioma_escolhido = None;
        self.passfrase = None;
        self.frase_pendente = None;
        self.coleta = Some(Coleta::nova(idioma, fonte));
        self.limpar_aviso();
    }

    /// Volta da coleta para a fonte, descartando os bits já lançados.
    pub fn cancelar_coleta(&mut self) {
        let Some(coleta) = self.coleta.take() else {
            return;
        };
        self.foco_fonte = coleta.fonte.indice();
        self.idioma_escolhido = Some(coleta.idioma);
    }

    /// Põe o foco na opção `indice` da coleta, sem registrar nada. Dígito fora
    /// da grade (9 no dado, 3 na moeda) não mexe no foco.
    pub fn focar_lancamento(&mut self, indice: usize) {
        if let Some(coleta) = self.coleta.as_mut() {
            if coleta.fonte.opcao_valida(indice) {
                coleta.foco = indice;
            }
        }
    }

    pub fn registrar_lancamento(&mut self, indice: usize) {
        if let Some(coleta) = self.coleta.as_mut() {
            coleta.registrar(indice);
        }
    }

    pub fn desfazer_lancamento(&mut self) {
        if let Some(coleta) = self.coleta.as_mut() {
            coleta.desfazer_lancamento();
        }
    }

    pub fn mover_coleta(&mut self, delta: isize) {
        if let Some(coleta) = self.coleta.as_mut() {
            coleta.mover(delta);
        }
    }

    /// ◄/►: transita entre as colunas da grade de lançamentos.
    pub fn mover_coluna_coleta(&mut self, delta: isize) {
        if let Some(coleta) = self.coleta.as_mut() {
            coleta.mover_coluna(delta);
        }
    }

    pub fn coleta_completa(&self) -> bool {
        self.coleta.as_ref().is_some_and(Coleta::completa)
    }

    /// O foco da coleta está no item `cancelar` (Enter cancela a coleta).
    pub fn coleta_no_cancelar(&self) -> bool {
        self.coleta.as_ref().is_some_and(Coleta::no_cancelar)
    }

    /// O foco da coleta está no item `desfazer` (Enter desfaz o último
    /// lançamento).
    pub fn coleta_no_desfazer(&self) -> bool {
        self.coleta.as_ref().is_some_and(Coleta::no_desfazer)
    }

    /// Retira a coleta completa para o núcleo gerar a frase. A entropia sai
    /// daqui e é zerada assim que vira `Mnemonic`.
    pub fn tomar_coleta(&mut self) -> Option<Coleta> {
        self.coleta.take()
    }

    /* --------------------------------------------------------- passphrase */

    /// Abre a janela da passphrase com a frase já gerada. É o último passo do
    /// `gerar`: a chave só nasce no `criar` da janela, com o texto que estiver
    /// nela. O idioma e a fonte vão junto, para o cancelar devolver à tela de
    /// entropia que gerou a frase.
    pub fn abrir_passfrase(&mut self, frase: Zeroizing<String>, idioma: Language, fonte: Fonte) {
        self.idioma_escolhido = None;
        self.frase_pendente = Some(frase);
        self.passfrase = Some(Passfrase::nova(idioma, fonte));
        self.limpar_aviso();
    }

    /// Move o foco na janela da passphrase, circulando: texto → criar →
    /// cancelar → texto.
    pub fn mover_passfrase(&mut self, delta: isize) {
        if let Some(p) = self.passfrase.as_mut() {
            p.mover(delta);
        }
    }

    pub fn focar_passfrase(&mut self, campo: CampoPassfrase) {
        if let Some(p) = self.passfrase.as_mut() {
            p.campo = campo;
        }
    }

    /// Enter na janela: no texto e no `criar`, a chave nasce; no `cancelar`,
    /// a janela fecha.
    pub fn enter_passfrase(&mut self) {
        match self.passfrase.as_ref().map(|p| p.campo) {
            Some(CampoPassfrase::Texto | CampoPassfrase::BotaoCriar) => self.confirmar_passfrase(),
            Some(CampoPassfrase::BotaoVoltar) => self.voltar_passfrase(),
            None => {}
        }
    }

    /// A tecla só entra no campo de texto; nas ações, é ignorada. O controle
    /// e os invisíveis também ficam de fora: a passphrase é uma linha, e um
    /// caractere invisível mudaria a chave derivada. O descarte acende o
    /// recado no rodapé da janela; um caractere válido o apaga.
    pub fn digitar_passfrase(&mut self, c: char) {
        let idioma = self.idioma_ui;
        let Some(p) = self.passfrase.as_mut() else {
            return;
        };
        if !p.no_texto() {
            return;
        }
        if passfrase_permitido(c) {
            p.texto.push(c);
            p.aviso = None;
        } else {
            p.aviso = Some(idioma.t(Txt::CaractereInvisivelIgnorado).to_string());
        }
    }

    /// Colar no campo de texto. Controles e invisíveis não entram: a
    /// passphrase é uma linha. Se algo for descartado, o recado do rodapé
    /// acende; uma colagem só de válidos o apaga.
    pub fn colar_passfrase(&mut self, texto: &str) {
        let idioma = self.idioma_ui;
        let Some(p) = self.passfrase.as_mut() else {
            return;
        };
        if !p.no_texto() {
            return;
        }
        let mut rejeitado = false;
        for c in texto.chars() {
            if passfrase_permitido(c) {
                p.texto.push(c);
            } else {
                rejeitado = true;
            }
        }
        p.aviso = rejeitado.then(|| idioma.t(Txt::CaractereInvisivelIgnorado).to_string());
    }

    pub fn apagar_passfrase(&mut self) {
        if let Some(p) = self.passfrase.as_mut() {
            if p.no_texto() {
                p.texto.pop();
            }
        }
    }

    /// Gera a chave com a frase pendente e o texto em vigor (vazio = sem
    /// passphrase). A frase e o texto saem da janela e são zerados ao fim.
    pub fn confirmar_passfrase(&mut self) {
        let Some(passfrase) = self.passfrase.take() else {
            return;
        };
        let Some(frase) = self.frase_pendente.take() else {
            /* Janela sem frase não é um estado possível: `abrir_passfrase`
            cria os dois juntos. Devolve a janela em vez de fechá-la em
            silêncio, para o texto digitado não sumir sem aviso. */
            debug_assert!(false, "janela da passphrase sem frase pendente");
            self.passfrase = Some(passfrase);
            return;
        };
        match crate::contas::derivar_frase_em(
            frase.as_str(),
            passfrase.texto.as_str(),
            self.idioma_ui,
        ) {
            Ok((fingerprint, derivadas)) => {
                self.guardar(frase, passfrase.texto, fingerprint, derivadas)
            }
            Err(e) => {
                /* Devolve os dois à janela: a derivação não tem o que recusar
                numa frase válida, mas o aviso não pode custar o que já foi
                digitado. */
                self.frase_pendente = Some(frase);
                self.passfrase = Some(passfrase);
                self.avisar(e);
            }
        }
    }

    /// Volta da passphrase para a fonte de entropia, com o foco na fonte em que
    /// a frase nasceu. A frase pendente cai (e é zerada): quem decide gerar de
    /// novo passa pela fonte outra vez.
    pub fn voltar_passfrase(&mut self) {
        let Some(passfrase) = self.passfrase.take() else {
            return;
        };
        self.frase_pendente = None;
        self.foco_fonte = passfrase.fonte.indice();
        self.idioma_escolhido = Some(passfrase.idioma);
        self.limpar_aviso();
    }

    pub fn guardar(
        &mut self,
        frase: Zeroizing<String>,
        passphrase: Zeroizing<String>,
        fingerprint: String,
        contas: Vec<Derivada>,
    ) {
        self.idioma_pendente = false;
        self.idioma_escolhido = None;
        self.coleta = None;
        self.passfrase = None;
        self.frase_pendente = None;
        self.importacao = None;
        self.seletor = None;
        self.analise = None;
        self.assinado = None;
        self.assinado_em = None;
        self.psbt_caminho = None;
        self.confirmar_assinatura = false;
        self.assinatura_armada_em = None;
        let entropia =
            entropia_da_frase(&frase).expect("a frase guardada já foi validada na derivação");
        self.chave = Some(Chave {
            frase,
            passphrase,
            fingerprint,
            contas,
            entropia,
        });
        self.rolagem.set(0);
        self.limpar_aviso();
        self.inicial = false;
        self.ir_para(Aba::Chave);
    }

    /// Sessão pública/privada para a análise e a assinatura do PSBT.
    pub fn carteira(&self) -> Result<psbt::Carteira, String> {
        let chave = self
            .chave
            .as_ref()
            .ok_or_else(|| self.texto(Txt::CarteiraErro).to_string())?;
        psbt::Carteira::nova_em(
            chave.frase.as_str(),
            chave.passphrase.as_str(),
            &chave.fingerprint,
            &chave.contas,
            self.idioma_ui,
        )
    }

    /* ---------------------------------------------------------- importar */

    pub fn abrir_importacao(&mut self) {
        self.importacao = Some(Importacao::nova());
        self.limpar_aviso();
    }

    pub fn cancelar_importacao(&mut self) {
        self.importacao = None;
    }

    pub fn focar_importacao(&mut self, campo: CampoImportacao) {
        if let Some(i) = self.importacao.as_mut() {
            /* O clique só alcança campo completo, a fronteira (o primeiro
            incompleto) e, com a lista inteira, a passphrase. */
            if !i.pode_focar(campo) {
                return;
            }
            if i.campo != campo {
                let progresso = i.progresso();
                i.confirmar_campo_atual(&progresso);
            }
            i.campo = campo;
            i.atualizar_sugestoes();
        }
    }

    /// Tab/↓: percorre as sugestões e, com a palavra preenchida, as opções do
    /// menu (passphrase → importar → cancelar).
    pub fn seguinte_importacao(&mut self) {
        if let Some(i) = self.importacao.as_mut() {
            i.seguinte();
        }
    }

    /// Shift+Tab/↑ fazem o caminho inverso.
    pub fn anterior_importacao(&mut self) {
        if let Some(i) = self.importacao.as_mut() {
            i.anterior();
        }
    }

    /// ►/◄ andam entre as palavras preenchidas e a última não preenchida; na
    /// palavra incompleta, ► sai para o cancelar.
    pub fn avancar_importacao(&mut self) {
        if let Some(i) = self.importacao.as_mut() {
            i.avancar();
        }
    }

    pub fn retroceder_importacao(&mut self) {
        if let Some(i) = self.importacao.as_mut() {
            i.retroceder();
        }
    }

    /// Enter: escolhe a sugestão em destaque (mesmo no campo vazio) e avança;
    /// na passphrase, confere a frase inteira.
    pub fn enter_importacao(&mut self) {
        match self.importacao.as_ref().map(|i| i.campo) {
            Some(CampoImportacao::Palavra(_)) => {
                if let Some(i) = self.importacao.as_mut() {
                    i.escolher_e_avancar();
                }
            }
            Some(CampoImportacao::Passphrase | CampoImportacao::BotaoImportar) => {
                self.confirmar_importacao()
            }
            Some(CampoImportacao::BotaoCancelar) => self.cancelar_importacao(),
            None => {}
        }
    }

    pub fn escolher_sugestao_importacao(&mut self, indice: usize) {
        if let Some(i) = self.importacao.as_mut() {
            if indice < i.sugestoes.len() {
                i.destaque = indice;
                i.aceitar_e_avancar();
            }
        }
    }

    pub fn digitar_importacao(&mut self, c: char) {
        let idioma = self.idioma_ui;
        let Some(i) = self.importacao.as_mut() else {
            return;
        };
        match i.campo {
            CampoImportacao::Palavra(_) if c.is_whitespace() => i.aceitar_e_avancar(),
            CampoImportacao::Palavra(n) => {
                /* O caractere só entra se o campo continuar sendo começo de
                alguma palavra de alguma lista candidata. O que fica
                guardado é a forma minúscula da lista, não a tecla. */
                let mut candidato = i.palavras[n].clone();
                candidato.push(c);
                let mut normalizado = normalizar(&candidato);
                let aceito = prefixo_aceito(&i.palavras, n, &normalizado);
                candidato.zerar();
                normalizado.zerar();
                /* Fora da lista, a tecla é simplesmente ignorada. */
                if aceito {
                    i.palavras[n].extend(c.to_lowercase());
                    i.confirmadas[n] = false;
                    i.atualizar_sugestoes();
                }
            }
            /* A passphrase é uma linha: o controle (inclusive o C1 que o
            decodificador entrega como `Caractere`) e os invisíveis não
            entram; o descarte acende o recado do rodapé, e um caractere
            válido o apaga. */
            CampoImportacao::Passphrase => {
                if passfrase_permitido(c) {
                    i.passphrase.push(c);
                    i.aviso = None;
                } else {
                    i.aviso = Some(idioma.t(Txt::CaractereInvisivelIgnorado).to_string());
                }
            }
            CampoImportacao::BotaoImportar | CampoImportacao::BotaoCancelar => {}
        }
    }

    /// Colar distribui as palavras a partir do campo em foco. É tudo ou nada:
    /// se uma palavra não couber nas listas candidatas, nada é alterado.
    pub fn colar_importacao(&mut self, texto: &str) {
        let idioma = self.idioma_ui;
        let Some(i) = self.importacao.as_mut() else {
            return;
        };
        match i.campo {
            CampoImportacao::Palavra(inicio) => {
                let mut tentativa = i.palavras.clone();
                let mut confirmadas = i.confirmadas;
                let mut n = inicio;
                for palavra in texto.split_whitespace() {
                    if n >= PALAVRAS {
                        break;
                    }
                    let mut normalizada = normalizar(palavra);
                    let aceita = prefixo_aceito(&tentativa, n, &normalizada);
                    normalizada.zerar();
                    if !aceita {
                        for p in &mut tentativa {
                            p.zerar();
                        }
                        return;
                    }
                    let nova = palavra.to_lowercase();
                    substituir_texto(&mut tentativa[n], nova);
                    confirmadas[n] = true;
                    n += 1;
                }
                for p in &mut i.palavras {
                    p.zerar();
                }
                i.palavras = tentativa;
                i.confirmadas = confirmadas;
                let progresso = i.progresso();
                /* A passphrase só entra com as 24 palavras inteiras; se o
                que foi colado tem prefixo, o foco fica na primeira que falta. */
                i.campo = if n < PALAVRAS {
                    CampoImportacao::Palavra(n)
                } else if progresso.lista_completa() {
                    CampoImportacao::Passphrase
                } else {
                    CampoImportacao::Palavra(progresso.fronteira.unwrap_or(inicio))
                };
                /* O ◄/► das opções do menu volta à palavra que estava em foco:
                a passphrase, alcançada com a lista inteira, volta à 24ª. */
                i.ultima_palavra = match i.campo {
                    CampoImportacao::Palavra(n) => n,
                    _ => PALAVRAS - 1,
                };
                i.atualizar_sugestoes();
            }
            CampoImportacao::Passphrase => {
                /* Controles e invisíveis ficam de fora, como na digitação;
                algo descartado acende o recado do rodapé. */
                let mut rejeitado = false;
                for c in texto.chars() {
                    if passfrase_permitido(c) {
                        i.passphrase.push(c);
                    } else {
                        rejeitado = true;
                    }
                }
                i.aviso = rejeitado.then(|| idioma.t(Txt::CaractereInvisivelIgnorado).to_string());
            }
            CampoImportacao::BotaoImportar | CampoImportacao::BotaoCancelar => {}
        }
    }

    pub fn apagar_importacao(&mut self) {
        if let Some(i) = self.importacao.as_mut() {
            match i.campo {
                CampoImportacao::Palavra(n) => {
                    /* Campo vazio: o Backspace volta para o campo anterior, em
                    vez de apagar uma palavra já confirmada. */
                    i.confirmadas[n] = false;
                    if i.palavras[n].pop().is_none() && n > 0 {
                        i.campo = CampoImportacao::Palavra(n - 1);
                    }
                    i.atualizar_sugestoes();
                }
                CampoImportacao::Passphrase => {
                    i.passphrase.pop();
                }
                CampoImportacao::BotaoImportar | CampoImportacao::BotaoCancelar => {}
            }
        }
    }

    /// Confere e deriva as 24 palavras. O botão `importar` (e o Enter
    /// na passphrase) só age quando o mnemônico está completo e válido. A
    /// derivação não tem o que recusar num mnemônico válido, mas se recusar o
    /// motivo vai para o aviso em vez de sumir.
    pub fn confirmar_importacao(&mut self) {
        let Some((mut palavras, mut passphrase)) = self.importacao.as_ref().and_then(|i| {
            i.pode_importar().then(|| {
                let palavras: Vec<String> =
                    i.palavras.iter().map(|p| p.trim().to_string()).collect();
                (palavras, i.passphrase.clone())
            })
        }) else {
            return;
        };
        let mut frase = palavras.join(" ");
        for palavra in &mut palavras {
            palavra.zerar();
        }
        match crate::contas::derivar_frase_em(&frase, &passphrase, self.idioma_ui) {
            Ok((fingerprint, derivadas)) => {
                self.importacao = None;
                self.guardar(
                    Zeroizing::novo(frase),
                    Zeroizing::novo(passphrase),
                    fingerprint,
                    derivadas,
                );
            }
            Err(e) => {
                frase.zerar();
                passphrase.zerar();
                self.avisar(e);
            }
        }
    }

    /* ------------------------------------------------------------ arquivo */

    pub fn mover_seletor(&mut self, delta: isize) {
        let Some(s) = self.seletor.as_mut() else {
            return;
        };
        let total = s.entradas.len();
        if self.foco_lista_voltar {
            if delta < 0 && total > 0 {
                self.foco_lista_voltar = false;
                s.cursor = total - 1;
            }
            return;
        }
        if total == 0 {
            if delta > 0 {
                self.foco_lista_voltar = true;
            }
            return;
        }
        if delta > 0 && s.cursor + 1 >= total {
            self.foco_lista_voltar = true;
            return;
        }
        s.mover(delta);
    }

    /// Abre a pasta ou lê o arquivo selecionado. Devolve o erro para a própria
    /// tela do seletor, para o operador escolher outro arquivo.
    pub fn escolher_no_seletor(&mut self) {
        if self.foco_lista_voltar {
            self.sair_da_lista();
            return;
        }
        let Some(s) = self.seletor.as_mut() else {
            return;
        };
        let idioma = self.idioma_ui;
        if s.entrar_em(idioma) {
            self.rolagem.set(0);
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
        let ler_erro =
            |e: std::io::Error| self.fmt_texto(Txt::NaoFoiPossivelLerArquivo, &[&e.to_string()]);
        /* Um FIFO/socket/dispositivo bloqueia (ou falha) no `File::open` sem
        Ctrl+C: a conferência do `metadata` é melhor esforço — o arquivo pode
        mudar entre a checagem e o `open` —, mas recusa logo o que não é
        arquivo comum. O `read` limitado a 4 MiB + 1 continua sendo a
        proteção real. */
        let meta = fs::metadata(caminho).map_err(ler_erro)?;
        if !meta.file_type().is_file() {
            return Err(ler_erro(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "não é um arquivo comum",
            )));
        }
        /* Lê no máximo 4 MiB + 1: um byte além do teto basta para recusar. O
        limite é imposto na própria leitura, em vez de confiar num `metadata`
        que pode mudar entre a checagem e o `read`. */
        let arquivo = fs::File::open(caminho).map_err(ler_erro)?;
        let mut dados = Vec::new();
        arquivo
            .take(4 * 1024 * 1024 + 1)
            .read_to_end(&mut dados)
            .map_err(ler_erro)?;
        if dados.len() > 4 * 1024 * 1024 {
            return Err(self.texto(Txt::ArquivoGrandeDemais).to_string());
        }
        let bytes = psbt::decodificar_arquivo_em(&dados, self.idioma_ui)?;
        let carteira = self.carteira()?;
        let analise = psbt::analisar_em(&bytes, &carteira, self.idioma_ui)?;
        /* A revisão e a lista não coexistem: ao abrir o PSBT, a lista sai da
        tela para o desenho não esconder a revisão. */
        self.seletor = None;
        self.foco_lista_voltar = false;
        self.foco_revisao = if analise.ja_assinado {
            AcaoRevisao::Cancelar
        } else {
            AcaoRevisao::Assinar
        };
        self.analise = Some(analise);
        self.assinado = None;
        self.assinado_em = None;
        self.psbt_caminho = Some(caminho.to_path_buf());
        self.confirmar_assinatura = false;
        self.assinatura_armada_em = None;
        self.desarmar_confirmacao_pendente.set(false);
        self.limpar_aviso();
        self.entrar_aba_assinar();
        Ok(())
    }

    /// Esc na revisão: descarta o PSBT carregado e devolve a lista de
    /// arquivos da pasta dele, com o foco nela — a volta da revisão para a
    /// lista. Nada é gravado.
    pub fn cancelar_analise(&mut self) {
        let caminho = self.psbt_caminho.take();
        let dir = caminho
            .as_ref()
            .and_then(|p| p.parent().map(Path::to_path_buf))
            .unwrap_or_else(pasta_atual);
        self.analise = None;
        self.assinado = None;
        self.assinado_em = None;
        self.confirmar_assinatura = false;
        self.assinatura_armada_em = None;
        self.desarmar_confirmacao_pendente.set(false);
        self.limpar_aviso();
        self.foco_revisao = AcaoRevisao::Assinar;
        self.seletor = Some(Seletor::novo_em(dir, self.idioma_ui));
        /* A lista volta no arquivo revisado, não no topo da pasta. */
        if let (Some(caminho), Some(seletor)) = (caminho.as_ref(), self.seletor.as_mut()) {
            if let Some(i) = seletor.entradas.iter().position(|e| &e.caminho == caminho) {
                seletor.cursor = i;
            }
        }
        self.rolagem.set(0);
        self.entrar_na_lista();
    }

    /// Assina o PSBT em revisão e grava `assinado-<nome>` na mesma pasta do
    /// arquivo original, como o `assinado-` do Monitor. O destino nunca é
    /// sobrescrito: um `assinado-` que já exista (da rodada anterior) para a
    /// assinatura e pede outro nome, em vez de apagar a anterior em silêncio.
    pub fn assinar_psbt(&mut self) -> Result<(), String> {
        self.aplicar_desarme_pendente();
        if self.analise.is_none() {
            return Err(self.texto(Txt::NenhumPsbtRevisao).to_string());
        }
        if self.assinado.is_some() {
            return Err(self.texto(Txt::PsbtJaAssinadoSessao).to_string());
        }
        if !self.revisao_ate_o_fim() {
            self.desarmar_confirmacao();
            return Err(self.texto(Txt::RoleAteOFim).to_string());
        }
        let analise = self.analise.as_ref().expect("analise verificada acima");
        let bytes = analise.psbt.escrever();
        let carteira = self.carteira()?;
        let mut aux = psbt::aux_do_sistema;
        let assinado = psbt::assinar_em(&bytes, &carteira, &mut aux, self.idioma_ui)?;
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
        let mut arquivo = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&destino)
            .map_err(|e| match e.kind() {
                std::io::ErrorKind::AlreadyExists => {
                    self.fmt_texto(Txt::ArquivoJaExiste, &[&destino.display().to_string()])
                }
                _ => self.fmt_texto(
                    Txt::NaoFoiPossivelGravar,
                    &[&destino.display().to_string(), &e.to_string()],
                ),
            })?;
        let gravacao = arquivo
            .write_all(assinado.psbt_base64.as_bytes())
            .and_then(|()| arquivo.sync_all());
        if let Err(e) = gravacao {
            drop(arquivo);
            /* Não deixa um `assinado-` pela metade no disco: o arquivo só
            existe para o usuário quando a gravação inteira terminou. */
            let _ = fs::remove_file(&destino);
            return Err(self.fmt_texto(
                Txt::NaoFoiPossivelGravar,
                &[&destino.display().to_string(), &e.to_string()],
            ));
        }
        self.assinado = Some(assinado);
        self.assinado_em = Some(destino);
        self.confirmar_assinatura = false;
        self.assinatura_armada_em = None;
        self.limpar_aviso();
        Ok(())
    }

    /// Abre a sessão com a chave da frase de teste, para os testes de tela.
    #[doc(hidden)]
    pub fn com_chave_de_teste(&mut self) {
        let frase = frase_de_teste();
        let (fingerprint, derivadas) =
            crate::nucleo::contas::derivar_frase_em(&frase, "", IdiomaUi::Pt).expect("derivação");
        self.guardar(
            Zeroizing::novo(frase),
            Zeroizing::novo(String::new()),
            fingerprint,
            derivadas,
        );
    }
}

#[cfg(test)]
mod testes {
    use super::frase_de_teste as frase_valida;
    use super::*;

    /// Pasta temporária que se apaga no fim do teste, mesmo quando um
    /// `assert` falha. (A dos testes de `main.rs` não chega à lib.)
    struct PastaTemporaria(std::path::PathBuf);

    impl PastaTemporaria {
        fn nova(nome: &str) -> Self {
            let carimbo = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("relógio")
                .as_nanos();
            let dir = std::env::temp_dir()
                .join(format!("cofre-btc-{nome}-{}-{carimbo}", std::process::id()));
            std::fs::create_dir_all(&dir).expect("pasta temporária");
            PastaTemporaria(dir)
        }
    }

    impl Drop for PastaTemporaria {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn o_estado_padrao_nasce_em_portugues_sem_ler_o_ambiente() {
        let app = App::novo();
        assert_eq!(app.idioma_ui, IdiomaUi::Pt);
        assert!(app.idioma_ui_auto);
        assert_eq!(App::nova_em(IdiomaUi::En).idioma_ui, IdiomaUi::En);
    }

    #[test]
    fn o_aviso_da_confirmacao_acompanha_o_idioma_pelo_identificador() {
        let mut app = App::novo();
        app.avisar_id(AvisoId::ConfirmarAssinatura);
        app.escolher_idioma_ui(IdiomaUi::En);
        assert_eq!(
            app.aviso.as_deref(),
            Some(IdiomaUi::En.t(Txt::Pressione9Confirmar))
        );
        app.desarmar_confirmacao();
        assert!(app.aviso.is_none());
    }

    #[test]
    fn a_entropia_da_frase_e_os_bits_que_ela_codifica() {
        /* A frase de 24 palavras do keygen codifica 256 bits; a tela Chave
        desenha esses bits, não uma cópia guardada à parte. */
        let frase = frase_valida();
        let entropia = entropia_da_frase(&frase).expect("frase válida reparseia");
        assert_eq!(entropia.len(), 32, "24 palavras = 256 bits");
        assert!(entropia.iter().all(|b| *b == 0), "os 256 bits são zero");

        /* Uma frase inválida não vira entropia vazia silenciosa. */
        assert!(entropia_da_frase("não é uma frase do BIP39").is_none());
    }

    #[test]
    fn as_setas_alcancam_o_sair_da_coluna() {
        let mut app = App::novo();
        app.ir_para(Aba::Chave);
        assert!(!app.sair_em_foco(), "o foco nasce na aba em vigor");

        /* Descer abre a próxima aba, depois a Assinar, e enfim entrega o foco
        ao `sair`. */
        app.mover_foco_menu(1);
        assert_eq!(app.aba, Aba::Qrcode);
        assert!(!app.sair_em_foco());
        app.mover_foco_menu(1);
        assert_eq!(app.aba, Aba::Assinar);
        assert!(!app.sair_em_foco());
        app.mover_foco_menu(1);
        assert_eq!(app.aba, Aba::Assinar, "o sair não troca a aba");
        assert!(app.sair_em_foco());

        /* A roda fecha: depois do sair vem a primeira aba. */
        app.mover_foco_menu(1);
        assert_eq!(app.aba, Aba::Chave);
        assert!(!app.sair_em_foco());

        /* Subir também chega nele, pelo outro lado. */
        app.mover_foco_menu(-1);
        assert!(app.sair_em_foco());

        /* Um clique (ou um atalho de aba) devolve o foco para a aba. */
        app.ir_para(Aba::Assinar);
        assert!(!app.sair_em_foco());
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
    fn a_passphrase_do_keygen_fica_entre_a_entropia_e_a_chave() {
        let mut app = App::novo();
        let frase = frase_valida();
        app.abrir_passfrase(
            Zeroizing::novo(frase.clone()),
            Language::English,
            Fonte::Dado,
        );
        assert!(app.passfrase.is_some(), "a janela da passphrase abre");
        assert!(app.frase_pendente.is_some(), "a frase espera a passphrase");
        assert!(app.chave.is_none(), "a chave só nasce no criar");

        /* A janela é uma tela no fluxo: trocar de aba por baixo não move. */
        app.ir_para(Aba::Assinar);
        assert_eq!(app.aba, Aba::Chave);

        /* As setas percorrem texto, criar e voltar, circulando. */
        let campo = |app: &App| app.passfrase.as_ref().expect("aberta").campo;
        assert_eq!(campo(&app), CampoPassfrase::Texto);
        app.mover_passfrase(1);
        assert_eq!(campo(&app), CampoPassfrase::BotaoCriar);
        app.mover_passfrase(1);
        assert_eq!(campo(&app), CampoPassfrase::BotaoVoltar);
        app.mover_passfrase(1);
        assert_eq!(campo(&app), CampoPassfrase::Texto, "o ciclo fecha");

        /* O texto só entra no campo; nas ações, a tecla é ignorada. */
        app.digitar_passfrase('a');
        app.mover_passfrase(-1);
        assert_eq!(campo(&app), CampoPassfrase::BotaoVoltar);
        app.digitar_passfrase('x');
        assert_eq!(
            app.passfrase.as_ref().expect("aberta").texto.as_str(),
            "a",
            "a tecla na ação não vira texto"
        );
        app.apagar_passfrase();
        assert_eq!(
            app.passfrase.as_ref().expect("aberta").texto.as_str(),
            "a",
            "backspace também só age no campo"
        );
        app.mover_passfrase(1);
        assert_eq!(campo(&app), CampoPassfrase::Texto);
        app.apagar_passfrase();
        assert_eq!(
            app.passfrase.as_ref().expect("aberta").texto.as_str(),
            "",
            "no campo, backspace apaga"
        );
    }

    #[test]
    fn gerar_com_passphrase_deriva_a_chave_com_ela() {
        let frase = frase_valida();
        let mut app = App::novo();
        app.abrir_passfrase(
            Zeroizing::novo(frase.clone()),
            Language::English,
            Fonte::Automatico,
        );
        for c in "senha".chars() {
            app.digitar_passfrase(c);
        }
        app.confirmar_passfrase();

        let chave = app.chave.as_ref().expect("a chave nasce no criar");
        assert_eq!(chave.frase.as_str(), frase);
        assert_eq!(chave.passphrase.as_str(), "senha");
        assert!(app.passfrase.is_none(), "a janela fecha");
        assert!(
            app.frase_pendente.is_none(),
            "a frase pendente vira chave, sem cópia à parte"
        );
        assert!(!app.inicial, "a sessão entra no menu com a chave");

        /* A mesma frase com passphrase é outra carteira. */
        let (com_senha, _) =
            crate::contas::derivar_frase_em(&frase, "senha", IdiomaUi::Pt).expect("deriva");
        let (sem_senha, _) =
            crate::contas::derivar_frase_em(&frase, "", IdiomaUi::Pt).expect("deriva");
        assert_eq!(chave.fingerprint, com_senha);
        assert_ne!(chave.fingerprint, sem_senha);
    }

    #[test]
    fn a_digitacao_da_passphrase_ignora_caracteres_de_controle() {
        let mut app = App::novo();
        app.abrir_passfrase(
            Zeroizing::novo("pendente".to_string()),
            Language::Portuguese,
            Fonte::Automatico,
        );
        fn texto(app: &App) -> String {
            app.passfrase
                .as_ref()
                .expect("aberta")
                .texto
                .as_str()
                .to_string()
        }
        fn aviso(app: &App) -> bool {
            app.passfrase.as_ref().expect("aberta").aviso.is_some()
        }

        /* O C1 chega do teclado como `Caractere`; invisível, mudaria a chave
        derivada sem o operador ver. Ele não entra, e o descarte acende o
        recado do rodapé. */
        app.digitar_passfrase('\u{85}');
        assert_eq!(texto(&app), "", "o controle não vira passphrase");
        assert!(aviso(&app), "o descarte avisa no rodapé");
        app.digitar_passfrase('a');
        assert_eq!(texto(&app), "a", "a tecla comum entra depois do controle");
        assert!(!aviso(&app), "um caractere válido apaga o recado");

        /* Os formatos Cf não são controle (`is_control` não os pega): o
        filtro explícito é o que impede o ZWSP e os demais invisíveis de
        entrarem. O mesmo vale para os separadores U+2028/U+2029, o Hangul
        filler, o ALM, o separador mongol, os tags e os variation selectors. */
        for invisivel in [
            '\u{00AD}',
            '\u{200B}',
            '\u{200C}',
            '\u{200D}',
            '\u{2028}',
            '\u{2029}',
            '\u{202E}',
            '\u{2060}',
            '\u{061C}',
            '\u{115F}',
            '\u{1160}',
            '\u{17B4}',
            '\u{17B5}',
            '\u{180E}',
            '\u{3164}',
            '\u{13430}',
            '\u{1343F}',
            '\u{1BCA0}',
            '\u{1BCA3}',
            '\u{E0000}',
            '\u{E007F}',
            '\u{E0100}',
            '\u{E01EF}',
            '\u{FE00}',
            '\u{FE0F}',
            '\u{FEFF}',
        ] {
            app.digitar_passfrase(invisivel);
            assert_eq!(
                texto(&app),
                "a",
                "U+{:04X} não vira passphrase",
                invisivel as u32
            );
            assert!(aviso(&app), "U+{:04X} acende o recado", invisivel as u32);
        }
        app.digitar_passfrase('é');
        assert_eq!(texto(&app), "aé", "o caractere visível continua entrando");
        assert!(!aviso(&app), "o visível apaga o recado");
    }

    #[test]
    fn a_colagem_da_passphrase_filtra_controles_e_invisiveis() {
        let mut app = App::novo();
        app.abrir_passfrase(
            Zeroizing::novo("pendente".to_string()),
            Language::Portuguese,
            Fonte::Automatico,
        );
        app.colar_passfrase("a\u{200B}b\u{200C}\u{202A}c\u{2060}d\u{FEFF}e\u{85}f");
        assert_eq!(
            app.passfrase.as_ref().expect("aberta").texto.as_str(),
            "abcdef",
            "a colagem tira os invisíveis e mantém os visíveis"
        );
        assert!(
            app.passfrase.as_ref().expect("aberta").aviso.is_some(),
            "algo descartado na colagem acende o recado"
        );
        app.colar_passfrase("gh");
        assert_eq!(
            app.passfrase.as_ref().expect("aberta").texto.as_str(),
            "abcdefgh",
            "a colagem limpa segue entrando"
        );
        assert!(
            app.passfrase.as_ref().expect("aberta").aviso.is_none(),
            "uma colagem só de válidos apaga o recado"
        );

        /* A importação usa o mesmo filtro no campo da passphrase, com o
        mesmo recado no descarte. */
        let mut app = App::novo();
        app.abrir_importacao();
        app.colar_importacao(&frase_de_teste());
        app.colar_importacao("\u{200B}senha\u{200D}");
        assert_eq!(
            app.importacao.as_ref().expect("aberta").passphrase,
            "senha",
            "o invisível não entra pela colagem na importação"
        );
        assert!(
            app.importacao.as_ref().expect("aberta").aviso.is_some(),
            "o descarte na colagem acende o recado da importação"
        );
        app.digitar_importacao('\u{202E}');
        assert_eq!(
            app.importacao.as_ref().expect("aberta").passphrase,
            "senha",
            "o invisível também não entra digitado na importação"
        );
        assert!(
            app.importacao.as_ref().expect("aberta").aviso.is_some(),
            "o descarte digitado mantém o recado aceso"
        );
        app.digitar_importacao('!');
        assert_eq!(
            app.importacao.as_ref().expect("aberta").passphrase,
            "senha!",
            "o visível continua entrando na importação"
        );
        assert!(
            app.importacao.as_ref().expect("aberta").aviso.is_none(),
            "um caractere válido apaga o recado da importação"
        );
    }

    #[test]
    fn abrir_psbt_recusa_arquivo_alem_de_4_mib() {
        let pasta = PastaTemporaria::nova("psbt-grande");
        let caminho = pasta.0.join("grande.psbt");
        fs::write(&caminho, vec![b'x'; 4 * 1024 * 1024 + 1]).expect("grava");

        let mut app = App::novo();
        let erro = app.abrir_psbt(&caminho).unwrap_err();
        assert_eq!(
            erro,
            app.texto(Txt::ArquivoGrandeDemais).to_string(),
            "um byte além do teto é recusado com o aviso da tela"
        );
    }

    #[test]
    fn abrir_psbt_recusa_o_que_nao_e_arquivo_comum() {
        let pasta = PastaTemporaria::nova("psbt-nao-arquivo");
        let caminho = pasta.0.join("soquete.psbt");
        /* Um socket de domínio Unix é arquivo especial: abrir para leitura
        falha (e um FIFO bloquearia o processo). O `metadata` recusa antes do
        `File::open`, com a mesma mensagem de erro de leitura. */
        let _soquete =
            std::os::unix::net::UnixListener::bind(&caminho).expect("soquete temporário");
        let mut app = App::novo();
        let erro = app.abrir_psbt(&caminho).unwrap_err();
        assert_eq!(
            erro,
            app.fmt_texto(Txt::NaoFoiPossivelLerArquivo, &["não é um arquivo comum"]),
            "o socket é recusado antes do open"
        );
    }

    #[test]
    fn o_seletor_nao_lista_socket_nem_outro_arquivo_especial() {
        let pasta = PastaTemporaria::nova("seletor-especial");
        fs::write(pasta.0.join("comum.psbt"), "x").expect("arquivo");
        let _soquete =
            std::os::unix::net::UnixListener::bind(pasta.0.join("soquete")).expect("soquete");
        let s = Seletor::novo_em(pasta.0.clone(), IdiomaUi::Pt);
        let nomes: Vec<&str> = s.entradas.iter().map(|e| e.nome.as_str()).collect();
        assert!(
            nomes.contains(&"comum.psbt"),
            "o arquivo comum entra na lista: {nomes:?}"
        );
        assert!(
            !nomes.contains(&"soquete"),
            "o socket não entra na lista: {nomes:?}"
        );
    }

    #[test]
    fn voltar_da_passphrase_devolve_a_fonte_e_zera_a_frase() {
        let mut app = App::novo();
        app.abrir_passfrase(
            Zeroizing::novo(frase_valida()),
            Language::English,
            Fonte::Dado,
        );
        app.digitar_passfrase('s');

        app.voltar_passfrase();
        assert!(app.passfrase.is_none(), "a janela fecha");
        assert!(
            app.frase_pendente.is_none(),
            "a frase pendente cai e é zerada"
        );
        assert_eq!(
            app.idioma_escolhido,
            Some(Language::English),
            "a fonte volta com o idioma da frase"
        );
        assert_eq!(
            app.foco_fonte,
            Fonte::Dado.indice(),
            "o foco fica na fonte em que a frase nasceu"
        );
        assert!(app.chave.is_none(), "voltar não gera chave");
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
        assert_eq!(
            app.foco_idioma, 0,
            "a abertura seguinte não lembra o cursor"
        );
    }

    #[test]
    fn o_idioma_escolhido_abre_a_fonte_e_a_coleta() {
        let mut app = App::novo();
        app.abrir_idioma();
        app.escolher_idioma(Language::Portuguese);
        assert!(!app.idioma_pendente);
        assert_eq!(app.idioma_escolhido, Some(Language::Portuguese));
        assert_eq!(app.foco_fonte, 0, "o foco nasce em automático");

        /* A fonte é uma tela no fluxo: trocar de aba por baixo não move. */
        app.ir_para(Aba::Assinar);
        assert_eq!(app.aba, Aba::Chave);
        assert!(app.inicial);

        app.mover_fonte(1);
        assert_eq!(app.foco_fonte, 1);
        app.mover_fonte(-1);
        assert_eq!(app.foco_fonte, 0);
        app.mover_fonte(-1);
        assert_eq!(
            app.foco_fonte,
            Fonte::TODAS.len(),
            "↑ do automático vai ao voltar"
        );
        assert!(app.fonte_no_voltar());
        app.mover_fonte(1);
        assert_eq!(app.foco_fonte, 0, "↓ do voltar volta ao automático");
        assert!(!app.fonte_no_voltar());

        app.iniciar_coleta(Fonte::Moeda);
        let coleta = app.coleta.as_ref().expect("coleta");
        assert_eq!(coleta.idioma, Language::Portuguese);
        assert_eq!(coleta.fonte, Fonte::Moeda);
        assert_eq!(coleta.n, 0);
    }

    #[test]
    fn moeda_cara_e_coroa_registram_0_e_1_na_ordem_dos_bits() {
        let mut c = Coleta::nova(Language::English, Fonte::Moeda);
        assert_eq!(c.opcoes(), &["cara", "coroa"]);
        assert_eq!(Fonte::Moeda.bit(0), Some(0), "cara registra 0");
        assert_eq!(Fonte::Moeda.bit(1), Some(1), "coroa registra 1");
        assert_eq!(Fonte::Moeda.bit(2), None, "moeda tem dois lançamentos");

        /* Oito coroas enchem o primeiro byte; o nono bit abre o segundo, no
        bit mais significativo, como em `entropia::de_bits`. */
        for _ in 0..8 {
            assert!(c.registrar(1));
        }
        assert_eq!(c.bits[0], 0xFF);
        assert!(c.registrar(1));
        assert!(c.registrar(0), "cara não acende bit");
        assert_eq!(c.bits[0], 0xFF);
        assert_eq!(c.bits[1], 0x80, "o nono lançamento abre o segundo byte");
        assert_eq!(c.n, 10);
    }

    #[test]
    fn dado_registra_as_faces_como_digitos_ascii() {
        let digitos: Vec<Option<u8>> = (0..7).map(|i| Fonte::Dado.digito(i)).collect();
        assert_eq!(
            digitos,
            vec![
                Some(b'1'),
                Some(b'2'),
                Some(b'3'),
                Some(b'4'),
                Some(b'5'),
                Some(b'6'),
                None
            ]
        );
        let mut c = Coleta::nova(Language::English, Fonte::Dado);
        for i in 0..6 {
            assert!(c.registrar(i));
        }
        assert_eq!(&c.rolagens[..6], b"123456");
        assert_eq!(c.n, 6);
    }

    #[test]
    fn a_coleta_desfaz_o_ultimo_lancamento() {
        let mut c = Coleta::nova(Language::English, Fonte::Moeda);
        c.registrar(1);
        c.registrar(1);
        c.desfazer_lancamento();
        assert_eq!(c.n, 1);
        assert_eq!(c.bits[0], 0x80, "o bit desfeito volta a zero");

        c.desfazer_lancamento();
        c.desfazer_lancamento();
        assert_eq!(c.n, 0, "desfazer no vazio não faz nada");
        assert_eq!(c.bits[0], 0x00);

        let mut d = Coleta::nova(Language::English, Fonte::Dado);
        assert!(d.registrar(4));
        assert!(d.registrar(5));
        assert_eq!(&d.rolagens[..2], b"56");
        d.desfazer_lancamento();
        assert_eq!(d.n, 1);
        assert_eq!(&d.rolagens[..2], b"5\0", "a face desfeita volta a zero");
    }

    #[test]
    fn as_setas_percorrem_a_grade_do_dado_e_as_acoes() {
        let mut c = Coleta::nova(Language::English, Fonte::Dado);
        assert_eq!(c.colunas(), 2);
        assert_eq!(c.linhas(), 3);

        /* ↓ percorre a lista na ordem da grade (1 2 3, 4 5 6) e, depois da
        última face, passa pelo desfazer e depois pelo cancelar antes de
        voltar ao 1. */
        for esperado in 1..=6 {
            c.mover(1);
            assert_eq!(c.foco, esperado, "↓ segue a ordem da grade");
        }
        assert!(c.no_desfazer(), "depois do 6 vem o desfazer");
        c.mover(1);
        assert!(c.no_cancelar(), "depois do desfazer vem o cancelar");
        c.mover(1);
        assert_eq!(c.foco, 0, "↓ do cancelar volta ao 1");
        c.mover(-1);
        assert!(c.no_cancelar(), "↑ do 1 vai ao cancelar");
        c.mover(-1);
        assert!(c.no_desfazer(), "↑ do cancelar vai ao desfazer");

        /* ► passa para a mesma linha da coluna vizinha; ◄ volta. */
        c.foco = 2;
        c.mover_coluna(1);
        assert_eq!(c.foco, 5, "do 3 para o 6");
        c.mover_coluna(1);
        assert_eq!(c.foco, 2, "do 6 circula para o 3");
        c.mover_coluna(-1);
        assert_eq!(c.foco, 5, "◄ volta para o 6");

        /* As ações estão fora da grade: ◄► não saem delas. */
        c.foco = c.desfazer();
        c.mover_coluna(1);
        assert!(c.no_desfazer(), "◄► não saem do desfazer");
        c.foco = c.cancelar();
        c.mover_coluna(1);
        assert!(c.no_cancelar(), "◄► não saem do cancelar");

        /* A moeda tem uma coluna só: ◄► não têm para onde ir. */
        let mut m = Coleta::nova(Language::English, Fonte::Moeda);
        m.mover_coluna(1);
        assert_eq!(m.foco, 0);
        m.mover(1);
        assert_eq!(m.foco, 1);
        m.mover(1);
        assert!(m.no_desfazer(), "↓ da coroa vai ao desfazer");
        m.mover(1);
        assert!(m.no_cancelar(), "↓ do desfazer vai ao cancelar");
        m.mover(1);
        assert_eq!(m.foco, 0, "↓ do cancelar volta ao cara");
    }

    #[test]
    fn o_atalho_da_coleta_deixa_a_seta_na_face_apertada() {
        let mut app = App::novo();
        app.escolher_idioma(Language::English);
        app.iniciar_coleta(Fonte::Dado);

        app.focar_lancamento(4);
        app.registrar_lancamento(4);
        let coleta = app.coleta.as_ref().expect("coleta");
        assert_eq!(coleta.foco, 4, "a seta vai para o 5");
        assert_eq!(coleta.n, 1, "e a face dele entra");
        assert_eq!(coleta.rolagens[0], b'5');
        assert!(!coleta.em_acao());

        /* Dígito fora da grade não mexe no foco nem registra. */
        app.focar_lancamento(8);
        app.registrar_lancamento(8);
        let coleta = app.coleta.as_ref().expect("coleta");
        assert_eq!(coleta.foco, 4, "o 9 não tem face para focar");
        assert_eq!(coleta.n, 1);
    }

    #[test]
    fn a_coleta_fecha_aos_256_lancamentos() {
        let mut c = Coleta::nova(Language::English, Fonte::Dado);
        for _ in 0..LANCAMENTOS {
            assert!(c.registrar(5));
        }
        assert!(c.completa());
        assert_eq!(&c.rolagens[..], &[b'6'; LANCAMENTOS][..]);
        assert!(!c.registrar(5), "depois dos 256 nada entra");
        assert_eq!(c.n, LANCAMENTOS);
    }

    #[test]
    fn cancelar_a_coleta_volta_para_a_fonte_do_mesmo_idioma() {
        let mut app = App::novo();
        app.abrir_idioma();
        app.escolher_idioma(Language::English);
        app.mover_fonte(2);
        app.iniciar_coleta(Fonte::Dado);
        app.registrar_lancamento(3);
        assert_eq!(app.coleta.as_ref().expect("coleta").n, 1);

        app.cancelar_coleta();
        assert!(app.coleta.is_none(), "os lançamentos pendentes caem");
        assert_eq!(app.idioma_escolhido, Some(Language::English));
        assert_eq!(
            app.foco_fonte,
            Fonte::Dado.indice(),
            "o foco fica na fonte escolhida"
        );

        app.voltar_idioma();
        assert!(app.idioma_pendente);
        assert!(app.idioma_escolhido.is_none());
    }

    #[test]
    fn o_campo_vazio_ja_mostra_as_palavras_candidatas() {
        let mut i = Importacao::nova();
        i.atualizar_sugestoes();
        assert!(!i.sugestoes.is_empty(), "a lista aparece sem nada digitado");
        assert!(i.sugestoes.contains(&"abandon"), "palavra do inglês");
        assert!(i.sugestoes.contains(&"abacate"), "palavra do português");

        /* Depois de uma palavra, o campo vazio mostra só o idioma dela. */
        i.palavras[0] = "abacate".to_string();
        i.campo = CampoImportacao::Palavra(1);
        i.atualizar_sugestoes();
        assert_eq!(i.sugestoes.len(), 2048, "a lista inteira do português");
        assert!(
            i.sugestoes
                .iter()
                .all(|p| Language::Portuguese.posicao(p).is_some()),
            "nenhuma sugestão de fora do português"
        );
    }

    #[test]
    fn a_palavra_vazia_ou_incompleta_manda_ao_cancelar() {
        let mut i = Importacao::nova();
        i.avancar();
        assert_eq!(
            i.campo,
            CampoImportacao::BotaoCancelar,
            "vazio vai ao cancelar"
        );

        /* ◄ no cancelar volta à palavra em foco. */
        i.retroceder();
        assert_eq!(i.campo, CampoImportacao::Palavra(0));

        for c in "ab".chars() {
            i.palavras[0].push(c);
        }
        i.atualizar_sugestoes();
        i.avancar();
        assert_eq!(i.campo, CampoImportacao::BotaoCancelar, "prefixo também");

        /* Enter, com a palavra em foco, completa e avança para a próxima. */
        i.retroceder();
        i.aceitar_e_avancar();
        assert_eq!(i.palavras[0], "abandon");
        assert_eq!(i.campo, CampoImportacao::Palavra(1));
    }

    #[test]
    fn o_clique_nao_pula_palavra_vazia_nem_prefixo() {
        let mut app = App::novo();
        app.abrir_importacao();
        let campo = |app: &App| app.importacao.as_ref().expect("aberta").campo;

        app.focar_importacao(CampoImportacao::Palavra(5));
        assert_eq!(campo(&app), CampoImportacao::Palavra(0), "vazio trava");
        app.focar_importacao(CampoImportacao::Passphrase);
        assert_eq!(
            campo(&app),
            CampoImportacao::Palavra(0),
            "a passphrase também fica atrás da palavra"
        );

        app.digitar_importacao('a');
        app.digitar_importacao('b');
        app.focar_importacao(CampoImportacao::Palavra(1));
        assert_eq!(campo(&app), CampoImportacao::Palavra(0), "prefixo trava");

        /* Com a palavra inteira, o clique alcança o campo completo. */
        app.colar_importacao("abandon");
        app.focar_importacao(CampoImportacao::Palavra(0));
        assert_eq!(
            campo(&app),
            CampoImportacao::Palavra(0),
            "campo completo recebe o foco"
        );

        /* O primeiro incompleto (campo 1) é a fronteira: pode ser focado; o 2
        não, nem a passphrase com a lista pela metade. */
        app.focar_importacao(CampoImportacao::Palavra(1));
        assert_eq!(
            campo(&app),
            CampoImportacao::Palavra(1),
            "a fronteira recebe o foco"
        );
        app.focar_importacao(CampoImportacao::Palavra(2));
        assert_eq!(campo(&app), CampoImportacao::Palavra(1), "o 2 fica atrás");
        app.focar_importacao(CampoImportacao::Passphrase);
        assert_eq!(campo(&app), CampoImportacao::Palavra(1), "lista incompleta");
    }

    #[test]
    fn a_passphrase_da_importacao_ignora_caracteres_de_controle() {
        let mut app = App::novo();
        app.abrir_importacao();
        /* A frase inteira abre o campo da passphrase para o clique. */
        app.colar_importacao(&frase_valida());
        app.focar_importacao(CampoImportacao::Passphrase);
        assert_eq!(
            app.importacao.as_ref().expect("aberta").campo,
            CampoImportacao::Passphrase
        );
        fn texto(app: &App) -> String {
            app.importacao.as_ref().expect("aberta").passphrase.clone()
        }

        app.digitar_importacao('\u{85}');
        assert_eq!(texto(&app), "", "o controle não vira passphrase");
        app.digitar_importacao('a');
        assert_eq!(texto(&app), "a", "a tecla comum entra depois do controle");
    }

    #[test]
    fn o_autocompletar_consulta_todas_as_listas_na_primeira_palavra() {
        let mut i = Importacao::nova();
        for c in "ab".chars() {
            i.palavras[0].push(c);
        }
        i.atualizar_sugestoes();
        assert_eq!(i.listas_anteriores(0).len(), TODAS.len());
        assert!(i.sugestoes.contains(&"abandon"), "palavra do inglês");
        assert!(i.sugestoes.contains(&"abacate"), "palavra do português");
    }

    #[test]
    fn o_autocompletar_depois_da_primeira_palavra_fica_no_idioma() {
        let mut i = Importacao::nova();
        i.palavras[0] = "abacate".to_string();
        i.campo = CampoImportacao::Palavra(1);
        for c in "ab".chars() {
            i.palavras[1].push(c);
        }
        i.atualizar_sugestoes();
        assert_eq!(i.listas_anteriores(1), vec![Language::Portuguese]);
        assert!(!i.sugestoes.is_empty());
        assert!(
            i.sugestoes
                .iter()
                .all(|p| Language::Portuguese.posicao(p).is_some()),
            "nenhuma sugestão de fora do português"
        );
        assert!(!i.sugestoes.contains(&"abandon"), "o inglês não entra");
    }

    #[test]
    fn a_palavra_inteira_decide_pela_lista_exata() {
        let mut i = Importacao::nova();
        /* "about" é palavra do inglês; no francês só existe "aboutir". A
        palavra inteira não pode manter o francês como candidato. */
        i.palavras[0] = "about".to_string();
        assert_eq!(i.listas_anteriores(1), vec![Language::English]);
    }

    #[test]
    fn enter_aceita_a_sugestao_e_avanca_sem_perder_a_palavra_inteira() {
        let mut i = Importacao::nova();
        for c in "abacate".chars() {
            i.palavras[0].push(c);
        }
        i.atualizar_sugestoes();
        i.aceitar_e_avancar();
        assert_eq!(i.palavras[0], "abacate", "a palavra inteira não é trocada");
        assert_eq!(i.campo, CampoImportacao::Palavra(1));
    }

    #[test]
    fn colar_a_frase_distribui_as_palavras_nos_campos() {
        let mut app = App::novo();
        app.abrir_importacao();
        let frase = frase_valida();
        app.colar_importacao(&frase);
        let i = app.importacao.as_ref().expect("importação");
        assert!(i.palavras.iter().all(|p| !p.is_empty()));
        assert_eq!(i.palavras[0], "abandon");
        assert_eq!(i.palavras[23], "art");
        assert_eq!(
            i.campo,
            CampoImportacao::Passphrase,
            "a passphrase vem depois do último campo"
        );
    }

    #[test]
    fn colar_prefixos_nao_pula_para_a_passphrase() {
        let mut app = App::novo();
        app.abrir_importacao();
        let frase = std::iter::repeat_n("ab", PALAVRAS)
            .collect::<Vec<_>>()
            .join(" ");
        app.colar_importacao(&frase);
        let i = app.importacao.as_ref().expect("aberta");
        assert_eq!(
            i.campo,
            CampoImportacao::Palavra(0),
            "com prefixo, o foco fica na palavra que falta"
        );
        assert!(i.sugestoes.contains(&"abandon"));
    }

    #[test]
    fn caractere_fora_das_listas_nao_entra_no_campo() {
        let mut app = App::novo();
        app.abrir_importacao();
        app.digitar_importacao('a');
        app.digitar_importacao('1');
        let i = app.importacao.as_ref().expect("importação");
        assert_eq!(i.palavras[0], "a", "o dígito não entra");

        app.digitar_importacao('b');
        let i = app.importacao.as_ref().expect("importação");
        assert_eq!(i.palavras[0], "ab");
    }

    #[test]
    fn maiuscula_entra_na_forma_minuscula_da_lista() {
        let mut app = App::novo();
        app.abrir_importacao();
        for c in "ABACATE".chars() {
            app.digitar_importacao(c);
        }
        let i = app.importacao.as_ref().expect("importação");
        assert_eq!(i.palavras[0], "abacate");
    }

    #[test]
    fn o_campo_so_aceita_caracteres_do_idioma_identificado() {
        let mut app = App::novo();
        app.abrir_importacao();
        app.colar_importacao("abacate");
        assert_eq!(
            app.importacao.as_ref().expect("importação").campo,
            CampoImportacao::Palavra(1)
        );

        /* "k" e "w" não abrem palavra nenhuma do português. */
        app.digitar_importacao('k');
        let i = app.importacao.as_ref().expect("importação");
        assert!(i.palavras[1].is_empty(), "k não existe na lista portuguesa");

        /* "x" abre xadrez, xarope, ... */
        app.digitar_importacao('x');
        assert_eq!(
            app.importacao.as_ref().expect("importação").palavras[1],
            "x"
        );
    }

    #[test]
    fn as_setas_alcancam_as_opcoes_do_menu() {
        let mut app = App::novo();
        app.abrir_importacao();
        let campo = |app: &App| app.importacao.as_ref().expect("aberta").campo;

        /* Frase completa: no fim das sugestões da 24ª, ↓ entra nas opções
        do menu, na ordem passphrase → importar → cancelar. */
        app.colar_importacao(&frase_valida());
        {
            let i = app.importacao.as_mut().expect("aberta");
            i.campo = CampoImportacao::Palavra(23);
            i.atualizar_sugestoes();
            i.destaque = i.sugestoes.len() - 1;
        }
        app.seguinte_importacao();
        assert_eq!(campo(&app), CampoImportacao::Passphrase);
        app.seguinte_importacao();
        assert_eq!(campo(&app), CampoImportacao::BotaoImportar);
        app.seguinte_importacao();
        assert_eq!(campo(&app), CampoImportacao::BotaoCancelar);
        app.seguinte_importacao();
        assert_eq!(campo(&app), CampoImportacao::BotaoCancelar, "fim da lista");

        /* ↑ faz o caminho inverso. */
        app.anterior_importacao();
        assert_eq!(campo(&app), CampoImportacao::BotaoImportar);
        app.anterior_importacao();
        assert_eq!(campo(&app), CampoImportacao::Passphrase);

        /* A passphrase entra na sequência das setas como a 25ª palavra:
        ◄/► andam por ela e pelas opções na ordem inversa de ↓/↑. */
        app.retroceder_importacao();
        assert_eq!(campo(&app), CampoImportacao::Palavra(23), "◄ da 25ª à 24ª");
        app.avancar_importacao();
        assert_eq!(
            campo(&app),
            CampoImportacao::Passphrase,
            "► da 24ª desce à passphrase"
        );
        app.avancar_importacao();
        assert_eq!(
            campo(&app),
            CampoImportacao::BotaoImportar,
            "► depois da passphrase, no menu"
        );
        app.avancar_importacao();
        assert_eq!(campo(&app), CampoImportacao::BotaoCancelar);
        app.avancar_importacao();
        assert_eq!(
            campo(&app),
            CampoImportacao::Passphrase,
            "► depois do cancelar volta à sequência"
        );
        app.retroceder_importacao();
        assert_eq!(campo(&app), CampoImportacao::Palavra(23), "◄ da 25ª à 24ª");
        app.avancar_importacao();
        app.avancar_importacao();
        assert_eq!(campo(&app), CampoImportacao::BotaoImportar, "► no menu");
        app.retroceder_importacao();
        assert_eq!(campo(&app), CampoImportacao::Passphrase, "◄ no menu");
        app.retroceder_importacao();
        assert_eq!(campo(&app), CampoImportacao::Palavra(23));
    }

    #[test]
    fn enter_em_campo_vazio_escolhe_a_palavra_em_destaque() {
        /* Campo vazio tem sugestões (as dez listas): Enter grava a palavra
        marcada e avança. O espaço continua apenas avançando, sem escolher
        palavra que o operador não apertou. */
        let mut app = App::novo();
        app.abrir_importacao();
        let campo = |app: &App| app.importacao.as_ref().expect("aberta").campo;
        let primeira = |app: &App| app.importacao.as_ref().expect("aberta").palavras[0].clone();

        app.enter_importacao();
        assert_eq!(primeira(&app), "abandon", "Enter grava a marcada");
        assert_eq!(campo(&app), CampoImportacao::Palavra(1), "e avança");

        /* A palavra escolhida é a que está em destaque, não sempre a primeira. */
        app.cancelar_importacao();
        app.abrir_importacao();
        app.seguinte_importacao();
        let marcada = app.importacao.as_ref().expect("aberta").sugestoes[1];
        app.enter_importacao();
        assert_eq!(
            app.importacao.as_ref().expect("aberta").palavras[0],
            marcada,
            "a sugestão em destaque é a escolhida"
        );

        app.cancelar_importacao();
        app.abrir_importacao();
        app.digitar_importacao(' ');
        assert_eq!(primeira(&app), "", "espaço no campo vazio não grava");
        assert_eq!(campo(&app), CampoImportacao::BotaoCancelar, "só avança");

        /* Com prefixo digitado, Enter continua aceitando a sugestão. */
        app.cancelar_importacao();
        app.abrir_importacao();
        for c in "aband".chars() {
            app.digitar_importacao(c);
        }
        app.enter_importacao();
        assert_eq!(
            app.importacao.as_ref().expect("aberta").palavras[0],
            "abandon",
            "o prefixo vira a palavra da lista"
        );
    }

    #[test]
    fn depois_de_colar_a_frase_as_setas_voltam_a_ultima_palavra() {
        let mut app = App::novo();
        app.abrir_importacao();
        let campo = |app: &App| app.importacao.as_ref().expect("aberta").campo;

        app.colar_importacao(&frase_valida());
        assert_eq!(campo(&app), CampoImportacao::Passphrase);
        app.retroceder_importacao();
        assert_eq!(
            campo(&app),
            CampoImportacao::Palavra(PALAVRAS - 1),
            "◄ da passphrase volta à 24ª, não à primeira"
        );
    }

    #[test]
    fn o_voltar_do_primeiro_campo_vai_ao_cancelar() {
        let mut app = App::novo();
        app.abrir_importacao();
        let campo = |app: &App| app.importacao.as_ref().expect("aberta").campo;

        /* ↑ no topo das sugestões fica; ◄ na primeira palavra vai ao cancelar. */
        app.anterior_importacao();
        assert_eq!(campo(&app), CampoImportacao::Palavra(0), "↑ fica");
        app.retroceder_importacao();
        assert_eq!(campo(&app), CampoImportacao::BotaoCancelar, "← vai");
    }

    #[test]
    fn as_setas_separam_sugestoes_de_palavras_e_opcoes() {
        let mut app = App::novo();
        app.abrir_importacao();
        let campo = |app: &App| app.importacao.as_ref().expect("aberta").campo;
        let destaque = |app: &App| app.importacao.as_ref().expect("aberta").destaque;

        /* Campo vazio: ↓/↑ percorrem as sugestões, sem sair do campo. */
        app.seguinte_importacao();
        assert_eq!(campo(&app), CampoImportacao::Palavra(0), "↓ fica na lista");
        assert_eq!(destaque(&app), 1);
        app.anterior_importacao();
        assert_eq!(destaque(&app), 0);
        app.anterior_importacao();
        assert_eq!(destaque(&app), 0, "no topo, fica");

        /* ► na palavra vazia vai ao cancelar; ◄ nas opções volta a ela. */
        app.avancar_importacao();
        assert_eq!(campo(&app), CampoImportacao::BotaoCancelar);
        app.retroceder_importacao();
        assert_eq!(campo(&app), CampoImportacao::Palavra(0));

        /* ► no cancelar fecha o ciclo voltando à fronteira (o campo em que a
        digitação continua), como ◄ volta ao cancelar na primeira palavra. */
        app.avancar_importacao();
        assert_eq!(campo(&app), CampoImportacao::BotaoCancelar);
        app.avancar_importacao();
        assert_eq!(
            campo(&app),
            CampoImportacao::Palavra(0),
            "► no fim da sequência dá a volta"
        );

        /* ◄ na primeira palavra vai ao cancelar; e de lá volta. */
        app.retroceder_importacao();
        assert_eq!(campo(&app), CampoImportacao::BotaoCancelar);
        app.retroceder_importacao();
        assert_eq!(campo(&app), CampoImportacao::Palavra(0));

        /* Prefixo: ↓ continua na lista; ► sai ao cancelar; ◄ não sai. */
        app.digitar_importacao('a');
        app.digitar_importacao('b');
        app.seguinte_importacao();
        assert_eq!(campo(&app), CampoImportacao::Palavra(0));
        assert_eq!(destaque(&app), 1);
        app.retroceder_importacao();
        assert_eq!(campo(&app), CampoImportacao::Palavra(0), "prefixo não sai");
        app.avancar_importacao();
        assert_eq!(campo(&app), CampoImportacao::BotaoCancelar);
        app.enter_importacao();
        assert!(app.importacao.is_none(), "o cancelar aciona");

        /* Palavra preenchida: ► anda entre as palavras. */
        let mut app = App::novo();
        app.abrir_importacao();
        for c in "abandon".chars() {
            app.digitar_importacao(c);
        }
        app.avancar_importacao();
        assert_eq!(campo(&app), CampoImportacao::Palavra(1));
        app.retroceder_importacao();
        assert_eq!(campo(&app), CampoImportacao::Palavra(0));

        /* No fim das sugestões da palavra preenchida, ↓ desce ao cancelar
        (as 24 ainda não estão completas). */
        {
            let i = app.importacao.as_mut().expect("aberta");
            i.destaque = i.sugestoes.len() - 1;
        }
        app.seguinte_importacao();
        assert_eq!(campo(&app), CampoImportacao::BotaoCancelar);
        app.retroceder_importacao();
        assert_eq!(campo(&app), CampoImportacao::Palavra(0));

        /* ◄ na primeira palavra já preenchida também vai ao cancelar. */
        app.retroceder_importacao();
        assert_eq!(campo(&app), CampoImportacao::BotaoCancelar);
    }

    #[test]
    fn a_passphrase_so_entra_com_a_lista_completa() {
        let mut app = App::novo();
        app.abrir_importacao();
        let campo = |app: &App| app.importacao.as_ref().expect("aberta").campo;
        let fim = |app: &mut App| {
            let i = app.importacao.as_mut().expect("aberta");
            i.destaque = i.sugestoes.len() - 1;
        };
        let frase = frase_valida();
        let vinte_tres = frase
            .split_whitespace()
            .take(23)
            .collect::<Vec<_>>()
            .join(" ");

        app.colar_importacao(&vinte_tres);
        assert_eq!(campo(&app), CampoImportacao::Palavra(23));
        /* 24ª vazia: ↓ no fim da lista fica; ► sai para o cancelar. */
        fim(&mut app);
        app.seguinte_importacao();
        assert_eq!(
            campo(&app),
            CampoImportacao::Palavra(23),
            "lista incompleta: ↓ fica"
        );
        app.avancar_importacao();
        assert_eq!(campo(&app), CampoImportacao::BotaoCancelar);
        app.focar_importacao(CampoImportacao::Passphrase);
        assert_eq!(
            campo(&app),
            CampoImportacao::BotaoCancelar,
            "nem o clique entra"
        );

        /* Com a 24ª preenchida, ↓ no fim da lista desce à passphrase. */
        app.retroceder_importacao();
        assert_eq!(campo(&app), CampoImportacao::Palavra(23));
        let ultima = frase.split_whitespace().nth(23).expect("24ª palavra");
        for c in ultima.chars() {
            app.digitar_importacao(c);
        }
        fim(&mut app);
        app.seguinte_importacao();
        assert_eq!(campo(&app), CampoImportacao::Passphrase);
    }

    #[test]
    fn a_passphrase_e_a_25a_palavra_mesmo_sem_o_importar() {
        /* Lista completa (as 24 conhecidas) mas com checksum inválido: a
        passphrase é alcançável, o importar não. ► nela vai direto ao
        cancelar, sem pular a sequência. */
        let mut app = App::novo();
        app.abrir_importacao();
        let campo = |app: &App| app.importacao.as_ref().expect("aberta").campo;

        let sem_checksum = std::iter::repeat_n("abandon", 24)
            .collect::<Vec<_>>()
            .join(" ");
        app.colar_importacao(&sem_checksum);
        assert_eq!(campo(&app), CampoImportacao::Passphrase);
        assert!(!app.importacao.as_ref().expect("aberta").pode_importar());

        app.avancar_importacao();
        assert_eq!(campo(&app), CampoImportacao::BotaoCancelar);
        /* Sem o importar, ◄ no cancelar volta à 1ª palavra (o limite da
        esquerda), não à passphrase. */
        app.retroceder_importacao();
        assert_eq!(
            campo(&app),
            CampoImportacao::Palavra(0),
            "◄ volta ao limite esquerdo"
        );
        app.retroceder_importacao();
        assert_eq!(
            campo(&app),
            CampoImportacao::BotaoCancelar,
            "e fecha o ciclo"
        );

        /* ► no cancelar volta ao campo que falta; com as 24 inteiras, a
        passphrase, e dela (importar inativo) de novo ao cancelar. */
        app.avancar_importacao();
        assert_eq!(
            campo(&app),
            CampoImportacao::Passphrase,
            "as 24 estão inteiras: o ► volta à passphrase"
        );
        app.avancar_importacao();
        assert_eq!(
            campo(&app),
            CampoImportacao::BotaoCancelar,
            "sem importar, ► para no cancelar"
        );
    }

    #[test]
    fn o_importar_inativo_nao_confirma_e_o_ativo_deriva() {
        let mut app = App::novo();
        app.abrir_importacao();

        app.importacao.as_mut().expect("aberta").campo = CampoImportacao::BotaoImportar;
        app.enter_importacao();
        assert!(app.importacao.is_some(), "inativo não importa");
        assert!(app.chave.is_none());

        app.abrir_importacao();
        app.colar_importacao(&frase_valida());
        assert!(app.importacao.as_ref().expect("aberta").pode_importar());
        app.focar_importacao(CampoImportacao::BotaoImportar);
        app.enter_importacao();
        assert!(app.importacao.is_none(), "com 24 palavras válidas, importa");
        assert!(app.chave.is_some());

        app.abrir_importacao();
        app.importacao.as_mut().expect("aberta").campo = CampoImportacao::BotaoCancelar;
        app.enter_importacao();
        assert!(app.importacao.is_none(), "cancelar fecha a tela");
    }

    #[test]
    fn o_importar_so_fica_ativo_com_24_palavras_validas() {
        let mut app = App::novo();
        app.abrir_importacao();
        assert!(!app.importacao.as_ref().expect("aberta").pode_importar());

        /* 23 palavras válidas ainda não bastam. */
        let vinte_tres = std::iter::repeat_n("abandon", 23)
            .collect::<Vec<_>>()
            .join(" ");
        app.colar_importacao(&vinte_tres);
        assert!(!app.importacao.as_ref().expect("aberta").pode_importar());

        /* 24 palavras conhecidas, mas com checksum inválido. */
        app.abrir_importacao();
        let sem_checksum = std::iter::repeat_n("abandon", 24)
            .collect::<Vec<_>>()
            .join(" ");
        app.colar_importacao(&sem_checksum);
        assert!(!app.importacao.as_ref().expect("aberta").pode_importar());

        /* O mnemônico completo e válido libera o botão. */
        app.abrir_importacao();
        app.colar_importacao(&frase_valida());
        assert!(app.importacao.as_ref().expect("aberta").pode_importar());
    }

    #[test]
    fn o_importar_espera_o_enter_confirmar_a_ultima_palavra() {
        let mut app = App::novo();
        app.abrir_importacao();
        let campo = |app: &App| app.importacao.as_ref().expect("aberta").campo;

        let frase = frase_valida();
        let palavras: Vec<&str> = frase.split_whitespace().collect();
        let vinte_tres = palavras[..PALAVRAS - 1].join(" ");
        app.colar_importacao(&vinte_tres);
        assert_eq!(campo(&app), CampoImportacao::Palavra(PALAVRAS - 1));

        /* Terminar de digitar a 24ª palavra não libera o botão: falta o
        Enter de confirmação. */
        for c in palavras[PALAVRAS - 1].chars() {
            app.digitar_importacao(c);
        }
        let imp = app.importacao.as_ref().expect("aberta");
        assert_eq!(imp.palavras[PALAVRAS - 1], palavras[PALAVRAS - 1]);
        assert!(
            !imp.pode_importar(),
            "a última palavra ainda não foi confirmada"
        );

        app.enter_importacao();
        assert_eq!(campo(&app), CampoImportacao::Passphrase);
        assert!(app.importacao.as_ref().expect("aberta").pode_importar());

        /* Editar a última palavra volta a exigir confirmação. */
        app.focar_importacao(CampoImportacao::Palavra(PALAVRAS - 1));
        app.apagar_importacao();
        app.digitar_importacao('t');
        assert!(!app.importacao.as_ref().expect("aberta").pode_importar());
    }

    #[test]
    fn digitar_as_24_palavras_com_setas_e_enter_na_passphrase_importa() {
        /* Nenhum campo é confirmado com Enter no meio do caminho: as setas
        que saem de cada palavra inteira já a confirmam. */
        let mut app = App::novo();
        app.abrir_importacao();
        let frase = frase_valida();
        for (i, palavra) in frase.split_whitespace().enumerate() {
            for c in palavra.chars() {
                app.digitar_importacao(c);
            }
            app.avancar_importacao();
            let esperado = if i + 1 < PALAVRAS {
                CampoImportacao::Palavra(i + 1)
            } else {
                CampoImportacao::Passphrase
            };
            assert_eq!(
                app.importacao.as_ref().expect("aberta").campo,
                esperado,
                "depois de {} palavras",
                i + 1
            );
        }
        assert!(app.importacao.as_ref().expect("aberta").pode_importar());
        app.enter_importacao();
        assert!(app.chave.is_some(), "o Enter na passphrase importa");
    }

    #[test]
    fn clicar_na_passphrase_confirma_a_ultima_palavra_digitada() {
        let mut app = App::novo();
        app.abrir_importacao();
        let frase = frase_valida();
        let palavras: Vec<&str> = frase.split_whitespace().collect();
        app.colar_importacao(&palavras[..PALAVRAS - 1].join(" "));
        for c in palavras[PALAVRAS - 1].chars() {
            app.digitar_importacao(c);
        }
        assert!(!app.importacao.as_ref().expect("aberta").pode_importar());

        app.focar_importacao(CampoImportacao::Passphrase);
        let imp = app.importacao.as_ref().expect("aberta");
        assert_eq!(imp.campo, CampoImportacao::Passphrase);
        assert!(
            imp.pode_importar(),
            "sair da palavra pelo clique a confirma"
        );
    }

    #[test]
    fn editar_palavra_anterior_e_sair_com_seta_reativa_importar() {
        let mut app = App::novo();
        app.abrir_importacao();
        app.colar_importacao(&frase_valida());
        app.focar_importacao(CampoImportacao::Palavra(PALAVRAS - 2));
        app.apagar_importacao();
        assert!(!app.importacao.as_ref().expect("aberta").pode_importar());
        app.digitar_importacao('n');
        assert!(!app.importacao.as_ref().expect("aberta").pode_importar());

        app.avancar_importacao();
        assert_eq!(
            app.importacao.as_ref().expect("aberta").campo,
            CampoImportacao::Palavra(PALAVRAS - 1)
        );
        app.avancar_importacao();
        let imp = app.importacao.as_ref().expect("aberta");
        assert_eq!(imp.campo, CampoImportacao::Passphrase);
        assert!(imp.pode_importar());
        assert!(imp.importar_ativo(), "o botão volta a ficar ativo");
    }

    #[test]
    fn as_23_palavras_de_listas_diferentes_nao_pedem_para_completar() {
        let mut app = App::novo();
        app.abrir_importacao();
        {
            let i = app.importacao.as_mut().expect("aberta");
            for p in i.palavras.iter_mut().take(PALAVRAS - 2) {
                *p = "abandon".to_string();
            }
            i.palavras[PALAVRAS - 2] = "abacate".to_string();
            i.campo = CampoImportacao::Palavra(PALAVRAS - 1);
            i.atualizar_sugestoes();
        }
        let imp = app.importacao.as_ref().expect("aberta");
        assert!(imp.sugestoes.is_empty());
        assert!(imp.fechamento_pendente());
        assert!(imp.fechamento_sem_lista_comum());
    }

    #[test]
    fn as_sugestoes_da_24a_palavra_so_trazem_checksums_validos() {
        let mut app = App::novo();
        app.abrir_importacao();
        let frase = frase_valida();
        let palavras: Vec<&str> = frase.split_whitespace().collect();
        let vinte_tres = palavras[..PALAVRAS - 1].join(" ");
        app.colar_importacao(&vinte_tres);

        {
            let imp = app.importacao.as_ref().expect("aberta");
            assert_eq!(imp.campo, CampoImportacao::Palavra(PALAVRAS - 1));
            assert!(!imp.fechamento_pendente());
            let langs = imp.listas_anteriores(PALAVRAS - 1);
            assert!(!langs.is_empty());
            assert!(
                imp.sugestoes.len() <= langs.len() * 8,
                "no máximo oito opções válidas por idioma candidato"
            );
            assert!(imp.sugestoes.len() >= 8);
            assert!(imp.sugestoes.contains(&palavras[PALAVRAS - 1]));
            for ultima in &imp.sugestoes {
                let completa = format!("{vinte_tres} {ultima}");
                assert!(
                    langs.iter().any(|lang| bip39::validar(&completa, *lang)),
                    "sugestão sem checksum válido: {ultima}"
                );
            }
        }

        /* O prefixo digitado estreita as opções válidas. */
        app.digitar_importacao('a');
        app.digitar_importacao('r');
        let imp = app.importacao.as_ref().expect("aberta");
        assert!(imp.sugestoes.contains(&"art"));
        assert!(imp.sugestoes.iter().all(|p| p.starts_with("ar")));
        assert!(!imp.fechamento_pendente());
    }

    #[test]
    fn a_24a_palavra_fica_pendente_enquanto_as_23_anteriores_faltam() {
        let mut app = App::novo();
        app.abrir_importacao();
        let frase = frase_valida();
        let mut palavras: Vec<&str> = frase.split_whitespace().collect();
        /* A 23ª fica só com prefixo: o checksum não pode ser fechado. */
        palavras[PALAVRAS - 2] = "ar";
        app.colar_importacao(&palavras[..PALAVRAS - 1].join(" "));
        let imp = app.importacao.as_ref().expect("aberta");
        assert_eq!(imp.campo, CampoImportacao::Palavra(PALAVRAS - 1));
        assert!(imp.fechamento_pendente());
        assert!(imp.sugestoes.is_empty());
    }

    #[test]
    fn o_importar_fica_inativo_com_o_foco_na_lista_de_palavras() {
        let mut app = App::novo();
        app.abrir_importacao();
        app.colar_importacao(&frase_valida());

        let ativo = |app: &App| app.importacao.as_ref().expect("aberta").importar_ativo();
        assert!(ativo(&app), "foco na passphrase");
        for campo in [
            CampoImportacao::BotaoImportar,
            CampoImportacao::BotaoCancelar,
            CampoImportacao::Passphrase,
        ] {
            app.focar_importacao(campo);
            assert!(ativo(&app), "foco em {campo:?}");
        }
        for campo in [
            CampoImportacao::Palavra(0),
            CampoImportacao::Palavra(PALAVRAS - 1),
        ] {
            app.focar_importacao(campo);
            assert!(!ativo(&app), "foco na lista em {campo:?}");
            assert!(app.importacao.as_ref().expect("aberta").pode_importar());
        }
    }

    #[test]
    fn o_importar_aceita_palavras_em_maiuscula() {
        // `pode_importar` normaliza como o resto do formulário: quem digitou
        // (ou colou) em caixa alta vê a sugestão certa e libera o botão.
        let mut importacao = Importacao::nova();
        importacao.palavras = std::array::from_fn(|n| {
            if n == PALAVRAS - 1 {
                "ART".to_string()
            } else {
                "ABANDON".to_string()
            }
        });
        importacao.confirmadas = [true; PALAVRAS];
        assert!(importacao.pode_importar());
    }

    #[test]
    fn colar_com_palavra_recusada_nao_altera_nada() {
        let mut app = App::novo();
        app.abrir_importacao();
        app.colar_importacao("abandon 1234 art");
        let i = app.importacao.as_ref().expect("importação");
        assert!(i.palavras.iter().all(|p| p.is_empty()), "nada foi inserido");
        assert_eq!(i.campo, CampoImportacao::Palavra(0));
    }

    #[test]
    fn o_atalho_3_abre_a_lista_ja_com_o_foco_nela() {
        let mut app = App::novo();
        app.com_chave_de_teste();
        app.ir_para(Aba::Assinar);
        assert_eq!(app.aba, Aba::Assinar);
        assert!(app.seletor.is_some(), "a lista aparece junto com a aba");
        assert!(!app.foco_na_lista(), "ir_para mantém o foco no menu");

        /* O atalho 3 entra direto na lista; Esc devolve o foco ao menu sem
        fechar a lista, e 3 refoca a lista. */
        app.ir_para_assinar();
        assert!(app.foco_na_lista(), "3 entra direto na lista");
        app.sair_da_lista();
        assert!(!app.foco_na_lista());
        assert!(
            app.seletor.is_some(),
            "sem revisão por baixo, a lista fica à vista"
        );
        app.ir_para_assinar();
        assert!(app.foco_na_lista(), "3 volta a focar a lista");

        /* Trocar de aba larga o foco da lista; 3 reabre já com foco. */
        app.ir_para(Aba::Chave);
        assert!(!app.foco_na_lista());
        app.ir_para_assinar();
        assert!(app.seletor.is_some());
        assert!(app.foco_na_lista());
    }

    #[test]
    fn sem_chave_a_aba_assinar_nao_abre_a_lista() {
        let mut app = App::novo();
        app.ir_para(Aba::Assinar);
        assert_eq!(app.aba, Aba::Assinar);
        assert!(app.seletor.is_none(), "sem chave não há o que escolher");
        assert!(!app.foco_na_lista());
    }

    #[test]
    fn a_janela_da_lista_segue_o_cursor_sem_escrever_no_app() {
        let mut app = App::novo();
        app.seletor = Some(Seletor {
            dir: PathBuf::from("."),
            entradas: (0..10)
                .map(|i| EntradaArquivo {
                    nome: format!("f{i}"),
                    caminho: PathBuf::from(format!("f{i}")),
                    dir: false,
                })
                .collect(),
            cursor: 7,
            erro: None,
            em_foco: false,
        });

        /* Sem foco, o cursor não mexe na janela. */
        app.rolagem.set(0);
        assert_eq!(app.janela_da_lista(3), (0, 3));
        assert_eq!(app.rolagem.get(), 0, "a janela não escreve no App");

        /* Com foco, o cursor fora da janela puxa o início. */
        app.entrar_na_lista();
        assert_eq!(app.janela_da_lista(3), (5, 3));
        assert_eq!(app.rolagem.get(), 0, "a janela não escreve no App");
    }

    #[test]
    fn a_lista_vazia_nao_foca_o_voltar_com_seta_para_cima() {
        let mut app = App::novo();
        app.seletor = Some(Seletor {
            dir: PathBuf::from("."),
            entradas: Vec::new(),
            cursor: 0,
            erro: None,
            em_foco: false,
        });
        app.entrar_na_lista();

        app.mover_seletor(-1);
        assert!(
            !app.lista_no_voltar(),
            "▲ na lista vazia não pula ao voltar"
        );
        app.mover_seletor(1);
        assert!(app.lista_no_voltar(), "▼ na lista vazia alcança o voltar");
    }

    #[test]
    fn ir_para_a_aba_atual_preserva_a_lista_e_a_rolagem() {
        let mut app = App::novo();
        app.com_chave_de_teste();
        app.ir_para(Aba::Assinar);
        app.seletor = Some(Seletor {
            dir: PathBuf::from("."),
            entradas: (0..10)
                .map(|i| EntradaArquivo {
                    nome: format!("f{i}"),
                    caminho: PathBuf::from(format!("f{i}")),
                    dir: false,
                })
                .collect(),
            cursor: 4,
            erro: None,
            em_foco: false,
        });
        app.entrar_na_lista();
        app.rolagem.set(3);

        app.ir_para(Aba::Assinar);
        assert!(app.foco_na_lista(), "o foco permanece na lista");
        assert_eq!(app.rolagem.get(), 3, "a rolagem não volta ao topo");
        assert_eq!(app.seletor.as_ref().expect("seletor").cursor, 4);
    }
}
