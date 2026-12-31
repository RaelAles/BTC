//! Assinador offline — entropia, BIP39, BIP32 e as quatro contas, com um
//! menu de terminal que abre em quatro opções (gerar / restaurar / sobre /
//! sair) e, depois da escolha, navega entre Chave, QRCode e Assinar.
//!
//! `Assinar` lê e assina PSBT v0. O binário é exclusivamente TUI: não há
//! subcomandos nem argumentos de linha de comando. O caminho de geração de
//! chave e o PSBT são conferidos pelos testes em `cargo test --locked`.

use cofre_btc::app::{Aba, App, CampoImportacao, Coleta, Contexto, Fonte, ITENS_IDIOMA_UI};
use cofre_btc::i18n::{Chave as Txt, IdiomaUi, TODOS as IDIOMAS_UI};
use cofre_btc::nucleo::bip39;
use cofre_btc::nucleo::entropia;
use cofre_btc::nucleo::segredo::{Segredo, Zeravel};
use cofre_btc::tela::{Buffer, Frame, Position, Rect};
use cofre_btc::term::{self, Botao, Decodificador, Evento, Modificadores, Tecla};
use cofre_btc::ui::{self, Acao};
use std::io;

fn main() {
    /* O binário é só TUI e não aceita subcomando nem argumento. Antes da
    remoção do CLI, um argumento desconhecido era erro; agora é recusado aqui,
    com código 2, em vez de abrir a TUI em silêncio. */
    let idioma = IdiomaUi::do_ambiente();
    if let Some(arg) = std::env::args_os().nth(1) {
        eprintln!(
            "{}: {}",
            idioma.t(Txt::Erro),
            idioma.fmt(Txt::CliArgumento, &[&arg.to_string_lossy()])
        );
        std::process::exit(2);
    }
    std::process::exit(menu(idioma));
}

/* ------------------------------------------------------------------- menu */

fn menu(idioma: IdiomaUi) -> i32 {
    /* Desliga core dump e ptrace antes de qualquer segredo existir. Em Tails
    o processo roda sem swap; o resto da memória é responsabilidade do SO. */
    cofre_btc::nucleo::endurecimento::endurecer_processo();
    /* Os tratadores de morte entram antes do modo bruto: a flag do terminal
    nasce desligada, então o tratador é inócuo até o modo bruto existir — e
    não há janela entre o modo bruto e o tratador instalado em que um sinal
    (SIGTERM, SIGHUP, SIGQUIT, SIGINT) deixaria o terminal preso em modo
    bruto, já que nessa morte o `Drop` não roda. */
    term::instalar_tratadores_de_sinal();
    /* Sem tty não há como desenhar. Em vez de pânico no meio da abertura, um
    recado e o código de erro. */
    let Some(mut sessao) = term::Sessao::entrar() else {
        eprintln!("{}: {}", idioma.t(Txt::Erro), idioma.t(Txt::CliTerminal));
        return 2;
    };
    let resultado = laco(&mut sessao, idioma);
    drop(sessao);
    match resultado {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("{}: {e}", idioma.t(Txt::Erro));
            1
        }
    }
}

fn laco(sessao: &mut term::Sessao, idioma: IdiomaUi) -> io::Result<()> {
    let mut estado = App::nova_em(idioma);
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

        let mut bytes = sessao.ler();
        if bytes.is_empty() {
            continue;
        }
        precisa = true;
        let mut sair = false;
        for evento in decodificador.decodificar(&bytes) {
            match evento {
                Evento::Tecla(tecla, mods) => {
                    if teclado(&mut estado, tecla, mods) || estado.sair {
                        sair = true;
                        break;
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
                                sair = true;
                                break;
                            }
                        }
                    }
                    _ => {}
                },
                /* Colar a frase inteira é o caminho natural para restaurar uma
                carteira; as palavras entram a partir do campo em foco. O texto
                é zerado quando o evento cai, no fim deste braço. */
                Evento::Colar(ref texto) if !estado.idioma_ui_pendente => {
                    estado.colar_importacao(texto);
                    estado.colar_passfrase(texto);
                }
                _ => {}
            }
        }
        bytes.zerar();
        if sair {
            return Ok(());
        }
    }
}

/// Atalhos globais do rodapé: `+` abre a tela de idiomas da interface e `-`
/// troca o tema. Com Ctrl ou Alt, não disparam. Devolve `Some(sair)` quando o
/// atalho foi consumido (`sair` é o valor que o laço deve devolver).
fn atalho_global(estado: &mut App, codigo: Tecla, mods: Modificadores) -> Option<bool> {
    if mods.ctrl || mods.alt {
        return None;
    }
    match codigo {
        Tecla::Caractere('+') => {
            estado.abrir_idioma_ui();
            Some(false)
        }
        Tecla::Caractere('-') => {
            estado.claro = !estado.claro;
            Some(false)
        }
        _ => None,
    }
}

/// Devolve `true` quando o laço deve terminar.
fn teclado(estado: &mut App, codigo: Tecla, mods: Modificadores) -> bool {
    /* Tela de idiomas da interface: é modal sobre qualquer tela, então vem
    antes de tudo. O foco abre no item em vigor (o automático, quando em
    vigor); as setas alternam só os disponíveis (os marcados saem do foco),
    Enter escolhe, Esc/voltar fecham devolvendo a origem ao mesmo ponto de
    leitura. O `-` continua trocando o tema. */
    if estado.idioma_ui_pendente {
        if let Some(sair) = atalho_global(estado, codigo, mods) {
            return sair;
        }
        match codigo {
            Tecla::Esc => estado.fechar_idioma_ui(),
            Tecla::Caractere('c') if mods.ctrl => return true,
            Tecla::Cima | Tecla::BackTab => estado.mover_foco_idioma_ui(-1),
            Tecla::Baixo | Tecla::Tab => estado.mover_foco_idioma_ui(1),
            Tecla::PageUp => estado.rolar_pagina(-1),
            Tecla::PageDown => estado.rolar_pagina(1),
            Tecla::Enter => {
                if estado.foco_idioma_ui + 1 == ITENS_IDIOMA_UI {
                    estado.fechar_idioma_ui();
                } else if estado.foco_idioma_ui == 0 {
                    estado.escolher_idioma_ui_auto();
                } else if let Some(idioma) = IDIOMAS_UI.get(estado.foco_idioma_ui - 1) {
                    estado.escolher_idioma_ui(*idioma);
                }
            }
            _ => {}
        }
        return false;
    }

    /* Importação: o teclado é do formulário; Enter aceita a sugestão e
    avança (confirma na passphrase e no botão `importar`), Esc volta. Não há
    atalho de letra ou dígito para confirmar a importação. Fora do campo da
    passphrase, `+` e `-` continuam sendo os atalhos globais. */
    if estado.importacao.is_some() {
        let no_campo_passphrase = estado
            .importacao
            .as_ref()
            .is_some_and(|i| i.campo == CampoImportacao::Passphrase);
        if !no_campo_passphrase {
            if let Some(sair) = atalho_global(estado, codigo, mods) {
                return sair;
            }
        }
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
            Tecla::Caractere(c) if !mods.ctrl && !mods.alt => estado.digitar_importacao(c),
            _ => {}
        }
        return false;
    }

    /* Passphrase do keygen: o campo recebe o texto e `Enter` (ou o `criar`)
    gera a chave; Esc volta à fonte de entropia e a frase pendente cai. Fora
    do campo de texto, `+` e `-` continuam sendo os atalhos globais. */
    if estado.passfrase.is_some() {
        let no_texto = estado.passfrase.as_ref().is_some_and(|p| p.no_texto());
        if !no_texto {
            if let Some(sair) = atalho_global(estado, codigo, mods) {
                return sair;
            }
        }
        match codigo {
            Tecla::Esc => estado.voltar_passfrase(),
            Tecla::Enter => estado.enter_passfrase(),
            Tecla::Tab | Tecla::Baixo => estado.mover_passfrase(1),
            Tecla::BackTab | Tecla::Cima => estado.mover_passfrase(-1),
            Tecla::Backspace => estado.apagar_passfrase(),
            Tecla::PageUp => estado.rolar_pagina(-1),
            Tecla::PageDown => estado.rolar_pagina(1),
            Tecla::Caractere('c') if mods.ctrl => return true,
            Tecla::Caractere(c) if !mods.ctrl && !mods.alt => estado.digitar_passfrase(c),
            _ => {}
        }
        return false;
    }

    /* Atalhos globais do rodapé: `+` abre a tela de idiomas da interface e
    `-` troca o tema. Ficam fora da importação e da passphrase, onde os dois
    sinais são texto do campo. */
    if let Some(sair) = atalho_global(estado, codigo, mods) {
        return sair;
    }

    /* Lista de arquivos em foco (aba Assinar): ▲/▼ percorrem as pastas e
    arquivos e Enter entra na pasta ou abre o arquivo; Esc e Tab devolvem o
    foco ao menu, sem fechar a lista. As setas ◄/► não agem aqui e os
    atalhos `1`, `2` e `3` ficam desativados: o foco entra na lista pelo `3`
    fora dela, pelo clique ou pelo Enter; para sair, Esc duas vezes ou o item
    `sair`. */
    if estado.foco_na_lista() {
        match codigo {
            Tecla::Esc | Tecla::Tab | Tecla::BackTab => estado.sair_da_lista(),
            Tecla::Enter => estado.escolher_no_seletor(),
            Tecla::Cima => estado.mover_seletor(-1),
            Tecla::Baixo => estado.mover_seletor(1),
            Tecla::PageUp => estado.rolar_pagina(-1),
            Tecla::PageDown => estado.rolar_pagina(1),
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
            /* O dígito registra (e deixa a seta na face apertada). Com Ctrl
            ou Alt — AltGr é Alt+tecla — o atalho não dispara, como nos menus
            principais. */
            Tecla::Caractere(digito) if !mods.ctrl && !mods.alt => {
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
            /* 1/2/3 escolhem a fonte; com Ctrl ou Alt o atalho não dispara
            (AltGr é Alt+tecla), como nos menus principais. */
            Tecla::Caractere('1') if !mods.ctrl && !mods.alt => {
                escolher_fonte(estado, Fonte::Automatico)
            }
            Tecla::Caractere('2') if !mods.ctrl && !mods.alt => {
                escolher_fonte(estado, Fonte::Moeda)
            }
            Tecla::Caractere('3') if !mods.ctrl && !mods.alt => escolher_fonte(estado, Fonte::Dado),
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
            /* 1/2/3 abrem gerar, restaurar e sobre; com Ctrl ou Alt o atalho
            não dispara (AltGr é Alt+tecla), como nos menus principais. */
            Tecla::Caractere('1') if !mods.ctrl && !mods.alt => {
                estado.foco_inicial = 0;
                executar(estado, Acao::IniciarGerar);
            }
            Tecla::Caractere('2') if !mods.ctrl && !mods.alt => {
                estado.foco_inicial = 1;
                executar(estado, Acao::IniciarRestaurar);
            }
            Tecla::Caractere('3') if !mods.ctrl && !mods.alt => {
                estado.foco_inicial = 2;
                executar(estado, Acao::Sobre);
            }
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
        Chave, QRCode e Sair. */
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
        /* O `1` troca para a aba Chave fora da revisão; na revisão modal é
        ignorado, como o `2` e o `3`. Com Ctrl ou Alt o atalho não dispara,
        como no ramo de idioma. */
        Tecla::Caractere('1') if !mods.ctrl && !mods.alt && !estado.em_revisao() => {
            estado.ir_para(Aba::Chave);
        }
        /* Na revisão do PSBT o `9` aciona `assinar`/`confirmar`, como o
        `Enter` sobre o botão em foco (`ASSINAR`/`CONFIRMAR`). Com Ctrl ou
        Alt o atalho não dispara: um `Alt+9` não arma a assinatura. */
        Tecla::Caractere('9')
            if !mods.ctrl && !mods.alt && estado.contexto() == Contexto::Revisao =>
        {
            executar(estado, Acao::AssinarPsbt);
        }
        /* O `2` abre a aba QRCode nos menus; a revisão do PSBT é modal e
        ignora o atalho, como já ignorava antes. Com Ctrl ou Alt o atalho não
        dispara, como no `1`. */
        Tecla::Caractere('2') if !mods.ctrl && !mods.alt && !estado.em_revisao() => {
            estado.ir_para(Aba::Qrcode);
        }
        Tecla::Caractere('3') if !mods.ctrl && !mods.alt && !estado.em_revisao() => {
            estado.ir_para_assinar();
        }
        /* Setas ◄/► na aba QRCode giram entre as quatro contas; nas demais
        telas continuam sem efeito. */
        Tecla::Esquerda if estado.contexto() == Contexto::Qrcode => {
            estado.mover_conta_qrcode(-1);
        }
        Tecla::Direita if estado.contexto() == Contexto::Qrcode => {
            estado.mover_conta_qrcode(1);
        }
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
            /* O atalho `9` e o clique marcam o botão antes de acioná-lo, para
            o `Enter` seguinte confirmar em vez de cancelar. */
            estado.focar_revisao(cofre_btc::app::AcaoRevisao::Assinar);
            if let Err(e) = estado.acionar_assinatura() {
                estado.avisar_recusa_assinatura(e);
            }
        }
        Acao::Tema => estado.claro = !estado.claro,
        Acao::AbrirIdiomaUi => estado.abrir_idioma_ui(),
        Acao::EscolherIdiomaUiAuto => estado.escolher_idioma_ui_auto(),
        Acao::EscolherIdiomaUi(idioma) => estado.escolher_idioma_ui(idioma),
        Acao::VoltarIdiomaUi => estado.fechar_idioma_ui(),
        Acao::Rolar(direcao) => estado.rolar_pagina(direcao),
        Acao::EscolherContaQrcode(indice) => estado.focar_conta_qrcode(indice),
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
        None => {
            let msg = estado.texto(Txt::EntropiaRecusada).to_string();
            estado.avisar(msg);
        }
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
                estado.avisar(msg);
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
        None => {
            let msg = estado.texto(Txt::EntropiaRecusada).to_string();
            estado.avisar(msg);
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use cofre_btc::app::CampoImportacao;
    use cofre_btc::i18n::IdiomaUi;
    use cofre_btc::nucleo::bip39::Idioma;
    use cofre_btc::nucleo::contas;
    use std::time::{Duration, Instant};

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
                .join(format!("cofre-btc-{nome}-{}-{carimbo}", std::process::id()));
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

    /// `App` com a chave dos vetores e o PSBT p2wpkh aberto na revisão.
    fn app_em_revisao(nome: &str) -> (App, PastaTemporaria) {
        let v: serde_json::Value =
            serde_json::from_str(include_str!("../tests/psbt-vectors.json")).expect("vetores");
        let frase = v["mnemonic"].as_str().expect("frase");
        let (fingerprint, derivadas) =
            contas::derivar_frase_em(frase, "", IdiomaUi::Pt).expect("derivação");
        let mut app = App::novo();
        app.guardar(
            Segredo::novo(frase.to_string()),
            Segredo::novo(String::new()),
            fingerprint,
            derivadas,
        );
        let dir = PastaTemporaria::nova(nome);
        let arquivo = dir.path().join("teste.psbt");
        std::fs::write(
            &arquivo,
            v["casos"]["p2wpkh"]["psbt"].as_str().expect("psbt"),
        )
        .expect("arquivo");
        app.ir_para(Aba::Assinar);
        app.abrir_psbt(&arquivo).expect("análise do PSBT");
        /* Os testes de atalho partem de uma revisão já medida pelo desenho e
        que cabe na tela; o portão falhar fechado antes do desenho é testado
        em telas.rs. */
        let mut quadro = Buffer::novo(Rect::new(0, 0, 100, 40));
        {
            let mut moldura = Frame::sobre(&mut quadro);
            ui::desenhar(&mut moldura, &app);
        }
        assert!(app.revisao_ate_o_fim(), "a revisão cabe na janela do teste");
        assert_eq!(app.contexto(), Contexto::Revisao);
        (app, dir)
    }

    #[test]
    fn o_atalho_3_entra_direto_na_lista_de_arquivos() {
        let mut app = App::novo();
        app.com_chave_de_teste();
        assert!(!tecla(&mut app, Tecla::Caractere('3')));
        assert_eq!(app.aba, Aba::Assinar);
        assert!(app.seletor.is_some(), "a lista abre junto com a aba");
        assert!(app.foco_na_lista(), "3 entra direto na lista");

        assert!(!tecla(&mut app, Tecla::Cima));
        assert!(app.foco_na_lista(), "↑ percorre a lista sem sair dela");

        assert!(!tecla(&mut app, Tecla::Esc));
        assert!(!app.foco_na_lista(), "Esc devolve o foco ao menu");
        assert!(!app.sair, "Esc na lista não encerra a sessão");
        assert!(app.seletor.is_some(), "a lista fica à vista");

        assert!(!tecla(&mut app, Tecla::Baixo));
        assert!(
            app.sair_em_foco(),
            "fora da lista, a descida depois de Assinar chega ao sair"
        );
        assert_eq!(app.aba, Aba::Assinar, "o sair não troca a aba");
    }

    #[test]
    fn na_lista_as_setas_cima_baixo_percorrem_e_enter_abre() {
        let dir = PastaTemporaria::nova("setas-pastas");
        let sub = dir.path().join("sub");
        std::fs::create_dir_all(&sub).expect("subpasta");
        std::fs::write(dir.path().join("a.psbt"), "x").expect("arquivo");
        let mut app = App::novo();
        app.com_chave_de_teste();
        app.ir_para(Aba::Assinar);
        app.seletor = Some(cofre_btc::app::Seletor::novo_em(
            dir.path().to_path_buf(),
            IdiomaUi::Pt,
        ));
        app.entrar_na_lista();
        assert_eq!(app.seletor.as_ref().expect("seletor").cursor, 0);

        /* ◄/► não agem na lista: o cursor e o foco continuam onde estão. */
        assert!(!tecla(&mut app, Tecla::Esquerda));
        assert_eq!(app.seletor.as_ref().expect("seletor").cursor, 0);
        assert!(app.foco_na_lista(), "◄ não tira o foco da lista");
        assert!(!tecla(&mut app, Tecla::Direita));
        assert_eq!(app.seletor.as_ref().expect("seletor").cursor, 0);
        assert!(app.foco_na_lista(), "► não tira o foco da lista");

        /* ↑ no início fica onde está; ↓ anda até a pasta; Enter entra. */
        assert!(!tecla(&mut app, Tecla::Cima));
        assert_eq!(app.seletor.as_ref().expect("seletor").cursor, 0);
        assert!(!tecla(&mut app, Tecla::Baixo));
        assert_eq!(app.seletor.as_ref().expect("seletor").cursor, 1);
        assert!(!tecla(&mut app, Tecla::Enter));
        assert_eq!(
            app.seletor.as_ref().expect("seletor").dir,
            sub,
            "Enter entra na pasta selecionada"
        );

        /* Na subpasta, Enter em .. volta à pasta original; depois ↓ anda
        até o arquivo e Enter tenta abri-lo. */
        assert!(!tecla(&mut app, Tecla::Enter));
        assert_eq!(
            app.seletor.as_ref().expect("seletor").dir,
            dir.path(),
            "Enter em .. volta à pasta de cima"
        );
        assert!(!tecla(&mut app, Tecla::Baixo));
        assert!(!tecla(&mut app, Tecla::Baixo));
        assert!(!tecla(&mut app, Tecla::Enter));
        assert!(
            app.seletor.as_ref().expect("seletor").erro.is_some(),
            "Enter no arquivo tenta abrir o PSBT"
        );
    }

    #[test]
    fn o_voltar_da_lista_recebe_o_foco_com_a_seta_baixo() {
        let dir = PastaTemporaria::nova("voltar-lista");
        std::fs::write(dir.path().join("a.psbt"), "x").expect("arquivo");
        let mut app = App::novo();
        app.com_chave_de_teste();
        app.ir_para(Aba::Assinar);
        app.seletor = Some(cofre_btc::app::Seletor::novo_em(
            dir.path().to_path_buf(),
            IdiomaUi::Pt,
        ));
        app.entrar_na_lista();

        let total = app.seletor.as_ref().expect("seletor").entradas.len();
        for _ in 0..=total {
            assert!(!tecla(&mut app, Tecla::Baixo));
        }
        assert!(app.lista_no_voltar(), "↓ no fim chega ao VOLTAR");
        assert!(!tecla(&mut app, Tecla::Enter));
        assert!(
            !app.foco_na_lista(),
            "Enter no VOLTAR devolve o foco ao menu"
        );
        assert!(app.seletor.is_some(), "a lista continua à vista");
    }

    #[test]
    fn o_atalho_2_abre_o_qrcode_e_as_setas_trocam_a_conta() {
        let mut app = App::novo();
        app.com_chave_de_teste();
        assert!(!tecla(&mut app, Tecla::Caractere('2')));
        assert_eq!(app.aba, Aba::Qrcode);
        assert_eq!(app.conta_qrcode().map(|(i, _)| i), Some(0));

        assert!(!tecla(&mut app, Tecla::Esquerda));
        assert_eq!(app.conta_qrcode().map(|(i, _)| i), Some(3));
        assert!(!tecla(&mut app, Tecla::Direita));
        assert_eq!(app.conta_qrcode().map(|(i, _)| i), Some(0));

        assert!(!tecla(&mut app, Tecla::Caractere('1')));
        assert_eq!(app.aba, Aba::Chave);
    }

    #[test]
    fn o_clique_em_pasta_entra_na_lista_e_mostra_o_voltar() {
        let dir = PastaTemporaria::nova("clique-foco");
        let sub = dir.path().join("sub");
        std::fs::create_dir_all(&sub).expect("subpasta");
        let mut app = App::novo();
        app.com_chave_de_teste();
        app.ir_para(Aba::Assinar);
        app.seletor = Some(cofre_btc::app::Seletor::novo_em(
            dir.path().to_path_buf(),
            IdiomaUi::Pt,
        ));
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
        assert!(!tecla(&mut app, Tecla::Caractere('3')));
        assert!(app.foco_na_lista(), "3 entra direto na lista");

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
        assert!(!tecla(&mut app, Tecla::Caractere('3')));
        assert!(app.seletor.is_some(), "a aba abre a lista");
        assert!(app.foco_na_lista(), "3 entra direto na lista");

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
        assert!(!tecla(&mut app, Tecla::Caractere('3')));
        assert!(app.foco_na_lista(), "3 entra direto na lista");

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
        let (fingerprint, derivadas) =
            contas::derivar_frase_em(frase, "", IdiomaUi::Pt).expect("derivação");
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
    fn o_atalho_9_assina_na_revisao() {
        let (mut app, _dir) = app_em_revisao("revisao-9");

        /* O `1` não age na revisão modal: não troca de aba, não arma nem
        assina. */
        assert!(!tecla(&mut app, Tecla::Caractere('1')));
        assert_eq!(app.aba, Aba::Assinar, "1 não troca de aba na revisão");
        assert!(!app.confirmar_assinatura, "1 não arma a confirmação");
        assert!(app.assinado.is_none(), "1 não assina");
        assert!(app.analise.is_some(), "1 não descarta a revisão");

        /* Mesmo com o foco no cancelar, o atalho marca o botão assinar
        antes de acioná-lo: o Enter seguinte confirma, não cancela. */
        app.mover_foco_revisao(1);
        assert!(app.revisao_em_foco(cofre_btc::app::AcaoRevisao::Cancelar));

        assert!(!tecla(&mut app, Tecla::Caractere('9')));
        assert_eq!(app.aba, Aba::Assinar, "9 não troca de aba na revisão");
        assert!(app.assinado.is_none(), "o primeiro toque só arma");
        assert!(
            app.confirmar_assinatura,
            "o primeiro toque arma a confirmação"
        );
        assert!(
            app.revisao_em_foco(cofre_btc::app::AcaoRevisao::Assinar),
            "9 marca o botão assinar/confirmar"
        );
        assert!(app.analise.is_some(), "a revisão segue aberta");

        /* O Enter confirma no botão marcado — depois da pausa anti-
        auto-repeat, simulada movendo o instante do armar para trás. */
        app.definir_assinatura_armada_em(Some(Instant::now() - Duration::from_millis(301)));
        assert!(!tecla(&mut app, Tecla::Enter));
        assert!(app.assinado.is_some(), "o Enter confirma no botão marcado");
        assert_eq!(app.aba, Aba::Assinar);

        /* O segundo toque do próprio `9` também confirma, passada a pausa. */
        let (mut app, _dir2) = app_em_revisao("revisao-9-dois");
        assert!(!tecla(&mut app, Tecla::Caractere('9')));
        assert!(app.confirmar_assinatura);
        app.definir_assinatura_armada_em(Some(Instant::now() - Duration::from_millis(301)));
        assert!(!tecla(&mut app, Tecla::Caractere('9')));
        assert!(app.assinado.is_some(), "o segundo toque assina");
    }

    #[test]
    fn o_auto_repeat_do_9_nao_arma_e_confirma_em_milissegundos() {
        let (mut app, _dir) = app_em_revisao("revisao-9-repeat");

        /* Dois toques colados (auto-repeat): o segundo chega antes dos 300 ms
        e não assina; a janela reinicia a cada tentativa precoce, então um
        toque segurado nunca assina. O instante do armar é re-fixado antes de
        cada toque precoce: o intervalo medido é ~0 e o teste não depende do
        relógio real — uma pausa do CI entre dois toques não pode virar
        assinatura. */
        assert!(!tecla(&mut app, Tecla::Caractere('9')));
        assert!(app.confirmar_assinatura, "o primeiro toque arma");
        assert!(
            app.assinatura_armada_em().is_some(),
            "o armar marca o instante"
        );
        app.definir_assinatura_armada_em(Some(Instant::now()));
        assert!(!tecla(&mut app, Tecla::Caractere('9')));
        assert!(app.assinado.is_none(), "o repeat não assina");
        assert!(
            app.confirmar_assinatura,
            "a confirmação segue armada para um toque real"
        );
        assert!(app.analise.is_some(), "a revisão segue aberta");

        /* O Enter seguido do 9 também não confirma antes da pausa. */
        app.definir_assinatura_armada_em(Some(Instant::now()));
        assert!(!tecla(&mut app, Tecla::Enter));
        assert!(app.assinado.is_none(), "Enter precoce não assina");
        assert!(app.confirmar_assinatura, "segue armado");

        /* Passados os 300 ms, o próximo toque assina. */
        app.definir_assinatura_armada_em(Some(Instant::now() - Duration::from_millis(301)));
        assert!(!tecla(&mut app, Tecla::Caractere('9')));
        assert!(app.assinado.is_some(), "passados 300 ms, o toque assina");
        assert!(
            app.assinatura_armada_em().is_none(),
            "depois de assinar, o instante cai"
        );
    }

    #[test]
    fn o_atalho_9_fora_da_revisao_e_ignorado() {
        let mut app = App::novo();
        app.com_chave_de_teste();
        app.ir_para(Aba::Qrcode);
        assert!(!tecla(&mut app, Tecla::Caractere('9')));
        assert_eq!(app.aba, Aba::Qrcode, "9 não troca de aba fora da revisão");
        assert!(!app.sair, "9 não encerra a sessão");
        assert!(app.assinado.is_none(), "9 não assina fora da revisão");
        assert!(app.analise.is_none(), "9 não abre revisão");
    }

    #[test]
    fn o_2_na_revisao_nao_troca_de_aba() {
        let (mut app, _dir) = app_em_revisao("revisao-2");
        assert!(!tecla(&mut app, Tecla::Caractere('2')));
        assert_eq!(app.aba, Aba::Assinar, "2 não troca de aba na revisão");
        assert!(app.analise.is_some(), "a revisão continua aberta");
        assert!(app.assinado.is_none(), "2 não assina");
    }

    #[test]
    fn o_3_na_revisao_nao_encerra_a_sessao() {
        let (mut app, _dir) = app_em_revisao("revisao-3");
        assert!(!tecla(&mut app, Tecla::Caractere('3')));
        assert!(!app.sair, "3 na revisão não encerra a sessão");
        assert!(app.analise.is_some(), "a revisão continua aberta");
        assert_eq!(app.aba, Aba::Assinar);
    }

    #[test]
    fn os_atalhos_1_2_e_3_nao_disparam_com_ctrl_ou_alt() {
        for (rotulo, mods) in [
            (
                "Alt",
                Modificadores {
                    alt: true,
                    ctrl: false,
                },
            ),
            (
                "Ctrl",
                Modificadores {
                    alt: false,
                    ctrl: true,
                },
            ),
        ] {
            let mut app = App::novo();
            app.com_chave_de_teste();
            app.ir_para(Aba::Qrcode);
            assert!(!teclado(&mut app, Tecla::Caractere('1'), mods));
            assert_eq!(app.aba, Aba::Qrcode, "{rotulo}+1 não troca de aba");
            app.ir_para(Aba::Chave);
            assert!(!teclado(&mut app, Tecla::Caractere('2'), mods));
            assert_eq!(app.aba, Aba::Chave, "{rotulo}+2 não troca de aba");
            assert!(!teclado(&mut app, Tecla::Caractere('3'), mods));
            assert_eq!(app.aba, Aba::Chave, "{rotulo}+3 não troca de aba");
        }
    }

    #[test]
    fn os_digitos_na_coleta_na_fonte_e_na_tela_inicial_nao_disparam_com_modificadores() {
        for (rotulo, mods) in [
            (
                "Alt",
                Modificadores {
                    alt: true,
                    ctrl: false,
                },
            ),
            (
                "Ctrl",
                Modificadores {
                    alt: false,
                    ctrl: true,
                },
            ),
        ] {
            /* Coleta: AltGr (Alt+1) não registra o lançamento. */
            let mut app = App::novo();
            app.escolher_idioma(Idioma::English);
            app.iniciar_coleta(Fonte::Moeda);
            assert!(!teclado(&mut app, Tecla::Caractere('1'), mods));
            assert_eq!(
                app.coleta.as_ref().expect("coleta").n,
                0,
                "{rotulo}+1 não registra o lançamento"
            );

            /* Fonte: Alt+1 não escolhe o automático. */
            let mut app = App::novo();
            app.escolher_idioma(Idioma::English);
            assert_eq!(app.foco_fonte, 0, "o foco nasce no automático");
            app.mover_fonte(1);
            assert!(!teclado(&mut app, Tecla::Caractere('1'), mods));
            assert_eq!(app.foco_fonte, 1, "{rotulo}+1 não move o foco da fonte");
            assert!(!teclado(&mut app, Tecla::Caractere('2'), mods));
            assert_eq!(
                app.foco_fonte, 1,
                "{rotulo}+2 não escolhe a moeda na tela de fonte"
            );
            assert!(app.coleta.is_none(), "nenhuma coleta abriu");

            /* Tela inicial: Alt+1 não abre o gerar. */
            let mut app = App::novo();
            assert!(app.inicial, "a tela inicial está aberta");
            assert!(!teclado(&mut app, Tecla::Caractere('1'), mods));
            assert!(
                !app.idioma_pendente,
                "{rotulo}+1 não abre a escolha de idioma (gerar)"
            );
            assert!(!teclado(&mut app, Tecla::Caractere('2'), mods));
            assert!(
                app.importacao.is_none(),
                "{rotulo}+2 não abre a importação (restaurar)"
            );
            assert!(!teclado(&mut app, Tecla::Caractere('3'), mods));
            assert!(!app.sobre, "{rotulo}+3 não abre o sobre");
        }
    }

    #[test]
    fn o_alt_9_na_revisao_nao_arma_nem_assina() {
        for (rotulo, mods) in [
            (
                "Alt+9",
                Modificadores {
                    alt: true,
                    ctrl: false,
                },
            ),
            (
                "Ctrl+9",
                Modificadores {
                    alt: false,
                    ctrl: true,
                },
            ),
        ] {
            let (mut app, _dir) = app_em_revisao("revisao-mod-9");
            assert!(
                !teclado(&mut app, Tecla::Caractere('9'), mods),
                "{rotulo} não encerra a sessão"
            );
            assert!(!app.confirmar_assinatura, "{rotulo} não arma a confirmação");
            assert!(app.assinado.is_none(), "{rotulo} não assina");
            assert!(app.analise.is_some(), "{rotulo} não descarta a revisão");
        }
    }
    #[test]
    fn os_atalhos_globais_trocam_tema_e_abrem_os_idiomas() {
        let mut app = App::novo();
        app.claro = false;

        assert!(!tecla(&mut app, Tecla::Caractere('-')));
        assert!(app.claro, "'-' troca o tema");
        assert!(!tecla(&mut app, Tecla::Caractere('t')));
        assert!(app.claro, "'t' não troca mais o tema");

        assert!(!tecla(&mut app, Tecla::Caractere('+')));
        assert!(app.idioma_ui_pendente, "'+' abre a tela de idiomas");
        assert!(!tecla(&mut app, Tecla::Caractere('-')));
        assert!(
            !app.claro,
            "'-' continua trocando o tema na tela de idiomas"
        );
        assert!(!tecla(&mut app, Tecla::Caractere('+')));
        assert!(app.idioma_ui_pendente, "'+' não reabre a tela já aberta");

        assert!(!tecla(&mut app, Tecla::Esc));
        assert!(!app.idioma_ui_pendente, "Esc fecha a tela de idiomas");
    }

    #[test]
    fn os_atalhos_globais_funcionam_fora_do_campo_de_texto_da_passphrase() {
        /* Janela passphrase: no campo de texto os sinais entram no texto; no
        botão, `-` troca o tema e `+` abre os idiomas. */
        let mut app = App::novo();
        app.abrir_passfrase(
            Segredo::novo("frase pendente".to_string()),
            Idioma::Portuguese,
            Fonte::Automatico,
        );
        app.claro = false;
        assert!(!tecla(&mut app, Tecla::Caractere('-')));
        assert!(!app.claro, "no campo de texto, '-' entra no texto");
        assert_eq!(app.passfrase.as_ref().expect("aberta").texto.as_str(), "-");
        app.focar_passfrase(cofre_btc::app::CampoPassfrase::BotaoCriar);
        assert!(!tecla(&mut app, Tecla::Caractere('-')));
        assert!(app.claro, "no botão, '-' troca o tema");
        assert!(!tecla(&mut app, Tecla::Caractere('+')));
        assert!(app.idioma_ui_pendente, "no botão, '+' abre os idiomas");
        app.fechar_idioma_ui();

        /* Importação: no campo da passphrase os sinais entram no texto; nos
        campos de palavra e nos botões, valem os atalhos globais. */
        let mut app = App::novo();
        app.abrir_importacao();
        app.claro = false;
        app.focar_importacao(CampoImportacao::Palavra(0));
        assert!(!tecla(&mut app, Tecla::Caractere('-')));
        assert!(app.claro, "na palavra, '-' troca o tema");
        let frase = std::iter::repeat_n("abandon", 23)
            .chain(std::iter::once("art"))
            .collect::<Vec<_>>()
            .join(" ");
        app.colar_importacao(&frase);
        assert_eq!(
            app.importacao.as_ref().expect("aberta").campo,
            CampoImportacao::Passphrase
        );
        assert!(!tecla(&mut app, Tecla::Caractere('-')));
        assert!(app.claro, "na passphrase, '-' não troca o tema");
        assert_eq!(app.importacao.as_ref().expect("aberta").passphrase, "-");
        assert!(!tecla(&mut app, Tecla::Caractere('+')));
        assert!(
            !app.idioma_ui_pendente,
            "na passphrase, '+' entra no texto e não abre os idiomas"
        );
        assert!(
            app.importacao
                .as_ref()
                .expect("aberta")
                .passphrase
                .ends_with('+'),
            "'+' entra no texto da passphrase"
        );
        app.focar_importacao(CampoImportacao::BotaoCancelar);
        assert!(!tecla(&mut app, Tecla::Caractere('+')));
        assert!(app.idioma_ui_pendente, "no botão, '+' abre os idiomas");
    }

    #[test]
    fn ctrl_e_alt_nao_digitam_na_passphrase_do_keygen() {
        let mut app = App::novo();
        app.abrir_passfrase(
            Segredo::novo("frase pendente".to_string()),
            Idioma::Portuguese,
            Fonte::Automatico,
        );
        let ctrl = Modificadores {
            ctrl: true,
            alt: false,
        };
        let alt = Modificadores {
            ctrl: false,
            alt: true,
        };
        assert!(!teclado(&mut app, Tecla::Caractere('a'), ctrl));
        assert_eq!(
            app.passfrase.as_ref().expect("aberta").texto.as_str(),
            "",
            "Ctrl+A não digita no campo da passphrase"
        );
        assert!(!teclado(&mut app, Tecla::Caractere('a'), alt));
        assert_eq!(
            app.passfrase.as_ref().expect("aberta").texto.as_str(),
            "",
            "Alt+A não digita no campo da passphrase"
        );
        assert!(
            teclado(&mut app, Tecla::Caractere('c'), ctrl),
            "Ctrl+C continua encerrando a sessão"
        );
    }

    #[test]
    fn ctrl_e_alt_nao_digitam_na_passphrase_da_importacao() {
        let mut app = App::novo();
        app.abrir_importacao();
        app.colar_importacao(&cofre_btc::app::frase_de_teste());
        assert_eq!(
            app.importacao.as_ref().expect("aberta").campo,
            CampoImportacao::Passphrase,
            "com as 24 palavras, o foco vai para a passphrase"
        );
        let ctrl = Modificadores {
            ctrl: true,
            alt: false,
        };
        let alt = Modificadores {
            ctrl: false,
            alt: true,
        };
        assert!(!teclado(&mut app, Tecla::Caractere('a'), ctrl));
        assert!(
            app.importacao
                .as_ref()
                .expect("aberta")
                .passphrase
                .is_empty(),
            "Ctrl+A não digita na passphrase da importação"
        );
        assert!(!teclado(&mut app, Tecla::Caractere('a'), alt));
        assert!(
            app.importacao
                .as_ref()
                .expect("aberta")
                .passphrase
                .is_empty(),
            "Alt+A não digita na passphrase da importação"
        );
        assert!(
            teclado(&mut app, Tecla::Caractere('c'), ctrl),
            "Ctrl+C continua encerrando a sessão"
        );
    }

    #[test]
    fn a_tela_de_idiomas_marca_escolha_e_resultado_e_pula_os_marcados() {
        let mut app = App::novo();
        app.idioma_ui = IdiomaUi::Pt;
        app.idioma_ui_auto = true;
        app.abrir_idioma_ui();

        assert!(app.item_idioma_ui_marcado(0), "automático em vigor");
        let idx_pt = 1 + IDIOMAS_UI.iter().position(|l| *l == IdiomaUi::Pt).unwrap();
        assert!(app.item_idioma_ui_marcado(idx_pt), "idioma efetivo marcado");
        assert_eq!(app.foco_idioma_ui, 0, "o foco abre no automático em vigor");

        for _ in 0..ITENS_IDIOMA_UI * 2 {
            app.mover_foco_idioma_ui(1);
            assert!(
                !app.item_idioma_ui_marcado(app.foco_idioma_ui),
                "o foco não para em item marcado"
            );
        }

        app.escolher_idioma_ui(IdiomaUi::En);
        assert_eq!(app.idioma_ui, IdiomaUi::En);
        assert!(!app.idioma_ui_auto);
        assert!(!app.idioma_ui_pendente, "a escolha fecha a tela");

        app.abrir_idioma_ui();
        assert!(
            !app.item_idioma_ui_marcado(0),
            "manual: automático disponível"
        );
        assert!(!app.item_idioma_ui_marcado(idx_pt));
        let idx_en = 1 + IDIOMAS_UI.iter().position(|l| *l == IdiomaUi::En).unwrap();
        assert!(app.item_idioma_ui_marcado(idx_en));
        assert_eq!(
            app.foco_idioma_ui, idx_en,
            "manual: o foco abre no idioma em vigor"
        );

        /* As setas pulam o marcado e alcançam o automático; Enter nele
        resolve pelo ambiente e fecha. */
        for _ in 0..ITENS_IDIOMA_UI {
            if app.foco_idioma_ui == 0 {
                break;
            }
            app.mover_foco_idioma_ui(1);
        }
        assert_eq!(app.foco_idioma_ui, 0, "as setas alcançam o automático");
        assert!(!tecla(&mut app, Tecla::Enter));
        assert!(app.idioma_ui_auto);
        assert!(!app.idioma_ui_pendente);
    }

    #[test]
    fn o_botao_de_idioma_abre_a_tela_e_nao_age_enquanto_ela_esta_aberta() {
        let mut app = App::novo();
        assert!(!tecla(&mut app, Tecla::Caractere('+')));
        assert!(app.idioma_ui_pendente);
        /* O botão do rodapé não age enquanto a tela está aberta: a ação de
        abrir não existe no mapa, então reabrir não faz nada. */
        app.abrir_idioma_ui();
        assert!(app.idioma_ui_pendente);
        assert!(!tecla(&mut app, Tecla::Esc));
        assert!(!app.idioma_ui_pendente);
        app.abrir_idioma_ui();
        assert!(app.idioma_ui_pendente);
    }
}
