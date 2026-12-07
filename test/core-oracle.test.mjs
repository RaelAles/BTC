/* Confronto do código de uso com os vetores de referência de terceiro.

   Os vetores vêm de test/vectors/oracle-core.json, gerados por
   scripts/gen-oracle-vectors.mjs com noble/curves (curva) e bitcoinjs-lib
   (serialização/endereço/sighash), ancorados em vetores oficiais (BIP340#0,
   BIP86, BIP32#1/#2). Este teste NÃO importa nenhuma delas: lê o JSON, roda
   as duas cópias do código de uso — src/btc-core.js e o núcleo embutido em
   public/cofre-btc.html — e confere byte a byte.

   Consequências de propósito:
     - `npm test` continua sem node_modules; o job de release, que publica o
       Cofre, não executa código de terceiro;
     - o oráculo não pode afrouxar o produto: nenhuma linha de public/ ou
       src/ importa as libs (test/no-third-party.test.mjs vigia isso);
     - o JSON é o diff revisável: acrescentar caso = regenerar e ler o diff.

   O que este teste cobre: BIP39 (PBKDF2), BIP32 (xprv/xpub/fingerprint),
   ECDSA (r/s/DER/compact/recid), Schnorr BIP340, tweak e chave de saída
   Taproot, Base58Check/Bech32/Bech32m e script de endereço, leitura e
   serialização de transação, os três sighashes e a serialização de PSBT.

   O que ele NÃO cobre (e nenhum oráculo cobre): seleção de moedas, taxa,
   política de RBF/CPFP, protocolo Electrum e canal lateral.

   node test/core-oracle.test.mjs */
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import BTC from '../src/btc-core.js';
import { loadCofreCore } from './cofre-core-fixture.mjs';

const root = path.join(path.dirname(fileURLToPath(import.meta.url)), '..');
const V = JSON.parse(fs.readFileSync(path.join(root, 'test/vectors/oracle-core.json'), 'utf8'));
const C = loadCofreCore();

/* As duas cópias do código de uso recebem exatamente o mesmo caso. */
const CORES = [
  ['src/btc-core.js', BTC],
  ['public/cofre-btc.html', C]
];
async function confrontar(secao, cada) {
  for (const [nome, K] of CORES) {
    try {
      await cada(K, nome);
    } catch (erro) {
      erro.message = '[' + secao + '][' + nome + '] ' + erro.message;
      throw erro;
    }
  }
}

const hex = (b) => Buffer.from(b).toString('hex');
const bytes = (h) => new Uint8Array(Buffer.from(h, 'hex'));
const big = (h) => BigInt('0x' + h);
const pad = (v) => new Uint8Array(Buffer.from(v.toString(16).padStart(64, '0'), 'hex'));

assert.ok(V.bip39.length && V.bip32.length && V.ecdsa.length && V.schnorr.length,
  'os vetores do oráculo não estão vazios');

/* --------------------------------------------------------------- BIP39 */
await confrontar('bip39', async (K) => {
  for (const caso of V.bip39) {
    assert.equal(hex(await K.bip39Seed(caso.mnemonic, caso.passphrase)), caso.seed,
      'seed BIP39 (' + caso.passphrase + ')');
  }
});

/* --------------------------------------------------------------- BIP32 */
await confrontar('bip32', async (K) => {
  for (const caso of V.bip32) {
    const master = await K.masterFromSeed(bytes(caso.seed));
    const node = await K.derivePath(master, caso.path);
    assert.equal(K.extendedKey(0x0488ade4, node, true), caso.xprv, 'xprv ' + caso.path);
    assert.equal(K.extendedKey(0x0488b21e, node, false), caso.xpub, 'xpub ' + caso.path);
    /* fingerprint = 4 primeiros bytes do hash160 da pública do próprio nó */
    assert.equal(hex(K.hash160(K.pubCompressed(K.pointFromD(node.d))).subarray(0, 4)),
      caso.fingerprint, 'fingerprint ' + caso.path);
  }
});

/* --------------------------------------------------------------- ECDSA */
await confrontar('ecdsa', (K) => {
  for (const caso of V.ecdsa) {
    const Q = K.pointFromD(big(caso.d));
    assert.equal(hex(K.pubCompressed(Q)), caso.pub, 'pubkey comprimida');
    assert.equal(hex(K.pubUncompressed(Q)), caso.pubUncompressed, 'pubkey não comprimida');
    const sig = K.signDigest(big(caso.d), bytes(caso.digest));
    assert.equal(hex(sig.der), caso.der, 'DER');
    assert.equal(hex(pad(sig.r)), caso.r, 'r');
    assert.equal(hex(pad(sig.s)), caso.s, 's');
    assert.equal(hex(sig.compact), caso.compact, 'compacta (r||s||recid)');
    assert.equal(sig.recid, caso.recid, 'recid');
    assert.equal(K.verifyDigest(K.pointFromD(big(caso.d)), bytes(caso.digest), sig.r, sig.s),
      true, 'a própria assinatura verifica');
    /* Assinatura de outra chave não pode passar: o verificador não é um "true". */
    assert.equal(K.verifyDigest(K.pointFromD(big(V.ecdsa[0].d)), bytes(caso.digest), sig.r, sig.s),
      big(V.ecdsa[0].d) === big(caso.d) ? true : false, 'chave trocada é recusada');
  }
});

/* ------------------------------------------------------------- Schnorr */
await confrontar('schnorr', (K) => {
  for (const caso of V.schnorr) {
    const d = big(caso.d);
    const px = pad(K.pointFromD(d).x);
    assert.equal(hex(px), caso.px, 'chave pública x-only');
    const sig = K.bip340Sign(d, bytes(caso.msg), bytes(caso.aux));
    assert.equal(hex(sig), caso.sig, 'assinatura BIP340');
    assert.equal(K.bip340Verify(bytes(caso.px), bytes(caso.msg), bytes(caso.sig)), true,
      'a assinatura do oráculo verifica');
    assert.equal(K.bip340Verify(bytes(caso.px), bytes(caso.msg), sig), true,
      'a própria assinatura verifica');
  }
});

/* ------------------------------------------------------------- Taproot */
await confrontar('taproot', (K) => {
  for (const caso of V.taproot) {
    /* Key path sem árvore; o caso com merkleRoot fica em `tweak`, conferido
       por tweakPrivate (que valida a chave de saída ajustada). */
    assert.equal(hex(K.taprootOutputKey(bytes(caso.xonly))), caso.out, 'chave de saída P2TR');
  }
});

await confrontar('tweak', (K) => {
  for (const caso of V.tweak) {
    const d = big(caso.d);
    const merkleRoot = caso.merkleRoot ? bytes(caso.merkleRoot) : new Uint8Array(0);
    const out = K.tweakPrivate(d, caso.merkleRoot ? merkleRoot : undefined);
    assert.equal(hex(pad(out)), caso.outD, 'chave privada ajustada (BIP341)');
    assert.equal(hex(pad(K.pointFromD(out).x)), caso.outX, 'pública da chave ajustada');
  }
});

/* ----------------------------------------------------------- Endereços */
await confrontar('address', (K) => {
  /* scriptKind devolve o tipo lido do script: um P2SH-P2WPKH é um `p2sh`. */
  const KINDS = [
    ['p2pkh', 'p2pkh', 'p2pkhScript', 'p2pkh'],
    ['p2sh-p2wpkh', 'p2sh', 'p2shScript', 'p2sh'],
    ['p2wpkh', 'p2wpkh', 'p2wpkhScript', 'p2wpkh'],
    ['p2tr', 'p2tr', 'p2trScript', 'p2tr']
  ];
  for (const caso of V.address) {
    const Q = K.pointFromD(big(caso.d));
    for (const [kind, campoEndereco, campoScript, kindLido] of KINDS) {
      const endereco = K.addressFor(kind, Q);
      assert.equal(endereco, caso[campoEndereco], 'endereço ' + kind);
      const script = K.scriptForKind(kind, Q);
      assert.equal(hex(script), caso[campoScript], 'script ' + kind);
      assert.equal(K.scriptKind(script), kindLido, 'tipo do script ' + kind);
      assert.equal(K.addressFromScript(script), endereco, 'script → endereço ' + kind);
    }
  }
});

/* --------------------------------------------------- Transação e sighash */
await confrontar('tx', (K) => {
  for (const caso of V.tx) {
    const tx = K.readTx(bytes(caso.hex));
    assert.equal(tx.inputs.length, caso.inputs, 'entradas da transação');
    assert.equal(tx.outputs.length, caso.outputs, 'saídas da transação');
    assert.equal(K.txidOf(tx), caso.txid, 'txid');
    /* Serializar de volta tem de reproduzir os mesmos bytes (com witness). */
    assert.equal(hex(K.writeTx(tx, true)), caso.hex, 'round-trip da transação com witness');
  }
});

await confrontar('sighash', (K, nome) => {
  for (const caso of V.sighash) {
    const tx = K.readTx(bytes(caso.tx));
    if (caso.tipo === 'taproot' && caso.hashType !== 0 && nome === 'public/cofre-btc.html') {
      /* Divergência de propósito: o Cofre é o assinador e só assina
         SIGHASH_DEFAULT (0x00); o src/btc-core.js aceita também 0x01. O
         oráculo confere o digest que o Cofre recusa, e a recusa é o esperado. */
      assert.throws(() => K.sighashTaproot(tx, caso.index, [], 1), /SIGHASH/,
        'o Cofre recusa SIGHASH_ALL no Taproot');
      continue;
    }
    let digest;
    if (caso.tipo === 'legacy') {
      digest = K.sighashLegacy(tx, caso.index, bytes(caso.scriptCode), caso.hashType);
    } else if (caso.tipo === 'v0') {
      digest = K.sighashV0(tx, caso.index, bytes(caso.scriptCode), BigInt(caso.amount), caso.hashType);
    } else {
      const prevouts = caso.prevouts.map((p) => ({ script: bytes(p.script), value: BigInt(p.value) }));
      digest = K.sighashTaproot(tx, caso.index, prevouts, caso.hashType);
    }
    assert.equal(hex(digest), caso.out, 'sighash ' + caso.tipo + ' (hashType ' + caso.hashType + ')');
  }
});

/* ----------------------------------------------------------------- PSBT */
await confrontar('psbt', (K) => {
  for (const caso of V.psbt) {
    const psbt = K.parsePsbt(new Uint8Array(Buffer.from(caso.base64, 'base64')));
    assert.equal(psbt.inputs.length, caso.inputs, 'entradas do PSBT');
    assert.equal(psbt.outputs.length, caso.outputs, 'saídas do PSBT');
    assert.equal(K.txidOf(psbt.tx), caso.txid, 'txid da transação do PSBT');
    /* O PSBT escrito de volta tem de bater com o que o bitcoinjs produziu. */
    assert.equal(K.b64encode(K.writePsbt(psbt)), caso.base64, 'round-trip do PSBT');
  }
});

console.log('ok   vetores do oráculo conferem com as duas cópias do núcleo (' +
  (V.bip39.length + V.bip32.length + V.ecdsa.length + V.schnorr.length + V.taproot.length +
   V.tweak.length + V.address.length + V.tx.length + V.sighash.length + V.psbt.length) + ' casos)');
