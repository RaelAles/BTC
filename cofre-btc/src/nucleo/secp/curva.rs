//! secp256k1: a curva, os pontos, a serialização SEC1 e o ajuste de chave.
//!
//! Coordenadas jacobianas. A multiplicação escalar usa janela fixa de 4 bits
//! com tabela de 16 múltiplos e **seleção por máscara**: o índice da janela é
//! segredo, então cada janela varre as 16 entradas e escolhe por aritmética,
//! nunca por `if`.
//!
//! As fórmulas de adição e dobragem têm casos excepcionais (ponto no infinito,
//! 2-torção, pontos iguais e opostos). Em vez de desviar, o código calcula
//! todos os candidatos e escolhe por máscara: custa mais e não vaza o caso
//! pelo tempo nem pelo caminho de execução.

use super::campos::{Fn, Fp};

/// Gx e Gy do gerador, em big-endian.
const GX: [u8; 32] = [
    0x79, 0xbe, 0x66, 0x7e, 0xf9, 0xdc, 0xbb, 0xac, 0x55, 0xa0, 0x62, 0x95, 0xce, 0x87, 0x0b, 0x07,
    0x02, 0x9b, 0xfc, 0xdb, 0x2d, 0xce, 0x28, 0xd9, 0x59, 0xf2, 0x81, 0x5b, 0x16, 0xf8, 0x17, 0x98,
];
const GY: [u8; 32] = [
    0x48, 0x3a, 0xda, 0x77, 0x26, 0xa3, 0xc4, 0x65, 0x5d, 0xa4, 0xfb, 0xfc, 0x0e, 0x11, 0x08, 0xa8,
    0xfd, 0x17, 0xb4, 0x48, 0xa6, 0x85, 0x54, 0x19, 0x9c, 0x47, 0xd0, 0x8f, 0xfb, 0x10, 0xd4, 0xb8,
];

/// Ponto em coordenadas jacobianas. `z == 0` é o ponto no infinito.
#[derive(Clone, Copy, Debug)]
pub struct Ponto {
    pub(crate) x: Fp,
    pub(crate) y: Fp,
    pub(crate) z: Fp,
}

impl PartialEq for Ponto {
    fn eq(&self, outro: &Self) -> bool {
        match (self.afim(), outro.afim()) {
            (None, None) => true,
            (Some(a), Some(b)) => a == b,
            _ => false,
        }
    }
}
impl Eq for Ponto {}

/// Máscara de igualdade entre palavras, sem ramo.
fn iguais(a: u64, b: u64) -> u64 {
    let x = a ^ b;
    let nao_zero = (x | x.wrapping_neg()) >> 63;
    nao_zero.wrapping_sub(1)
}

/// Escolhe `b` onde a máscara é `!0`, `a` onde é `0`.
fn escolher_ponto(a: &Ponto, b: &Ponto, m: u64) -> Ponto {
    let mut saida = Ponto::INFINITO;
    for i in 0..4 {
        saida.x.limbos_mut()[i] = (b.x.limbos()[i] & m) | (a.x.limbos()[i] & !m);
        saida.y.limbos_mut()[i] = (b.y.limbos()[i] & m) | (a.y.limbos()[i] & !m);
        saida.z.limbos_mut()[i] = (b.z.limbos()[i] & m) | (a.z.limbos()[i] & !m);
    }
    saida
}

impl Ponto {
    pub const INFINITO: Ponto = Ponto {
        x: Fp::ZERO,
        y: Fp::ZERO,
        z: Fp::ZERO,
    };

    /// Apaga as coordenadas da memória (melhor esforço, como `gej_clear` da
    /// libsecp256k1).
    pub fn zerar(&mut self) {
        self.x.zerar();
        self.y.zerar();
        self.z.zerar();
    }

    pub fn gerador() -> Ponto {
        Ponto {
            x: Fp::de_bytes(&GX).expect("Gx em Fp"),
            y: Fp::de_bytes(&GY).expect("Gy em Fp"),
            z: Fp::UM,
        }
    }

    /// (x, y) em afim, ou `None` para o infinito.
    pub fn afim(&self) -> Option<(Fp, Fp)> {
        let z_inv = self.z.inverter()?;
        let z2 = z_inv.quadrado();
        let z3 = z2.multiplicar(&z_inv);
        Some((self.x.multiplicar(&z2), self.y.multiplicar(&z3)))
    }

    pub fn e_infinito(&self) -> bool {
        self.z.e_zero()
    }

    /// y² = x³ + 7.
    pub fn de_afim(x: Fp, y: Fp) -> Option<Ponto> {
        if verifica_curva(&x, &y) {
            Some(Ponto { x, y, z: Fp::UM })
        } else {
            None
        }
    }

    /// A partir só de x, escolhendo a paridade de y.
    pub fn de_x(x: Fp, y_impar: bool) -> Option<Ponto> {
        let sete = Fp::de_u64(7);
        let y2 = x.quadrado().multiplicar(&x).somar(&sete);
        let raiz = y2.raiz()?;
        let y = if raiz.e_impar() == y_impar {
            raiz
        } else {
            raiz.negar()
        };
        Some(Ponto { x, y, z: Fp::UM })
    }

    /// Dobragem (a = 0), dbl-2009-l. Infinito e 2-torção saem por máscara.
    pub fn dobrar(&self) -> Ponto {
        let a = self.x.quadrado();
        let b = self.y.quadrado();
        let c = b.quadrado();
        let t = self.x.somar(&b).quadrado().subtrair(&a).subtrair(&c);
        let d = t.somar(&t);
        let e = a.somar(&a).somar(&a);
        let f = e.quadrado();
        let x3 = f.subtrair(&d).subtrair(&d);
        let oito_c = {
            let mut soma = c;
            for _ in 0..3 {
                soma = soma.somar(&c);
            }
            soma.somar(&soma) // 8C
        };
        let y3 = e.multiplicar(&d.subtrair(&x3)).subtrair(&oito_c);
        let z3 = self
            .y
            .multiplicar(&self.z)
            .somar(&self.y.multiplicar(&self.z));

        let resultado = Ponto {
            x: x3,
            y: y3,
            z: z3,
        };
        // Infinito dobra em infinito; y = 0 (2-torção) dobra em infinito.
        let caso = self.z.e_zero_mascara() | self.y.e_zero_mascara();
        escolher_ponto(&resultado, &Ponto::INFINITO, caso)
    }

    /// Adição, add-2007-bl, com exceções por seleção.
    pub fn somar(&self, outro: &Ponto) -> Ponto {
        let z1z1 = self.z.quadrado();
        let z2z2 = outro.z.quadrado();
        let u1 = self.x.multiplicar(&z2z2);
        let u2 = outro.x.multiplicar(&z1z1);
        let s1 = self.y.multiplicar(&outro.z).multiplicar(&z2z2);
        let s2 = outro.y.multiplicar(&self.z).multiplicar(&z1z1);

        let h = u2.subtrair(&u1);
        let r = s2.subtrair(&s1);

        let dois_h = h.somar(&h);
        let i = dois_h.quadrado();
        let j = h.multiplicar(&i);
        let dois_r = r.somar(&r);
        let v = u1.multiplicar(&i);
        let x3 = dois_r.quadrado().subtrair(&j).subtrair(&v).subtrair(&v);
        let s1j = s1.multiplicar(&j);
        let y3 = dois_r
            .multiplicar(&v.subtrair(&x3))
            .subtrair(&s1j.somar(&s1j));
        let z3 = self
            .z
            .somar(&outro.z)
            .quadrado()
            .subtrair(&z1z1)
            .subtrair(&z2z2)
            .multiplicar(&h);
        let generico = Ponto {
            x: x3,
            y: y3,
            z: z3,
        };

        // h == 0: mesmo x. r == 0 junto é o mesmo ponto (dobra); separado, são
        // opostos (infinito).
        let m_h = h.e_zero_mascara();
        let m_r = r.e_zero_mascara();
        let mut saida = escolher_ponto(&generico, &self.dobrar(), m_h & m_r);
        saida = escolher_ponto(&saida, &Ponto::INFINITO, m_h & !m_r);
        // Infinito é elemento neutro.
        saida = escolher_ponto(&saida, outro, self.z.e_zero_mascara());
        escolher_ponto(&saida, self, outro.z.e_zero_mascara())
    }

    /// k·P com janela fixa de 4 bits e seleção por máscara na tabela.
    pub fn multiplicar(&self, k: &Fn) -> Ponto {
        let mut tabela = [Ponto::INFINITO; 16];
        tabela[1] = *self;
        for i in 2..16 {
            tabela[i] = tabela[i - 1].somar(self);
        }

        let bits = k.limbos_canonicos();
        let mut acumulado = Ponto::INFINITO;
        for janela in (0..64).rev() {
            acumulado = acumulado.dobrar();
            acumulado = acumulado.dobrar();
            acumulado = acumulado.dobrar();
            acumulado = acumulado.dobrar();

            // O índice é segredo: montado por aritmética, sem `if`.
            let mut indice = 0u32;
            for bit in 0..4 {
                let posicao = janela * 4 + bit;
                let valor = ((bits[posicao / 64] >> (posicao % 64)) & 1) as u32;
                indice |= valor << bit;
            }
            acumulado = acumulado.somar(&selecionar(&tabela, indice));
        }
        // A tabela e o acumulador carregam múltiplos do escalar secreto;
        // apaga as cópias locais antes de devolver o resultado (a cópia de
        // retorno é feita antes, como o `gej_clear` da libsecp256k1).
        let resultado = acumulado;
        acumulado.zerar();
        for ponto in tabela.iter_mut() {
            ponto.zerar();
        }
        resultado
    }

    /// k·G.
    pub fn multiplicar_gerador(k: &Fn) -> Ponto {
        Ponto::gerador().multiplicar(k)
    }

    /// P + t·G, o ajuste de chave do BIP32 e do BIP341.
    pub fn ajustar(&self, t: &Fn) -> Ponto {
        self.somar(&Ponto::multiplicar_gerador(t))
    }

    /// Serialização comprimida SEC1 (33 bytes).
    pub fn comprimido(&self) -> Option<[u8; 33]> {
        let (x, y) = self.afim()?;
        let mut saida = [0u8; 33];
        saida[0] = if y.e_impar() { 0x03 } else { 0x02 };
        saida[1..].copy_from_slice(&x.bytes());
        Some(saida)
    }

    /// Serialização sem compressão SEC1 (65 bytes).
    pub fn sem_comprimir(&self) -> Option<[u8; 65]> {
        let (x, y) = self.afim()?;
        let mut saida = [0u8; 65];
        saida[0] = 0x04;
        saida[1..33].copy_from_slice(&x.bytes());
        saida[33..].copy_from_slice(&y.bytes());
        Some(saida)
    }

    /// x só (32 bytes), como o Taproot usa.
    pub fn x_apenas(&self) -> Option<[u8; 32]> {
        Some(self.afim()?.0.bytes())
    }

    /// Lê SEC1: `02/03` + x (33 bytes) ou `04` + x + y (65 bytes).
    pub fn de_sec1(bytes: &[u8]) -> Option<Ponto> {
        match bytes.len() {
            33 => {
                let mut x = [0u8; 32];
                x.copy_from_slice(&bytes[1..]);
                let x = Fp::de_bytes(&x)?;
                match bytes[0] {
                    0x02 | 0x03 => Ponto::de_x(x, bytes[0] == 0x03),
                    _ => None,
                }
            }
            65 => {
                if bytes[0] != 0x04 {
                    return None;
                }
                let mut x = [0u8; 32];
                let mut y = [0u8; 32];
                x.copy_from_slice(&bytes[1..33]);
                y.copy_from_slice(&bytes[33..]);
                Ponto::de_afim(Fp::de_bytes(&x)?, Fp::de_bytes(&y)?)
            }
            _ => None,
        }
    }

    /// Lê uma chave x-only (BIP340): y sempre par.
    pub fn de_x_apenas(bytes: &[u8; 32]) -> Option<Ponto> {
        Ponto::de_x(Fp::de_bytes(bytes)?, false)
    }

    /// O mesmo ponto com y par.
    pub fn com_y_par(&self) -> Option<Ponto> {
        let (x, y) = self.afim()?;
        Some(Ponto {
            x,
            y: if y.e_impar() { y.negar() } else { y },
            z: Fp::UM,
        })
    }
}

/// y² == x³ + 7.
fn verifica_curva(x: &Fp, y: &Fp) -> bool {
    let sete = Fp::de_u64(7);
    y.quadrado() == x.quadrado().multiplicar(x).somar(&sete)
}

/// Escolha por máscara da entrada `indice` da tabela, sem ramo no índice.
fn selecionar(tabela: &[Ponto; 16], indice: u32) -> Ponto {
    let mut escolhido = Ponto::INFINITO;
    for (i, ponto) in tabela.iter().enumerate() {
        let m = iguais(i as u64, indice as u64);
        escolhido = escolher_ponto(&escolhido, ponto, m);
    }
    escolhido
}

#[cfg(test)]
mod testes {
    use super::*;

    fn escalar(v: u64) -> Fn {
        Fn::de_u64(v)
    }

    #[test]
    fn gerador_esta_na_curva() {
        let g = Ponto::gerador();
        let (x, y) = g.afim().unwrap();
        assert!(verifica_curva(&x, &y));
        assert_eq!(g.comprimido().unwrap()[0], 0x02);
    }

    #[test]
    fn identidades_do_grupo() {
        let g = Ponto::gerador();
        assert_eq!(g.somar(&Ponto::INFINITO), g);
        assert_eq!(Ponto::INFINITO.somar(&g), g);
        assert_eq!(g.somar(&g), g.dobrar());
        assert_eq!(
            g.multiplicar(&escalar(2)),
            g.dobrar(),
            "2G pela tabela e pela dobragem"
        );
        assert_eq!(g.multiplicar(&escalar(0)), Ponto::INFINITO);
        assert_eq!(g.multiplicar(&escalar(1)), g);
    }

    #[test]
    fn ordem_do_grupo_e_associatividade() {
        let g = Ponto::gerador();
        let a = g.multiplicar(&escalar(7));
        let b = g.multiplicar(&escalar(11));
        assert_eq!(a.somar(&b), g.multiplicar(&escalar(18)));
        assert_eq!(a.somar(&b).somar(&g), a.somar(&b.somar(&g)), "associativa");
        assert_eq!(g.somar(&g.multiplicar(&escalar(0))), g);
    }

    #[test]
    fn sec1_vai_e_volta() {
        let g = Ponto::gerador();
        for k in [1u64, 2, 3, 17, 1234] {
            let p = g.multiplicar(&escalar(k));
            let comp = p.comprimido().unwrap();
            assert_eq!(Ponto::de_sec1(&comp).unwrap(), p);
            let cheio = p.sem_comprimir().unwrap();
            assert_eq!(Ponto::de_sec1(&cheio).unwrap(), p);
            assert_eq!(
                Ponto::de_x_apenas(&p.x_apenas().unwrap()).unwrap(),
                p.com_y_par().unwrap()
            );
        }
    }

    #[test]
    fn ponto_fora_da_curva_e_recusado() {
        let mut errado = Ponto::gerador().sem_comprimir().unwrap();
        errado[64] ^= 1;
        assert!(Ponto::de_sec1(&errado).is_none());
        assert!(Ponto::de_sec1(&[0u8; 33]).is_none());
        assert!(Ponto::de_sec1(&[0u8; 65]).is_none());
    }

    #[test]
    fn ajuste_de_chave_soma_t_vezes_g() {
        let g = Ponto::gerador();
        let p = g.multiplicar(&escalar(5));
        let ajustado = p.ajustar(&escalar(9));
        assert_eq!(ajustado, g.multiplicar(&escalar(14)));
        // Ajuste que anula o ponto devolve o infinito.
        assert!(p.ajustar(&escalar(5).negar()).e_infinito());
    }

    #[test]
    fn zerar_deixa_o_ponto_no_infinito() {
        let mut p = Ponto::gerador();
        p.zerar();
        assert!(p.e_infinito());
        assert!(p.afim().is_none());
    }

    #[test]
    fn com_y_par_troca_o_sinal() {
        let g = Ponto::gerador();
        let (_, y) = g.afim().unwrap();
        assert!(!y.e_impar(), "Gy é par");
        let p = g.multiplicar(&escalar(3));
        let par = p.com_y_par().unwrap();
        let (_, y_par) = par.afim().unwrap();
        assert!(!y_par.e_impar());
        assert_eq!(par.x_apenas(), p.x_apenas());
    }
}
