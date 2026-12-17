//! Endurecimento do processo no Linux, sem dependência externa.
//!
//! O TUI roda num SO de uso geral e pode ser alvo de core dump ou de outro
//! processo do mesmo usuário tentando ler a memória. Aqui, antes de qualquer
//! frase ou chave existir:
//!
//! - `prctl(PR_SET_DUMPABLE, 0)` desliga core dump e impede que outro processo
//!   do mesmo usuário faça `ptrace` neste processo;
//! - `setrlimit(RLIMIT_CORE, {0, 0})` reforça o limite de core dump herdado.
//!
//! Não há `mlock` global: travar toda a memória (`mlockall`) faria uma
//! alocação grande do TUI (por exemplo um PSBT de alguns MiB) falhar quando o
//! limite de memória travada do usuário é pequeno. O modelo de ameaças conta
//! com o Tails sem swap e com a máquina dedicada; o processo apenas recusa
//! deixar o segredo sair por dump/ptrace.

#[cfg(target_os = "linux")]
#[repr(C)]
struct Rlimit {
    rlim_cur: u64,
    rlim_max: u64,
}

#[cfg(target_os = "linux")]
extern "C" {
    fn prctl(option: i32, ...) -> i32;
    fn setrlimit(resource: i32, rlim: *const Rlimit) -> i32;
}

/// Deixa o processo não-dumpável e sem core dump. Falhas são ignoradas de
/// propósito: em um kernel/sandbox que já negue `prctl`, o processo continua
/// funcionando; o que não pode é a falha virar panico antes de abrir a TUI.
pub fn endurecer_processo() {
    #[cfg(target_os = "linux")]
    unsafe {
        const PR_SET_DUMPABLE: i32 = 4;
        const RLIMIT_CORE: i32 = 4;
        /* prctl variádico: o kernel lê os argumentos seguintes; passar zeros
        é a forma documentada de PR_SET_DUMPABLE. */
        let _ = prctl(PR_SET_DUMPABLE, 0i32, 0i32, 0i32, 0i32);
        let zero = Rlimit {
            rlim_cur: 0,
            rlim_max: 0,
        };
        let _ = setrlimit(RLIMIT_CORE, &zero);
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn endurecer_nao_entra_em_panico() {
        endurecer_processo();
    }
}
