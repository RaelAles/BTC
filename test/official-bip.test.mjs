/* Confronto com as especificações oficiais do Bitcoin (bitcoin/bips).

   O arquivo test/vectors/official-bip.json guarda valores transcritos à mão
   dos BIPs. Este teste NÃO calcula vetor e NÃO importa terceiro: roda o
   código de uso — src/btc-core.js — contra o que a especificação publica.

   Por que ele existe separado de core-oracle.test.mjs: aquele compara com
   noble/curves e bitcoinjs-lib, que são oráculos de terceiro. Este compara com
   o BIP. Se as duas coisas discordarem, quem está errado é o código, e este
   teste é o que decide.

   O que cobre: BIP39 (seed e master, inclusive NFKD com acento e passphrase),
   BIP32 (xprv/xpub nas versões zpub/ypub/uprv), BIP49 (testnet), BIP84 e
   BIP86 (conta, endereços de recebimento e de troco, internal key, output key
   e scriptPubKey do Taproot) e o conjunto fixo de contas do projeto.

   O que NÃO cobre: BIP44 — o BIP44 não publica vetor de teste. A conta
   m/44'/0'/0' é coberta por scripts/check-core-concordance.mjs, que confere
   com bitcoin-cli deriveaddresses.

   node test/official-bip.test.mjs */
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import BTC from '../src/btc-core.js';

const root = path.join(path.dirname(fileURLToPath(import.meta.url)), '..');
const V = JSON.parse(fs.readFileSync(path.join(root, 'test/vectors/official-bip.json'), 'utf8'));

const CORES = [
  ['src/btc-core.js', BTC]
];

const hex = (b) => Buffer.from(b).toString('hex');
const ver = (h) => parseInt(h, 16);
const bytes = (h) => new Uint8Array(Buffer.from(h, 'hex'));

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

/* Deriva a conta do caso e devolve o nó e a raiz, que é o que os BIPs listam. */
async function raizEconta(K, caso) {
  const seed = await K.bip39Seed(caso.mnemonic, caso.passphrase);
  const master = await K.masterFromSeed(seed);
  const node = await K.derivePath(master, caso.path);
  return { master, node };
}
async function filho(K, master, caminho) {
  const node = await K.derivePath(master, caminho);
  return { node, ponto: K.pointFromD(node.d) };
}
/* O JSON tem de ter as quatro contas e as três premissas do BIP39. */
assert.deepEqual(V.contas.map((c) => c.id), ['bip86', 'bip84', 'bip49', 'bip44'],
  'official-bip.json lista as quatro contas na ordem do projeto');
assert.equal(V.bip39.length, 3, 'official-bip.json tem os três casos do BIP39');
assert.ok(V.fonte.transcricao && V.fonte.bip84 && V.fonte.bip86 && V.fonte.bip49,
  'official-bip.json registra a fonte de cada seção');
assert.deepEqual(
  fs.readFileSync(path.join(root, 'cofre-btc/tests/data/official-bip.json')),
  fs.readFileSync(path.join(root, 'test/vectors/official-bip.json')),
  'a cópia dos vetores dentro do crate é a mesma de test/vectors/official-bip.json');

/* ---------------------------------------- conjunto fixo de contas do projeto */
/* O projeto não aceita caminho arbitrário: ele deriva exatamente estas quatro
   contas. Se o caminho ou o byte de versão sair do BIP, esta é a falha. */
await confrontar('contas', (K) => {
  for (const esperado of V.contas) {
    const conta = K.HD_ACCOUNTS.find((c) => c.id === esperado.id);
    assert.ok(conta, 'HD_ACCOUNTS tem a conta ' + esperado.id);
    assert.equal(conta.path, esperado.path, 'caminho da conta ' + esperado.id);
    assert.equal(conta.kind, esperado.kind, 'tipo de endereço da conta ' + esperado.id);
    assert.equal(conta.xprv, ver(esperado.versaoXprv), 'versão xprv da conta ' + esperado.id);
    assert.equal(conta.xpub, ver(esperado.versaoXpub), 'versão xpub da conta ' + esperado.id);
  }
});
console.log('ok   as quatro contas do projeto seguem BIP86/84/49/44 (caminho, tipo e versão)');

/* --------------------------------------------------------------- BIP39 */
await confrontar('bip39', async (K) => {
  for (const caso of V.bip39) {
    const seed = await K.bip39Seed(caso.mnemonic, caso.passphrase);
    assert.equal(hex(seed), caso.seed, 'seed BIP39 (' + caso.origem + ')');
    const master = await K.masterFromSeed(seed);
    assert.equal(K.extendedKey(0x0488ade4, master, true), caso.xprv,
      'xprv mestre do BIP39 (' + caso.origem + ')');
  }
});
console.log('ok   BIP39: seed e chave mestre contra os vetores citados pelo BIP 39');

/* --------------------------------------------------------------- BIP84 */
await confrontar('bip84', async (K) => {
  const caso = V.bip84;
  const { master, node } = await raizEconta(K, caso);
  const pontoRaiz = K.pointFromD(master.d);
  assert.equal(K.extendedKey(ver(caso.versaoXprv), master, true), caso.raizXprv, 'zprv mestre');
  assert.equal(K.extendedKey(ver(caso.versaoXpub), master, false, K.pubCompressed(pontoRaiz)),
    caso.raizXpub, 'zpub mestre');
  const ponto = K.pointFromD(node.d);
  assert.equal(K.extendedKey(ver(caso.versaoXprv), node, true), caso.contaXprv, 'zprv da conta');
  assert.equal(K.extendedKey(ver(caso.versaoXpub), node, false, K.pubCompressed(ponto)),
    caso.contaXpub, 'zpub da conta');
  for (const alvo of caso.enderecos) {
    const { ponto: p } = await filho(K, master, caso.path + '/' + alvo.caminho.slice(2));
    assert.equal(hex(K.pubCompressed(p)), alvo.pub, 'pubkey ' + alvo.caminho);
    assert.equal(K.addressFor(caso.kind, p), alvo.endereco, 'endereço ' + alvo.caminho);
  }
});
console.log('ok   BIP84: zprv/zpub da conta e os três endereços de bc1q');

/* --------------------------------------------------------------- BIP86 */
await confrontar('bip86', async (K) => {
  const caso = V.bip86;
  const { master, node } = await raizEconta(K, caso);
  const pontoRaiz = K.pointFromD(master.d);
  assert.equal(K.extendedKey(ver(caso.versaoXprv), master, true), caso.raizXprv, 'xprv mestre');
  assert.equal(K.extendedKey(ver(caso.versaoXpub), master, false, K.pubCompressed(pontoRaiz)),
    caso.raizXpub, 'xpub mestre');
  const ponto = K.pointFromD(node.d);
  assert.equal(K.extendedKey(ver(caso.versaoXprv), node, true), caso.contaXprv, 'xprv da conta');
  assert.equal(K.extendedKey(ver(caso.versaoXpub), node, false, K.pubCompressed(ponto)),
    caso.contaXpub, 'xpub da conta');
  for (const alvo of caso.enderecos) {
    const { node: n, ponto: p } = await filho(K, master, caso.path + '/' + alvo.caminho.slice(2));
    const xonly = hex(K.pad32(p.x));
    assert.equal(xonly, alvo.internalKey, 'internal key ' + alvo.caminho);
    assert.equal(hex(K.taprootOutputKey(bytes(alvo.internalKey))), alvo.outputKey,
      'output key ' + alvo.caminho);
    assert.equal('5120' + alvo.outputKey, alvo.scriptPubKey, 'scriptPubKey ' + alvo.caminho);
    assert.equal(K.addressFor(caso.kind, p), alvo.endereco, 'endereço ' + alvo.caminho);
    if (alvo.xprv) {
      assert.equal(K.extendedKey(ver(caso.versaoXprv), n, true), alvo.xprv, 'xprv ' + alvo.caminho);
      assert.equal(K.extendedKey(ver(caso.versaoXpub), n, false, K.pubCompressed(p)),
        alvo.xpub, 'xpub ' + alvo.caminho);
    }
  }
});
console.log('ok   BIP86: conta, tweak Taproot e os três endereços de bc1p');

/* --------------------------------------------------------------- BIP49 */
/* O único vetor publicado é de testnet, e o projeto não deriva endereço de
   testnet: o caminho aqui é montar o endereço peça por peça, com o prefixo
   0xc4 do próprio vetor. Isso confere hash160, script de resgate e
   base58check sem pedir ao código um formato que ele não emite. */
await confrontar('bip49', async (K) => {
  const caso = V.bip49;
  const { master, node } = await raizEconta(K, caso);
  assert.equal(K.extendedKey(ver(caso.versaoXprv), master, true), caso.raizXprv, 'uprv mestre');
  const ponto = K.pointFromD(node.d);
  assert.equal(K.extendedKey(ver(caso.versaoXprv), node, true), caso.contaXprv, 'uprv da conta');
  assert.equal(K.extendedKey(ver(caso.versaoXpub), node, false, K.pubCompressed(ponto)),
    caso.contaXpub, 'upub da conta');

  const { ponto: p } = await filho(K, master, caso.path + '/' + caso.caminhoFilho.slice(2));
  const pub = K.pubCompressed(p);
  assert.equal(hex(pub), caso.pub, 'pubkey ' + caso.caminhoFilho);
  assert.equal(hex(K.hash160(pub)), caso.keyhash, 'keyhash ' + caso.caminhoFilho);

  /* scriptSig = <0 <keyhash>>; o P2SH gasta hash160 desse script. */
  const redeem = K.concatBytes(new Uint8Array([0x00, 0x14]), K.hash160(pub));
  assert.equal(hex(redeem), caso.redeemScript, 'script de resgate ' + caso.caminhoFilho);
  const hashDoRedeem = K.hash160(redeem);
  assert.equal(hex(hashDoRedeem), caso.hashDoRedeem, 'hash160 do script de resgate');
  const endereco = K.base58check(K.concatBytes(bytes(caso.prefixoP2sh), hashDoRedeem));
  assert.equal(endereco, caso.endereco, 'endereço P2SH (prefixo 0xc4, testnet)');
});
console.log('ok   BIP49: uprv/upub da conta e o endereço P2SH do vetor de testnet');
