/* Monitor BTC — leitor de QR local.
   Decodifica um QR a partir dos pixels de um quadro de câmera, sem
   biblioteca de terceiro: a imagem nunca sai do aparelho e o único código
   que lê o símbolo é este arquivo, que roda no próprio contexto da página.

   O caminho segue a ISO/IEC 18004, na ordem em que o símbolo é lido:

   1. binarização por bloco (limiar local, robusto a sombra e reflexo);
   2. localização dos três padrões de posição (1:1:3:1:1) e do padrão de
      alinhamento, com o tamanho de módulo medido em pixels;
   3. transformação projetiva dos quatro pontos conhecidos para a grade de
      módulos — a imagem pode estar torta, girada ou em perspectiva;
   4. informação de formato (BCH(15,5)) e de versão (BCH(18,6));
   5. leitura dos codewords em zigue-zague, com a máscara de dados aplicada;
   6. Reed–Solomon em GF(256) por bloco, emendando até ec/2 codewords;
   7. segmentos de dados (numérico, alfanumérico, bytes) até o terminador.

   A API é uma função só: decodeImageData({data,width,height}) devolve o texto
   ou null. Quem chama decide o que fazer com o texto. */
(function (global) {
  'use strict';

  /* ---------------------------------------------------------- tabelas ISO */

  /* Codewords de correção por bloco e número de blocos, indexados pelo nível
     de correção (0 = L, 1 = M, 2 = Q, 3 = H) e pela versão (1..40). O índice
     0 é preenchido com -1 para nunca ser lido por engano. */
  var ECC_PER_BLOCK = [
    [-1, 7, 10, 15, 20, 26, 18, 20, 24, 30, 18, 20, 24, 26, 30, 22, 24, 28, 30, 28, 28, 28, 28, 30, 30, 26, 28, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30],
    [-1, 10, 16, 26, 18, 24, 16, 18, 22, 22, 26, 30, 22, 22, 24, 24, 28, 28, 26, 26, 26, 26, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28],
    [-1, 13, 22, 18, 26, 18, 24, 18, 22, 20, 24, 28, 26, 24, 20, 30, 24, 28, 28, 26, 30, 28, 30, 30, 30, 30, 28, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30],
    [-1, 17, 28, 22, 16, 22, 28, 26, 26, 24, 28, 24, 28, 22, 24, 24, 30, 28, 28, 26, 28, 30, 24, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30]
  ];
  var NUM_BLOCKS = [
    [-1, 1, 1, 1, 1, 1, 2, 2, 2, 2, 4, 4, 4, 4, 4, 6, 6, 6, 6, 7, 8, 8, 9, 9, 10, 12, 12, 12, 13, 14, 15, 16, 17, 18, 19, 19, 20, 21, 22, 24, 25],
    [-1, 1, 1, 1, 2, 2, 4, 4, 4, 5, 5, 5, 8, 9, 9, 10, 10, 11, 13, 14, 16, 17, 17, 18, 20, 21, 23, 25, 26, 28, 29, 31, 33, 35, 37, 38, 40, 43, 45, 47, 49],
    [-1, 1, 1, 2, 2, 4, 4, 6, 6, 8, 8, 8, 10, 12, 16, 12, 17, 16, 18, 21, 20, 23, 23, 25, 27, 29, 34, 34, 35, 38, 40, 43, 45, 48, 51, 53, 56, 59, 62, 65, 68],
    [-1, 1, 1, 2, 4, 4, 4, 5, 6, 8, 8, 11, 11, 16, 16, 18, 16, 19, 21, 25, 25, 25, 34, 30, 32, 35, 37, 40, 42, 45, 48, 51, 54, 57, 60, 63, 66, 70, 74, 77, 81]
  ];

  /* A ordem dos níveis em ECC_PER_BLOCK é L, M, Q, H; no formato da ISO o
     valor de 2 bits é L=01, M=00, Q=11, H=10. Este mapa leva de um ao outro. */
  var ORDINAL_DE_FORMATO = [1, 0, 3, 2];

  /* Máscaras de dados, na numeração da ISO (i = linha, j = coluna). */
  var MASCARAS = [
    function (i, j) { return (i + j) % 2 === 0; },
    function (i) { return i % 2 === 0; },
    function (i, j) { return j % 3 === 0; },
    function (i, j) { return (i + j) % 3 === 0; },
    function (i, j) { return (Math.floor(i / 2) + Math.floor(j / 3)) % 2 === 0; },
    function (i, j) { return (i * j) % 2 + (i * j) % 3 === 0; },
    function (i, j) { return ((i * j) % 2 + (i * j) % 3) % 2 === 0; },
    function (i, j) { return ((i + j) % 2 + (i * j) % 3) % 2 === 0; }
  ];

  /* ------------------------------------------------------------- utilidades */

  function contarBits(valor) {
    var n = 0;
    while (valor) { n += valor & 1; valor >>>= 1; }
    return n;
  }

  function grauDe(valor) {
    var g = -1;
    while (valor) { valor >>>= 1; g++; }
    return g;
  }

  /* Resto da divisão polinomial em GF(2): o BCH da informação de formato e
     de versão é só isso, sem tabela de 34 linhas. */
  function restoBch(valor, polinomio) {
    var grauPolinomio = grauDe(polinomio);
    while (valor && grauDe(valor) >= grauPolinomio) {
      valor ^= polinomio << (grauDe(valor) - grauPolinomio);
    }
    return valor;
  }

  /* Os 32 valores válidos da informação de formato, já com o XOR da ISO. */
  var FORMATO_VALIDO = (function () {
    var out = [];
    for (var dados = 0; dados < 32; dados++) {
      out.push(((dados << 10) | restoBch(dados << 10, 0x537)) ^ 0x5412);
    }
    return out;
  })();

  /* --------------------------------------------------------- 1. binarização */

  /* Converte RGBA em tons de cinza com a luma de BT.601. */
  function cinzaDeRgba(data, width, height) {
    var n = width * height;
    var out = new Uint8Array(n);
    for (var i = 0, p = 0; i < n; i++, p += 4) {
      out[i] = (data[p] * 77 + data[p + 1] * 150 + data[p + 2] * 29) >> 8;
    }
    return out;
  }

  /* Limiar local por bloco de 8x8: cada bloco recebe a média dos blocos
     vizinhos (janela 5x5), então uma sombra de um lado do quadro não engole
     o outro. Bloco sem contraste (parede lisa) herda o limiar global, medido
     pelo histograma — assim o branco do fundo continua branco. */
  function binarizar(cinza, width, height) {
    var bloco = 8;
    var bw = Math.ceil(width / bloco);
    var bh = Math.ceil(height / bloco);
    var somaBloco = new Float64Array(bw * bh);
    var minBloco = new Uint8Array(bw * bh).fill(255);
    var maxBloco = new Uint8Array(bw * bh);
    var hist = new Uint32Array(256);

    for (var y = 0; y < height; y++) {
      var linha = y * width;
      var faixa = ((y / bloco) | 0) * bw;
      for (var x = 0; x < width; x++) {
        var v = cinza[linha + x];
        hist[v]++;
        var b = faixa + ((x / bloco) | 0);
        somaBloco[b] += v;
        if (v < minBloco[b]) minBloco[b] = v;
        if (v > maxBloco[b]) maxBloco[b] = v;
      }
    }

    /* Limiar global de Otsu: separa as duas classes do histograma pelo
       maior contraste entre médias. Serve de base para os blocos sem
       contraste próprio (parede lisa, fundo de um lado só). */
    var somaTotal = 0;
    for (var t = 0; t < 256; t++) somaTotal += t * hist[t];
    var pesoFundo = 0;
    var somaFundo = 0;
    var global = 127;
    var melhorVariancia = -1;
    for (var gv = 0; gv < 256; gv++) {
      pesoFundo += hist[gv];
      if (!pesoFundo) continue;
      var pesoFrente = width * height - pesoFundo;
      if (!pesoFrente) break;
      somaFundo += gv * hist[gv];
      var mediaFundo = somaFundo / pesoFundo;
      var mediaFrente = (somaTotal - somaFundo) / pesoFrente;
      var diferenca = mediaFundo - mediaFrente;
      var variancia = pesoFundo * pesoFrente * diferenca * diferenca;
      if (variancia > melhorVariancia) { melhorVariancia = variancia; global = gv; }
    }

    /* Bloco sem contraste (max - min pequeno) não tem limiar próprio útil:
       herda o de Otsu da imagem inteira. Um bloco preto liso fica preto e
       um branco liso fica branco; o bloco com borda usa a média dele. */
    var mediaBloco = new Float64Array(bw * bh);
    for (var j = 0; j < bw * bh; j++) {
      var media = somaBloco[j] / (bloco * bloco);
      mediaBloco[j] = maxBloco[j] - minBloco[j] <= 24 ? global : media;
    }

    var limiar = new Float64Array(bw * bh);
    for (var by = 0; by < bh; by++) {
      for (var bx = 0; bx < bw; bx++) {
        var total = 0;
        var conta = 0;
        for (var dy = -2; dy <= 2; dy++) {
          var ny = by + dy;
          if (ny < 0 || ny >= bh) continue;
          for (var dx = -2; dx <= 2; dx++) {
            var nx = bx + dx;
            if (nx < 0 || nx >= bw) continue;
            total += mediaBloco[ny * bw + nx];
            conta++;
          }
        }
        limiar[by * bw + bx] = total / conta;
      }
    }

    var bits = new Uint8Array(width * height);
    for (var py = 0; py < height; py++) {
      var l = py * width;
      var bl = ((py / bloco) | 0) * bw;
      for (var px = 0; px < width; px++) {
        bits[l + px] = cinza[l + px] <= limiar[bl + ((px / bloco) | 0)] ? 1 : 0;
      }
    }
    return bits;
  }

  /* ------------------------------------------------- 2. padrões de posição */

  /* Razão 1:1:3:1:1 com tolerância de meio módulo, como manda a ISO. */
  function razaoDePadrao(counts) {
    var total = counts[0] + counts[1] + counts[2] + counts[3] + counts[4];
    if (total < 7) return false;
    var modulo = total / 7;
    var meio = modulo * 0.6;
    return Math.abs(counts[0] - modulo) < meio &&
      Math.abs(counts[1] - modulo) < meio &&
      Math.abs(counts[2] - 3 * modulo) < 3 * meio &&
      Math.abs(counts[3] - modulo) < meio &&
      Math.abs(counts[4] - modulo) < meio;
  }

  function centroDoFim(counts, fim) {
    return fim - counts[4] - counts[3] - counts[2] / 2;
  }

  /* Confere a razão na vertical, na coluna do candidato, e devolve o centro
     refinado em y e o módulo vertical. Null quando não fecha. O limite de
     comprimento é o total do padrão horizontal: run maior que isso é outra
     coisa. */
  function conferirVertical(bits, width, height, x, y, limite) {
    var c = [0, 0, 0, 0, 0];
    var py = y;
    while (py >= 0 && bits[py * width + x] && c[2] <= limite) { c[2]++; py--; }
    if (py < 0 || c[2] > limite) return NaN;
    while (py >= 0 && !bits[py * width + x] && c[1] <= limite) { c[1]++; py--; }
    if (py < 0 || c[1] > limite) return NaN;
    while (py >= 0 && bits[py * width + x] && c[0] <= limite) { c[0]++; py--; }
    py = y + 1;
    while (py < height && bits[py * width + x] && c[2] <= limite) { c[2]++; py++; }
    if (py >= height || c[2] > limite) return NaN;
    while (py < height && !bits[py * width + x] && c[3] <= limite) { c[3]++; py++; }
    if (py >= height || c[3] > limite) return NaN;
    while (py < height && bits[py * width + x] && c[4] <= limite) { c[4]++; py++; }
    if (py >= height || c[4] > limite) return null;
    if (!razaoDePadrao(c)) return null;
    /* O módulo vertical sai do total dos cinco trechos, como o horizontal. */
    return { centro: centroDoFim(c, py), modulo: (c[0] + c[1] + c[2] + c[3] + c[4]) / 7 };
  }

  /* Mesma conferência na horizontal, partindo do ponto já refinado. */
  function conferirHorizontal(bits, width, height, x, y, limite) {
    var c = [0, 0, 0, 0, 0];
    var px = x;
    while (px >= 0 && bits[y * width + px] && c[2] <= limite) { c[2]++; px--; }
    if (px < 0 || c[2] > limite) return NaN;
    while (px >= 0 && !bits[y * width + px] && c[1] <= limite) { c[1]++; px--; }
    if (px < 0 || c[1] > limite) return NaN;
    while (px >= 0 && bits[y * width + px] && c[0] <= limite) { c[0]++; px--; }
    px = x + 1;
    while (px < width && bits[y * width + px] && c[2] <= limite) { c[2]++; px++; }
    if (px >= width || c[2] > limite) return NaN;
    while (px < width && !bits[y * width + px] && c[3] <= limite) { c[3]++; px++; }
    if (px >= width || c[3] > limite) return NaN;
    while (px < width && bits[y * width + px] && c[4] <= limite) { c[4]++; px++; }
    if (px >= width || c[4] > limite) return NaN;
    return razaoDePadrao(c) ? centroDoFim(c, px) : NaN;
  }

  /* Junta os avistamentos do mesmo padrão. O módulo é guardado nos dois
     eixos porque a câmera pode comprimir um deles (perspectiva): a dimensão
     da grade é medida ao longo de cada perna do "L", com o módulo daquela
     direção, e não com uma média que mistura os dois. */
  function juntarCandidato(lista, x, y, moduloX, moduloY) {
    var media = (moduloX + moduloY) / 2;
    for (var i = 0; i < lista.length; i++) {
      var c = lista[i];
      if (Math.abs(c.x - x) <= media && Math.abs(c.y - y) <= media) {
        /* Média ponderada pelo número de avistamentos: o centro converge
           para o meio do padrão, não para a primeira linha que o viu. */
        c.x = (c.x * c.visto + x) / (c.visto + 1);
        c.y = (c.y * c.visto + y) / (c.visto + 1);
        c.moduloX = (c.moduloX * c.visto + moduloX) / (c.visto + 1);
        c.moduloY = (c.moduloY * c.visto + moduloY) / (c.visto + 1);
        c.modulo = (c.moduloX + c.moduloY) / 2;
        c.visto++;
        return;
      }
    }
    lista.push({ x: x, y: y, moduloX: moduloX, moduloY: moduloY, modulo: media, visto: 1 });
  }

  /* Varre as linhas atrás dos três padrões. Devolve os candidatos já
     agrupados; o teto evita gastar tempo em quadro que é só ruído. */
  function acharPadroes(bits, width, height) {
    var candidatos = [];
    var limiteCandidatos = 24;
    var runs = [];

    for (var y = 0; y < height; y++) {
      var linha = y * width;
      runs.length = 0;
      var atual = bits[linha];
      var inicio = 0;
      for (var x = 1; x <= width; x++) {
        var cor = x < width ? bits[linha + x] : -1;
        if (cor !== atual) {
          runs.push({ start: inicio, len: x - inicio, preto: atual === 1 });
          inicio = x;
          atual = cor;
        }
      }
      for (var i = 0; i + 4 < runs.length; i++) {
        if (!runs[i].preto) continue;
        var counts = [runs[i].len, runs[i + 1].len, runs[i + 2].len, runs[i + 3].len, runs[i + 4].len];
        if (!razaoDePadrao(counts)) continue;
        var total = counts[0] + counts[1] + counts[2] + counts[3] + counts[4];
        var modulo = total / 7;
        var centro = centroDoFim(counts, runs[i + 4].start + runs[i + 4].len);
        var limite = Math.ceil(total);
        var vertical = conferirVertical(bits, width, height, Math.round(centro), y, limite);
        if (!vertical) continue;
        var cx = conferirHorizontal(bits, width, height, Math.round(centro), Math.round(vertical.centro), limite);
        if (isNaN(cx)) continue;
        juntarCandidato(candidatos, cx, vertical.centro, modulo, vertical.modulo);
        if (candidatos.length >= limiteCandidatos) return candidatos;
      }
    }
    return candidatos;
  }

  /* Escolhe o trio que forma o "L": o vértice com ângulo reto é o canto
     superior esquerdo; o sinal do produto vetorial separa TR de BL.

     O padrão de posição é grande e aparece em muitas linhas da varredura; um
     trecho de dados com a mesma razão 1:1:3:1:1 aparece em poucas. Por isso
     o desempate é pelo número de avistamentos — a média de módulo sozinha não
     separa os dois casos, e a perspectiva faz a perna do "L" variar. */
  function escolherTrio(padroes) {
    var ordenados = padroes.slice().sort(function (x, y) { return y.visto - x.visto; }).slice(0, 10);
    var melhor = null;
    for (var a = 0; a < ordenados.length; a++) {
      for (var b = a + 1; b < ordenados.length; b++) {
        for (var c = b + 1; c < ordenados.length; c++) {
          var trio = [ordenados[a], ordenados[b], ordenados[c]];
          var visto = trio[0].visto + trio[1].visto + trio[2].visto;
          var menor = Math.min(trio[0].modulo, trio[1].modulo, trio[2].modulo);
          var maior = Math.max(trio[0].modulo, trio[1].modulo, trio[2].modulo);
          if (maior > menor * 1.6) continue;

          for (var v = 0; v < 3; v++) {
            var p = trio[v];
            var q = trio[(v + 1) % 3];
            var r = trio[(v + 2) % 3];
            var vq = { x: q.x - p.x, y: q.y - p.y };
            var vr = { x: r.x - p.x, y: r.y - p.y };
            var dq = Math.hypot(vq.x, vq.y);
            var dr = Math.hypot(vr.x, vr.y);
            if (dq < 1 || dr < 1) continue;
            var cos = (vq.x * vr.x + vq.y * vr.y) / (dq * dr);
            var angulo = Math.acos(Math.max(-1, Math.min(1, cos))) * 180 / Math.PI;
            /* O "L" tem 90° no vértice e pernas de tamanho parecido; o desvio
               de 90° e a diferença entre as pernas pesam no erro. */
            var erro = Math.abs(angulo - 90) + Math.abs(dq - dr) / Math.max(dq, dr) * 45;
            if (erro > 45) continue;
            if (!melhor || visto > melhor.visto || (visto === melhor.visto && erro < melhor.erro)) {
              var cruz = vq.x * vr.y - vq.y * vr.x;
              melhor = {
                erro: erro,
                visto: visto,
                tl: p,
                tr: cruz > 0 ? q : r,
                bl: cruz > 0 ? r : q
              };
            }
          }
        }
      }
    }
    return melhor ? [melhor.tl, melhor.tr, melhor.bl] : null;
  }

  /* ------------------------------------------- 3. grade de módulos */

  /* Homografia que leva (u,v) de módulo para (x,y) de pixel, resolvida por
     eliminação de Gauss no sistema 8x8 de quatro pontos. */
  function homografia(pares) {
    var m = [];
    for (var i = 0; i < pares.length; i++) {
      var u = pares[i].u, v = pares[i].v, x = pares[i].x, y = pares[i].y;
      m.push([u, v, 1, 0, 0, 0, -u * x, -v * x, x]);
      m.push([0, 0, 0, u, v, 1, -u * y, -v * y, y]);
    }
    var n = 8;
    for (var col = 0; col < n; col++) {
      var pivo = col;
      for (var linha = col + 1; linha < n; linha++) {
        if (Math.abs(m[linha][col]) > Math.abs(m[pivo][col])) pivo = linha;
      }
      if (Math.abs(m[pivo][col]) < 1e-9) return null;
      var troca = m[col]; m[col] = m[pivo]; m[pivo] = troca;
      var divisor = m[col][col];
      for (var k = col; k <= n; k++) m[col][k] /= divisor;
      for (var r2 = 0; r2 < n; r2++) {
        if (r2 === col) continue;
        var fator = m[r2][col];
        if (!fator) continue;
        for (var k2 = col; k2 <= n; k2++) m[r2][k2] -= fator * m[col][k2];
      }
    }
    var h = [];
    for (var i2 = 0; i2 < n; i2++) h.push(m[i2][n]);
    return h;
  }

  function aplicarHomografia(h, u, v) {
    var den = h[6] * u + h[7] * v + 1;
    if (!den) return null;
    return {
      x: (h[0] * u + h[1] * v + h[2]) / den,
      y: (h[3] * u + h[4] * v + h[5]) / den
    };
  }

  /* Transformação afim a partir dos três padrões: serve para a versão 1 (que
     não tem padrão de alinhamento) e quando o alinhamento não aparece. */
  function afim(tl, tr, bl, dimensao) {
    var passo = dimensao - 7;
    if (passo <= 0) return null;
    var ex = { x: (tr.x - tl.x) / passo, y: (tr.y - tl.y) / passo };
    var ey = { x: (bl.x - tl.x) / passo, y: (bl.y - tl.y) / passo };
    return {
      x: function (u, v) { return tl.x + (u - 3.5) * ex.x + (v - 3.5) * ey.x; },
      y: function (u, v) { return tl.y + (u - 3.5) * ex.y + (v - 3.5) * ey.y; }
    };
  }

  /* Módulo medido ao longo de uma direção, em pixels. A conta é a distância
     entre as duas bordas do anel branco que fica ao lado da faixa preta
     central do padrão de posição — um módulo exato. Medir do centro até a
     borda acumularia o meio pixel da amostragem e errava a versão. */
  function moduloAoLongo(bits, width, height, centro, direcaoX, direcaoY) {
    var limite = Math.max(12, (width + height) / 2);
    var entrouBranco = -1;
    var dentro = false;
    for (var t = 0.25; t < limite; t += 0.25) {
      var px = Math.round(centro.x + direcaoX * t);
      var py = Math.round(centro.y + direcaoY * t);
      if (px < 0 || py < 0 || px >= width || py >= height) break;
      var preto = bits[py * width + px] === 1;
      if (!dentro && !preto) { entrouBranco = t; dentro = true; }
      else if (dentro && preto) return t - entrouBranco;
    }
    return 0;
  }

  function moduloNaDirecao(bits, width, height, a, b) {
    var vx = b.x - a.x, vy = b.y - a.y;
    var norma = Math.hypot(vx, vy);
    if (!norma) return 0;
    var direcaoX = vx / norma;
    var direcaoY = vy / norma;
    /* Cada centro é medido para dentro do símbolo: de `a` no sentido de `b`,
       de `b` no sentido de `a`. */
    var ma = moduloAoLongo(bits, width, height, a, direcaoX, direcaoY);
    var mb = moduloAoLongo(bits, width, height, b, -direcaoX, -direcaoY);
    var media = (ma + mb) / 2;
    return media > 0 ? media : (a.modulo + b.modulo) / 2;
  }

  /* Ajusta um valor para a grade, que é sempre 1 mod 4 (21, 25, ... 177).
     Devolve 0 quando o valor não tem candidato próximo. */
  function ajustarDimensao(valor) {
    if (!(valor > 0)) return 0;
    var resto = valor & 3;
    if (resto === 0) valor += 1;
    else if (resto === 2) valor -= 1;
    else if (resto === 3) return 0;
    return valor >= 21 && valor <= 177 ? valor : 0;
  }

  /* Dimensões candidatas, em ordem de confiança. Duas contas independentes:

     1. módulo medido ao longo de cada perna do "L", que acerta quando a
        imagem está em perspectiva (os dois eixos têm escalas diferentes);
     2. módulo médio dos três padrões, que acerta quando a imagem só está
        girada (a varredura por linha mede o módulo esticado pelo ângulo, e a
        distância entre os centros está esticada na mesma proporção).

     Nenhuma das duas vence sempre; quem decide é a leitura — a informação de
     versão, o formato e o Reed–Solomon recusam a grade de dimensão errada. */
  function dimensoesProvaveis(bits, width, height, tl, tr, bl) {
    var saida = [];
    function adicionar(valor) {
      var ajustada = ajustarDimensao(valor);
      if (ajustada && saida.indexOf(ajustada) < 0) saida.push(ajustada);
    }

    var mtr = moduloNaDirecao(bits, width, height, tl, tr);
    var mbl = moduloNaDirecao(bits, width, height, tl, bl);
    if (mtr > 0 && mbl > 0) {
      adicionar(((Math.round(Math.hypot(tr.x - tl.x, tr.y - tl.y) / mtr) +
        Math.round(Math.hypot(bl.x - tl.x, bl.y - tl.y) / mbl)) / 2 | 0) + 7);
    }

    var modulo = (tl.modulo + tr.modulo + bl.modulo) / 3;
    if (modulo > 0) {
      adicionar(((Math.round(Math.hypot(tr.x - tl.x, tr.y - tl.y) / modulo) +
        Math.round(Math.hypot(bl.x - tl.x, bl.y - tl.y) / modulo)) / 2 | 0) + 7);
    }
    return saida;
  }

  /* Procura o padrão de alinhamento perto do ponto previsto, na grade de
     módulos local (as direções vêm dos padrões de posição). O padrão é 5x5:
     centro escuro, anel claro e borda escura; a conferência das 25 células
     descarta os 1:1:1 que aparecem por acaso nos dados.

     A busca é em duas passadas: uma grossa, de meio módulo, que cobre até dez
     módulos de erro da previsão linear — em perspectiva forte o canto oposto
     anda bastante —, e uma fina em volta do melhor ponto. */
  function acharAlinhamento(bits, width, height, previsto, ex, ey) {
    var melhor = null;

    function pontuar(centroX, centroY) {
      var acertos = 0;
      for (var i = -2; i <= 2; i++) {
        for (var j = -2; j <= 2; j++) {
          var px = Math.round(centroX + i * ex.x + j * ey.x);
          var py = Math.round(centroY + i * ex.y + j * ey.y);
          if (px < 0 || py < 0 || px >= width || py >= height) continue;
          var anel = Math.max(Math.abs(i), Math.abs(j));
          if (bits[py * width + px] === (anel === 1 ? 0 : 1)) acertos++;
        }
      }
      return acertos;
    }

    function varrer(a0, a1, b0, b1, passo, aoRedor) {
      for (var a = a0; a <= a1; a += passo) {
        for (var b = b0; b <= b1; b += passo) {
          var centroX = (aoRedor ? aoRedor.x : previsto.x) + a * ex.x + b * ey.x;
          var centroY = (aoRedor ? aoRedor.y : previsto.y) + a * ex.y + b * ey.y;
          if (centroX < 0 || centroY < 0 || centroX >= width || centroY >= height) continue;
          var acertos = pontuar(centroX, centroY);
          if (acertos < 20) continue;
          /* Mais acertos vence; empatado, fica o mais perto da previsão. */
          var distancia = Math.hypot(centroX - previsto.x, centroY - previsto.y);
          if (!melhor || acertos > melhor.acertos ||
              (acertos === melhor.acertos && distancia < melhor.distancia)) {
            melhor = { x: centroX, y: centroY, acertos: acertos, distancia: distancia };
          }
        }
      }
    }

    varrer(-10, 10, -10, 10, 0.5, null);
    if (melhor) varrer(-0.6, 0.6, -0.6, 0.6, 0.125, melhor);
    return melhor;
  }

  /* Marca os módulos que não carregam dados: padrões fixos, formato e
     versão. A leitura em zigue-zague pula exatamente esses. */
  function mapaDeFuncoes(dimensao) {
    var mapa = [];
    for (var i = 0; i < dimensao; i++) mapa.push(new Uint8Array(dimensao));
    function marcar(x, y) {
      if (x >= 0 && y >= 0 && x < dimensao && y < dimensao) mapa[y][x] = 1;
    }
    function caixa(x0, y0, x1, y1) {
      for (var y = y0; y <= y1; y++) for (var x = x0; x <= x1; x++) marcar(x, y);
    }
    /* Padrões de posição com separadores. */
    caixa(0, 0, 8, 8);
    caixa(dimensao - 8, 0, dimensao - 1, 8);
    caixa(0, dimensao - 8, 8, dimensao - 1);
    /* Linhas e colunas de sincronismo. */
    for (var t = 8; t < dimensao - 8; t++) { marcar(t, 6); marcar(6, t); }
    /* Informação de formato (as duas cópias) e o módulo sempre escuro. */
    caixa(0, 8, 8, 8);
    caixa(8, 0, 8, 8);
    caixa(8, dimensao - 7, 8, dimensao - 1);
    caixa(dimensao - 8, 8, dimensao - 1, 8);
    marcar(8, dimensao - 8);

    var versao = (dimensao - 17) / 4;
    if (versao >= 7) {
      caixa(dimensao - 11, 0, dimensao - 9, 5);
      caixa(0, dimensao - 11, 5, dimensao - 9);
    }
    return mapa;
  }

  function posicoesDeAlinhamento(versao) {
    if (versao === 1) return [];
    var num = Math.floor(versao / 7) + 2;
    var passo = versao === 32 ? 26 : Math.ceil((versao * 4 + 4) / (num * 2 - 2)) * 2;
    var pos = [6];
    for (var p = versao * 4 + 10; pos.length < num; p -= passo) pos.splice(1, 0, p);
    return pos;
  }

  /* Marca os padrões de alinhamento: 5x5, menos os três cantos que já são
     padrões de posição. */
  function marcarAlinhamentos(mapa, dimensao) {
    var versao = (dimensao - 17) / 4;
    var pos = posicoesDeAlinhamento(versao);
    for (var a = 0; a < pos.length; a++) {
      for (var b = 0; b < pos.length; b++) {
        if ((a === 0 && b === 0) ||
            (a === 0 && b === pos.length - 1) ||
            (a === pos.length - 1 && b === 0)) continue;
        var cx = pos[b];
        var cy = pos[a];
        for (var dy = -2; dy <= 2; dy++) {
          for (var dx = -2; dx <= 2; dx++) {
            var x = cx + dx;
            var y = cy + dy;
            if (x >= 0 && y >= 0 && x < dimensao && y < dimensao) mapa[y][x] = 1;
          }
        }
      }
    }
  }

  /* ------------------------------------------------------------- GF(256) */

  var GF_EXP = new Uint8Array(512);
  var GF_LOG = new Uint8Array(256);
  (function () {
    var x = 1;
    for (var i = 0; i < 255; i++) {
      GF_EXP[i] = x;
      GF_LOG[x] = i;
      x <<= 1;
      if (x & 0x100) x ^= 0x11d;
    }
    for (var j = 255; j < 512; j++) GF_EXP[j] = GF_EXP[j - 255];
  })();

  function gfMul(a, b) {
    if (!a || !b) return 0;
    return GF_EXP[GF_LOG[a] + GF_LOG[b]];
  }

  function gfDiv(a, b) {
    if (!b) throw new Error('divisão por zero em GF(256)');
    if (!a) return 0;
    return GF_EXP[(GF_LOG[a] + 255 - GF_LOG[b]) % 255];
  }

  function gfInverso(a) {
    if (!a) throw new Error('inverso de zero em GF(256)');
    return GF_EXP[255 - GF_LOG[a]];
  }

  /* Polinômios em ordem crescente de grau: p[0] é o termo constante. Os
     coeficientes líderes zero são aparados para o grau ser o real. */
  function aparar(p) {
    var i = p.length - 1;
    while (i > 0 && p[i] === 0) i--;
    return p.length === i + 1 ? p : p.slice(0, i + 1);
  }

  function coef(p, grau) {
    return grau < 0 || grau >= p.length ? 0 : p[grau];
  }

  function pSomar(a, b) {
    var n = Math.max(a.length, b.length);
    var out = new Uint8Array(n);
    for (var i = 0; i < n; i++) out[i] = coef(a, i) ^ coef(b, i);
    return aparar(out);
  }

  function pMultiplicar(a, b) {
    var out = new Uint8Array(a.length + b.length - 1);
    for (var i = 0; i < a.length; i++) {
      if (!a[i]) continue;
      for (var j = 0; j < b.length; j++) out[i + j] ^= gfMul(a[i], b[j]);
    }
    return aparar(out);
  }

  function pEscalar(a, escalar) {
    var out = new Uint8Array(a.length);
    for (var i = 0; i < a.length; i++) out[i] = gfMul(a[i], escalar);
    return aparar(out);
  }

  /* Multiplica por x^grau: os coeficientes sobem `grau` posições, porque o
     índice do vetor é o grau do termo. */
  function pMonomio(a, grau, escalar) {
    var out = new Uint8Array(a.length + grau);
    for (var i = 0; i < a.length; i++) out[i + grau] = gfMul(a[i], escalar);
    return aparar(out);
  }

  function pAvaliar(p, x) {
    if (x === 0) return p[0];
    var y = p[p.length - 1];
    for (var i = p.length - 2; i >= 0; i--) y = gfMul(y, x) ^ p[i];
    return y;
  }

  /* Algoritmo de Euclides estendido: acha o localizador de erros (sigma) e o
     avaliador (omega) a partir dos síndromes. */
  function euclides(a, b, R) {
    if (a.length < b.length) { var t = a; a = b; b = t; }
    var rUltimo = a, r = b;
    var tUltimo = new Uint8Array([0]), tAtual = new Uint8Array([1]);

    while (r.length - 1 >= R / 2) {
      var rUltimoUltimo = rUltimo;
      var tUltimoUltimo = tUltimo;
      rUltimo = r;
      tUltimo = tAtual;
      if (rUltimo.length === 1 && rUltimo[0] === 0) throw new Error('RS sem solução');
      r = rUltimoUltimo;
      var q = new Uint8Array([0]);
      var inversoDlt = gfInverso(rUltimo[rUltimo.length - 1]);
      while (r.length >= rUltimo.length && !(r.length === 1 && r[0] === 0)) {
        var diferenca = r.length - rUltimo.length;
        var escala = gfMul(r[r.length - 1], inversoDlt);
        q = pSomar(q, pMonomio(new Uint8Array([1]), diferenca, escala));
        r = pSomar(r, pMonomio(rUltimo, diferenca, escala));
      }
      tAtual = pSomar(pMultiplicar(q, tUltimo), tUltimoUltimo);
    }

    var escalaFinal = tAtual[0];
    if (!escalaFinal) throw new Error('RS com localizador nulo');
    return {
      sigma: pEscalar(tAtual, gfInverso(escalaFinal)),
      omega: pEscalar(r, gfInverso(escalaFinal))
    };
  }

  /* Emenda um bloco. Devolve o bloco corrigido ou null quando não fecha: a
     conferência final é o que impede devolver dado inventado.

     O bloco chega na ordem em que foi lido (o primeiro codeword é o termo de
     maior grau). A álgebra aqui é em ordem crescente de grau, então o bloco é
     invertido na entrada e devolvido na ordem original na saída. */
  function corrigirBloco(bloco, ecLength) {
    var p = new Uint8Array(bloco.length);
    for (var r = 0; r < bloco.length; r++) p[r] = bloco[bloco.length - 1 - r];

    var sindromes = new Uint8Array(ecLength);
    var temErro = false;
    for (var i = 0; i < ecLength; i++) {
      var valor = pAvaliar(p, GF_EXP[i]);
      sindromes[i] = valor;
      if (valor) temErro = true;
    }
    if (!temErro) return bloco;

    var resultado;
    try {
      /* Euclides parte de x^ec e do polinômio de síndromes. */
      resultado = euclides(pMonomio(new Uint8Array([1]), ecLength, 1), aparar(sindromes), ecLength);
    } catch (e) {
      return null;
    }
    var sigma = resultado.sigma;
    var omega = resultado.omega;
    var numErros = sigma.length - 1;
    if (numErros < 1 || numErros * 2 > ecLength) return null;

    /* Chien: sigma(alpha^-j) = 0 marca erro no grau j. */
    var posicoes = [];
    for (var j = 0; j < bloco.length; j++) {
      var xInverso = GF_EXP[(255 - (j % 255)) % 255];
      if (pAvaliar(sigma, xInverso) === 0) posicoes.push({ indice: j, local: GF_EXP[j] });
    }
    if (posicoes.length !== numErros) return null;

    var corrigido = new Uint8Array(p);
    for (var n = 0; n < posicoes.length; n++) {
      var pos = posicoes[n];
      /* Forney com base 0: magnitude = omega(X^-1) / prod(1 - Xm * X^-1). */
      var xiInverso = gfInverso(pos.local);
      var denominador = 1;
      for (var m = 0; m < posicoes.length; m++) {
        if (m === n) continue;
        denominador = gfMul(denominador, 1 ^ gfMul(posicoes[m].local, xiInverso));
      }
      if (!denominador) return null;
      var magnitude = gfMul(pAvaliar(omega, xiInverso), gfInverso(denominador));
      corrigido[pos.indice] ^= magnitude;
    }

    for (var s = 0; s < ecLength; s++) {
      if (pAvaliar(corrigido, GF_EXP[s])) return null;
    }

    var saida = new Uint8Array(bloco.length);
    for (var v = 0; v < bloco.length; v++) saida[v] = corrigido[bloco.length - 1 - v];
    return saida;
  }

  /* ------------------------------------------------ 5. codewords e blocos */

  /* Lê a informação de formato das duas cópias. Devolve o nível e a máscara,
     ou null se nenhuma cópia estiver a 3 bits de um valor válido. */
  function lerFormato(grade, dimensao) {
    function g(x, y) { return grade[y][x]; }
    var copia1 = 0;
    for (var i = 0; i < 6; i++) copia1 = (copia1 << 1) | g(i, 8);
    copia1 = (copia1 << 1) | g(7, 8);
    copia1 = (copia1 << 1) | g(8, 8);
    copia1 = (copia1 << 1) | g(8, 7);
    for (var j = 5; j >= 0; j--) copia1 = (copia1 << 1) | g(8, j);

    var copia2 = 0;
    for (var k = dimensao - 1; k >= dimensao - 7; k--) copia2 = (copia2 << 1) | g(8, k);
    for (var l = dimensao - 8; l < dimensao; l++) copia2 = (copia2 << 1) | g(l, 8);

    var melhor = null;
    for (var idx = 0; idx < FORMATO_VALIDO.length; idx++) {
      var alvo = FORMATO_VALIDO[idx];
      var erro = Math.min(contarBits(copia1 ^ alvo), contarBits(copia2 ^ alvo));
      if (erro <= 3 && (!melhor || erro < melhor.erro)) melhor = { erro: erro, dados: idx };
    }
    if (!melhor) return null;
    return {
      nivel: ORDINAL_DE_FORMATO[(melhor.dados >> 3) & 3],
      mascara: melhor.dados & 7
    };
  }

  /* Confere a informação de versão (só existe da versão 7 em diante). O bit
     i é o módulo (dim-11 + i%3, i/3) na cópia de cima e o espelho dele na de
     baixo; a leitura é do bit menos significativo para o mais. */
  function lerVersao(grade, dimensao) {
    function g(x, y) { return grade[y][x]; }
    var copia1 = 0;
    var copia2 = 0;
    for (var i = 0; i < 18; i++) {
      var deslocamento = dimensao - 11 + (i % 3);
      var linha = (i / 3) | 0;
      copia1 |= g(deslocamento, linha) << i;
      copia2 |= g(linha, deslocamento) << i;
    }
    var melhor = null;
    for (var versao = 7; versao <= 40; versao++) {
      var alvo = (versao << 12) | restoBch(versao << 12, 0x1f25);
      var erro = Math.min(contarBits(copia1 ^ alvo), contarBits(copia2 ^ alvo));
      if (erro <= 3 && (!melhor || erro < melhor.erro)) melhor = { erro: erro, versao: versao };
    }
    return melhor ? melhor.versao : 0;
  }

  function lerCodewords(grade, dimensao, mascara) {
    var mapa = mapaDeFuncoes(dimensao);
    marcarAlinhamentos(mapa, dimensao);
    var mascaraFn = MASCARAS[mascara];
    var bytes = [];
    var atual = 0;
    var bits = 0;

    for (var direita = dimensao - 1; direita > 0; direita -= 2) {
      if (direita === 6) direita = 5;
      for (var vertical = 0; vertical < dimensao; vertical++) {
        var y = (((dimensao - 1 - direita) & 2) === 0) ? dimensao - 1 - vertical : vertical;
        for (var col = 0; col < 2; col++) {
          var x = direita - col;
          if (mapa[y][x]) continue;
          var bit = grade[y][x] ^ (mascaraFn(y, x) ? 1 : 0);
          atual = (atual << 1) | bit;
          if (++bits === 8) { bytes.push(atual); atual = 0; bits = 0; }
        }
      }
    }
    return bytes;
  }

  /* Desintercala os blocos, corrige cada um e devolve os dados em sequência. */
  function decodificarDados(bytes, versao, nivel) {
    var numBlocos = NUM_BLOCKS[nivel][versao];
    var ecLength = ECC_PER_BLOCK[nivel][versao];
    if (!numBlocos || !ecLength) return null;
    var totalCodewords = bytes.length;
    var blocoCurto = Math.floor(totalCodewords / numBlocos) - ecLength;
    if (blocoCurto < 0) return null;
    var inicioLongos = numBlocos - (totalCodewords % numBlocos);

    var blocos = [];
    for (var b = 0; b < numBlocos; b++) {
      blocos.push(new Uint8Array(b < inicioLongos ? blocoCurto + ecLength : blocoCurto + 1 + ecLength));
    }

    var offset = 0;
    for (var i = 0; i < blocoCurto; i++) {
      for (var j = 0; j < numBlocos; j++) blocos[j][i] = bytes[offset++];
    }
    for (var k = inicioLongos; k < numBlocos; k++) blocos[k][blocoCurto] = bytes[offset++];
    for (var e = 0; e < ecLength; e++) {
      for (var m = 0; m < numBlocos; m++) {
        var alvo = blocoCurto + e + (m < inicioLongos ? 0 : 1);
        if (offset >= bytes.length) return null;
        blocos[m][alvo] = bytes[offset++];
      }
    }

    var dados = [];
    for (var n = 0; n < numBlocos; n++) {
      var corrigido = corrigirBloco(blocos[n], ecLength);
      if (!corrigido) return null;
      for (var p = 0; p < blocoCurto; p++) dados.push(corrigido[p]);
      if (n >= inicioLongos) dados.push(corrigido[blocoCurto]);
    }
    return dados;
  }

  /* ------------------------------------------------- 7. segmentos de dados */

  var ALFANUMERICO = '0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ $%*+-./:';

  function lerSegmentos(dados, versao) {
    var bits = 0;
    var totalBits = dados.length * 8;
    var texto = '';
    var eci = 0;

    function ler(n) {
      var valor = 0;
      for (var i = 0; i < n; i++) {
        valor = (valor << 1) | ((dados[bits >> 3] >> (7 - (bits & 7))) & 1);
        bits++;
      }
      return valor;
    }
    function bitsDoContador(modo) {
      if (modo === 1) return versao <= 9 ? 10 : versao <= 26 ? 12 : 14;
      if (modo === 2) return versao <= 9 ? 9 : versao <= 26 ? 11 : 13;
      return versao <= 9 ? 8 : 16;
    }

    while (bits + 4 <= totalBits) {
      var modo = ler(4);
      if (modo === 0) break;
      if (modo === 7) {
        /* ECI: o indicador de 8/16/24 bits escolhe o conjunto. Só UTF-8 (26)
           e ISO-8859-1 (3) importam aqui. */
        var primeiro = ler(8);
        if ((primeiro & 0x80) === 0) eci = primeiro;
        else if ((primeiro & 0xc0) === 0x80) eci = ((primeiro & 0x3f) << 8) | ler(8);
        else eci = ((primeiro & 0x1f) << 16) | ler(16);
        continue;
      }
      if (modo === 3) {
        /* Cabeçalho de anexação estruturada: agrupa símbolos, não muda o
           texto deste. */
        if (bits + 16 > totalBits) break;
        ler(16);
        continue;
      }
      if (modo === 8) return null;  // kanji: fora do escopo desta tela
      if (modo !== 1 && modo !== 2 && modo !== 4) return null;

      var contador = ler(bitsDoContador(modo));
      if (contador < 0) return null;

      if (modo === 1) {
        while (contador >= 3) {
          if (bits + 10 > totalBits) return null;
          var trio = ler(10);
          if (trio > 999) return null;
          texto += (trio < 100 ? '0' : '') + (trio < 10 ? '0' : '') + trio;
          contador -= 3;
        }
        if (contador === 2) {
          if (bits + 7 > totalBits) return null;
          var par = ler(7);
          if (par > 99) return null;
          texto += (par < 10 ? '0' : '') + par;
        } else if (contador === 1) {
          if (bits + 4 > totalBits) return null;
          var unico = ler(4);
          if (unico > 9) return null;
          texto += String(unico);
        }
        continue;
      }
      if (modo === 2) {
        while (contador >= 2) {
          if (bits + 11 > totalBits) return null;
          var dupla = ler(11);
          if (dupla >= 45 * 45) return null;
          texto += ALFANUMERICO[Math.floor(dupla / 45)] + ALFANUMERICO[dupla % 45];
          contador -= 2;
        }
        if (contador === 1) {
          if (bits + 6 > totalBits) return null;
          var sozinho = ler(6);
          if (sozinho >= 45) return null;
          texto += ALFANUMERICO[sozinho];
        }
        continue;
      }

      var bytes = new Uint8Array(contador);
      for (var b = 0; b < contador; b++) {
        if (bits + 8 > totalBits) return null;
        bytes[b] = ler(8);
      }
      texto += decodificarBytes(bytes, eci);
    }
    return texto || null;
  }

  /* Bytes viram texto: UTF-8 quando é UTF-8 válido, senão Latin-1, que é o
     padrão da ISO sem ECI. */
  function decodificarBytes(bytes, eci) {
    if (eci !== 3) {
      try {
        return new TextDecoder('utf-8', { fatal: true }).decode(bytes);
      } catch (e) { /* cai para Latin-1 */ }
    }
    var out = '';
    for (var i = 0; i < bytes.length; i++) out += String.fromCharCode(bytes[i]);
    return out;
  }

  /* --------------------------------------------------------- leitura do QR */

  /* Amostra a grade: cada módulo é o voto de cinco pontos (o centro e quatro
     deslocamentos de um quarto de módulo), o que absorve um pixel errado na
     borda do módulo. */
  function amostrar(pontos, dimensao, bits, width, height) {
    var grade = [];
    for (var y = 0; y < dimensao; y++) grade.push(new Uint8Array(dimensao));
    var deslocamentos = [[0, 0], [-0.25, 0], [0.25, 0], [0, -0.25], [0, 0.25]];
    for (var v = 0; v < dimensao; v++) {
      for (var u = 0; u < dimensao; u++) {
        var votos = 0;
        for (var d = 0; d < deslocamentos.length; d++) {
          var du = u + 0.5 + deslocamentos[d][0];
          var dv = v + 0.5 + deslocamentos[d][1];
          var px = Math.round(pontos.x(du, dv));
          var py = Math.round(pontos.y(du, dv));
          if (!isFinite(px) || !isFinite(py)) continue;
          if (px < 0 || py < 0 || px >= width || py >= height) continue;
          votos += bits[py * width + px];
        }
        grade[v][u] = votos * 2 >= deslocamentos.length ? 1 : 0;
      }
    }
    return grade;
  }

  /* Lê a grade já amostrada: formato, versão, codewords, RS e segmentos. */
  function lerGrade(grade, dimensao) {
    var versao = (dimensao - 17) / 4;
    if (versao < 1 || versao > 40) return null;
    var formato = lerFormato(grade, dimensao);
    if (!formato) return null;
    if (versao >= 7) {
      var versaoLida = lerVersao(grade, dimensao);
      if (!versaoLida || versaoLida !== versao) return null;
    }
    var bytes = lerCodewords(grade, dimensao, formato.mascara);
    var dados = decodificarDados(bytes, versao, formato.nivel);
    if (!dados) return null;
    return lerSegmentos(dados, versao);
  }

  /* Espelha a grade na horizontal: é o que a câmera frontal (ou um espelho)
     entrega quando a imagem chega invertida. */
  function espelhar(grade, dimensao) {
    var out = [];
    for (var y = 0; y < dimensao; y++) {
      var linha = new Uint8Array(dimensao);
      for (var x = 0; x < dimensao; x++) linha[x] = grade[y][dimensao - 1 - x];
      out.push(linha);
    }
    return out;
  }

  /* Monta as transformações possíveis — a projetiva, que usa o padrão de
     alinhamento, e a afim, que usa só os três padrões de posição — e tenta
     cada uma nas duas orientações da grade. O alinhamento achado pode estar
     meio pixel fora; a afim é a segunda chance para esse caso. */
  function tentarLeitura(bits, width, height, tl, tr, bl) {
    var dimensoes = dimensoesProvaveis(bits, width, height, tl, tr, bl);
    for (var d = 0; d < dimensoes.length; d++) {
      var texto = tentarDimensao(bits, width, height, tl, tr, bl, dimensoes[d]);
      if (texto) return texto;
    }
    return null;
  }

  /* Monta as transformações possíveis — a projetiva, que usa o padrão de
     alinhamento, e a afim, que usa só os três padrões de posição — e tenta
     cada uma nas duas orientações da grade. O alinhamento achado pode estar
     meio pixel fora; a afim é a segunda chance para esse caso. */
  function tentarDimensao(bits, width, height, tl, tr, bl, dimensao) {
    var versao = (dimensao - 17) / 4;
    var transformacoes = [];

    if (versao >= 2) {
      var fracao = (dimensao - 10) / (dimensao - 7);
      var previsto = {
        x: tl.x + ((tr.x - tl.x) + (bl.x - tl.x)) * fracao,
        y: tl.y + ((tr.y - tl.y) + (bl.y - tl.y)) * fracao
      };
      /* Base local de um módulo, para procurar o alinhamento na grade. */
      var passo = dimensao - 7;
      var ex = { x: (tr.x - tl.x) / passo, y: (tr.y - tl.y) / passo };
      var ey = { x: (bl.x - tl.x) / passo, y: (bl.y - tl.y) / passo };
      var alinhamento = acharAlinhamento(bits, width, height, previsto, ex, ey);
      if (alinhamento) {
        var h = homografia([
          { u: 3.5, v: 3.5, x: tl.x, y: tl.y },
          { u: dimensao - 3.5, v: 3.5, x: tr.x, y: tr.y },
          { u: 3.5, v: dimensao - 3.5, x: bl.x, y: bl.y },
          { u: dimensao - 6.5, v: dimensao - 6.5, x: alinhamento.x, y: alinhamento.y }
        ]);
        if (h) {
          transformacoes.push({
            x: function (u, v) { var p = aplicarHomografia(h, u, v); return p ? p.x : NaN; },
            y: function (u, v) { var p = aplicarHomografia(h, u, v); return p ? p.y : NaN; }
          });
        }
      }
    }

    var af = afim(tl, tr, bl, dimensao);
    if (af) transformacoes.push(af);

    for (var t = 0; t < transformacoes.length; t++) {
      var amostra = amostrar(transformacoes[t], dimensao, bits, width, height);
      var texto = lerGrade(amostra, dimensao);
      if (texto) return texto;
      texto = lerGrade(espelhar(amostra, dimensao), dimensao);
      if (texto) return texto;
    }
    return null;
  }

  /* ------------------------------------------------------------ entrada */

  /* Lê um quadro. Aceita {data, width, height} no formato do ImageData
     (RGBA) ou {gray, width, height} quando o chamador já tem a luma. */
  function decodeImageData(imagem) {
    if (!imagem || !imagem.width || !imagem.height) return null;
    /* A API é pública dentro da página: sem pixels (nem luma) não há quadro
       para ler, e `cinzaDeRgba` estouraria num TypeError. */
    if (!imagem.gray && !imagem.data) return null;
    var width = imagem.width;
    var height = imagem.height;
    var cinza = imagem.gray || cinzaDeRgba(imagem.data, width, height);
    var bits = binarizar(cinza, width, height);
    var padroes = acharPadroes(bits, width, height);
    if (padroes.length < 3) return null;
    var trio = escolherTrio(padroes);
    if (!trio) return null;

    var texto = tentarLeitura(bits, width, height, trio[0], trio[1], trio[2]);
    if (texto) return texto;
    return tentarLeitura(bits, width, height, trio[0], trio[2], trio[1]);
  }

  global.QR_LOCAL = {
    decodeImageData: decodeImageData,
    /* Peças puras, para o teste exercitar sem câmera: o símbolo montado à
       mão (formato, codewords, blocos, segmentos) e o Reed–Solomon. */
    _internos: {
      cinzaDeRgba: cinzaDeRgba,
      binarizar: binarizar,
      posicoesDeAlinhamento: posicoesDeAlinhamento,
      mapaDeFuncoes: mapaDeFuncoes,
      corrigirBloco: corrigirBloco,
      lerSegmentos: lerSegmentos,
      lerFormato: lerFormato,
      lerVersao: lerVersao,
      lerCodewords: lerCodewords,
      decodificarDados: decodificarDados,
      lerGrade: lerGrade,
      FORMATO_VALIDO: FORMATO_VALIDO
    }
  };
})(typeof window !== 'undefined' ? window : globalThis);
