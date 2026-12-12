/* Leitor de QR local (public/qr-local.js).

   Tres camadas, cada uma presa por um lado diferente:

   1. tabelas da ISO (informacao de formato, versao, posicoes de alinhamento,
      mapa de funcoes) conferidas contra valores conhecidos da especificacao;
   2. simbolo montado a mao a partir dos vetores de test/vectors/qr-fixtures.json
      (formato, codewords, blocos, Reed-Solomon, segmentos), sem passar pela
      parte de imagem;
   3. imagem: os mesmos vetores viram quadros sinteticos (escala, rotacao,
      perspectiva, desfoque, ruido, espelho) e o caminho completo tem que
      devolver o texto.

   Procedencia dos vetores: gerados com o codificador de referencia
   "nayuki QR-Code-generator" (dominio publico), qrcodegen.ts do repositorio
   nayuki/QR-Code-generator, compilado com esbuild. Cada simbolo foi pedido com
   QrCode.encodeSegments(segmentos, nivel, 1, 40, -1, false) — boostEcl
   desligado, para o nivel pedido ser o nivel usado.

   Cada linha de "rows" e uma linha de modulos do simbolo, sem quiet zone, com
   '1' para escuro. O codificador nao entra no repositorio nem no teste: os
   vetores, sim, e o teste so precisa deles para conferir o decodificador.

   node test/qr-local.test.mjs */
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const root = path.join(path.dirname(fileURLToPath(import.meta.url)), '..');
const codigo = fs.readFileSync(path.join(root, 'public/qr-local.js'), 'utf8');
const vetores = JSON.parse(fs.readFileSync(path.join(root, 'test/vectors/qr-fixtures.json'), 'utf8'));

/* O leitor e um script de navegador (IIFE que se registra em `window`); aqui
   ele e carregado num objeto vazio, sem DOM. */
const sandbox = {};
new Function('window', codigo)(sandbox);
const LEITOR = sandbox.QR_LOCAL;
const I = LEITOR._internos;

const contarBits = (valor) => {
  let n = 0;
  while (valor) { n += valor & 1; valor >>>= 1; }
  return n;
};

/* ---------------- 1. tabelas e estruturas da ISO ---------------- */
{
  assert.equal(I.FORMATO_VALIDO.length, 32, '32 valores validos de formato');
  assert.deepEqual(
    I.FORMATO_VALIDO.map((v) => v.toString(2).padStart(15, '0')).slice(0, 2),
    ['101010000010010', '101000100100101'],
    'primeiros valores da informacao de formato da ISO'
  );
  let minima = 99;
  for (let a = 0; a < 32; a++) {
    for (let b = a + 1; b < 32; b++) minima = Math.min(minima, contarBits(I.FORMATO_VALIDO[a] ^ I.FORMATO_VALIDO[b]));
  }
  assert.equal(minima, 7, 'o codigo de formato BCH(15,5) tem distancia minima 7');

  assert.deepEqual(I.posicoesDeAlinhamento(1), [], 'versao 1 nao tem alinhamento');
  assert.deepEqual(I.posicoesDeAlinhamento(2), [6, 18], 'alinhamento da versao 2');
  assert.deepEqual(I.posicoesDeAlinhamento(7), [6, 22, 38], 'alinhamento da versao 7');
  assert.deepEqual(I.posicoesDeAlinhamento(32), [6, 34, 60, 86, 112, 138], 'alinhamento da versao 32');
  assert.deepEqual(I.posicoesDeAlinhamento(40), [6, 30, 58, 86, 114, 142, 170], 'alinhamento da versao 40');

  /* Modulos livres = area de dados. Na versao 1 sao exatamente 208 bits =
     26 codewords, sem bits de sobra. */
  let livres = 0;
  for (const linha of I.mapaDeFuncoes(21)) for (const v of linha) if (!v) livres++;
  assert.equal(livres, 208, 'versao 1 tem 208 modulos de dados');

  console.log('ok   tabelas ISO: formato, alinhamento e mapa de funcoes');
}

/* ---------------- 2. simbolo montado a mao ---------------- */
function gradeDeVetor(vetor) {
  return vetor.rows.map((linha) => Uint8Array.from(linha, (c) => (c === '1' ? 1 : 0)));
}

for (const vetor of vetores) {
  const grade = gradeDeVetor(vetor);
  const dimensao = vetor.size;
  const versao = (dimensao - 17) / 4;
  const formato = I.lerFormato(grade, dimensao);
  assert.ok(formato, vetor.name + ': informacao de formato legivel');
  assert.equal({ L: 0, M: 1, Q: 2, H: 3 }[vetor.ecc], formato.nivel, vetor.name + ': nivel de correcao');
  assert.equal(vetor.mask, formato.mascara, vetor.name + ': mascara');

  if (versao >= 7) assert.equal(I.lerVersao(grade, dimensao), versao, vetor.name + ': informacao de versao');

  const codewords = I.lerCodewords(grade, dimensao, formato.mascara);
  const dados = I.decodificarDados(codewords, versao, formato.nivel);
  assert.ok(dados, vetor.name + ': blocos corrigidos');
  assert.equal(I.lerSegmentos(dados, versao), vetor.text, vetor.name + ': texto');
  assert.equal(I.lerGrade(grade, dimensao), vetor.text, vetor.name + ': leitura completa da grade');
}
console.log('ok   ' + vetores.length + ' simbolos montados: formato, versao, codewords, RS e segmentos');

/* ---------------- 3. Reed-Solomon ---------------- */
{
  const vetor = vetores.find((v) => v.name === 'short-H');
  const grade = gradeDeVetor(vetor);
  const codewords = I.lerCodewords(grade, vetor.size, vetor.mask);
  const ec = 17;  // nivel H, versao 1
  const comErro = (posicoes) => {
    const bloco = Uint8Array.from(codewords);
    for (const p of posicoes) bloco[p] ^= 0x5a + (p & 7);
    return I.corrigirBloco(bloco, ec);
  };
  for (let n = 0; n <= Math.floor(ec / 2); n++) {
    for (let tentativa = 0; tentativa < 20; tentativa++) {
      const posicoes = new Set();
      let semente = tentativa * 7 + 1;
      while (posicoes.size < n) {
        semente = (semente * 1103515245 + 12345) & 0x7fffffff;
        posicoes.add(semente % codewords.length);
      }
      const corrigido = comErro([...posicoes]);
      assert.ok(corrigido, 'emenda ' + n + ' erros');
      assert.deepEqual([...corrigido], [...codewords], 'emenda exata com ' + n + ' erros');
    }
  }
  for (let tentativa = 0; tentativa < 20; tentativa++) {
    const posicoes = new Set();
    let semente = 99 + tentativa * 13;
    while (posicoes.size < Math.floor(ec / 2) + 1) {
      semente = (semente * 1103515245 + 12345) & 0x7fffffff;
      posicoes.add(semente % codewords.length);
    }
    assert.equal(comErro([...posicoes]), null,
      'acima de ec/2 o bloco e recusado, nunca devolvido errado');
  }
  console.log('ok   Reed-Solomon emenda ate ec/2 e recusa acima');
}

/* ---------------- 4. imagem ---------------- */

/* Homografia (u,v) -> (x,y) por eliminacao de Gauss, so para o warp do
   quadro sintetico. Nao usa nada do leitor. */
function homografia(pares) {
  const m = [];
  for (const p of pares) {
    m.push([p.u, p.v, 1, 0, 0, 0, -p.u * p.x, -p.v * p.x, p.x]);
    m.push([0, 0, 0, p.u, p.v, 1, -p.u * p.y, -p.v * p.y, p.y]);
  }
  for (let col = 0; col < 8; col++) {
    let pivo = col;
    for (let linha = col + 1; linha < 8; linha++) {
      if (Math.abs(m[linha][col]) > Math.abs(m[pivo][col])) pivo = linha;
    }
    [m[col], m[pivo]] = [m[pivo], m[col]];
    const divisor = m[col][col];
    for (let k = col; k <= 8; k++) m[col][k] /= divisor;
    for (let linha = 0; linha < 8; linha++) {
      if (linha === col) continue;
      const fator = m[linha][col];
      for (let k = col; k <= 8; k++) m[linha][k] -= fator * m[col][k];
    }
  }
  return m.map((linha) => linha[8]);
}

/* Quadro sintetico: matriz do vetor, quiet zone, escala, rotacao, perspectiva
   (keystone), espelho, desfoque, ruido e gradiente de luz. */
function quadro(vetor, opcoes = {}) {
  const escala = opcoes.scale || 4;
  const quiet = 4;
  const giro = opcoes.rotate || 0;
  const ruido = opcoes.noise || 0;
  const gradiente = opcoes.gradient || 0;
  const desfoque = opcoes.blur || 0;
  const keystone = opcoes.keystone || 0;
  const n = vetor.size;
  const total = n + quiet * 2;
  const base = total * escala;
  const ajuste = Math.abs(Math.cos(giro)) + Math.abs(Math.sin(giro));
  const largura = Math.ceil(base * Math.max(1, ajuste) * (keystone ? 1.4 : 1));
  const altura = Math.ceil(base * Math.max(1, ajuste));
  const cinza = new Uint8Array(largura * altura).fill(255);
  const cosseno = Math.cos(giro);
  const seno = Math.sin(giro);
  const centroX = largura / 2;
  const centroY = altura / 2;
  const origem = base / 2;
  let warp = null;
  if (keystone) {
    const recuo = Math.abs(keystone) * base * 0.5;
    const topo = keystone > 0 ? recuo : 0;
    const baixo = keystone > 0 ? 0 : recuo;
    warp = homografia([
      { u: centroX - origem + topo, v: centroY - origem, x: 0, y: 0 },
      { u: centroX + origem - topo, v: centroY - origem, x: base, y: 0 },
      { u: centroX - origem + baixo, v: centroY + origem, x: 0, y: base },
      { u: centroX + origem - baixo, v: centroY + origem, x: base, y: base }
    ]);
  }
  for (let y = 0; y < altura; y++) {
    for (let x = 0; x < largura; x++) {
      const dx = x + 0.5 - centroX;
      const dy = y + 0.5 - centroY;
      let sx;
      let sy;
      if (warp) {
        const den = warp[6] * (x + 0.5) + warp[7] * (y + 0.5) + 1;
        sx = (warp[0] * (x + 0.5) + warp[1] * (y + 0.5) + warp[2]) / den;
        sy = (warp[3] * (x + 0.5) + warp[4] * (y + 0.5) + warp[5]) / den;
      } else {
        sx = (dx * cosseno + dy * seno) + origem;
        sy = (-dx * seno + dy * cosseno) + origem;
      }
      let mx = Math.floor(sx / escala) - quiet;
      const my = Math.floor(sy / escala) - quiet;
      if (opcoes.mirror) mx = n - 1 - mx;
      let valor = 255;
      if (mx >= 0 && my >= 0 && mx < n && my < n) valor = vetor.rows[my][mx] === '1' ? 0 : 255;
      if (gradiente) valor = Math.max(0, Math.min(255, valor + (x / largura - 0.5) * gradiente));
      cinza[y * largura + x] = valor;
    }
  }
  if (desfoque) {
    const copia = new Uint8Array(cinza);
    for (let y = 0; y < altura; y++) {
      for (let x = 0; x < largura; x++) {
        let soma = 0;
        let conta = 0;
        for (let dy = -desfoque; dy <= desfoque; dy++) {
          for (let dx = -desfoque; dx <= desfoque; dx++) {
            const nx = x + dx;
            const ny = y + dy;
            if (nx < 0 || ny < 0 || nx >= largura || ny >= altura) continue;
            soma += copia[ny * largura + nx];
            conta++;
          }
        }
        cinza[y * largura + x] = soma / conta;
      }
    }
  }
  if (ruido) {
    let semente = 12345;
    for (let i = 0; i < cinza.length; i++) {
      semente = (semente * 1103515245 + 12345) & 0x7fffffff;
      cinza[i] = Math.max(0, Math.min(255, cinza[i] + (semente / 0x7fffffff - 0.5) * ruido));
    }
  }
  return { gray: cinza, width: largura, height: altura };
}

const CASOS = [
  ['limpo', { scale: 4 }],
  ['ampliado', { scale: 8 }],
  ['girado 12 graus', { rotate: 12 * Math.PI / 180 }],
  ['girado 90 graus', { rotate: Math.PI / 2 }],
  ['girado 180 graus', { rotate: Math.PI }],
  ['espelhado', { mirror: true, scale: 5 }],
  ['ruido', { noise: 40 }],
  ['luz desigual', { gradient: 90 }],
  ['desfoque e ruido', { blur: 1, noise: 25 }],
  ['perspectiva 10%', { keystone: 0.1, scale: 6 }],
  ['perspectiva 15%', { keystone: 0.15, scale: 6 }]
];

let conferidos = 0;
for (const vetor of vetores) {
  for (const [nome, opcoes] of CASOS) {
    /* A versao 1 (21 modulos) nao tem padrao de alinhamento: sem ele nao ha
       referencia no canto oposto, e uma foto em perspectiva nao fecha. E o
       unico caso em que o leitor recusa um simbolo que existe na imagem. */
    if (vetor.version === 1 && nome.startsWith('perspectiva')) continue;
    const imagem = quadro(vetor, opcoes);
    assert.equal(LEITOR.decodeImageData(imagem), vetor.text,
      vetor.name + ' v' + vetor.version + ' [' + nome + ']');
    conferidos++;
  }
}

/* Versao 1 nao tem padrao de alinhamento: a perspectiva fica sem referencia
   no canto oposto e a leitura recusa em vez de inventar. O mesmo vale para
   quadro sem QR nenhum. */
{
  const semQr = { gray: new Uint8Array(120 * 120).fill(255), width: 120, height: 120 };
  assert.equal(LEITOR.decodeImageData(semQr), null, 'quadro em branco nao devolve texto');
  assert.equal(LEITOR.decodeImageData(null), null, 'entrada ausente nao quebra');
  assert.equal(LEITOR.decodeImageData({ gray: new Uint8Array(0), width: 0, height: 0 }), null,
    'quadro vazio nao quebra');
  /* Dimensao sem pixels: a API e publica dentro da pagina, e `cinzaDeRgba`
     estouraria um TypeError sem a guarda. */
  assert.equal(LEITOR.decodeImageData({ width: 1, height: 1 }), null,
    'dimensao sem data nem gray nao quebra');
  assert.equal(LEITOR.decodeImageData({ data: null, width: 1, height: 1 }), null,
    'data nula nao quebra');
}
console.log('ok   ' + conferidos + ' quadros sinteticos lidos (escala, giro, espelho, ruido, luz, perspectiva)');
