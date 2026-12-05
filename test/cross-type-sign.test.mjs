/* Gasto de UTXO num formato de endereço diferente do BIP da xpub colada.

   O monitor deriva da conta importada e grava a origem no PSBT. Para
   zpub/ypub o caminho da conta é conhecido pela versão; para xpub simples
   (BIP44 e BIP86 usam a mesma versão) o prefixo pode vir do tipo da linha e
   o Cofre resolve a conta pela impressão digital. Em todos os casos a chave
   e o script continuam sendo conferidos. O teste fecha o ciclo
   monitor → Cofre → monitor, sem rede.

   node test/cross-type-sign.test.mjs */
import assert from 'node:assert/strict';
import { readFileSync, writeFileSync, mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { createRequire } from 'node:module';
import { deriveAddress, parseXpub } from '../src/derivation.js';
import { scripthash, openElectrum, setConnectOverride } from '../src/electrum.js';
import { WalletScanner } from '../src/wallet-sync.js';
import { broadcastSignedPsbt } from '../src/broadcast.js';
import BTC from '../src/btc-core.js';
import { startFakeElectrum, nodeConnect } from './fake-electrum.mjs';
import { makeTx } from './tx-fixture.mjs';
import { embeddedCore } from '../scripts/sync-cofre-core.mjs';

setConnectOverride(nodeConnect);

/* Núcleo do Cofre, extraído do HTML como nos testes do cofre. */
const html = readFileSync(new URL('../public/cofre-btc.html', import.meta.url), 'utf8');
const dir = mkdtempSync(join(tmpdir(), 'cofre-cross-'));
const coreFile = join(dir, 'core.cjs');
writeFileSync(coreFile, embeddedCore(html));
const C = createRequire(import.meta.url)(coreFile);

const bits = '1' + '0'.repeat(255);
const hd = await BTC.deriveHD(bits);
const ehd = await C.deriveHD(bits);
const zeros = new Uint8Array(32);
const destination = BTC.derive('10' + '0'.repeat(254)).addresses.p2wpkh;
const externalScript = BTC.scriptFromAddress(destination);

async function spendFrom(xpub, type, truePath) {
  const account = parseXpub(xpub);
  const receive = await deriveAddress(type, account, 0, 0);
  const funding = makeTx([{ txid: 'a1'.repeat(32), vout: 0 }],
    [{ value: 100000, script: receive.script }]);
  const fake = await startFakeElectrum({
    histories: { [scripthash(receive.script)]: [{ height: 800000, tx_hash: funding.txid }] },
    txs: { [funding.txid]: funding.raw }
  });
  const client = await openElectrum({
    servers: [{ host: '127.0.0.1', port: fake.port, secure: false }],
    timeoutMs: 5000
  });
  const scanner = await new WalletScanner({ xpub, account, client, gap: 2 }).init();
  await scanner.fullSync();

  const payload = await scanner.payload();
  assert.equal(payload.balance.total, 100000, type + ': o UTXO entra no saldo');

  const prepared = await scanner.prepare({
    address: destination, amountSats: 50000, feeRate: 10
  });
  const psbt = BTC.psbtParseInput(prepared.psbt);

  /* O Cofre analisa com o caminho resolvido (o real), não com o rótulo. */
  const review = await C.analyzePsbt(psbt, ehd);
  assert.equal(review.inputs[0].path, truePath + '/0/0',
    type + ': caminho real da chave no PSBT');
  assert.ok(review.outputs.some(o => o.own === 'troco'),
    type + ': o troco é reconhecido');

  const signed = await C.signPsbt(psbt, ehd, zeros);
  const byCore = await BTC.signPsbt(psbt, hd, zeros);
  assert.equal(signed.txHex, byCore.txHex, type + ': Cofre e núcleo assinam igual');

  const broadcast = await broadcastSignedPsbt({
    client, scanner, psbtText: signed.psbtBase64
  });
  assert.equal(broadcast.txid, signed.txid, type + ': o monitor transmite');
  assert.equal(fake.broadcasts.length, 1, type + ': uma transmissão');

  await fake.close();
  return payload;
}

/* zpub (BIP84): a origem verdadeira é m/84' nos quatro formatos. */
for (const type of ['bip84', 'bip86', 'bip49', 'bip44']) {
  const payload = await spendFrom(hd.accounts.bip84.xpub, type, "m/84'/0'/0'");
  for (const row of payload.types) {
    assert.ok(row.path.startsWith("m/84'/0'/0'/0/"),
      type + ': o monitor grava o caminho da conta em ' + row.type);
  }
}

/* xpub simples: BIP44 e BIP86 usam a mesma versão. O prefixo do monitor pode
   vir do tipo da linha; o Cofre resolve a conta pela impressão digital. */
{
  const payload = await spendFrom(hd.accounts.bip86.xpub, 'bip44', "m/86'/0'/0'");
  assert.equal(payload.types.find(t => t.type === 'bip44').path, "m/44'/0'/0'/0/1",
    'xpub simples grava o caminho do tipo da linha');
}
for (const type of ['bip84', 'bip49']) {
  await spendFrom(hd.accounts.bip86.xpub, type, "m/86'/0'/0'");
}
await spendFrom(hd.accounts.bip44.xpub, 'bip86', "m/44'/0'/0'");

/* Conta 1' (zpub): o caminho real leva o índice da conta, não 0'. */
{
  const node = await BTC.derivePath(hd.master, "m/84'/0'/1'");
  const zpub1 = BTC.extendedKey(0x04b24746, node, false);
  const payload = await spendFrom(zpub1, 'bip84', "m/84'/0'/1'");
  for (const row of payload.types.filter(t => t.type === 'bip84')) {
    assert.ok(row.path.startsWith("m/84'/0'/1'/0/"),
      "conta 1' grava o índice real no caminho: " + row.path);
  }
}

/* PSBT de coordenador externo: a impressão digital é a da RAIZ. O prefixo
   declarado pode estar errado; a conta é resolvida pelo par cadeia/índice e
   a chave e o script continuam decidindo. */
{
  const account = parseXpub(hd.accounts.bip86.xpub);
  const leaf = await deriveAddress('bip86', account, 0, 0);
  const prev = {
    version: 2,
    inputs: [{ txid: '00'.repeat(32), vout: 0, scriptSig: new Uint8Array(0), sequence: 0xffffffff }],
    outputs: [{ value: 100000n, script: leaf.script }], witnesses: [], locktime: 0, segwit: false
  };
  const rawTx = BTC.writeTx(prev, false);
  const built = BTC.buildPsbt({
    inputs: [{
      txid: BTC.txidOf(prev), vout: 0, value: 100000n, script: leaf.script,
      kind: 'p2tr', pub: leaf.pub, path: "m/44'/0'/0'/0/0",
      fingerprint: ehd.fingerprint, rawTx
    }],
    outputs: [{ value: 99000n, script: externalScript }]
  });
  const review = await C.analyzePsbt(built.bytes, ehd);
  assert.equal(review.inputs[0].path, "m/86'/0'/0'/0/0",
    'impressão digital da raiz resolve a conta pelo par cadeia/índice');
  const signed = await C.signPsbt(built.bytes, ehd, zeros);
  const byCore = await BTC.signPsbt(built.bytes, hd, zeros);
  assert.equal(signed.txHex, byCore.txHex, 'raiz: Cofre e núcleo assinam igual');
}

/* Monta um PSBT de uma entrada com a origem BIP32 declarada à mão. */
function psbtWithOrigin({ kind, script, pub, path, fingerprint }) {
  const prev = {
    version: 2,
    inputs: [{ txid: '00'.repeat(32), vout: 0, scriptSig: new Uint8Array(0), sequence: 0xffffffff }],
    outputs: [{ value: 100000n, script }], witnesses: [], locktime: 0, segwit: false
  };
  const rawTx = BTC.writeTx(prev, false);
  return BTC.buildPsbt({
    inputs: [{
      txid: BTC.txidOf(prev), vout: 0, value: 100000n, script, kind,
      pub, path, fingerprint, rawTx
    }],
    outputs: [{ value: 99000n, script: externalScript }]
  }).bytes;
}

/* Resolver a conta pela impressão digital não assina chave estranha: a
   pubkey do PSBT continua tendo de ser a derivada do caminho. */
{
  const Q = BTC.pointFromD(21n);
  const script = BTC.scriptForKind('p2wpkh', Q);
  const fp = BTC.bytesToHex(BTC.hash160(parseXpub(hd.accounts.bip84.xpub).pub)).slice(0, 8);
  const built = psbtWithOrigin({
    kind: 'p2wpkh', script, pub: BTC.pubCompressed(Q),
    path: "m/44'/0'/0'/0/0", fingerprint: fp
  });
  await assert.rejects(C.signPsbt(built, ehd, zeros), /origem|pertence/,
    'impressão digital não assina chave estranha');
}

/* Prefixo igual ao da conta e chave estranha: o caminho completo é derivado,
   mas a pubkey não é a dele; recusa. */
{
  const Q = BTC.pointFromD(22n);
  const script = BTC.scriptForKind('p2wpkh', Q);
  const fp = BTC.bytesToHex(BTC.hash160(parseXpub(hd.accounts.bip84.xpub).pub)).slice(0, 8);
  const built = psbtWithOrigin({
    kind: 'p2wpkh', script, pub: BTC.pubCompressed(Q),
    path: "m/84'/0'/0'/0/0", fingerprint: fp
  });
  await assert.rejects(C.signPsbt(built, ehd, zeros), /origem|pertence/,
    'prefixo da conta com chave estranha não assina');
}

/* Impressão digital alheia com script e chave da carteira: sem conta
   resolvida não há candidato; recusa. */
{
  const account = parseXpub(hd.accounts.bip84.xpub);
  const leaf = await deriveAddress('bip84', account, 0, 0);
  const built = psbtWithOrigin({
    kind: 'p2wpkh', script: leaf.script, pub: leaf.pub,
    path: "m/84'/0'/0'/0/0", fingerprint: 'deadbeef'
  });
  await assert.rejects(C.signPsbt(built, ehd, zeros), /origem|pertence/,
    'impressão digital alheia não assina script da carteira');
}

rmSync(dir, { recursive: true, force: true });
console.log('ok   UTXO de formato diferente do BIP da xpub: monitor monta, Cofre assina e monitor transmite');
