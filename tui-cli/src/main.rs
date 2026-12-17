//! Assinador offline — entropia, BIP39, BIP32 e as quatro contas, com um
//! menu de terminal que abre em quatro opções (gerar / restaurar / sobre /
//! sair) e, depois da escolha, navega entre Chave e Assinar.
//!
//! `Assinar` lê e assina PSBT v0. O caminho de geração de chave é conferido
//! contra os vetores oficiais dos BIPs 39/49/84/86 (`cargo test --locked`) e
//! contra o Cofre (`npm run check:tui`).

use cofre_tui::app::{Aba, App, Coleta, Contexto, Fonte};
use cofre_tui::nucleo::bip39::{self, Idioma};
use cofre_tui::nucleo::contas;
use cofre_tui::nucleo::entropia;
use cofre_tui::nucleo::segredo::Segredo;
use cofre_tui::tela::{Buffer, Frame, Position, Rect};
use cofre_tui::term::{self, Botao, Decodificador, Evento, Modificadores, Tecla};
use cofre_tui::ui::{self, Acao};
use std::io::{self, BufRead, Write};

const USO: &str = "\
cofre-tui — assinador offline (menu)

USO
  cofre-tui [menu]                                   (sem argumento abre o menu)
  cofre-tui gerar   [--idioma <nome>] [--entropia <256 bits>] [--hex <64 hex>] [--json]
  cofre-tui derivar [--json]                         (frase e passphrase da entrada padrão)
  cofre-tui ajuda

A passphrase do keygen vem da variável COFRE_PASSPHRASE; `--passphrase <p>`
existe só para o teste de paridade, porque argv é público (`ps`, histórico do
shell). No menu, a passphrase é pedida na janela que vem depois da entropia.

Menu: na abertura, Gerar, Restaurar, Sobre e Sair, centralizados.
  - Gerar: escolha da lista BIP39 (as dez oficiais, com `1`–`9` e `0`,
    setas e Enter ou clique; Esc volta) e depois a fonte de entropia: automático (CSPRNG do
    sistema), moeda (cara/coroa, 256 lançamentos) ou dado (faces 1–6, 256
    lançamentos; os dígitos viram uma sequência ASCII contínua e o SHA-256
    dela é a entropia de 256 bits). Na coleta, as setas percorrem a grade
    (◄ ► trocam de coluna no dado), `backspace` desfaz o último lançamento
    (`DESFAZER`, inativo enquanto não há lançamento) e Esc cancela a coleta,
    devolvendo à fonte. Com a frase pronta,
    a janela da passphrase (opcional)
    vem antes da tela Chave: Enter ou `criar` geram a chave, Esc volta à
    fonte.
  - Restaurar: importação das 24 palavras, um campo por palavra em três
    colunas, com autocompletar pela lista (ou listas) em que as palavras
    anteriores cabem. Com o mnemônico válido e as palavras confirmadas ao
    sair do campo (Enter, espaço, setas, clique fora ou colagem), o botão
    `importar` fica ativo; Enter nele (ou na passphrase) confirma a
    importação.
  - Sobre: explica o que é a ferramenta.
Depois da escolha, a coluna traz Chave, Assinar e Sair: ↑ ↓, Tab, 1 2 3,
clique; Enter aciona o item em foco (as setas alcançam o sair), e Esc sai.
Em qualquer tela, `PgUp`/`PgDn`, as setas ▲/▼ e a roda do mouse rolam o
conteúdo que passa da janela; na tela Chave ficam à vista a frase, a
entropia, as privadas e as públicas.
Na tela Assinar, a lista de arquivos da pasta atual abre junto com a aba e
já recebe o foco (`2` ou o clique na aba); `Esc` e `Tab` devolvem o foco ao
menu sem fechar a lista, e as setas ◄/► não entram nem saem dela. Com a lista
em foco, `1`, `2` e `3` ficam desativados; no menu Assinar (lista sem foco),
`Esc` encerra a sessão como nas telas Chave e Sair. Na lista, ↑/↓ também
alcançam o `voltar` no fim; na revisão, ↑/↓/Tab percorrem `assinar` e `cancelar` e `Enter`
aciona o botão em foco. O PSBT assinado é gravado na mesma pasta, com
`assinado-` no nome.
Nada é gravado no sistema: a sessão é amnésica.

Em `derivar`, a entrada padrão tem duas linhas: a frase de 24 palavras e, na
segunda, a passphrase (vazia quando não houver). Nada de frase por argv.

Idiomas: english, spanish, french, italian, czech, portuguese, japanese,
korean, chinese-simplified, chinese-traditional.
";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let codigo = match args.first().map(String::as_str) {
        None => menu(),
        Some("menu") => menu(),
        Some("gerar") => gerar(&args[1..]),
        Some("derivar") => derivar(&args[1..]),
        Some("ajuda") | Some("--help") | Some("-h") => {
            print!("{USO}");
            0
        }
        Some(outro) => {
            eprintln!("erro: subcomando desconhecido: {outro}\n");
            eprint!("{USO}");
            2
        }
    };
    std::process::exit(codigo);
}

/* ------------------------------------------------------------------- menu */

fn menu() -> i32 {
    /* Sem tty não há como desenhar. Em vez de pânico no meio da abertura, um
    recado e o caminho de quem só quer a linha de comando. */
    let Some(mut sessao) = term::Sessao::entrar() else {
        eprintln!("erro: o menu precisa de um terminal interativo");
        eprintln!("sem terminal, use: cofre-tui gerar | derivar | ajuda");
        return 2;
    };
    let resultado = laco(&mut sessao);
    drop(sessao);
    match resultado {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("erro: {e}");
            1
        }
    }
}

fn laco(sessao: &mut term::Sessao) -> io::Result<()> {
    let mut estado = App::novo();
    let mut decodificador = Decodificador::novo();
    /* O tamanho do último quadro e o mapa de alvos que o clique usa. Guardar
    os dois fora do desenho deixa o quadro ser montado só quando precisa: o
    laço acorda no `poll` de `Sessao::ler` (a cada `ESPERA_MS`) e confere o
    tamanho da janela — sem isso, o redimensionamento só apareceria no próximo
    evento de teclado ou mouse. */
    let mut desenhado: Option<(u16, u16)> = None;
    let mut mapa = ui::Mapa::default();
    let mut precisa = true;

    loop {
        let tamanho = sessao.tamanho();
        if precisa || desenhado != Some(tamanho) {
            let (largura, altura) = tamanho;
            let mut quadro = Buffer::novo(Rect::new(0, 0, largura, altura));
            mapa = {
                let mut moldura = Frame::sobre(&mut quadro);
                ui::desenhar(&mut moldura, &estado)
            };
            sessao.desenhar(&quadro);
            desenhado = Some(tamanho);
            precisa = false;
        }

        let bytes = sessao.ler();
        if bytes.is_empty() {
            continue;
        }
        precisa = true;
        for evento in decodificador.decodificar(&bytes) {
            match evento {
                Evento::Tecla(tecla, mods) => {
                    if teclado(&mut estado, tecla, mods) {
                        return Ok(());
                    }
                    if estado.sair {
                        return Ok(());
                    }
                }
                /* A roda anda de linha em linha; o movimento do ponteiro só
                guarda a posição, e o próximo desenho acende o alvo sob o mouse
                (VG-EFE-08). */
                Evento::Mouse {
                    botao,
                    coluna,
                    linha,
                    ..
                } => match botao {
                    Botao::Movimento => {
                        if estado.ponteiro != Some((coluna, linha)) {
                            estado.ponteiro = Some((coluna, linha));
                        }
                    }
                    Botao::RodarCima => estado.rolar(-1),
                    Botao::RodarBaixo => estado.rolar(1),
                    Botao::Esquerdo => {
                        estado.ponteiro = Some((coluna, linha));
                        let pos = Position::new(coluna, linha);
                        if let Some(aba) = mapa.aba_em(pos) {
                            if aba == Aba::Assinar {
                                estado.ir_para_assinar();
                            } else {
                                estado.ir_para(aba);
                            }
                        } else if let Some(acao) = mapa.acao_em(pos) {
                            executar(&mut estado, acao);
                            if estado.sair {
                                return Ok(());
                            }
                        }
                    }
                    _ => {}
                },
                /* Colar a frase inteira é o caminho natural para restaurar uma
                carteira; as palavras entram a partir do campo em foco. */
                Evento::Colar(texto) => {
                    estado.colar_importacao(&texto);
                    estado.colar_passfrase(&texto);
                }
                _ => {}
            }
        }
    }
}

/// Devolve `true` quando o laço deve terminar.
fn teclado(estado: &mut App, codigo: Tecla, mods: Modificadores) -> bool {
    /* Importação: o teclado é do formulário; Enter aceita a sugestão e
    avança (confirma na passphrase e no botão `importar`), Esc volta. Não há
    atalho de letra ou dígito para confirmar a importação. */
    if estado.importacao.is_some() {
        match codigo {
            Tecla::Esc => estado.cancelar_importacao(),
            Tecla::Enter => estado.enter_importacao(),
            Tecla::Tab | Tecla::Baixo => estado.seguinte_importacao(),
            Tecla::BackTab | Tecla::Cima => estado.anterior_importacao(),
            Tecla::Direita => estado.avancar_importacao(),
            Tecla::Esquerda => estado.retroceder_importacao(),
            Tecla::Backspace => estado.apagar_importacao(),
            Tecla::PageUp => estado.rolar_pagina(-1),
            Tecla::PageDown => estado.rolar_pagina(1),
            Tecla::Caractere('c') if mods.ctrl => return true,
            Tecla::Caractere(c) => estado.digitar_importacao(c),
            _ => {}
        }
        return false;
    }

    /* Passphrase do keygen: o campo recebe o texto e `Enter` (ou o `criar`)
    gera a chave; Esc volta à fonte de entropia e a frase pendente cai. */
    if estado.passfrase.is_some() {
        match codigo {
            Tecla::Esc => estado.voltar_passfrase(),
            Tecla::Enter => estado.enter_passfrase(),
            Tecla::Tab | Tecla::Baixo => estado.mover_passfrase(1),
            Tecla::BackTab | Tecla::Cima => estado.mover_passfrase(-1),
            Tecla::Backspace => estado.apagar_passfrase(),
            Tecla::PageUp => estado.rolar_pagina(-1),
            Tecla::PageDown => estado.rolar_pagina(1),
            Tecla::Caractere('c') if mods.ctrl => return true,
            Tecla::Caractere(c) => estado.digitar_passfrase(c),
            _ => {}
        }
        return false;
    }

    /* Lista de arquivos em foco (aba Assinar): ▲▼ movem e Enter escolhe;
    Esc e Tab devolvem o foco ao menu, sem fechar a lista. As setas ◄/► não
    agem aqui e os atalhos `1`, `2` e `3` ficam desativados: o foco entra na
    lista pelo `2` fora dela, pelo clique ou pelo Enter; para sair, Esc duas
    vezes ou o item `sair`. */
    if estado.foco_na_lista() {
        match codigo {
            Tecla::Esc | Tecla::Tab | Tecla::BackTab => estado.sair_da_lista(),
            Tecla::Enter => estado.escolher_no_seletor(),
            Tecla::Cima => estado.mover_seletor(-1),
            Tecla::Baixo => estado.mover_seletor(1),
            Tecla::PageUp => estado.rolar_pagina(-1),
            Tecla::PageDown => estado.rolar_pagina(1),
            Tecla::Caractere('t') => estado.claro = !estado.claro,
            Tecla::Caractere('c') if mods.ctrl => return true,
            _ => {}
        }
        return false;
    }

    /* Coleta manual: as setas movem o foco, Enter ou o dígito registram um
    lançamento (o dígito também deixa a seta na face apertada), backspace
    desfaz o último lançamento (`desfazer`) e Esc cancela a coleta, voltando à
    fonte. Aos 256 a frase nasce. */
    if estado.coleta.is_some() {
        match codigo {
            Tecla::Caractere('c') if mods.ctrl => return true,
            Tecla::Esc => estado.cancelar_coleta(),
            Tecla::Backspace => estado.desfazer_lancamento(),
            Tecla::Enter => {
                if estado.coleta_no_cancelar() {
                    estado.cancelar_coleta();
                } else if estado.coleta_no_desfazer() {
                    estado.desfazer_lancamento();
                } else {
                    let foco = estado.coleta.as_ref().map(|c| c.foco).unwrap_or(0);
                    registrar_lancamento(estado, foco);
                }
            }
            Tecla::Cima | Tecla::BackTab => estado.mover_coleta(-1),
            Tecla::Baixo | Tecla::Tab => estado.mover_coleta(1),
            Tecla::Esquerda => estado.mover_coluna_coleta(-1),
            Tecla::Direita => estado.mover_coluna_coleta(1),
            Tecla::PageUp => estado.rolar_pagina(-1),
            Tecla::PageDown => estado.rolar_pagina(1),
            Tecla::Caractere(digito) => {
                if let Some(n) = digito.to_digit(10) {
                    if n >= 1 {
                        /* A seta vai para a face apertada, além do bit. */
                        estado.focar_lancamento(n as usize - 1);
                        registrar_lancamento(estado, n as usize - 1);
                    }
                }
            }
            _ => {}
        }
        return false;
    }

    /* Escolha da fonte de entropia: setas e Tab percorrem (o último item é o
    voltar), Enter escolhe, Esc volta à lista de idiomas. */
    if estado.idioma_escolhido.is_some() {
        match codigo {
            Tecla::Esc => estado.voltar_idioma(),
            Tecla::Caractere('c') if mods.ctrl => return true,
            Tecla::Cima | Tecla::BackTab => estado.mover_fonte(-1),
            Tecla::Baixo | Tecla::Tab => estado.mover_fonte(1),
            Tecla::PageUp => estado.rolar_pagina(-1),
            Tecla::PageDown => estado.rolar_pagina(1),
            Tecla::Caractere('1') => escolher_fonte(estado, Fonte::Automatico),
            Tecla::Caractere('2') => escolher_fonte(estado, Fonte::Moeda),
            Tecla::Caractere('3') => escolher_fonte(estado, Fonte::Dado),
            Tecla::Enter => {
                if estado.fonte_no_voltar() {
                    estado.voltar_idioma();
                } else {
                    escolher_fonte(estado, Fonte::TODAS[estado.foco_fonte]);
                }
            }
            _ => {}
        }
        return false;
    }

    /* A escolha de idioma é a tela: setas e Enter percorrem a lista, voltar
    incluso; Esc volta. */
    if estado.idioma_pendente {
        match codigo {
            Tecla::Esc => estado.cancelar_idioma(),
            Tecla::Enter => {
                if estado.foco_idioma == ui::IDIOMAS.len() {
                    estado.cancelar_idioma();
                } else {
                    let lang = ui::IDIOMAS[estado.foco_idioma].0;
                    executar(estado, Acao::EscolherIdioma(lang));
                }
            }
            Tecla::Cima | Tecla::BackTab => {
                estado.foco_idioma = (estado.foco_idioma + ui::ITENS_IDIOMA - 1) % ui::ITENS_IDIOMA;
            }
            Tecla::Baixo | Tecla::Tab => {
                estado.foco_idioma = (estado.foco_idioma + 1) % ui::ITENS_IDIOMA;
            }
            Tecla::PageUp => estado.rolar_pagina(-1),
            Tecla::PageDown => estado.rolar_pagina(1),
            /* 1–9 escolhem o 1º ao 9º idioma e 0 o 10º, como o padrão
            1-based do resto da TUI; o foco fica no idioma escolhido. */
            Tecla::Caractere(c) if c.is_ascii_digit() && !mods.ctrl && !mods.alt => {
                if let Some(digito) = c.to_digit(10) {
                    let indice = if digito == 0 { 9 } else { digito as usize - 1 };
                    if indice < ui::IDIOMAS.len() {
                        estado.foco_idioma = indice;
                        let lang = ui::IDIOMAS[indice].0;
                        executar(estado, Acao::EscolherIdioma(lang));
                    }
                }
            }
            Tecla::Caractere('q') => return true,
            Tecla::Caractere('c') if mods.ctrl => return true,
            _ => {}
        }
        return false;
    }

    /* A tela Sobre é a tela: Esc, Enter e `q` voltam à tela inicial; nada é
    lido nem gravado. */
    if estado.sobre {
        match codigo {
            Tecla::Esc | Tecla::Enter | Tecla::Caractere('q') => estado.fechar_sobre(),
            Tecla::PageUp => estado.rolar_pagina(-1),
            Tecla::PageDown => estado.rolar_pagina(1),
            Tecla::Caractere('c') if mods.ctrl => return true,
            Tecla::Caractere('t') => estado.claro = !estado.claro,
            _ => {}
        }
        return false;
    }

    /* Primeira tela: gerar, restaurar, sobre e sair. Setas e Tab trocam o
    foco; Enter escolhe; Esc e `q` saem. Nada é gravado. */
    if estado.inicial {
        match codigo {
            Tecla::Esc | Tecla::Caractere('q') => return true,
            Tecla::Caractere('c') if mods.ctrl => return true,
            Tecla::Cima | Tecla::BackTab => {
                estado.foco_inicial = (estado.foco_inicial + 3) % 4;
            }
            Tecla::Baixo | Tecla::Tab => {
                estado.foco_inicial = (estado.foco_inicial + 1) % 4;
            }
            Tecla::PageUp => estado.rolar_pagina(-1),
            Tecla::PageDown => estado.rolar_pagina(1),
            Tecla::Caractere('1') => {
                estado.foco_inicial = 0;
                executar(estado, Acao::IniciarGerar);
            }
            Tecla::Caractere('2') => {
                estado.foco_inicial = 1;
                executar(estado, Acao::IniciarRestaurar);
            }
            Tecla::Caractere('3') => {
                estado.foco_inicial = 2;
                executar(estado, Acao::Sobre);
            }
            Tecla::Caractere('t') => estado.claro = !estado.claro,
            Tecla::Enter => {
                let acao = match estado.foco_inicial {
                    0 => Acao::IniciarGerar,
                    1 => Acao::IniciarRestaurar,
                    2 => Acao::Sobre,
                    _ => Acao::Sair,
                };
                executar(estado, acao);
            }
            _ => {}
        }
        return false;
    }

    match codigo {
        /* Revisão do PSBT na aba Assinar: Esc descarta o carregamento e
        devolve a lista de arquivos, em vez de encerrar a sessão. No menu
        Assinar com a lista sem foco, o Esc encerra a sessão como nos menus
        Chave e Sair. */
        Tecla::Esc => {
            if estado.em_revisao() {
                estado.cancelar_analise();
            } else {
                return true;
            }
        }
        Tecla::Caractere('c') if mods.ctrl => return true,
        Tecla::Tab | Tecla::Baixo => {
            if estado.em_revisao() {
                estado.mover_foco_revisao(1);
            } else {
                estado.mover_foco_menu(1);
            }
        }
        Tecla::BackTab | Tecla::Cima => {
            if estado.em_revisao() {
                estado.mover_foco_revisao(-1);
            } else {
                estado.mover_foco_menu(-1);
            }
        }
        Tecla::Caractere('1') => estado.ir_para(Aba::Chave),
        Tecla::Caractere('2') => estado.ir_para_assinar(),
        Tecla::Caractere('3') => executar(estado, Acao::Sair),
        Tecla::Enter => {
            /* Enter aciona o item em foco na coluna: a lista de arquivos, a
            assinatura do PSBT na aba Assinar, o `sair` ou, no estado vazio
            da aba Assinar, reabre a lista. Na aba Chave, nada. */
            match estado.contexto() {
                Contexto::Sair => executar(estado, Acao::Sair),
                Contexto::ListaSemFoco => estado.entrar_na_lista(),
                Contexto::Revisao | Contexto::RevisaoSemAssinar => {
                    estado.ativar_foco_revisao();
                }
                Contexto::RevisaoAssinada => estado.cancelar_analise(),
                Contexto::Assinar => estado.abrir_lista(),
                _ => {}
            }
        }
        Tecla::PageDown => estado.rolar_pagina(1),
        Tecla::PageUp => estado.rolar_pagina(-1),
        Tecla::Caractere('t') => estado.claro = !estado.claro,
        _ => {}
    }
    false
}

fn executar(estado: &mut App, acao: Acao) {
    match acao {
        Acao::IniciarGerar => estado.abrir_idioma(),
        Acao::IniciarRestaurar => estado.abrir_importacao(),
        Acao::Sobre => estado.abrir_sobre(),
        Acao::FecharSobre => estado.fechar_sobre(),
        Acao::Sair => estado.sair = true,
        Acao::EscolherIdioma(lang) => estado.escolher_idioma(lang),
        Acao::VoltarIdioma => estado.cancelar_idioma(),
        Acao::VoltarFonte => estado.voltar_idioma(),
        Acao::EscolherFonte(fonte) => escolher_fonte(estado, fonte),
        Acao::RegistrarLancamento(indice) => {
            /* O foco acompanha o clique: o Enter seguinte registra a face que o
            operador apertou, não a que estava sob o ►. */
            estado.focar_lancamento(indice);
            registrar_lancamento(estado, indice);
        }
        Acao::CancelarColeta => estado.cancelar_coleta(),
        Acao::DesfazerColeta => estado.desfazer_lancamento(),
        Acao::FocarPassfrase(campo) => estado.focar_passfrase(campo),
        Acao::ConfirmarPassfrase => estado.confirmar_passfrase(),
        Acao::VoltarPassfrase => estado.voltar_passfrase(),
        Acao::FocarImportacao(campo) => estado.focar_importacao(campo),
        Acao::EscolherSugestao(i) => estado.escolher_sugestao_importacao(i),
        Acao::ConfirmarImportacao => estado.confirmar_importacao(),
        Acao::CancelarImportacao => estado.cancelar_importacao(),
        Acao::EntradaArquivo(i) => {
            /* O clique também entra na lista: a seleção começou pelo mouse,
            então o `►` e o `VOLTAR` aparecem como se fosse o Enter. */
            estado.entrar_na_lista();
            if let Some(s) = estado.seletor.as_mut() {
                s.cursor = i;
            }
            estado.escolher_no_seletor();
        }
        Acao::SairDaLista => estado.sair_da_lista(),
        Acao::CancelarAnalise => estado.cancelar_analise(),
        Acao::AssinarPsbt => {
            if let Err(e) = estado.assinar_psbt() {
                estado.aviso = Some(e);
            }
        }
        Acao::Tema => estado.claro = !estado.claro,
        Acao::Rolar(direcao) => estado.rolar_pagina(direcao),
    }
}

/// Escolhe a fonte de entropia. `automático` gera na hora com o CSPRNG do
/// sistema; `moeda` e `dado` abrem a coleta de 256 lançamentos.
fn escolher_fonte(estado: &mut App, fonte: Fonte) {
    /* O foco acompanha a escolha: ao voltar da coleta, a fonte em vigor
    continua marcada na tela anterior. */
    estado.foco_fonte = fonte.indice();
    match fonte {
        Fonte::Automatico => gerar_automatico(estado),
        Fonte::Moeda | Fonte::Dado => estado.iniciar_coleta(fonte),
    }
}

/// Registra um lançamento e, aos 256 lançamentos, gera a frase no idioma
/// escolhido.
fn registrar_lancamento(estado: &mut App, indice: usize) {
    estado.registrar_lancamento(indice);
    if estado.coleta_completa() {
        concluir_coleta(estado);
    }
}

/// Produz a frase no idioma escolhido com o CSPRNG do sistema. A entropia
/// pendente cai (e é zerada pelo `Zeroizing`) assim que vira a frase, que fica
/// à espera da passphrase na janela seguinte.
fn gerar_automatico(estado: &mut App) {
    let Some(lang) = estado.idioma_escolhido else {
        return;
    };
    let bits = entropia::do_sistema();
    match bip39::entropia_para_frase(bits.as_ref(), lang) {
        Some(frase) => {
            estado.abrir_passfrase(Segredo::novo(frase), lang, Fonte::Automatico);
        }
        None => estado.aviso = Some("entropia recusada pelo BIP39".to_string()),
    }
}

/// Os 256 lançamentos completos viram frase: na moeda os bits vão direto ao
/// BIP39; no dado, a sequência ASCII `1`–`6` passa pelo SHA-256 e o hash de
/// 32 bytes é a entropia. A coleta sai do estado e os lançamentos são zerados
/// ao fim; a frase fica à espera da passphrase.
fn concluir_coleta(estado: &mut App) {
    let Some(coleta) = estado.tomar_coleta() else {
        return;
    };
    /* Campos movidos, não copiados: os bits da moeda passam ao `Segredo` sem
    deixar cópia na pilha, e o que sobra na `Coleta` é zerado ao cair. */
    let Coleta {
        fonte,
        idioma,
        bits: bits_moeda,
        rolagens,
        n,
        ..
    } = coleta;
    let bits: Segredo<[u8; 32]> = match fonte {
        Fonte::Dado => match entropia::de_rolagens(&rolagens[..n]) {
            Ok(bits) => bits,
            Err(msg) => {
                estado.aviso = Some(msg);
                return;
            }
        },
        Fonte::Moeda => bits_moeda,
        Fonte::Automatico => return,
    };
    match bip39::entropia_para_frase(bits.as_ref(), idioma) {
        Some(frase) => {
            estado.abrir_passfrase(Segredo::novo(frase), idioma, fonte);
        }
        None => estado.aviso = Some("entropia recusada pelo BIP39".to_string()),
    }
}

/* ------------------------------------------------------------ linha de comando */

/// Opções da linha de comando lidas uma vez só, sem confundir o valor de uma
/// opção (uma passphrase pode começar por `--`) com outra opção. Qualquer
/// opção desconhecida, sem valor ou repetida é erro: cair no CSPRNG ou numa
/// passphrase vazia em silêncio geraria uma carteira diferente da pedida.
struct Opcoes<'a> {
    valores: Vec<(&'a str, &'a str)>,
    booleanas: Vec<&'a str>,
}

impl<'a> Opcoes<'a> {
    fn ler(args: &'a [String], com_valor: &[&str], booleanas: &[&str]) -> Result<Self, String> {
        let mut opcoes = Opcoes {
            valores: Vec::new(),
            booleanas: Vec::new(),
        };
        let mut i = 0usize;
        while i < args.len() {
            let nome: &'a str = args[i].as_str();
            if booleanas.contains(&nome) {
                if opcoes.booleanas.contains(&nome) {
                    return Err(format!("opção repetida: {nome}"));
                }
                opcoes.booleanas.push(nome);
                i += 1;
            } else if com_valor.contains(&nome) {
                if opcoes.valores.iter().any(|(n, _)| *n == nome) {
                    return Err(format!("opção repetida: {nome}"));
                }
                let Some(valor) = args.get(i + 1).map(String::as_str) else {
                    return Err(format!("a opção {nome} precisa de um valor"));
                };
                opcoes.valores.push((nome, valor));
                i += 2;
            } else {
                return Err(format!("opção desconhecida: {nome}"));
            }
        }
        Ok(opcoes)
    }

    fn valor(&self, nome: &str) -> Option<&'a str> {
        self.valores
            .iter()
            .find(|(n, _)| *n == nome)
            .map(|(_, valor)| *valor)
    }

    fn tem(&self, nome: &str) -> bool {
        self.booleanas.iter().any(|n| *n == nome)
    }
}

/// Passphrase do keygen em `gerar`. O caminho normal é a variável de
/// ambiente; `--passphrase` continua atendendo o teste de paridade, mas fica
/// visível em `ps` e no histórico do shell, então não é o caminho documentado.
fn passphrase_do_keygen(opcoes: &Opcoes<'_>) -> Result<String, String> {
    if let Some(p) = opcoes.valor("--passphrase") {
        return Ok(p.to_string());
    }
    match std::env::var("COFRE_PASSPHRASE") {
        Ok(p) => Ok(p),
        Err(std::env::VarError::NotPresent) => Ok(String::new()),
        Err(e) => Err(format!("COFRE_PASSPHRASE ilegível: {e}")),
    }
}

fn idioma(nome: &str) -> Result<Idioma, String> {
    contas::idioma_por_nome(nome)
}

fn gerar(args: &[String]) -> i32 {
    let opcoes = match Opcoes::ler(
        args,
        &["--idioma", "--entropia", "--hex", "--passphrase"],
        &["--json"],
    ) {
        Ok(opcoes) => opcoes,
        Err(e) => return erro(&e),
    };
    let json = opcoes.tem("--json");
    let passphrase = match passphrase_do_keygen(&opcoes) {
        Ok(p) => p,
        Err(msg) => return erro(&msg),
    };

    let tem_bits = opcoes.valor("--entropia").is_some();
    let tem_hex = opcoes.valor("--hex").is_some();
    if tem_bits && tem_hex {
        return erro("use só uma fonte de entropia: --entropia ou --hex");
    }
    let bits = if let Some(bits) = opcoes.valor("--entropia") {
        match entropia::de_bits(bits) {
            Ok(b) => b,
            Err(e) => return erro(&e),
        }
    } else if let Some(hex) = opcoes.valor("--hex") {
        match entropia::de_hex(hex) {
            Ok(b) => b,
            Err(e) => return erro(&e),
        }
    } else {
        entropia::do_sistema()
    };

    let lang = match opcoes.valor("--idioma") {
        Some(nome) => match idioma(nome) {
            Ok(l) => l,
            Err(e) => return erro(&e),
        },
        None => Idioma::English,
    };

    let Some(frase) = bip39::entropia_para_frase(bits.as_ref(), lang) else {
        return erro("entropia recusada pelo BIP39");
    };
    imprimir(&frase, &passphrase, json)
}

fn derivar(args: &[String]) -> i32 {
    let opcoes = match Opcoes::ler(args, &["--passphrase"], &["--json"]) {
        Ok(opcoes) => opcoes,
        Err(e) => return erro(&e),
    };
    let json = opcoes.tem("--json");
    let passphrase_no_argv = opcoes.valor("--passphrase");

    let entrada = io::stdin().lock();
    let mut linhas = entrada.lines();
    let frase = match linhas.next() {
        Some(Ok(linha)) => linha,
        Some(Err(e)) => return erro(&format!("não foi possível ler a frase da entrada padrão: {e}")),
        None => String::new(),
    };
    let da_entrada = match linhas.next() {
        Some(Ok(linha)) => Some(linha),
        Some(Err(e)) => {
            return erro(&format!(
                "não foi possível ler a passphrase da entrada padrão: {e}"
            ))
        }
        None => None,
    };
    let frase = frase.trim();
    if frase.is_empty() {
        return erro("frase vazia: a entrada padrão tem de trazer a frase de 24 palavras");
    }
    let passphrase = match (passphrase_no_argv, da_entrada) {
        (Some(p), _) => p.to_string(),
        (None, Some(p)) => p.trim_end_matches(['\r', '\n']).to_string(),
        (None, None) => String::new(),
    };

    let Some(lang) = bip39::idioma_da_frase(frase) else {
        return erro("frase não reconhecida em nenhuma lista do BIP39");
    };
    if !bip39::validar(frase, lang) {
        return erro("frase inválida: palavra fora da lista ou checksum errado");
    }
    imprimir(frase, &passphrase, json)
}

fn erro(msg: &str) -> i32 {
    eprintln!("erro: {msg}");
    1
}

fn escapar(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

fn imprimir(frase: &str, passphrase: &str, json: bool) -> i32 {
    let seed = bip39::frase_para_seed(frase, passphrase);
    let Some(mestre) =
        cofre_tui::nucleo::bip32::Xpriv::mestre(&seed[..], cofre_tui::nucleo::bip32::XPRV)
    else {
        return erro("BIP32 recusou a seed");
    };
    let fp = contas::impressao_digital(&mestre);
    let derivadas = contas::derivar(&mestre);

    let mut saida = io::stdout().lock();
    let resultado: io::Result<()> = (|| {
        if json {
            let contas_json: Vec<String> = derivadas
                .iter()
                .map(|c| {
                    format!(
                        "{{\"id\":\"{}\",\"path\":\"{}\",\"kind\":\"{}\",\"xprv\":\"{}\",\"xpub\":\"{}\",\"recebimento\":\"{}\",\"troco\":\"{}\"}}",
                        c.id, c.path, c.kind, c.xprv, c.xpub, c.recebimento, c.troco
                    )
                })
                .collect();
            writeln!(
                saida,
                "{{\"fingerprint\":\"{}\",\"frase\":\"{}\",\"contas\":[{}]}}",
                fp,
                escapar(frase),
                contas_json.join(",")
            )?;
        } else {
            writeln!(saida, "frase  {frase}")?;
            writeln!(saida, "fp     {fp}")?;
            for c in &derivadas {
                writeln!(saida, "\n{}  {}  {}", c.id, c.path, c.kind)?;
                writeln!(saida, "  xprv  {}", c.xprv)?;
                writeln!(saida, "  xpub  {}", c.xpub)?;
                writeln!(saida, "  rec   {}", c.recebimento)?;
                writeln!(saida, "  troco {}", c.troco)?;
            }
        }
        saida.flush()
    })();
    match resultado {
        Ok(()) => 0,
        Err(e) => erro(&format!("não foi possível escrever a saída: {e}")),
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use cofre_tui::app::CampoImportacao;

    /// Pasta temporária que se apaga no fim do teste, mesmo quando um
    /// `assert` falha.
    struct PastaTemporaria(std::path::PathBuf);

    impl PastaTemporaria {
        fn nova(nome: &str) -> Self {
            let carimbo = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("relógio")
                .as_nanos();
            let dir = std::env::temp_dir()
                .join(format!("cofre-tui-{nome}-{}-{carimbo}", std::process::id()));
            std::fs::create_dir_all(&dir).expect("pasta temporária");
            PastaTemporaria(dir)
        }

        fn path(&self) -> &std::path::Path {
            &self.0
        }
    }

    impl Drop for PastaTemporaria {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn tecla(app: &mut App, tecla: Tecla) -> bool {
        teclado(app, tecla, Modificadores::NENHUM)
    }

    #[test]
    fn o_atalho_2_entra_direto_na_lista_de_arquivos() {
        let mut app = App::novo();
        app.com_chave_de_teste();
        assert!(!tecla(&mut app, Tecla::Caractere('2')));
        assert_eq!(app.aba, Aba::Assinar);
        assert!(app.seletor.is_some(), "a lista abre junto com a aba");
        assert!(app.foco_na_lista(), "2 entra direto na lista");

        assert!(!tecla(&mut app, Tecla::Esquerda));
        assert!(app.foco_na_lista(), "← não sai da lista");

        assert!(!tecla(&mut app, Tecla::Esc));
        assert!(!app.foco_na_lista(), "Esc devolve o foco ao menu");
        assert!(!app.sair, "Esc na lista não encerra a sessão");
        assert!(app.seletor.is_some(), "a lista fica à vista");

        assert!(!tecla(&mut app, Tecla::Baixo));
        assert!(app.sair_em_foco(), "fora da lista, as setas andam no menu");
    }

    #[test]
    fn o_clique_em_pasta_entra_na_lista_e_mostra_o_voltar() {
        let dir = PastaTemporaria::nova("clique-foco");
        let sub = dir.path().join("sub");
        std::fs::create_dir_all(&sub).expect("subpasta");
        let mut app = App::novo();
        app.com_chave_de_teste();
        app.ir_para(Aba::Assinar);
        app.seletor = Some(cofre_tui::app::Seletor::novo(dir.path().to_path_buf()));
        assert!(!app.foco_na_lista(), "antes do clique o foco é do menu");
        let indice = app
            .seletor
            .as_ref()
            .expect("seletor")
            .entradas
            .iter()
            .position(|e| e.nome == "sub")
            .expect("entrada sub");

        executar(&mut app, Acao::EntradaArquivo(indice));

        let sel = app.seletor.as_ref().expect("a lista fica");
        assert_eq!(sel.dir, sub, "o clique entra na pasta");
        assert!(app.foco_na_lista(), "o clique entra na lista");
    }

    #[test]
    fn na_lista_os_atalhos_1_2_e_3_ficam_desativados() {
        let mut app = App::novo();
        app.com_chave_de_teste();
        assert!(!tecla(&mut app, Tecla::Caractere('2')));
        assert!(app.foco_na_lista(), "2 entra direto na lista");

        assert!(!tecla(&mut app, Tecla::Caractere('1')));
        assert_eq!(app.aba, Aba::Assinar, "1 não troca para Chave");
        assert!(app.foco_na_lista(), "1 não tira o foco da lista");

        assert!(!tecla(&mut app, Tecla::Caractere('2')));
        assert_eq!(app.aba, Aba::Assinar, "2 não troca de aba");
        assert!(app.foco_na_lista(), "2 não tira o foco da lista");

        assert!(!tecla(&mut app, Tecla::Caractere('3')));
        assert!(!app.sair, "3 não encerra a sessão com a lista em foco");
        assert!(app.foco_na_lista(), "3 não tira o foco da lista");
    }

    #[test]
    fn o_esc_no_menu_assinar_encerra_sem_fechar_a_lista() {
        let mut app = App::novo();
        app.com_chave_de_teste();
        assert!(!tecla(&mut app, Tecla::Caractere('2')));
        assert!(app.seletor.is_some(), "a aba abre a lista");
        assert!(app.foco_na_lista(), "2 entra direto na lista");

        assert!(!tecla(&mut app, Tecla::Esc));
        assert!(!app.foco_na_lista(), "Esc devolve o foco ao menu");
        assert!(app.seletor.is_some(), "a lista continua à vista");

        assert!(
            tecla(&mut app, Tecla::Esc),
            "Esc no menu Assinar encerra a sessão como em Chave e Sair"
        );
        assert!(app.seletor.is_some(), "o Esc não fecha a lista");
    }

    #[test]
    fn o_tab_na_lista_devolve_o_foco_ao_menu() {
        let mut app = App::novo();
        app.com_chave_de_teste();
        assert!(!tecla(&mut app, Tecla::Caractere('2')));
        assert!(app.foco_na_lista(), "2 entra direto na lista");

        assert!(!tecla(&mut app, Tecla::Tab));
        assert!(!app.foco_na_lista(), "Tab devolve o foco ao menu");
        assert!(app.seletor.is_some(), "a lista fica à vista");
    }

    #[test]
    fn o_digito_1_nao_e_atalho_de_importacao() {
        let frase = std::iter::repeat_n("abandon", 23)
            .chain(std::iter::once("art"))
            .collect::<Vec<_>>()
            .join(" ");

        let mut app = App::novo();
        app.abrir_importacao();
        app.focar_importacao(CampoImportacao::BotaoCancelar);
        assert!(!tecla(&mut app, Tecla::Caractere('1')));
        assert!(app.importacao.is_some(), "inativo não importa");

        /* Na passphrase, o dígito continua sendo digitado. */
        app.abrir_importacao();
        app.colar_importacao(&frase);
        assert!(app.importacao.as_ref().expect("aberta").pode_importar());
        assert!(!tecla(&mut app, Tecla::Caractere('1')));
        assert_eq!(
            app.importacao.as_ref().expect("aberta").passphrase,
            "1",
            "o dígito vai para a passphrase"
        );
        assert!(app.chave.is_none(), "digitar não confirma");

        /* Com foco numa palavra, o dígito é recusado e não confirma. */
        app.focar_importacao(CampoImportacao::Palavra(0));
        assert!(!tecla(&mut app, Tecla::Caractere('1')));
        assert!(app.importacao.is_some(), "não há atalho de importar");
        assert!(app.chave.is_none());

        /* Com foco nas ações, o dígito também não confirma. */
        for botao in [
            CampoImportacao::BotaoImportar,
            CampoImportacao::BotaoCancelar,
        ] {
            let mut app = App::novo();
            app.abrir_importacao();
            app.colar_importacao(&frase);
            app.focar_importacao(botao);
            assert!(!tecla(&mut app, Tecla::Caractere('1')));
            assert!(
                app.importacao.is_some(),
                "com foco em {botao:?}, 1 não importa"
            );
            assert!(app.chave.is_none());
        }
    }

    #[test]
    fn os_digitos_escolhem_o_idioma_na_lista() {
        for (digito, indice) in [('1', 0), ('5', 4), ('6', 5), ('9', 8), ('0', 9)] {
            let mut app = App::novo();
            app.abrir_idioma();
            assert!(!tecla(&mut app, Tecla::Caractere(digito)));
            assert_eq!(
                app.idioma_escolhido,
                Some(ui::IDIOMAS[indice].0),
                "tecla {digito}"
            );
            assert_eq!(app.foco_idioma, indice, "o foco fica no idioma escolhido");
        }
    }

    #[test]
    fn a_coleta_distingue_cancelar_de_desfazer() {
        let mut app = App::novo();
        app.escolher_idioma(Idioma::English);
        app.iniciar_coleta(Fonte::Moeda);
        app.registrar_lancamento(1);
        assert_eq!(app.coleta.as_ref().expect("coleta").n, 1);

        assert!(!tecla(&mut app, Tecla::Backspace));
        assert_eq!(
            app.coleta.as_ref().expect("coleta").n,
            0,
            "backspace desfaz o último lançamento"
        );
        assert!(app.coleta.is_some(), "desfazer não cancela a coleta");

        /* Enter sobre o desfazer inativo não mexe na coleta. */
        app.coleta.as_mut().expect("coleta").foco = app.coleta.as_ref().expect("coleta").desfazer();
        assert!(!tecla(&mut app, Tecla::Enter));
        assert!(
            app.coleta.is_some(),
            "Enter no desfazer inativo não cancela"
        );
        assert_eq!(app.coleta.as_ref().expect("coleta").n, 0);

        /* Com lançamento, Enter no desfazer desfaz; Enter no cancelar cancela. */
        app.registrar_lancamento(0);
        app.coleta.as_mut().expect("coleta").foco = app.coleta.as_ref().expect("coleta").desfazer();
        assert!(!tecla(&mut app, Tecla::Enter));
        assert_eq!(
            app.coleta.as_ref().expect("coleta").n,
            0,
            "Enter no desfazer desfaz o último lançamento"
        );
        assert!(
            app.coleta.is_some(),
            "Enter no desfazer não cancela a coleta"
        );

        app.coleta.as_mut().expect("coleta").foco = app.coleta.as_ref().expect("coleta").cancelar();
        assert!(!tecla(&mut app, Tecla::Enter));
        assert!(app.coleta.is_none(), "Enter no cancelar cancela a coleta");

        app.escolher_idioma(Idioma::English);
        app.iniciar_coleta(Fonte::Moeda);
        assert!(!tecla(&mut app, Tecla::Esc));
        assert!(app.coleta.is_none(), "Esc cancela a coleta");
    }

    #[test]
    fn o_esc_na_revisao_descarta_o_carregamento_e_volta_a_lista() {
        let v: serde_json::Value =
            serde_json::from_str(include_str!("../tests/psbt-vectors.json")).expect("vetores");
        let mut app = App::novo();
        /* A chave é a dos vetores: é ela que assina o PSBT do caso. */
        let frase = v["mnemonic"].as_str().expect("frase");
        let (fingerprint, derivadas) = contas::derivar_frase(frase, "").expect("derivação");
        app.guardar(
            Segredo::novo(frase.to_string()),
            Segredo::novo(String::new()),
            fingerprint,
            derivadas,
        );
        let dir = PastaTemporaria::nova("revisao-esc");
        let arquivo = dir.path().join("teste.psbt");
        std::fs::write(
            &arquivo,
            v["casos"]["p2wpkh"]["psbt"].as_str().expect("psbt"),
        )
        .expect("arquivo");
        /* A aba Assinar abre a lista; o PSBT importado a fecha, para a revisão
        não ser escondida por ela. */
        app.ir_para(Aba::Assinar);
        assert!(app.seletor.is_some(), "a aba abre a lista de arquivos");
        app.abrir_psbt(&arquivo).expect("análise do PSBT");
        assert!(app.analise.is_some(), "a revisão ocupa a tela");
        assert!(app.seletor.is_none(), "sem lista por baixo da revisão");

        /* A revisão é modal: as setas do menu não levam ao `sair` nem trocam
        de aba — sem isso, um ↓ mudaria o Esc de cancelar para encerrar. */
        assert!(!tecla(&mut app, Tecla::Baixo));
        assert!(!app.sair_em_foco(), "a revisão mantém o foco na aba");
        assert_eq!(app.aba, Aba::Assinar, "a revisão não troca de aba");

        assert!(!tecla(&mut app, Tecla::Esc));
        assert!(!app.sair, "Esc na revisão não encerra a sessão");
        assert!(app.analise.is_none(), "o carregamento é descartado");
        assert!(app.psbt_caminho.is_none(), "o caminho cai junto");
        let sel = app.seletor.as_ref().expect("a lista volta");
        assert_eq!(
            sel.dir.as_path(),
            dir.path(),
            "a pasta é a do PSBT importado"
        );
        assert!(
            sel.entradas.iter().any(|e| e.nome == "teste.psbt"),
            "o arquivo importado aparece na lista"
        );
        assert!(app.foco_na_lista(), "o foco entra na lista");
    }

    #[test]
    fn opcoes_recusam_o_que_nao_e_opcao_e_o_valor_nao_vira_opcao() {
        let args = |lista: &[&str]| -> Vec<String> {
            lista.iter().map(|a| (*a).to_string()).collect()
        };
        assert!(
            Opcoes::ler(&args(&["--hex"]), &["--hex"], &[]).is_err(),
            "opção sem valor não pode cair no automático"
        );
        assert!(
            Opcoes::ler(&args(&["--passphrase"]), &["--passphrase"], &[]).is_err(),
            "passphrase sem valor não pode virar vazia"
        );
        assert!(
            Opcoes::ler(&args(&["--desconhecida"]), &[], &[]).is_err(),
            "opção desconhecida não pode ser ignorada"
        );
        assert!(
            Opcoes::ler(&args(&["--json", "--json"]), &[], &["--json"]).is_err(),
            "opção repetida"
        );
        // O valor de --passphrase é consumido como valor, mesmo começando
        // por `--`; não vira a opção `--hex`.
        let validos = args(&["--passphrase", "--hex", "--json"]);
        let opcoes = Opcoes::ler(&validos, &["--passphrase", "--hex"], &["--json"])
            .expect("opções válidas");
        assert_eq!(opcoes.valor("--passphrase"), Some("--hex"));
        assert_eq!(opcoes.valor("--hex"), None);
        assert!(opcoes.tem("--json"));
    }
}
