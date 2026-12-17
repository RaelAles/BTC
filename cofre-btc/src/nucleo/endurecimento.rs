//! Endurecimento do processo e do segredo em memória (Linux), sem dependência
//! externa.
//!
//! - `prctl(PR_SET_DUMPABLE, 0)` e `RLIMIT_CORE = 0` desligam core dump e
//!   impedem que outro processo do mesmo usuário faça `ptrace`;
//! - `RLIMIT_MEMLOCK` sobe até o teto permitido e cada `Segredo` tenta
//!   `mlock(2)` no seu buffer, para impedir swap/zram;
//! - `mlock` é melhor esforço: se o limite do usuário não permitir,
//!   `trava_ativa()` fica falso e o segredo continua existindo, só que sem a
//!   garantia de não ir para disco. `mlockall` não é usado de propósito:
//!   travar toda a memória faria uma alocação grande do TUI (PSBT de alguns
//!   MiB) falhar quando `RLIMIT_MEMLOCK` é pequeno.

use std::sync::atomic::{AtomicBool, Ordering};

static TRAVA_ATIVA: AtomicBool = AtomicBool::new(false);

/// `true` se ao menos uma página de segredo foi travada com sucesso.
pub fn trava_ativa() -> bool {
    TRAVA_ATIVA.load(Ordering::Relaxed)
}

#[cfg(target_os = "linux")]
#[repr(C)]
struct Rlimit {
    rlim_cur: u64,
    rlim_max: u64,
}

#[cfg(target_os = "linux")]
extern "C" {
    fn prctl(option: i32, ...) -> i32;
    fn getrlimit(resource: i32, rlim: *mut Rlimit) -> i32;
    fn setrlimit(resource: i32, rlim: *const Rlimit) -> i32;
    fn mlock(addr: *const std::ffi::c_void, len: usize) -> i32;
    fn munlock(addr: *const std::ffi::c_void, len: usize) -> i32;
}

/// Prepara o processo antes de qualquer segredo existir: sem core dump,
/// sem ptrace e com o teto de memória travada liberado até onde o sistema
/// permitir.
pub fn endurecer_processo() {
    #[cfg(target_os = "linux")]
    unsafe {
        const PR_SET_DUMPABLE: i32 = 4;
        const RLIMIT_CORE: i32 = 4;
        const RLIMIT_MEMLOCK: i32 = 8;
        let _ = prctl(PR_SET_DUMPABLE, 0i32, 0i32, 0i32, 0i32);
        let zero = Rlimit {
            rlim_cur: 0,
            rlim_max: 0,
        };
        let _ = setrlimit(RLIMIT_CORE, &zero);
        let mut atual = Rlimit {
            rlim_cur: 0,
            rlim_max: 0,
        };
        if getrlimit(RLIMIT_MEMLOCK, &mut atual) == 0 && atual.rlim_max > atual.rlim_cur {
            let novo = Rlimit {
                rlim_cur: atual.rlim_max,
                rlim_max: atual.rlim_max,
            };
            let _ = setrlimit(RLIMIT_MEMLOCK, &novo);
        }
    }
}

/// Trava as páginas que contêm `bytes`. Falha é silenciosa de propósito e
/// mantém `trava_ativa()` falso.
pub fn travar(bytes: &[u8]) {
    if bytes.is_empty() {
        return;
    }
    #[cfg(target_os = "linux")]
    unsafe {
        if mlock(bytes.as_ptr().cast(), bytes.len()) == 0 {
            TRAVA_ATIVA.store(true, Ordering::Relaxed);
        }
    }
}

/// Solta as páginas que contêm `bytes`.
///
/// `mlock`/`munlock` operam em granularidade de página: dois `Segredo` que
/// caibam na mesma página compartilham a trava, e o `Drop` de um solta a
/// página do outro; `TRAVA_ATIVA` também nunca volta a `false` depois do
/// primeiro `mlock` bem-sucedido. É melhor esforço, como o módulo declara.
pub fn destravar(bytes: &[u8]) {
    if bytes.is_empty() {
        return;
    }
    #[cfg(target_os = "linux")]
    unsafe {
        let _ = munlock(bytes.as_ptr().cast(), bytes.len());
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn endurecer_nao_entra_em_panico() {
        endurecer_processo();
    }

    #[test]
    fn travar_e_destravar_nao_entra_em_panico() {
        let mut bytes = [7u8; 32];
        travar(&bytes);
        destravar(&bytes);
        bytes[0] = 0;
        assert_eq!(bytes[0], 0);
    }
}
