//! Codificador QR mínimo, escrito no próprio crate: modo byte, correção de
//! erro L, versões 1 a 10 (até 271 bytes), máscara escolhida pela penalidade
//! da ISO/IEC 18004.
//!
//! A tela `QRCode` do assinador só precisa mostrar as chaves públicas
//! estendidas (111 caracteres em base58, modo byte). Como o binário não leva
//! dependência de terceiro, o codificador vive aqui; nenhuma parte do QR é
//! criptografia, e as tabelas são as da norma (capacidade, blocos de Reed-
//! Solomon, posição dos padrões de alinhamento, informação de formato e de
//! versão).

/// Correção de erro L: tabela por versão com `(blocos, dados por bloco,
/// ec por bloco)`. Só as versões 1 a 10 são necessárias para 271 bytes.
const BLOCOS_L: [&[(usize, usize, usize)]; 10] = [
    &[(1, 19, 7)],
    &[(1, 34, 10)],
    &[(1, 55, 15)],
    &[(1, 80, 20)],
    &[(1, 108, 26)],
    &[(2, 68, 18)],
    &[(2, 78, 20)],
    &[(2, 97, 24)],
    &[(2, 116, 30)],
    &[(2, 68, 18), (2, 69, 18)],
];

/// Coordenadas dos centros dos padrões de alinhamento (versão 2 em diante).
const ALINHAMENTO: [&[usize]; 10] = [
    &[],
    &[6, 18],
    &[6, 22],
    &[6, 26],
    &[6, 30],
    &[6, 34],
    &[6, 22, 38],
    &[6, 24, 42],
    &[6, 26, 46],
    &[6, 28, 50],
];

/// Informação de formato (15 bits, já com BCH) para nível L e máscara 0..7.
const FORMATO_L: [u16; 8] = [
    0x77c4, 0x72f3, 0x7daa, 0x789d, 0x662f, 0x6318, 0x6c41, 0x6976,
];

/// Informação de versão (18 bits, já com BCH) das versões 7 a 10.
const VERSAO_INFO: [u32; 4] = [0x07c94, 0x085bc, 0x09a99, 0x0a4d3];

/// Matriz do QR: `true` é módulo escuro. `modulos` está em ordem de linha.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CodigoQr {
    pub versao: u8,
    pub lado: usize,
    modulos: Vec<bool>,
}

impl CodigoQr {
    /// `true` quando o módulo em (`x` coluna, `y` linha) é escuro.
    pub fn escuro(&self, x: usize, y: usize) -> bool {
        self.modulos[y * self.lado + x]
    }
}

/// Codifica `dados` em modo byte, nível de correção L, na menor versão que
/// couber (1 a 10). Devolve `None` acima de 271 bytes.
pub fn codificar(dados: &[u8]) -> Option<CodigoQr> {
    let versao = escolher_versao(dados)?;
    let fluxo = montar_fluxo(dados, versao);
    let dados_cw = fluxo_a_codewords(fluxo, capacidade_dados(versao));
    let mensagem = codewords_finais(&dados_cw, versao);
    Some(matriz(versao, &mensagem))
}

fn capacidade_dados(versao: u8) -> usize {
    BLOCOS_L[versao as usize - 1]
        .iter()
        .map(|(blocos, dados, _)| blocos * dados)
        .sum()
}

fn escolher_versao(dados: &[u8]) -> Option<u8> {
    for versao in 1..=10u8 {
        let contagem = if versao <= 9 { 8 } else { 16 };
        let bits = 4 + contagem + dados.len() * 8;
        if bits <= capacidade_dados(versao) * 8 && dados.len() < (1usize << contagem) {
            return Some(versao);
        }
    }
    None
}

/// Fluxo de bits do segmento: modo byte (0100), contador, dados, terminador
/// de até 4 zeros e padding até o limite de codewords.
fn montar_fluxo(dados: &[u8], versao: u8) -> Vec<bool> {
    let contagem = if versao <= 9 { 8 } else { 16 };
    let capacidade = capacidade_dados(versao) * 8;
    let mut bits = Vec::with_capacity(capacidade);
    empilhar(&mut bits, 0b0100, 4);
    empilhar(&mut bits, dados.len() as u32, contagem);
    for &byte in dados {
        empilhar(&mut bits, byte as u32, 8);
    }
    let terminador = (capacidade - bits.len()).min(4);
    bits.extend(std::iter::repeat_n(false, terminador));
    while bits.len() % 8 != 0 {
        bits.push(false);
    }
    bits
}

fn empilhar(bits: &mut Vec<bool>, valor: u32, quantidade: usize) {
    for i in (0..quantidade).rev() {
        bits.push((valor >> i) & 1 != 0);
    }
}

fn fluxo_a_codewords(mut bits: Vec<bool>, capacidade_bytes: usize) -> Vec<u8> {
    bits.resize(bits.len().div_ceil(8) * 8, false);
    let mut saida: Vec<u8> = bits
        .chunks(8)
        .map(|chunk| chunk.iter().fold(0u8, |acc, &b| (acc << 1) | u8::from(b)))
        .collect();
    let mut alternar = true;
    while saida.len() < capacidade_bytes {
        saida.push(if alternar { 0xEC } else { 0x11 });
        alternar = !alternar;
    }
    saida
}

/// Corpo de Galois GF(256) com o polinômio primitivo 0x11D.
struct Galois {
    exp: [u8; 512],
    log: [u8; 256],
}

impl Galois {
    fn novo() -> Self {
        let mut exp = [0u8; 512];
        let mut log = [0u8; 256];
        let mut x: u16 = 1;
        for (i, slot) in exp.iter_mut().enumerate().take(255) {
            *slot = x as u8;
            log[x as usize] = i as u8;
            x <<= 1;
            if x & 0x100 != 0 {
                x ^= 0x11D;
            }
        }
        for i in 255..512 {
            exp[i] = exp[i - 255];
        }
        Galois { exp, log }
    }

    fn multiplicar(&self, a: u8, b: u8) -> u8 {
        if a == 0 || b == 0 {
            0
        } else {
            self.exp[self.log[a as usize] as usize + self.log[b as usize] as usize]
        }
    }
}

/// Coeficientes do gerador de Reed-Solomon de grau `n`, do termo de maior
/// grau (sempre 1) ao constante.
fn gerador(n: usize, gf: &Galois) -> Vec<u8> {
    let mut g = vec![1u8];
    for i in 0..n {
        let raiz = gf.exp[i];
        let mut proximo = vec![0u8; g.len() + 1];
        for (j, &coef) in g.iter().enumerate() {
            proximo[j] ^= coef;
            proximo[j + 1] ^= gf.multiplicar(coef, raiz);
        }
        g = proximo;
    }
    g
}

fn correcao(bloco: &[u8], n: usize, gf: &Galois) -> Vec<u8> {
    let g = gerador(n, gf);
    let mut trabalho = bloco.to_vec();
    trabalho.extend(std::iter::repeat_n(0u8, n));
    for i in 0..bloco.len() {
        let coef = trabalho[i];
        if coef != 0 {
            for (j, &g_j) in g.iter().enumerate() {
                trabalho[i + j] ^= gf.multiplicar(g_j, coef);
            }
        }
    }
    trabalho[bloco.len()..].to_vec()
}

/// Divide os dados em blocos, calcula a correção de cada um e intercala dados
/// e correções na ordem da norma.
fn codewords_finais(dados: &[u8], versao: u8) -> Vec<u8> {
    let gf = Galois::novo();
    let mut blocos_dados: Vec<Vec<u8>> = Vec::new();
    let mut blocos_ec: Vec<Vec<u8>> = Vec::new();
    let mut inicio = 0;
    for &(quantidade, tamanho, ec) in BLOCOS_L[versao as usize - 1] {
        for _ in 0..quantidade {
            let bloco = &dados[inicio..inicio + tamanho];
            inicio += tamanho;
            blocos_dados.push(bloco.to_vec());
            blocos_ec.push(correcao(bloco, ec, &gf));
        }
    }
    let mut saida = Vec::with_capacity(dados.len() + blocos_ec.iter().map(Vec::len).sum::<usize>());
    let maior_dados = blocos_dados.iter().map(Vec::len).max().unwrap_or(0);
    for i in 0..maior_dados {
        for bloco in &blocos_dados {
            if let Some(&byte) = bloco.get(i) {
                saida.push(byte);
            }
        }
    }
    let maior_ec = blocos_ec.iter().map(Vec::len).max().unwrap_or(0);
    for i in 0..maior_ec {
        for bloco in &blocos_ec {
            if let Some(&byte) = bloco.get(i) {
                saida.push(byte);
            }
        }
    }
    saida
}

struct Matriz {
    lado: usize,
    modulos: Vec<bool>,
    reservado: Vec<bool>,
}

impl Matriz {
    fn novo(lado: usize) -> Self {
        Matriz {
            lado,
            modulos: vec![false; lado * lado],
            reservado: vec![false; lado * lado],
        }
    }

    fn indice(&self, x: usize, y: usize) -> usize {
        y * self.lado + x
    }

    fn definir(&mut self, x: usize, y: usize, escuro: bool) {
        let i = self.indice(x, y);
        self.modulos[i] = escuro;
        self.reservado[i] = true;
    }

    fn reservar(&mut self, x: usize, y: usize) {
        let i = self.indice(x, y);
        self.reservado[i] = true;
    }

    fn livre(&self, x: usize, y: usize) -> bool {
        !self.reservado[self.indice(x, y)]
    }
}

fn matriz(versao: u8, mensagem: &[u8]) -> CodigoQr {
    let lado = 17 + 4 * versao as usize;
    let mut m = Matriz::novo(lado);
    padroes_localizacao(&mut m);
    padrao_temporal(&mut m);
    padroes_alinhamento(&mut m, versao);
    reservar_formatacao(&mut m);
    if versao >= 7 {
        reservar_versao(&mut m);
    }

    let mut bits: Vec<bool> = Vec::with_capacity(mensagem.len() * 8);
    for &byte in mensagem {
        empilhar(&mut bits, byte as u32, 8);
    }
    colocar_codewords(&mut m, &bits);

    let mascara = melhor_mascara(&m);
    aplicar_mascara(&mut m, mascara);
    colocar_formatacao(&mut m, mascara);
    if versao >= 7 {
        colocar_versao(&mut m, versao);
    }

    CodigoQr {
        versao,
        lado,
        modulos: m.modulos,
    }
}

fn padroes_localizacao(m: &mut Matriz) {
    let lado = m.lado;
    for &(ox, oy) in &[
        (0isize, 0isize),
        (lado as isize - 7, 0),
        (0, lado as isize - 7),
    ] {
        for dy in -1isize..=7 {
            for dx in -1isize..=7 {
                let x = ox + dx;
                let y = oy + dy;
                if x < 0 || y < 0 || x >= lado as isize || y >= lado as isize {
                    continue;
                }
                let escuro = if (0..=6).contains(&dx) && (0..=6).contains(&dy) {
                    dx == 0
                        || dx == 6
                        || dy == 0
                        || dy == 6
                        || ((2..=4).contains(&dx) && (2..=4).contains(&dy))
                } else {
                    false
                };
                m.definir(x as usize, y as usize, escuro);
            }
        }
    }
}

fn padrao_temporal(m: &mut Matriz) {
    let lado = m.lado;
    for i in 8..lado - 8 {
        let escuro = i % 2 == 0;
        m.definir(i, 6, escuro);
        m.definir(6, i, escuro);
    }
}

fn padroes_alinhamento(m: &mut Matriz, versao: u8) {
    let posicoes = ALINHAMENTO[versao as usize - 1];
    if posicoes.is_empty() {
        return;
    }
    let lado = m.lado;
    for &cx in posicoes {
        for &cy in posicoes {
            /* Os três cantos dos localizadores já têm o padrão deles. */
            let canto =
                (cx == 6 && cy == 6) || (cx == 6 && cy == lado - 7) || (cx == lado - 7 && cy == 6);
            if canto {
                continue;
            }
            for dy in -2isize..=2 {
                for dx in -2isize..=2 {
                    let x = (cx as isize + dx) as usize;
                    let y = (cy as isize + dy) as usize;
                    let borda = dx.abs().max(dy.abs());
                    m.definir(x, y, borda != 1);
                }
            }
        }
    }
}

fn reservar_formatacao(m: &mut Matriz) {
    let lado = m.lado;
    for i in 0..=8 {
        m.reservar(i, 8);
        m.reservar(8, i);
    }
    for i in 0..8 {
        m.reservar(lado - 1 - i, 8);
        m.reservar(8, lado - 1 - i);
    }
    /* Módulo escuro fixo, abaixo do canto superior esquerdo. */
    m.definir(8, lado - 8, true);
}

fn reservar_versao(m: &mut Matriz) {
    let lado = m.lado;
    for i in 0..6 {
        for j in 0..3 {
            m.reservar(lado - 11 + j, i);
            m.reservar(i, lado - 11 + j);
        }
    }
}

/// Coloca o fluxo intercalado (dados + correção + bits de resto) nas colunas
/// de baixo para cima, aos pares, pulando a coluna do padrão temporal.
fn colocar_codewords(m: &mut Matriz, bits: &[bool]) {
    let lado = m.lado;
    let mut idx = 0;
    let mut direita = lado as isize - 1;
    while direita > 0 {
        let mut coluna = direita;
        if coluna <= 6 {
            coluna -= 1;
        }
        for vertical in 0..lado {
            for z in 0..2 {
                let x = (coluna - z) as usize;
                let mut para_cima = (coluna & 2) == 0;
                para_cima ^= x < 6;
                let y = if para_cima {
                    lado - 1 - vertical
                } else {
                    vertical
                };
                if m.livre(x, y) {
                    let bit = bits.get(idx).copied().unwrap_or(false);
                    idx += 1;
                    let pos = m.indice(x, y);
                    m.modulos[pos] = bit;
                }
            }
        }
        direita -= 2;
    }
}

fn mascara(mascara: u8, x: usize, y: usize) -> bool {
    let (i, j) = (y, x);
    match mascara {
        0 => (i + j) % 2 == 0,
        1 => i % 2 == 0,
        2 => j % 3 == 0,
        3 => (i + j) % 3 == 0,
        4 => (i / 2 + j / 3) % 2 == 0,
        5 => (i * j) % 2 + (i * j) % 3 == 0,
        6 => ((i * j) % 2 + (i * j) % 3) % 2 == 0,
        7 => ((i + j) % 2 + (i * j) % 3) % 2 == 0,
        _ => false,
    }
}

fn aplicar_mascara(m: &mut Matriz, escolhida: u8) {
    let lado = m.lado;
    for y in 0..lado {
        for x in 0..lado {
            let i = m.indice(x, y);
            if !m.reservado[i] && mascara(escolhida, x, y) {
                m.modulos[i] = !m.modulos[i];
            }
        }
    }
}

/// Escolhe a máscara de menor penalidade (N1..N4 da norma), sem a informação
/// de formato/versão no cômputo, como manda a especificação.
fn melhor_mascara(m: &Matriz) -> u8 {
    let lado = m.lado;
    let mut melhor = 0u8;
    let mut menor = u32::MAX;
    for candidata in 0..8u8 {
        let mut copia = Matriz {
            lado,
            modulos: m.modulos.clone(),
            reservado: m.reservado.clone(),
        };
        aplicar_mascara(&mut copia, candidata);
        let nota = penalidade(&copia.modulos, lado);
        if nota < menor {
            menor = nota;
            melhor = candidata;
        }
    }
    melhor
}

fn penalidade(modulos: &[bool], lado: usize) -> u32 {
    let em = |x: usize, y: usize| modulos[y * lado + x];
    let mut total = 0u32;

    /* N1: sequência de 5 ou mais módulos da mesma cor, em linha e coluna. */
    for y in 0..lado {
        let mut corrida = 0usize;
        let mut anterior = false;
        for x in 0..lado {
            let atual = em(x, y);
            if x > 0 && atual == anterior {
                corrida += 1;
            } else {
                if corrida >= 5 {
                    total += (corrida - 2) as u32;
                }
                corrida = 1;
            }
            anterior = atual;
        }
        if corrida >= 5 {
            total += (corrida - 2) as u32;
        }
    }
    for x in 0..lado {
        let mut corrida = 0usize;
        let mut anterior = false;
        for y in 0..lado {
            let atual = em(x, y);
            if y > 0 && atual == anterior {
                corrida += 1;
            } else {
                if corrida >= 5 {
                    total += (corrida - 2) as u32;
                }
                corrida = 1;
            }
            anterior = atual;
        }
        if corrida >= 5 {
            total += (corrida - 2) as u32;
        }
    }

    /* N2: blocos 2x2 da mesma cor. */
    for y in 1..lado {
        for x in 1..lado {
            let cor = em(x, y);
            if cor == em(x - 1, y) && cor == em(x, y - 1) && cor == em(x - 1, y - 1) {
                total += 3;
            }
        }
    }

    /* N3: padrão 1:1:3:1:1 (1011101) com quatro módulos claros de um lado. */
    let padrao = [true, false, true, true, true, false, true];
    for y in 0..lado {
        let linha: Vec<bool> = (0..lado).map(|x| em(x, y)).collect();
        total += 40 * ocorrencias_n3(&linha, &padrao);
    }
    for x in 0..lado {
        let coluna: Vec<bool> = (0..lado).map(|y| em(x, y)).collect();
        total += 40 * ocorrencias_n3(&coluna, &padrao);
    }

    /* N4: proporção de módulos escuros fora de 50 %. */
    let escuros = modulos.iter().filter(|&&b| b).count() as f64;
    let percentual = escuros / (lado * lado) as f64;
    let desvio = ((percentual * 100.0 - 50.0).abs() / 5.0) as u32;
    total += desvio * 10;

    total
}

fn ocorrencias_n3(sequencia: &[bool], padrao: &[bool; 7]) -> u32 {
    let n = sequencia.len();
    let claro = |i: isize| i < 0 || i >= n as isize || !sequencia[i as usize];
    let mut total = 0;
    let mut idx = 0usize;
    while idx + 7 <= n {
        if &sequencia[idx..idx + 7] == padrao {
            let antes = (1..=4).all(|k| claro(idx as isize - k));
            let depois = (0..4).all(|k| claro(idx as isize + 7 + k));
            if antes || depois {
                total += 1;
                idx += 7;
                continue;
            }
            idx += 4;
            continue;
        }
        idx += 1;
    }
    total
}

fn colocar_formatacao(m: &mut Matriz, escolhida: u8) {
    let lado = m.lado;
    let info = FORMATO_L[escolhida as usize];
    let mut voffset = 0usize;
    let mut hoffset = 0usize;
    for i in 0..8usize {
        let vbit = (info >> i) & 1 != 0;
        let hbit = (info >> (14 - i)) & 1 != 0;
        if i == 6 {
            voffset += 1;
            hoffset = 1;
        }
        let p = m.indice(8, i + voffset);
        m.modulos[p] = vbit;
        let p = m.indice(i + hoffset, 8);
        m.modulos[p] = hbit;
        let p = m.indice(lado - 1 - i, 8);
        m.modulos[p] = vbit;
        let p = m.indice(8, lado - 1 - i);
        m.modulos[p] = hbit;
    }
    let p = m.indice(8, lado - 8);
    m.modulos[p] = true;
}

fn colocar_versao(m: &mut Matriz, versao: u8) {
    let lado = m.lado;
    let info = VERSAO_INFO[(versao - 7) as usize];
    for i in 0..6 {
        let b1 = (info >> (i * 3)) & 1 != 0;
        let b2 = (info >> (i * 3 + 1)) & 1 != 0;
        let b3 = (info >> (i * 3 + 2)) & 1 != 0;
        let mut marcar = |x: usize, y: usize, valor: bool| {
            let p = m.indice(x, y);
            m.modulos[p] = valor;
        };
        marcar(i, lado - 11, b1);
        marcar(i, lado - 10, b2);
        marcar(i, lado - 9, b3);
        marcar(lado - 11, i, b1);
        marcar(lado - 10, i, b2);
        marcar(lado - 9, i, b3);
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::nucleo::hash::sha256;

    fn impressao(qr: &CodigoQr) -> String {
        let mut texto = String::with_capacity(qr.lado * qr.lado);
        for y in 0..qr.lado {
            for x in 0..qr.lado {
                texto.push(if qr.escuro(x, y) { '1' } else { '0' });
            }
        }
        sha256(texto.as_bytes())
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect()
    }

    /* As impressões conferem byte a byte com uma implementação externa da
    ISO/IEC 18004 (modo byte, nível L, padding padrão): um QR errado aqui
    apareceria como diferença de matriz, não só de versão. */
    #[test]
    fn a_matriz_bate_com_a_referencia_externa() {
        let hello = codificar(b"hello").expect("cabe");
        assert_eq!(hello.versao, 1);
        assert_eq!(
            impressao(&hello),
            "8bea13f4ef33adf0cd14c4d6d0114a1735aab1e1b0500837f3f9622758977a86"
        );

        let zpub = b"zpub6rFR7y4Q2AijBEqTUquhVz398htDFrtymD9xYYfG1m4wAcvPhXNfE3EfH1r1ADqtfSdVCToUG868RvUUkgDKf31mGDtKsAYz2oz2AGutZYs";
        let xpub = codificar(zpub).expect("cabe");
        assert_eq!(xpub.versao, 6, "111 bytes em nível L cabem na versão 6");
        assert_eq!(xpub.lado, 41);
        assert_eq!(
            impressao(&xpub),
            "bff41debec1afa9049c78d9585edff5f56d8d7ff6fbb72ce2e1b3b1cda96ba00"
        );

        let longo = codificar(&[b'C'; 135]).expect("cabe");
        assert_eq!(longo.versao, 7);
        assert_eq!(
            impressao(&longo),
            "83cb5f0c73f8b62ae9bce87e5f22d18c64eddbb2775065a67f1ad628d854dc1e"
        );

        let maximo = codificar(&[b'X'; 271]).expect("cabe");
        assert_eq!(maximo.versao, 10);
        assert_eq!(
            impressao(&maximo),
            "68f3a5663ee39288e8356981436028e1fb873af27bbcb50b11355c5762c8120b"
        );
    }

    #[test]
    fn a_versao_cresce_nos_limites_de_capacidade() {
        assert_eq!(codificar(&[b'a'; 17]).expect("17").versao, 1);
        assert_eq!(codificar(&[b'a'; 18]).expect("18").versao, 2);
        assert_eq!(codificar(&[b'a'; 134]).expect("134").versao, 6);
        assert_eq!(codificar(&[b'a'; 135]).expect("135").versao, 7);
        assert_eq!(codificar(&[b'a'; 271]).expect("271").versao, 10);
        assert!(codificar(&[b'a'; 272]).is_none(), "acima de 271 não cabe");
    }

    #[test]
    fn os_padroes_fixos_estao_no_lugar() {
        let qr = codificar(b"hello").expect("cabe");
        let lado = qr.lado;
        /* Localizadores: borda escura, anel claro, centro 3x3 escuro. */
        for &(ox, oy) in &[(0, 0), (lado - 7, 0), (0, lado - 7)] {
            assert!(qr.escuro(ox, oy), "canto do localizador");
            assert!(qr.escuro(ox + 3, oy + 3), "centro do localizador");
            assert!(!qr.escuro(ox + 1, oy + 1), "anel claro do localizador");
        }
        /* Módulo escuro fixo, abaixo do topo à esquerda. */
        assert!(qr.escuro(8, lado - 8));
    }
}
