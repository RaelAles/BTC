/* Aritmética da secp256k1 nas duas cópias do núcleo, com vetores fixos.

   Os valores abaixo foram gravados da implementação anterior (double-and-add
   com ramo por bit, inversão por Euclides estendido) e continuam valendo para
   a atual (soma-e-dobra sempre com seleção por aritmética, adição sem exceção
   e inversão por Fermat): é a prova de que a blindagem contra canal lateral
   não mudou nenhum resultado. Cobrem os escalares de borda do laço — 1, 2,
   2^255−1, 2^255, n−2, n−1 — onde um erro de normalização apareceria.

   Também guarda o desenho da análise watch-only: analisar um PSBT não pode
   precisar de escalar privado nenhum; a chave privada só é aberta no
   signPsbt, e é conferida contra a chave pública da entrada.

   node test/secp256k1.test.mjs */
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import BTC from '../src/btc-core.js';
import { loadCofreCore } from './cofre-core-fixture.mjs';

const C = loadCofreCore();
const hex = (b) => Buffer.from(b).toString('hex');
const bytes = (h) => new Uint8Array(Buffer.from(h, 'hex'));
const N = BTC.N;

const ESCALARES = {
  1: 1n,
  2: 2n,
  3: 3n,
  4: 4n,
  5: 5n,
  255: 255n,
  '2^255-1': (1n << 255n) - 1n,
  '2^255': 1n << 255n,
  'n-2': N - 2n,
  'n-1': N - 1n
};
const PUBS = {
  1: '0279be667ef9dcbbac55a06295ce870b07029bfcdb2dce28d959f2815b16f81798',
  2: '02c6047f9441ed7d6d3045406e95c07cd85c778e4b8cef3ca7abac09b95c709ee5',
  3: '02f9308a019258c31049344f85f89d5229b531c845836f99b08601f113bce036f9',
  4: '02e493dbf1c10d80f3581e4904930b1404cc6c13900ee0758474fa94abe8c4cd13',
  5: '022f8bde4d1a07209355b4a7250a5c5128e88b84bddc619ab7cba8d569b240efe4',
  255: '031b38903a43f7f114ed4500b4eac7083fdefece1cf29c63528d563446f972c180',
  '2^255-1': '02370ebfed473178159fd08c3f7bc07e12301792fbd251554a80298efc666c651d',
  '2^255': '02b23790a42be63e1b251ad6c94fdef07271ec0aada31db6c3e8bd32043f8be384',
  'n-2': '03c6047f9441ed7d6d3045406e95c07cd85c778e4b8cef3ca7abac09b95c709ee5',
  'n-1': '0379be667ef9dcbbac55a06295ce870b07029bfcdb2dce28d959f2815b16f81798'
};

/* ---------------- escalares de borda: mesmo ponto, mesmas duas cópias ------- */
for (const [rotulo, k] of Object.entries(ESCALARES)) {
  for (const [nome, core] of [['btc-core.js', BTC], ['cofre-btc.html', C]]) {
    const pub = hex(core.pubCompressed(core.pointFromD(k)));
    assert.equal(pub, PUBS[rotulo], nome + ': k·G para k = ' + rotulo);
  }
  /* n−1 = −G e n−2 = −2G: a negação troca o prefixo 02/03 e nada mais. */
  if (k === N - 1n || k === N - 2n) {
    const contrario = k === N - 1n ? 1n : 2n;
    const a = hex(BTC.pubCompressed(BTC.pointFromD(k)));
    const b = hex(BTC.pubCompressed(BTC.pointFromD(contrario)));
    assert.equal(a.slice(2), b.slice(2), 'n−' + contrario + ' é −' + contrario + '·G');
    assert.notEqual(a.slice(0, 2), b.slice(0, 2));
  }
}
console.log('ok   ' + Object.keys(ESCALARES).length + ' escalares de borda conferem nas duas cópias');

/* ---------------- ECDSA, Schnorr e o ajuste do Taproot -------------------- */
/* Mesma chave e mesmo digest da gravação: cobre a inversão modular (duas vezes
   por assinatura) e o nonce da RFC 6979. */
const sha = (texto) => createHash('sha256').update(texto).digest();
const D = BigInt('0x' + sha('chave-privada').toString('hex')) % (N - 1n) + 1n;
{
  const digest = new Uint8Array(sha('digest-de-teste'));
  const msg = new Uint8Array(sha('mensagem-de-teste'));
  const esperado = {
    r: 'a1e14253f72c4a80d41fe38bce4eea72b7735b17cf9f3ffff36197103f04e110',
    s: '7b7c417b0be0f53b012acc01ceb6817069e6b444753a3674b1423bc66e528627',
    der: '3045022100a1e14253f72c4a80d41fe38bce4eea72b7735b17cf9f3ffff36197103f04e110'
      + '02207b7c417b0be0f53b012acc01ceb6817069e6b444753a3674b1423bc66e528627',
    recid: 1
  };
  for (const [nome, core] of [['btc-core.js', BTC], ['cofre-btc.html', C]]) {
    const sig = core.signDigest(D, digest);
    assert.equal(sig.r.toString(16).padStart(64, '0'), esperado.r, nome + ': r do ECDSA');
    assert.equal(sig.s.toString(16).padStart(64, '0'), esperado.s, nome + ': s do ECDSA');
    assert.equal(hex(sig.der), esperado.der, nome + ': DER do ECDSA');
    assert.equal(sig.recid, esperado.recid, nome + ': recid');
    assert.equal(core.verifyDigest(core.pointFromD(D), digest, sig.r, sig.s), true,
      nome + ': a assinatura verifica na própria cópia');

    const ssig = core.bip340Sign(D, msg, new Uint8Array(32));
    assert.equal(hex(ssig),
      '33cfdd2effdcaa687618c7345ff3df32efb2d6fd3664e391a4b30960b2440dbe'
      + '446d908ed157aa0d57ec6d2483e98c424d3d165f4ce77bb2e59d51d54fd22c44',
      nome + ': assinatura Schnorr');
    assert.equal(core.bip340Verify(core.pad32(core.pointFromD(D).x), msg, ssig), true);

    assert.equal(core.tweakPrivate(D, null).toString(16), '3ae4f8d60ecc27e2527095ccbb89fbc4023280ef4483a824d20cb1cfcec10419',
      nome + ': escalar ajustado do Taproot');
    assert.equal(hex(core.taprootOutputKey(core.pad32(core.pointFromD(D).x))),
      '481c6f1ee888f85adbb22fe5fc72ea0eb29a31f453ec979100211242143513eb',
      nome + ': chave de saída do Taproot');
  }
  console.log('ok   ECDSA, Schnorr e Taproot batem com os vetores gravados nas duas cópias');
}

/* ---------------- análise watch-only: sem escalar privado ----------------- */
/* A conta entra só com chave pública e chain code; o nó privado é uma isca
   e a raiz privada explode se for lida. Se a análise passasse por qualquer um
   dos dois, este teste falharia. A assinatura é exercitada com duas iscas:
   escalar inexistente (d = 0) e escalar de outra origem (d = 1), cada uma com
   a mensagem que prova o caminho de recusa. */
{
  const hd = await BTC.deriveHD('1'.repeat(256), '');
  const bip84 = hd.accounts.bip84;
  const cabeca = (await BTC.derivePath(bip84.node, 'm/0/0')).d;
  const pub = BTC.pubCompressed(BTC.pointFromD(cabeca));
  const script = BTC.scriptForKind('p2wpkh', BTC.pointFromD(cabeca));
  const prev = {
    version: 2,
    inputs: [{ txid: '00'.repeat(32), vout: 0, scriptSig: new Uint8Array(0), sequence: 0xffffffff }],
    outputs: [{ value: 40000n, script }], witnesses: [], locktime: 0, segwit: false
  };
  const psbt = BTC.buildPsbt({
    inputs: [{
      txid: BTC.txidOf(prev), vout: 0, value: 40000n, script, kind: 'p2wpkh',
      pub, path: "m/84'/0'/0'/0/0", fingerprint: hd.fingerprint, rawTx: BTC.writeTx(prev, false)
    }],
    outputs: [{ value: 39000n, script: BTC.scriptForKind('p2wpkh', BTC.pointFromD(7n)) }]
  }).bytes;

  /* Carteira só com a parte pública das contas. `d` é o escalar da isca: 0n
     (nó sem chave) e 1n (chave válida, mas de outra origem) cobrem os dois
     caminhos de recusa da assinatura. A raiz privada explode se for lida. */
  const soPublico = (d) => {
    const publico = {
      fingerprint: hd.fingerprint,
      /* sem master: a análise não pode derivar caminho privado */
      master: new Proxy({}, { get() { throw new Error('análise leu a chave mestre privada'); } }),
      accounts: {}
    };
    for (const id of Object.keys(hd.accounts)) {
      const acc = hd.accounts[id];
      publico.accounts[id] = {
        id: acc.id, kind: acc.kind, path: acc.path,
        xpub: acc.xpub, pub: acc.pub,
        node: { d, chain: acc.node.chain, depth: acc.node.depth }
      };
    }
    return publico;
  };

  for (const [nome, core] of [['btc-core.js', BTC], ['cofre-btc.html', C]]) {
    const a = await core.analyzePsbt(psbt, soPublico(0n));
    assert.equal(a.alreadySigned, false);
    assert.equal(a.inputs.length, 1);
    assert.equal(a.inputs[0].key.accountId, 'bip84', nome + ': conta identificada pela chave pública');
    assert.equal(a.inputs[0].key.d, undefined, nome + ': a análise não carrega escalar');
    assert.equal(a.inputs[0].address, BTC.addressFor('p2wpkh', { x: BTC.pointFromD(cabeca).x, y: BTC.pointFromD(cabeca).y }));

    /* Isca 1: nó sem escalar (d = 0). A derivação privada não tem chave
       válida para abrir, e a assinatura para aí. */
    await assert.rejects(core.signPsbt(psbt, soPublico(0n), new Uint8Array(32)),
      /chave privada fora do intervalo/,
      nome + ': conta sem escalar não assina');

    /* Isca 2: escalar válido (d = 1), cadeia e índice válidos. A derivação
       funciona e produz uma chave que não é a do script: a recusa só pode vir
       da conferência contra a chave pública do PSBT. */
    await assert.rejects(core.signPsbt(psbt, soPublico(1n), new Uint8Array(32)),
      /não corresponde à chave pública/,
      nome + ': chave derivada de outra origem não assina');
  }
  /* com a chave completa, a mesma análise e a assinatura funcionam */
  const cheio = await C.analyzePsbt(psbt, hd);
  assert.equal(cheio.inputs[0].path, "m/84'/0'/0'/0/0");
  const assinado = await C.signPsbt(psbt, hd, new Uint8Array(32));
  assert.match(assinado.txid, /^[0-9a-f]{64}$/);
  console.log('ok   análise é watch-only (sem chave mestre e sem escalar) e a assinatura exige a privada');
}

console.log('\ntestes da curva secp256k1 passaram');
