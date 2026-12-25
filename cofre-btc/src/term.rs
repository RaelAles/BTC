//! Terminal sem dependência: modo bruto, tamanho, eventos e escrita ANSI.
//!
//! Substitui `crossterm` (e o `syscall` do `ratatui`) falando direto com
//! `termios`/`ioctl` do Linux via `extern "C"`. A decisão de plataforma é a
//! documentada no README: **só Linux**, uma definição de `struct termios`, um
//! caminho de código — menos superfície para revisar do que três plataformas.
//!
//! A parte que dá para testar sem terminal está separada da parte que mexe no
//! descritor: o decodificador de bytes em eventos e o codificador de estilo em
//! ANSI são funções puras, conferidas em `#[cfg(test)]`.

use crate::nucleo::segredo::{sobrescrever, Zeravel};
use crate::tela::Buffer;
use std::io::{self, Write};
use std::sync::atomic::{AtomicBool, Ordering};

/* ------------------------------------------------------------ termios/ioctl */

#[repr(C)]
#[derive(Clone, Copy)]
struct Termios {
    c_iflag: u32,
    c_oflag: u32,
    c_cflag: u32,
    c_lflag: u32,
    c_line: u8,
    c_cc: [u8; 32],
    c_ispeed: u32,
    c_ospeed: u32,
}

#[repr(C)]
#[derive(Default)]
struct Winsize {
    ws_row: u16,
    ws_col: u16,
    ws_xpixel: u16,
    ws_ypixel: u16,
}

/// `struct sigaction` do Linux x86_64 (glibc e musl usam o mesmo layout:
/// tratador, máscara de 128 bytes, flags, padding e restorer).
#[repr(C)]
struct SigAction {
    handler: usize,
    mask: [u64; 16],
    flags: i32,
    _reservado: i32,
    restorer: usize,
}

/// `stack_t` do Linux x86_64.
#[repr(C)]
struct StackT {
    ss_sp: *mut std::ffi::c_void,
    ss_flags: i32,
    _reservado: i32,
    ss_size: usize,
}

extern "C" {
    fn tcgetattr(fd: i32, termios: *mut Termios) -> i32;
    fn tcsetattr(fd: i32, acao: i32, termios: *const Termios) -> i32;
    fn ioctl(fd: i32, pedido: u64, ...) -> i32;
    fn isatty(fd: i32) -> i32;
    fn poll(fds: *mut PollFd, quantidade: u64, espera_ms: i32) -> i32;
    fn read(fd: i32, destino: *mut std::ffi::c_void, quanto: usize) -> isize;
    /* `write` é símbolo do runtime do std; o nome próprio evita a colisão
    sem trocar o símbolo ligado (a assinatura é a exata do `write` do std). */
    #[link_name = "write"]
    fn escrever(fd: i32, origem: *const std::ffi::c_void, quanto: usize) -> isize;
    fn sigaction(signum: i32, acao: *const SigAction, anterior: *mut SigAction) -> i32;
    fn sigaltstack(ss: *const StackT, anterior: *mut StackT) -> i32;
    fn raise(signum: i32) -> i32;
}

const STDIN: i32 = 0;
const STDOUT: i32 = 1;

// Sinais de morte do processo (asm-generic/signal.h).
const SIGHUP: i32 = 1;
const SIGINT: i32 = 2;
const SIGQUIT: i32 = 3;
const SIGTERM: i32 = 15;
const SIG_DFL: usize = 0;
// Executar o tratador na pilha alternativa (asm-generic/signal.h).
const SA_ONSTACK: i32 = 0x0800_0000;
// Syscall interrompida por sinal (asm-generic/errno-base.h): o `write` do
// tratador pode sair interrompido e precisa tentar de novo.
const EINTR: i32 = 4;

// Constantes do Linux (asm-generic/termbits.h).
const ISIG: u32 = 0o000001;
const ICANON: u32 = 0o000002;
const ECHO: u32 = 0o000010;
const IEXTEN: u32 = 0o100000;
const IXON: u32 = 0o002000;
const ICRNL: u32 = 0o000400;
const BRKINT: u32 = 0o000002;
const INPCK: u32 = 0o000020;
const ISTRIP: u32 = 0o000040;
const OPOST: u32 = 0o000001;
const VTIME: usize = 5;
const VMIN: usize = 6;
const TCSAFLUSH: i32 = 2;
const TIOCGWINSZ: u64 = 0x5413;

/* Espera de `ler` por bytes, em milissegundos: sem byte nesse tempo ela
devolve vazio e o laço de desenho confere se a janela mudou de tamanho. */
const ESPERA_MS: i32 = 100;
const POLLIN: i16 = 0x0001;

/// `struct pollfd` do Linux.
#[repr(C)]
struct PollFd {
    fd: i32,
    eventos: i16,
    retorno: i16,
}

/// `true` quando a entrada é um terminal de verdade.
pub fn e_terminal() -> bool {
    unsafe { isatty(STDIN) == 1 && isatty(STDOUT) == 1 }
}

/* Teto defensivo contra terminal hostil: o ioctl devolve qualquer
ws_col/ws_row, e o Buffer aloca largura×altura células (~40 bytes cada).
65535×65535 ≈ 4,3 bilhões de células derrubaria o processo por OOM;
1000×1000 cobre qualquer terminal real. */
const MAXIMO_COLUNAS: u16 = 1000;
const MAXIMO_LINHAS: u16 = 1000;

/// Limita o tamanho da janela ao teto defensivo.
fn limitar_tamanho(col: u16, lin: u16) -> (u16, u16) {
    (col.min(MAXIMO_COLUNAS), lin.min(MAXIMO_LINHAS))
}

/// Tamanho da janela em (colunas, linhas).
pub fn tamanho() -> Option<(u16, u16)> {
    if !e_terminal() {
        return None;
    }
    let mut janela = Winsize::default();
    let ok = unsafe { ioctl(STDOUT, TIOCGWINSZ, &mut janela as *mut Winsize) };
    if ok != 0 || janela.ws_col == 0 || janela.ws_row == 0 {
        return None;
    }
    Some(limitar_tamanho(janela.ws_col, janela.ws_row))
}

/// Modo bruto do terminal, restaurado quando o guarda cai.
pub struct ModoBruto {
    original: Termios,
}

/* ------------------------------------------------------ restauração por sinal */

/// Cópia do `termios` original, para o tratador de sinal devolver o terminal
/// ao modo canônico quando o processo morre sem passar pelo `Drop`.
///
/// # Segurança
/// O processo é single-threaded (só o laço da TUI existe) e o `static mut` é
/// escrito uma única vez, no `ModoBruto::entrar`, *antes* de `TERMINAL_ATIVO`
/// ficar `true`; o tratador só lê a cópia com a flag ligada. Um sinal que
/// chegue no meio da escrita vê a flag desligada e não restaura nada: o
/// terminal já está em modo bruto, e restaurar com a cópia pela metade
/// escreveria lixo nele.
static mut TERMINAL_ORIGINAL: Termios = Termios {
    c_iflag: 0,
    c_oflag: 0,
    c_cflag: 0,
    c_lflag: 0,
    c_line: 0,
    c_cc: [0u8; 32],
    c_ispeed: 0,
    c_ospeed: 0,
};

/// `true` enquanto o terminal está em modo bruto: o tratador de sinal só
/// restaura quando há o que restaurar.
static TERMINAL_ATIVO: AtomicBool = AtomicBool::new(false);

/// Tratador de sinais que matam o processo (SIGTERM, SIGHUP, SIGQUIT,
/// SIGINT): nessa morte o `Drop` da `Sessao`/`ModoBruto` não roda, e sem isto
/// o terminal ficaria preso em modo bruto e na tela alternativa. Só syscalls
/// async-signal-safe (`write`/`tcsetattr`/`sigaction`/`raise`): sem alocação
/// e sem locks. Depois de restaurar, devolve o sinal ao comportamento padrão
/// e o re-envia, para o processo morrer com o status do sinal (o núcleo não
/// é gravado: o endurecimento desliga o core dump).
extern "C" fn tratar_sinal(signum: i32) {
    if TERMINAL_ATIVO.load(Ordering::Relaxed) {
        // O mesmo roteiro de saída do `Sessao::drop`: tela alternativa off,
        // mouse off, colagem off, cores reset e cursor visível.
        let saida = b"\x1b[?1006l\x1b[?1003l\x1b[?1000l\x1b[?2004l\x1b[0m\x1b[?25h\x1b[?1049l";
        let original = std::ptr::addr_of!(TERMINAL_ORIGINAL);
        unsafe {
            /* O `write` pode sair pela metade ou ser interrompido por outro
            sinal (EINTR): o laço insiste até tudo sair, sem alocação e sem
            locks. Um erro de verdade encerra o laço e o roteiro segue com o
            que deu. */
            let mut pos = 0usize;
            while pos < saida.len() {
                let escrito = escrever(STDOUT, saida[pos..].as_ptr().cast(), saida.len() - pos);
                if escrito > 0 {
                    pos += escrito as usize;
                } else if escrito == 0
                    || std::io::Error::last_os_error().raw_os_error() != Some(EINTR)
                {
                    break;
                }
            }
            tcsetattr(STDIN, TCSAFLUSH, original);
        }
    }
    let padrao = SigAction {
        handler: SIG_DFL,
        mask: [0u64; 16],
        flags: 0,
        _reservado: 0,
        restorer: 0,
    };
    unsafe {
        sigaction(signum, &padrao, std::ptr::null_mut());
        raise(signum);
    }
}

/// Pilha alternativa do tratador de sinal. Só é escrita antes de instalar os
/// tratadores; o processo é single-threaded.
const TAMANHO_PILHA_SINAL: usize = 64 * 1024;
static mut PILHA_SINAL: [u8; TAMANHO_PILHA_SINAL] = [0u8; TAMANHO_PILHA_SINAL];

/// Instala os tratadores de morte antes de entrar no modo bruto (o `main`
/// chama antes do `Sessao::entrar`): a flag nasce desligada, então o tratador
/// é inócuo até o modo bruto existir, e não há janela entre o modo bruto e o
/// tratador instalado em que um sinal deixaria o terminal preso. Não é
/// preciso desinstalar: o processo termina ou segue até o `Drop` da sessão,
/// que restaura o terminal pela via normal.
///
/// Usa `sigaction` (não `signal`), com `SA_ONSTACK` e uma pilha alternativa
/// para o tratador continuar rodando mesmo se a pilha normal estiver
/// comprometida. Fica de fora `SIGSEGV`/`SIGABRT` (o runtime do Rust instala
/// o próprio tratador para relatar estouro de pilha) e `SIGPIPE` (o `std`
/// ignora o sinal; instalar um tratador aqui transformaria um `write` em
/// saída fechada em término do processo).
pub fn instalar_tratadores_de_sinal() {
    let pilha = StackT {
        ss_sp: std::ptr::addr_of_mut!(PILHA_SINAL).cast(),
        ss_flags: 0,
        _reservado: 0,
        ss_size: TAMANHO_PILHA_SINAL,
    };
    unsafe {
        let _ = sigaltstack(&pilha, std::ptr::null_mut());
    }
    let acao = SigAction {
        handler: tratar_sinal as *const () as usize,
        mask: [0u64; 16],
        flags: SA_ONSTACK,
        _reservado: 0,
        restorer: 0,
    };
    for sinal in [SIGHUP, SIGINT, SIGQUIT, SIGTERM] {
        unsafe {
            let _ = sigaction(sinal, &acao, std::ptr::null_mut());
        }
    }
}

impl ModoBruto {
    /// Entra em modo bruto (sem eco, sem canonical, sem sinais de teclado) e
    /// devolve o guarda. `None` quando a entrada não é um terminal.
    pub fn entrar() -> Option<ModoBruto> {
        if !e_terminal() {
            return None;
        }
        let mut original = Termios {
            c_iflag: 0,
            c_oflag: 0,
            c_cflag: 0,
            c_lflag: 0,
            c_line: 0,
            c_cc: [0u8; 32],
            c_ispeed: 0,
            c_ospeed: 0,
        };
        if unsafe { tcgetattr(STDIN, &mut original) } != 0 {
            return None;
        }
        let mut bruto = original;
        bruto.c_lflag &= !(ICANON | ECHO | ISIG | IEXTEN);
        bruto.c_iflag &= !(IXON | ICRNL | BRKINT | INPCK | ISTRIP);
        bruto.c_oflag &= !OPOST;
        bruto.c_cc[VMIN] = 1;
        bruto.c_cc[VTIME] = 0;
        if unsafe { tcsetattr(STDIN, TCSAFLUSH, &bruto) } != 0 {
            return None;
        }
        /* Guarda a cópia para o tratador de sinal e só então liga a flag:
        entre os dois passos o terminal já está em modo bruto (o `tcsetattr`
        de cima rodou), mas um sinal encontra a flag desligada e não
        restaura — restaurar com a cópia só pela metade escreveria lixo. */
        unsafe {
            std::ptr::write_volatile(std::ptr::addr_of_mut!(TERMINAL_ORIGINAL), original);
        }
        TERMINAL_ATIVO.store(true, Ordering::SeqCst);
        Some(ModoBruto { original })
    }
}

impl Drop for ModoBruto {
    fn drop(&mut self) {
        /* O `tcsetattr` vem antes de a flag cair: um sinal entre os dois
        ainda vê a flag ligada e restaura de novo — a segunda restauração é
        inócua —, e a flag só cai com o terminal já devolvido ao modo
        original. Com a ordem inversa, um sinal nesse meio pularia a
        restauração e o terminal morreria em modo bruto. */
        unsafe {
            tcsetattr(STDIN, TCSAFLUSH, &self.original);
        }
        TERMINAL_ATIVO.store(false, Ordering::SeqCst);
    }
}

/* ---------------------------------------------------------------- eventos */

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Modificadores {
    pub alt: bool,
    pub ctrl: bool,
}

impl Modificadores {
    pub const NENHUM: Modificadores = Modificadores {
        alt: false,
        ctrl: false,
    };

    fn de_bits(bits: u8) -> Modificadores {
        // xterm: 1 shift, 2 alt, 4 ctrl (o valor vem como bits + 1); o shift
        // não é usado por nenhum atalho e não entra na estrutura.
        Modificadores {
            alt: bits & 2 != 0,
            ctrl: bits & 4 != 0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tecla {
    Caractere(char),
    Enter,
    Esc,
    Tab,
    BackTab,
    Backspace,
    Delete,
    Insert,
    Home,
    End,
    PageUp,
    PageDown,
    Cima,
    Baixo,
    Esquerda,
    Direita,
    F(u8),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Botao {
    Esquerdo,
    Meio,
    Direito,
    Solto,
    RodarCima,
    RodarBaixo,
    /// Movimento sem botão (ou com botão apertado): só atualiza o ponteiro.
    Movimento,
}

#[derive(PartialEq, Eq)]
pub enum Evento {
    Tecla(Tecla, Modificadores),
    Mouse {
        botao: Botao,
        coluna: u16,
        linha: u16,
        modificadores: Modificadores,
    },
    Colar(String),
    Foco(bool),
}

/* O texto colado pode ser mnemônico/passphrase: o `Debug` nunca mostra o
conteúdo (só o tamanho) e o `Drop` zera o `String` antes da liberação. O
`Clone` foi removido de propósito: copiar um `Colar` duplicaria o segredo. */
impl std::fmt::Debug for Evento {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Evento::Tecla(tecla, mods) => f.debug_tuple("Tecla").field(tecla).field(mods).finish(),
            Evento::Mouse {
                botao,
                coluna,
                linha,
                modificadores,
            } => f
                .debug_struct("Mouse")
                .field("botao", botao)
                .field("coluna", coluna)
                .field("linha", linha)
                .field("modificadores", modificadores)
                .finish(),
            Evento::Colar(texto) => write!(f, "Colar({} bytes)", texto.len()),
            Evento::Foco(foco) => f.debug_tuple("Foco").field(foco).finish(),
        }
    }
}

impl Drop for Evento {
    fn drop(&mut self) {
        if let Evento::Colar(texto) = self {
            texto.zerar();
        }
    }
}

/// Estado do decodificador: colagem entre eventos exige memória, e uma
/// sequência partida entre duas leituras fica pendente até completar.
#[derive(Default)]
pub struct Decodificador {
    colando: bool,
    acumulado: String,
    resto: Vec<u8>,
}

impl Drop for Decodificador {
    fn drop(&mut self) {
        /* Uma colagem pode ter chegado pela metade (marcador de início sem o
        de fim): o texto acumulado é segredo em potencial e não pode ficar na
        memória liberada. O `resto` é zerado junto, por consistência. */
        self.acumulado.zerar();
        self.resto.zerar();
    }
}

impl Decodificador {
    pub fn novo() -> Decodificador {
        Decodificador::default()
    }

    pub fn colando(&self) -> bool {
        self.colando
    }

    /// Consome o máximo de eventos que os bytes permitem, na ordem.
    pub fn decodificar(&mut self, bytes: &[u8]) -> Vec<Evento> {
        let mut eventos = Vec::new();
        // Bytes que sobraram de uma leitura anterior entram na frente: uma
        // sequência pode chegar partida entre dois `read`.
        let mut combinado = Vec::new();
        let bytes: &[u8] = if self.resto.is_empty() {
            bytes
        } else {
            combinado = std::mem::take(&mut self.resto);
            combinado.extend_from_slice(bytes);
            &combinado
        };
        let mut pos = 0usize;
        while pos < bytes.len() {
            // Dentro de uma colagem, tudo é texto até a marca de fim; o texto
            // pode chegar partido entre duas leituras.
            if self.colando {
                const FIM: &[u8] = b"\x1b[201~";
                match procurar(bytes, pos, FIM) {
                    Some(i) => {
                        self.acumulado
                            .push_str(&String::from_utf8_lossy(&bytes[pos..i]));
                        self.colando = false;
                        let texto = std::mem::take(&mut self.acumulado);
                        eventos.push(Evento::Colar(texto));
                        pos = i + FIM.len();
                    }
                    None => {
                        self.acumulado
                            .push_str(&String::from_utf8_lossy(&bytes[pos..]));
                        pos = bytes.len();
                    }
                }
                continue;
            }
            if !bytes[pos].is_ascii() {
                // UTF-8: junta os bytes da sequência e vira caractere.
                let largura = match bytes[pos] {
                    0x00..=0x7f => 1,
                    0xc0..=0xdf => 2,
                    0xe0..=0xef => 3,
                    0xf0..=0xf7 => 4,
                    _ => 1,
                };
                if pos + largura > bytes.len() {
                    // Caractere partido: guarda para a próxima leitura.
                    self.guardar_resto(&bytes[pos..]);
                    break;
                }
                let fim = pos + largura;
                if let Ok(texto) = std::str::from_utf8(&bytes[pos..fim]) {
                    for c in texto.chars() {
                        eventos.push(Evento::Tecla(Tecla::Caractere(c), Modificadores::NENHUM));
                    }
                }
                pos = fim;
                continue;
            }
            match bytes[pos] {
                0x1b => {
                    // ESC sozinho ou início de sequência.
                    if pos + 1 >= bytes.len() {
                        eventos.push(Evento::Tecla(Tecla::Esc, Modificadores::NENHUM));
                        pos += 1;
                        continue;
                    }
                    match bytes[pos + 1] {
                        b'[' => match self.sequencia_csi(&bytes[pos..]) {
                            Some((evento, usado)) => {
                                if let Some(evento) = evento {
                                    eventos.push(evento);
                                }
                                pos += usado;
                            }
                            None => {
                                // Sequência CSI incompleta: guarda os bytes
                                // para a próxima leitura em vez de perdê-los
                                // como `Esc` + literais.
                                self.guardar_resto(&bytes[pos..]);
                                break;
                            }
                        },
                        b'O' => {
                            if pos + 3 > bytes.len() {
                                self.guardar_resto(&bytes[pos..]);
                                break;
                            }
                            match self.sequencia_ss3(&bytes[pos..]) {
                                Some((evento, usado)) => {
                                    eventos.push(evento);
                                    pos += usado;
                                }
                                None => {
                                    eventos.push(Evento::Tecla(Tecla::Esc, Modificadores::NENHUM));
                                    pos += 1;
                                }
                            }
                        }
                        0x1b => {
                            eventos.push(Evento::Tecla(Tecla::Esc, Modificadores::NENHUM));
                            pos += 1;
                        }
                        _ => {
                            // Alt + tecla.
                            let resto = &bytes[pos + 1..pos + 2];
                            if let Ok(texto) = std::str::from_utf8(resto) {
                                if let Some(c) = texto.chars().next() {
                                    eventos.push(Evento::Tecla(
                                        Tecla::Caractere(c),
                                        Modificadores {
                                            alt: true,
                                            ..Modificadores::NENHUM
                                        },
                                    ));
                                }
                            }
                            pos += 2;
                        }
                    }
                }
                0x0d | 0x0a => {
                    eventos.push(Evento::Tecla(Tecla::Enter, Modificadores::NENHUM));
                    pos += 1;
                }
                0x7f => {
                    eventos.push(Evento::Tecla(Tecla::Backspace, Modificadores::NENHUM));
                    pos += 1;
                }
                0x09 => {
                    eventos.push(Evento::Tecla(Tecla::Tab, Modificadores::NENHUM));
                    pos += 1;
                }
                0x00..=0x1f => {
                    // Ctrl + letra vira o caractere de controle correspondente.
                    let letra = (bytes[pos] + 0x60) as char;
                    eventos.push(Evento::Tecla(
                        Tecla::Caractere(letra),
                        Modificadores {
                            ctrl: true,
                            ..Modificadores::NENHUM
                        },
                    ));
                    pos += 1;
                }
                b => {
                    eventos.push(Evento::Tecla(
                        Tecla::Caractere(b as char),
                        Modificadores::NENHUM,
                    ));
                    pos += 1;
                }
            }
        }
        combinado.zerar();
        eventos
    }

    /// Guarda bytes para a próxima leitura, zerando o buffer anterior antes de
    /// reutilizá-lo: uma sequência/colagem partida pode conter segredo.
    fn guardar_resto(&mut self, bytes: &[u8]) {
        self.resto.zerar();
        self.resto.extend_from_slice(bytes);
    }

    fn sequencia_csi(&mut self, bytes: &[u8]) -> Option<(Option<Evento>, usize)> {
        // bytes[0] = ESC, bytes[1] = '['
        let mut pos = 2usize;
        let inicio = pos;
        // Parâmetros: dígitos e ';' até o byte final (0x40..=0x7e).
        while pos < bytes.len() && !(0x40..=0x7e).contains(&bytes[pos]) {
            pos += 1;
        }
        if pos >= bytes.len() {
            return None;
        }
        let finalizador = bytes[pos];
        let parametros = std::str::from_utf8(&bytes[inicio..pos]).ok()?;
        let usado = pos + 1;

        // Colagem entre colchetes: 200~ abre, 201~ fecha.
        if finalizador == b'~' {
            match parametros {
                "200" => {
                    self.colando = true;
                    self.acumulado.zerar();
                    return Some((None, usado));
                }
                "201" => {
                    self.colando = false;
                    let texto = std::mem::take(&mut self.acumulado);
                    return Some((Some(Evento::Colar(texto)), usado));
                }
                _ => {}
            }
        }

        let partes: Vec<&str> = parametros.split(';').collect();
        let numeros: Vec<u32> = partes
            .iter()
            .map(|p| p.parse::<u32>().unwrap_or(0))
            .collect();

        let evento = match finalizador {
            b'A' => Some(Evento::Tecla(Tecla::Cima, Modificadores::NENHUM)),
            b'B' => Some(Evento::Tecla(Tecla::Baixo, Modificadores::NENHUM)),
            b'C' => Some(Evento::Tecla(Tecla::Direita, Modificadores::NENHUM)),
            b'D' => Some(Evento::Tecla(Tecla::Esquerda, Modificadores::NENHUM)),
            b'H' => Some(Evento::Tecla(Tecla::Home, Modificadores::NENHUM)),
            b'F' => Some(Evento::Tecla(Tecla::End, Modificadores::NENHUM)),
            b'Z' => Some(Evento::Tecla(Tecla::BackTab, Modificadores::NENHUM)),
            b'~' => {
                let numero = numeros.first().copied().unwrap_or(0);
                let modificador = numeros
                    .get(1)
                    .map(|m| Modificadores::de_bits(m.saturating_sub(1) as u8))
                    .unwrap_or(Modificadores::NENHUM);
                match numero {
                    1 | 7 => Some(Evento::Tecla(Tecla::Home, modificador)),
                    2 => Some(Evento::Tecla(Tecla::Insert, modificador)),
                    3 => Some(Evento::Tecla(Tecla::Delete, modificador)),
                    4 | 8 => Some(Evento::Tecla(Tecla::End, modificador)),
                    5 => Some(Evento::Tecla(Tecla::PageUp, modificador)),
                    6 => Some(Evento::Tecla(Tecla::PageDown, modificador)),
                    11 => Some(Evento::Tecla(Tecla::F(1), modificador)),
                    12 => Some(Evento::Tecla(Tecla::F(2), modificador)),
                    13 => Some(Evento::Tecla(Tecla::F(3), modificador)),
                    14 => Some(Evento::Tecla(Tecla::F(4), modificador)),
                    15 => Some(Evento::Tecla(Tecla::F(5), modificador)),
                    17 => Some(Evento::Tecla(Tecla::F(6), modificador)),
                    18 => Some(Evento::Tecla(Tecla::F(7), modificador)),
                    19 => Some(Evento::Tecla(Tecla::F(8), modificador)),
                    20 => Some(Evento::Tecla(Tecla::F(9), modificador)),
                    21 => Some(Evento::Tecla(Tecla::F(10), modificador)),
                    23 => Some(Evento::Tecla(Tecla::F(11), modificador)),
                    24 => Some(Evento::Tecla(Tecla::F(12), modificador)),
                    _ => None,
                }
            }
            b'M' | b'm' => {
                // Mouse SGR: ESC [ < botao ; coluna ; linha M/m
                let mut texto = parametros;
                if let Some(resto) = texto.strip_prefix('<') {
                    texto = resto;
                }
                let campos: Vec<u32> = texto
                    .split(';')
                    .map(|p| p.parse::<u32>().unwrap_or(0))
                    .collect();
                if campos.len() < 3 {
                    return Some((None, usado));
                }
                let codigo = campos[0];
                // Clamp antes do `as u16`: um terminal hostil manda
                // coordenada ≥ 65536, o truncamento daria 0 e o -1
                // entraria em underflow. Coordenada absurda simplesmente
                // não acerta alvo nenhum.
                let coluna = campos[1].min(u16::MAX as u32).max(1) as u16 - 1;
                let linha = campos[2].min(u16::MAX as u32).max(1) as u16 - 1;
                let solto = finalizador == b'm';
                let botao = if codigo & 32 != 0 {
                    // Bit 32 é movimento; o de baixo diz se há botão apertado.
                    Botao::Movimento
                } else if solto {
                    Botao::Solto
                } else if codigo & 64 != 0 {
                    if codigo & 1 == 0 {
                        Botao::RodarCima
                    } else {
                        Botao::RodarBaixo
                    }
                } else {
                    match codigo & 3 {
                        0 => Botao::Esquerdo,
                        1 => Botao::Meio,
                        _ => Botao::Direito,
                    }
                };
                let modificadores = Modificadores {
                    alt: codigo & 8 != 0,
                    ctrl: codigo & 16 != 0,
                };
                Some(Evento::Mouse {
                    botao,
                    coluna,
                    linha,
                    modificadores,
                })
            }
            b'I' => Some(Evento::Foco(true)),
            b'O' => Some(Evento::Foco(false)),
            _ => None,
        };
        Some((evento, usado))
    }

    fn sequencia_ss3(&self, bytes: &[u8]) -> Option<(Evento, usize)> {
        // ESC O P/Q/R/S = F1..F4
        let terceiro = *bytes.get(2)?;
        let tecla = match terceiro {
            b'P' => Tecla::F(1),
            b'Q' => Tecla::F(2),
            b'R' => Tecla::F(3),
            b'S' => Tecla::F(4),
            b'A' => Tecla::Cima,
            b'B' => Tecla::Baixo,
            b'C' => Tecla::Direita,
            b'D' => Tecla::Esquerda,
            b'H' => Tecla::Home,
            b'F' => Tecla::End,
            _ => return None,
        };
        Some((Evento::Tecla(tecla, Modificadores::NENHUM), 3))
    }
}

/// Primeira ocorrência de `agulha` em `palheiro` a partir de `inicio`.
fn procurar(palheiro: &[u8], inicio: usize, agulha: &[u8]) -> Option<usize> {
    if agulha.is_empty() || palheiro.len() < agulha.len() {
        return None;
    }
    (inicio..=palheiro.len() - agulha.len()).find(|i| &palheiro[*i..*i + agulha.len()] == agulha)
}

/* ------------------------------------------------------- sessão de terminal */

/// O terminal de verdade: entra na tela alternativa, liga mouse e colagem, e
/// restaura tudo ao cair.
pub struct Sessao {
    _bruto: ModoBruto,
    saida: io::Stdout,
    anterior: Option<Buffer>,
}

impl Sessao {
    pub fn entrar() -> Option<Sessao> {
        let bruto = ModoBruto::entrar()?;
        let mut saida = io::stdout();
        // Tela alternativa, esconde cursor, liga colagem e mouse SGR com
        // movimento (1003), para o hover saber onde o ponteiro está.
        let _ =
            saida.write_all(b"\x1b[?1049h\x1b[?25l\x1b[?2004h\x1b[?1000h\x1b[?1003h\x1b[?1006h");
        let _ = saida.flush();
        Some(Sessao {
            _bruto: bruto,
            saida,
            anterior: None,
        })
    }

    pub fn tamanho(&self) -> (u16, u16) {
        tamanho().unwrap_or((80, 24))
    }

    pub fn desenhar(&mut self, quadro: &Buffer) {
        /* A janela mudou de tamanho: o terminal reflui o que já estava na tela,
        e o quadro anterior não serve mais de referência para o diff (célula
        igual aqui pode estar diferente lá). Limpa a tela e escreve o quadro
        inteiro, sem deixar rastro do tamanho antigo. */
        if precisa_limpar(self.anterior.as_ref(), quadro) {
            let _ = self.saida.write_all(b"\x1b[0m\x1b[2J");
            self.anterior = None;
        }
        let mut diferenca = quadro.diferenca(self.anterior.as_ref());
        if !diferenca.is_empty() {
            let _ = self.saida.write_all(diferenca.as_bytes());
            let _ = self.saida.flush();
        }
        diferenca.zerar();
        self.anterior = Some(quadro.clone());
    }

    /// Lê bytes da entrada padrão. Espera no máximo `ESPERA_MS`: sem byte
    /// nesse tempo devolve vazio, e o laço de desenho acorda para conferir se
    /// a janela mudou de tamanho. (Um tratador de `SIGWINCH` não bastaria: o
    /// `read` do `std` engole o `EINTR` e voltaria a bloquear.)
    ///
    /// A leitura é do descritor, sem o `Stdin` do `std`: ele guarda o que
    /// passou do pedido num buffer próprio, invisível para o `poll`, e uma
    /// colagem grande ficaria parada até chegar mais alguma coisa.
    pub fn ler(&mut self) -> Vec<u8> {
        let mut entrada = PollFd {
            fd: STDIN,
            eventos: POLLIN,
            retorno: 0,
        };
        let pronto = unsafe { poll(&mut entrada, 1, ESPERA_MS) };
        if pronto <= 0 || entrada.retorno & POLLIN == 0 {
            return Vec::new();
        }
        let mut buffer = [0u8; 256];
        let lidos = unsafe { read(STDIN, buffer.as_mut_ptr().cast(), buffer.len()) };
        if lidos <= 0 {
            sobrescrever(&mut buffer);
            return Vec::new();
        }
        let bytes = buffer[..lidos as usize].to_vec();
        sobrescrever(&mut buffer);
        bytes
    }
}

/// `true` quando o quadro mudou de tamanho e a tela precisa ser limpa em vez
/// de atualizada célula a célula.
fn precisa_limpar(anterior: Option<&Buffer>, quadro: &Buffer) -> bool {
    anterior.is_some_and(|a| a.area != quadro.area)
}

impl Drop for Sessao {
    fn drop(&mut self) {
        let _ = self
            .saida
            .write_all(b"\x1b[?1006l\x1b[?1003l\x1b[?1000l\x1b[?2004l\x1b[0m\x1b[?25h\x1b[?1049l");
        let _ = self.saida.flush();
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::tela::Rect;

    #[test]
    fn quadro_de_outro_tamanho_pede_limpeza() {
        /* O diff só serve entre quadros do mesmo tamanho: no redimensionamento
        o terminal reflui o texto e a tela precisa ser limpa. */
        let antes = Buffer::novo(Rect::new(0, 0, 80, 24));
        let igual = Buffer::novo(Rect::new(0, 0, 80, 24));
        let menor = Buffer::novo(Rect::new(0, 0, 60, 20));
        assert!(!precisa_limpar(None, &antes), "o primeiro quadro não limpa");
        assert!(
            !precisa_limpar(Some(&antes), &igual),
            "mesmo tamanho, só diff"
        );
        assert!(precisa_limpar(Some(&antes), &menor), "encolheu");
        assert!(precisa_limpar(Some(&menor), &antes), "cresceu");
    }

    #[test]
    fn teclas_simples() {
        let mut d = Decodificador::novo();
        assert_eq!(
            d.decodificar(b"a\x0d\x7f\x09"),
            vec![
                Evento::Tecla(Tecla::Caractere('a'), Modificadores::NENHUM),
                Evento::Tecla(Tecla::Enter, Modificadores::NENHUM),
                Evento::Tecla(Tecla::Backspace, Modificadores::NENHUM),
                Evento::Tecla(Tecla::Tab, Modificadores::NENHUM),
            ]
        );
    }

    #[test]
    fn setas_e_navegacao() {
        let mut d = Decodificador::novo();
        assert_eq!(
            d.decodificar(b"\x1b[A\x1b[B\x1b[C\x1b[D"),
            vec![
                Evento::Tecla(Tecla::Cima, Modificadores::NENHUM),
                Evento::Tecla(Tecla::Baixo, Modificadores::NENHUM),
                Evento::Tecla(Tecla::Direita, Modificadores::NENHUM),
                Evento::Tecla(Tecla::Esquerda, Modificadores::NENHUM),
            ]
        );
        assert_eq!(
            d.decodificar(b"\x1b[5~\x1b[6~\x1b[3~\x1b[H\x1b[F"),
            vec![
                Evento::Tecla(Tecla::PageUp, Modificadores::NENHUM),
                Evento::Tecla(Tecla::PageDown, Modificadores::NENHUM),
                Evento::Tecla(Tecla::Delete, Modificadores::NENHUM),
                Evento::Tecla(Tecla::Home, Modificadores::NENHUM),
                Evento::Tecla(Tecla::End, Modificadores::NENHUM),
            ]
        );
    }

    #[test]
    fn csi_com_parametro_zero_nao_entra_em_panico() {
        let mut d = Decodificador::novo();
        assert_eq!(
            d.decodificar(b"\x1b[5;0~"),
            vec![Evento::Tecla(Tecla::PageUp, Modificadores::NENHUM)]
        );
    }

    #[test]
    fn sequencia_partida_entre_leituras_e_reprocessada() {
        let mut d = Decodificador::novo();
        assert!(d.decodificar(b"\x1b[").is_empty());
        assert_eq!(
            d.decodificar(b"A"),
            vec![Evento::Tecla(Tecla::Cima, Modificadores::NENHUM)]
        );
        // UTF-8 partido: o primeiro byte fica pendente até o segundo chegar.
        assert!(d.decodificar(&"ç".as_bytes()[..1]).is_empty());
        assert_eq!(
            d.decodificar(&"ç".as_bytes()[1..]),
            vec![Evento::Tecla(Tecla::Caractere('ç'), Modificadores::NENHUM)]
        );
    }

    #[test]
    fn esc_sozinho_e_alt() {
        let mut d = Decodificador::novo();
        assert_eq!(
            d.decodificar(b"\x1b"),
            vec![Evento::Tecla(Tecla::Esc, Modificadores::NENHUM)]
        );
        assert_eq!(
            d.decodificar(b"\x1bx"),
            vec![Evento::Tecla(
                Tecla::Caractere('x'),
                Modificadores {
                    alt: true,
                    ..Modificadores::NENHUM
                }
            )]
        );
    }

    #[test]
    fn ctrl_vira_caractere() {
        let mut d = Decodificador::novo();
        assert_eq!(
            d.decodificar(&[0x03]),
            vec![Evento::Tecla(
                Tecla::Caractere('c'),
                Modificadores {
                    ctrl: true,
                    ..Modificadores::NENHUM
                }
            )]
        );
    }

    #[test]
    fn utf8_vira_caractere() {
        let mut d = Decodificador::novo();
        assert_eq!(
            d.decodificar("ç".as_bytes()),
            vec![Evento::Tecla(Tecla::Caractere('ç'), Modificadores::NENHUM)]
        );
        assert_eq!(
            d.decodificar("▲".as_bytes()),
            vec![Evento::Tecla(Tecla::Caractere('▲'), Modificadores::NENHUM)]
        );
    }

    #[test]
    fn mouse_sgr() {
        let mut d = Decodificador::novo();
        assert_eq!(
            d.decodificar(b"\x1b[<0;10;5M"),
            vec![Evento::Mouse {
                botao: Botao::Esquerdo,
                coluna: 9,
                linha: 4,
                modificadores: Modificadores::NENHUM,
            }]
        );
        assert_eq!(
            d.decodificar(b"\x1b[<0;10;5m"),
            vec![Evento::Mouse {
                botao: Botao::Solto,
                coluna: 9,
                linha: 4,
                modificadores: Modificadores::NENHUM,
            }]
        );
        assert_eq!(
            d.decodificar(b"\x1b[<65;3;7M"),
            vec![Evento::Mouse {
                botao: Botao::RodarBaixo,
                coluna: 2,
                linha: 6,
                modificadores: Modificadores::NENHUM,
            }]
        );
        assert_eq!(
            d.decodificar(b"\x1b[<64;3;7M"),
            vec![Evento::Mouse {
                botao: Botao::RodarCima,
                coluna: 2,
                linha: 6,
                modificadores: Modificadores::NENHUM,
            }]
        );
    }

    #[test]
    fn mouse_sgr_com_coordenada_gigante_nao_entra_em_panico() {
        // Terminal hostil manda coordenada ≥ 65536: o clamp antes da
        // subtração impede o underflow, e a coordenada absurda simplesmente
        // não acerta alvo nenhum.
        let mut d = Decodificador::novo();
        let eventos = d.decodificar(b"\x1b[<0;70000;70000M");
        assert_eq!(eventos.len(), 1, "um evento de mouse");
        match &eventos[0] {
            Evento::Mouse { coluna, linha, .. } => {
                // 70000 vira 65535 no clamp e 65534 depois do -1.
                assert_eq!(*coluna, 65534);
                assert_eq!(*linha, 65534);
            }
            outro => panic!("esperava Evento::Mouse, veio {outro:?}"),
        }
    }

    #[test]
    fn limitar_tamanho_corta_exagero_e_mantem_o_normal() {
        assert_eq!(limitar_tamanho(65535, 65535), (1000, 1000));
        assert_eq!(limitar_tamanho(80, 24), (80, 24));
        assert_eq!(limitar_tamanho(1000, 1000), (1000, 1000));
    }

    #[test]
    fn mouse_de_movimento() {
        let mut d = Decodificador::novo();
        assert_eq!(
            d.decodificar(b"\x1b[<35;12;8M"),
            vec![Evento::Mouse {
                botao: Botao::Movimento,
                coluna: 11,
                linha: 7,
                modificadores: Modificadores::NENHUM,
            }]
        );
    }

    #[test]
    fn colagem_entre_colchetes() {
        let mut d = Decodificador::novo();
        let eventos = d.decodificar(b"\x1b[200~abc\x1b[201~");
        assert_eq!(eventos, vec![Evento::Colar("abc".into())]);
        assert!(!d.colando());
    }

    #[test]
    fn o_debug_do_evento_de_colagem_nao_vaza_o_texto() {
        let evento = Evento::Colar("abandon abandon abandon".into());
        let formatado = format!("{evento:?}");
        assert!(
            !formatado.contains("abandon"),
            "o Debug não mostra o texto colado: {formatado}"
        );
        assert!(formatado.contains("Colar"), "{formatado}");
    }

    #[test]
    fn foco_e_redimensionar() {
        let mut d = Decodificador::novo();
        assert_eq!(d.decodificar(b"\x1b[I"), vec![Evento::Foco(true)]);
        assert_eq!(d.decodificar(b"\x1b[O"), vec![Evento::Foco(false)]);
    }

    #[test]
    fn terminal_de_verdade_e_reconhecido() {
        // Em CI não há tty; o teste só confirma que a resposta é coerente.
        if e_terminal() {
            assert!(tamanho().is_some());
            assert!(ModoBruto::entrar().is_some());
        } else {
            assert!(tamanho().is_none());
            assert!(ModoBruto::entrar().is_none());
        }
    }
}
