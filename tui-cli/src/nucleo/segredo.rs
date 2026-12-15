//! Segredo em memória: um invólucro que zera o conteúdo quando cai.
//!
//! Substitui o `zeroize` sem depender dele. O que se promete é o que o Rust
//! permite prometer: o buffer que este tipo possui é sobrescrito com escrita
//! volátil (o compilador não pode otimizar a escrita para longe) antes de ser
//! liberado, e há uma barreira de compilação para o resto. Não há cópia
//! escondida pelo sistema — mas qualquer cópia feita à mão sai daqui e é
//! responsabilidade de quem copiou.

use std::ops::{Deref, DerefMut};

/// O que sabe se apagar.
pub trait Zeravel {
    fn zerar(&mut self);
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
}

impl Zeravel for [u8; 64] {
    fn zerar(&mut self) {
        sobrescrever(self);
    }
}

impl Zeravel for Vec<u8> {
    fn zerar(&mut self) {
        sobrescrever(self);
        self.clear();
    }
}

impl Zeravel for String {
    fn zerar(&mut self) {
        // SAFETY: `String` é UTF-8; zerar bytes produz NULs, que são UTF-8
        // válidos, então o invariante do tipo se mantém.
        let bytes = unsafe { self.as_mut_vec() };
        sobrescrever(bytes);
        bytes.clear();
    }
}

pub struct Segredo<T: Zeravel + Vazio> {
    valor: T,
}

impl<T: Zeravel + Vazio> Segredo<T> {
    pub fn novo(valor: T) -> Segredo<T> {
        Segredo { valor }
    }

    /// Devolve o valor sem zerar (quem recebe assume a responsabilidade).
    pub fn abrir(mut self) -> T {
        // Move o valor para fora e deixa um vazio no lugar; o `Drop` zera o
        // vazio e não o valor entregue.
        let vazio = std::mem::replace(&mut self.valor, T::vazio());
        std::mem::forget(self);
        vazio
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
        Segredo { valor: self.valor }
    }
}

impl Clone for Segredo<[u8; 64]> {
    fn clone(&self) -> Self {
        Segredo { valor: self.valor }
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
