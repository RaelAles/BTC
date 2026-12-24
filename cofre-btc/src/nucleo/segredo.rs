//! Segredo em memória: um invólucro que zera o conteúdo quando cai.
//!
//! Substitui o `zeroize` sem depender dele. O que se promete é o que o Rust
//! permite prometer: o buffer que este tipo possui é sobrescrito com escrita
//! volátil (o compilador não pode otimizar a escrita para longe) antes de ser
//! liberado, e há uma barreira de compilação para o resto. Não há cópia
//! escondida pelo sistema — mas qualquer cópia feita à mão sai daqui e é
//! responsabilidade de quem copiou.

use super::endurecimento;
use std::ops::{Deref, DerefMut};

/// O que sabe se apagar e, opcionalmente, travar as páginas em memória.
pub trait Zeravel {
    fn zerar(&mut self);
    fn travar(&self) {}
    fn destravar(&self) {}
}

pub(crate) fn sobrescrever<T: Copy + Default>(itens: &mut [T]) {
    for item in itens.iter_mut() {
        // SAFETY: escrever em `&mut T` válido; volátil para o otimizador não
        // remover a escrita. `T::default()` é zero para u8, u32 e u64.
        unsafe { std::ptr::write_volatile(item, T::default()) };
    }
    std::sync::atomic::compiler_fence(std::sync::atomic::Ordering::SeqCst);
}

impl Zeravel for [u8; 32] {
    fn zerar(&mut self) {
        sobrescrever(self);
    }
    fn travar(&self) {
        endurecimento::travar(self);
    }
    fn destravar(&self) {
        endurecimento::destravar(self);
    }
}

impl Zeravel for [u8; 64] {
    fn zerar(&mut self) {
        sobrescrever(self);
    }
    fn travar(&self) {
        endurecimento::travar(self);
    }
    fn destravar(&self) {
        endurecimento::destravar(self);
    }
}

impl Zeravel for Vec<u8> {
    fn zerar(&mut self) {
        /* Zera também a capacidade alocada: bytes que já foram escritos por
        `extend`/`push` e ficaram além do `len` atual (após `truncate`, por
        exemplo) continuam na memória e podem ser segredo. */
        let capacidade = self.capacity();
        if capacidade > 0 {
            let ptr = self.as_mut_ptr();
            for i in 0..capacidade {
                // SAFETY: `i < capacity` está dentro da alocação do `Vec`;
                // `write_volatile` não lê o byte, então a região ainda não
                // inicializada também é um destino válido.
                unsafe { std::ptr::write_volatile(ptr.add(i), 0u8) };
            }
            std::sync::atomic::compiler_fence(std::sync::atomic::Ordering::SeqCst);
        }
        self.clear();
    }
    fn travar(&self) {
        endurecimento::travar(self.as_slice());
    }
    fn destravar(&self) {
        endurecimento::destravar(self.as_slice());
    }
}

impl Zeravel for String {
    fn zerar(&mut self) {
        // SAFETY: `String` é UTF-8; zerar bytes produz NULs, que são UTF-8
        // válidos, então o invariante do tipo se mantém.
        let bytes = unsafe { self.as_mut_vec() };
        // Zera também a cauda da capacidade: bytes já escritos (ex.: uma
        // passphrase editada com backspace) ficam além do `len` atual e
        // continuam na memória — mesma técnica do `Vec<u8>`.
        let capacidade = bytes.capacity();
        if capacidade > 0 {
            let ptr = bytes.as_mut_ptr();
            for i in 0..capacidade {
                // SAFETY: `i < capacity` está dentro da alocação do `Vec`;
                // `write_volatile` não lê o byte, então a região ainda não
                // inicializada também é um destino válido.
                unsafe { std::ptr::write_volatile(ptr.add(i), 0u8) };
            }
            std::sync::atomic::compiler_fence(std::sync::atomic::Ordering::SeqCst);
        }
        bytes.clear();
    }
    fn travar(&self) {
        endurecimento::travar(self.as_bytes());
    }
    fn destravar(&self) {
        endurecimento::destravar(self.as_bytes());
    }
}

pub struct Segredo<T: Zeravel + Vazio> {
    /// `Box` deixa o endereço do segredo estável quando o `Segredo` é movido:
    /// `mlock` trava a página desse endereço, e mover uma cópia na pilha não
    /// tira a trava do buffer original. `String`/`Vec` que crescem podem
    /// realocar (o buffer novo não é travado); arrays de tamanho fixo — seed,
    /// entropia, escalares — ficam travados de verdade.
    valor: Box<T>,
}

impl<T: Zeravel + Vazio> Segredo<T> {
    pub fn novo(valor: T) -> Segredo<T> {
        let valor = Box::new(valor);
        valor.travar();
        Segredo { valor }
    }

    /// Devolve o valor sem zerar e sem a trava (quem recebe assume a
    /// responsabilidade). O `Drop` do `Segredo` zera o vazio que fica no Box.
    pub fn abrir(mut self) -> T {
        let valor = std::mem::replace(&mut *self.valor, T::vazio());
        valor.destravar();
        valor
    }
}

/// Um valor "vazio" do mesmo tipo, para o `abrir` deixar no lugar.
pub trait Vazio {
    fn vazio() -> Self;
}

impl Vazio for [u8; 32] {
    fn vazio() -> Self {
        [0u8; 32]
    }
}
impl Vazio for [u8; 64] {
    fn vazio() -> Self {
        [0u8; 64]
    }
}
impl Vazio for Vec<u8> {
    fn vazio() -> Self {
        Vec::new()
    }
}
impl Vazio for String {
    fn vazio() -> Self {
        String::new()
    }
}

impl<T: Zeravel + Vazio> Zeravel for Segredo<T> {
    fn zerar(&mut self) {
        self.valor.zerar();
    }
}

impl<T: Zeravel + Vazio + PartialEq> PartialEq for Segredo<T> {
    fn eq(&self, outro: &Self) -> bool {
        self.valor == outro.valor
    }
}

impl<T: Zeravel + Vazio + Eq> Eq for Segredo<T> {}

/// Nunca imprime o conteúdo: um segredo não vaza por `{:?}`.
impl<T: Zeravel + Vazio> std::fmt::Debug for Segredo<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("<segredo>")
    }
}

impl<T: Zeravel + Vazio> Drop for Segredo<T> {
    fn drop(&mut self) {
        self.valor.zerar();
        self.valor.destravar();
    }
}

impl<T: Zeravel + Vazio> Deref for Segredo<T> {
    type Target = T;
    fn deref(&self) -> &T {
        &self.valor
    }
}

impl<T: Zeravel + Vazio> DerefMut for Segredo<T> {
    fn deref_mut(&mut self) -> &mut T {
        &mut self.valor
    }
}

impl Clone for Segredo<[u8; 32]> {
    fn clone(&self) -> Self {
        Segredo::novo(*self.valor)
    }
}

impl Clone for Segredo<[u8; 64]> {
    fn clone(&self) -> Self {
        Segredo::novo(*self.valor)
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn string_some_ao_cair() {
        let mut segredo = Segredo::novo(String::from("passphrase"));
        assert_eq!(&*segredo, "passphrase");
        segredo.deref_mut().push('!');
        assert_eq!(&*segredo, "passphrase!");
        drop(segredo); // sem pânico; o conteúdo foi sobrescrito
    }

    #[test]
    fn bytes_e_vetor() {
        let a: Segredo<[u8; 32]> = Segredo::novo([7u8; 32]);
        assert_eq!(a[0], 7);
        let b = Segredo::novo(vec![1u8, 2, 3]);
        assert_eq!(&*b, &[1u8, 2, 3]);
        drop(a);
        drop(b);
    }

    #[test]
    fn zerar_vetor_apaga_alem_do_tamanho() {
        let mut v = Vec::with_capacity(16);
        v.extend_from_slice(b"segredo");
        v.truncate(3);
        v.zerar();
        assert!(v.is_empty());
        let cap = v.capacity();
        // SAFETY: `zerar` acabou de inicializar todos os bytes da capacidade.
        let bytes = unsafe { std::slice::from_raw_parts(v.as_ptr(), cap) };
        assert!(
            bytes.iter().all(|&b| b == 0),
            "a cauda da capacidade também é sobrescrita"
        );
    }

    #[test]
    fn abrir_entrega_o_valor() {
        let s = Segredo::novo(String::from("entrega"));
        assert_eq!(s.abrir(), "entrega");
    }

    #[test]
    fn zerar_apaga_de_verdade() {
        let mut s = String::from("segredo");
        s.zerar();
        assert!(s.is_empty());
        let mut v = vec![9u8; 8];
        v.zerar();
        assert!(v.is_empty());
    }
}
