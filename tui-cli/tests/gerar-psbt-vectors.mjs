/* Gera tests/psbt-vectors.json para o teste de paridade do TUI.

   Os PSBTs são montados pelo núcleo do projeto (`src/btc-core.js`) e a
   análise/assinatura esperada vem do núcleo embutido em `public/cofre-btc.html`
   — o mesmo que o Cofre usa. O `aux` do Schnorr entra zerado, para a
   assinatura Taproot ser comparável; o TUI usa `getrandom` no uso real.

   node tui-cli/tests/gerar-psbt-vectors.mjs

   O arquivo é versionado; regenere quando as regras do Cofre mudarem e rode
   `cargo test --locked` em `tui-cli/`. */
import { writeFileSync } from 'node:fs';
import BTC from '../../src/btc-core.js';
import { loadCofreCore } from '../../test/cofre-core-fixture.mjs';

const C = loadCofreCore();
const hex = (b) => Buffer.from(b).toString('hex');
const bits = '1' + '0'.repeat(255);
const hd = await BTC.deriveHD(bits);
const zeros = new Uint8Array(32);
const externo = BTC.scriptForKind('p2wpkh', BTC.pointFromD(99n));

const kinds = [
  { kind: 'p2pkh', path: "m/44'/0'/0'", leaf: "m/44'/0'/0'/0/0" },
  { kind: 'p2sh-p2wpkh', path: "m/49'/0'/0'", leaf: "m/49'/0'/0'/0/0" },
  { kind: 'p2wpkh', path: "m/84'/0'/0'", leaf: "m/84'/0'/0'/0/0" },
  { kind: 'p2tr', path: "m/86'/0'/0'", leaf: "m/86'/0'/0'/0/0" }
];

async function contaDoCaso(c) {
  const leaf = await BTC.derivePath(hd.master, c.leaf);
  const Q = BTC.pointFromD(leaf.d);
  const pub = BTC.pubCompressed(Q);
  const script = BTC.scriptForKind(c.kind, Q);
  const account = await BTC.derivePath(hd.master, c.path);
  const fingerprint = hex(BTC.hash160(BTC.pubCompressed(BTC.pointFromD(account.d)))).slice(0, 8);
  const prev = {
    version: 2,
    inputs: [{ txid: '00'.repeat(32), vout: 0, scriptSig: new Uint8Array(0), sequence: 0xffffffff }],
    outputs: [{ value: 100000n, script }],
    witnesses: [], locktime: 0, segwit: false
  };
  const rawTx = BTC.writeTx(prev, false);
  return { leaf, pub, script, fingerprint, prevTxid: BTC.txidOf(prev), rawTx };
}

const casos = {};
const brutos = {};
for (const c of kinds) {
  const k = await contaDoCaso(c);
  const built = BTC.buildPsbt({
    inputs: [{ txid: k.prevTxid, vout: 0, value: 100000n, script: k.script, kind: c.kind, pub: k.pub, path: c.leaf, fingerprint: k.fingerprint, rawTx: k.rawTx }],
    outputs: [{ value: 90000n, script: externo }]
  });
  brutos[c.kind] = { built, k, c };
}

/* Mudança: saída própria na cadeia 1, índice 0. */
{
  const c = kinds[2];
  const k = await contaDoCaso(c);
  const change = await BTC.derivePath(hd.master, "m/84'/0'/0'/1/0");
  const cQ = BTC.pointFromD(change.d);
  const cpub = BTC.pubCompressed(cQ);
  const cscript = BTC.scriptForKind(c.kind, cQ);
  const prev = {
    version: 2,
    inputs: [{ txid: '00'.repeat(32), vout: 0, scriptSig: new Uint8Array(0), sequence: 0xfffffffd }],
    outputs: [{ value: 200000n, script: k.script }],
    witnesses: [], locktime: 0, segwit: false
  };
  const rawTx = BTC.writeTx(prev, false);
  const built = BTC.buildPsbt({
    inputs: [{ txid: BTC.txidOf(prev), vout: 0, value: 200000n, script: k.script, kind: c.kind, pub: k.pub, path: c.leaf, fingerprint: k.fingerprint, rawTx, sequence: 0xfffffffd }],
    outputs: [
      { value: 100000n, script: externo },
      { value: 90000n, script: cscript, origin: { pub: cpub, path: "m/84'/0'/0'/1/0", fingerprint: k.fingerprint } }
    ]
  });
  brutos.com_troco = { built, k, c };
}

for (const [nome, b] of Object.entries(brutos)) {
  const a = await C.analyzePsbt(b.built.bytes, hd);
  const s = await C.signPsbt(b.built.bytes, hd, zeros);
  casos[nome] = {
    psbt: Buffer.from(b.built.bytes).toString('base64'),
    analise: {
      fee: a.fee.toString(), vsize: a.vsize, txid: a.txid,
      txidEstimado: a.txidEstimated, jaAssinado: a.alreadySigned,
      entradas: a.inputs.map(x => ({ tipo: x.kind, path: x.path, valor: x.value.toString(), endereco: x.address })),
      saidas: a.outputs.map(x => ({ proprio: x.own, endereco: x.address, valor: x.value.toString(), path: x.path }))
    },
    assinado: { psbtBase64: s.psbtBase64, txHex: s.txHex, txid: s.txid, vsize: s.vsize, fee: s.fee.toString() }
  };
}

const recusas = {};
const p2w = brutos.p2wpkh;
const p2wMap = BTC.parsePsbt(p2w.built.bytes).inputs[0];
const p2wScript = p2wMap.find(e => e.key[0] === 1).value.slice(9);
const p2wRaw = p2wMap.find(e => e.key[0] === 0).value;
const base = {
  txid: p2w.built.tx.inputs[0].txid, vout: 0, value: 100000n, script: p2wScript,
  kind: 'p2wpkh', pub: p2w.k.pub, path: p2w.c.leaf, fingerprint: p2w.k.fingerprint, rawTx: p2wRaw
};

function reencode(psbt) { return Buffer.from(BTC.writePsbt(psbt)).toString('base64'); }
function addField(psbt, map, type, value) {
  map.push({ key: new Uint8Array([type]), value });
  map.sort((a, b) => Buffer.compare(Buffer.from(a.key), Buffer.from(b.key)));
}
function delField(psbt, map, type) {
  for (let i = map.length - 1; i >= 0; i--) if (map[i].key[0] === type) map.splice(i, 1);
}

{
  const built = BTC.buildPsbt({ inputs: [base], outputs: [{ value: 40000n, script: externo }, { value: 50000n, script: BTC.scriptForKind('p2wpkh', BTC.pointFromD(100n)) }] });
  recusas.dois_externos = Buffer.from(built.bytes).toString('base64');
}
{
  const built = BTC.buildPsbt({ inputs: [base], outputs: [{ value: 100000n, script: externo }] });
  recusas.taxa_zero = Buffer.from(built.bytes).toString('base64');
}
{
  const built = BTC.buildPsbt({ inputs: [base], outputs: [{ value: 0n, script: new Uint8Array([0x6a, 0x04, 1, 2, 3, 4]) }, { value: 90000n, script: externo }] });
  recusas.saida_nao_padrao = Buffer.from(built.bytes).toString('base64');
}
{
  const p2wsh = new Uint8Array(34); p2wsh[0] = 0x00; p2wsh[1] = 0x20;
  const built = BTC.buildPsbt({ inputs: [{ txid: base.txid, vout: 0, value: 100000n, script: p2wsh, kind: 'p2wsh', pub: base.pub, path: base.path, fingerprint: base.fingerprint }], outputs: [{ value: 90000n, script: externo }] });
  recusas.p2wsh = Buffer.from(built.bytes).toString('base64');
}
{
  const built = BTC.buildPsbt({ inputs: [{ ...base, rawTx: undefined }], outputs: [{ value: 90000n, script: externo }] });
  recusas.sem_nwu = Buffer.from(built.bytes).toString('base64');
}
{
  const p = BTC.parsePsbt(brutos.p2wpkh.built.bytes); delField(p, p.inputs[0], 0x06); recusas.sem_origem = reencode(p);
}
{
  const p = BTC.parsePsbt(brutos.p2wpkh.built.bytes); addField(p, p.inputs[0], 0x11, new Uint8Array([0, 0, 0, 0])); recusas.timelock = reencode(p);
}
{
  const p = BTC.parsePsbt(brutos.p2wpkh.built.bytes); addField(p, p.inputs[0], 0x05, new Uint8Array([0x51])); recusas.witness_script = reencode(p);
}
{
  const p = BTC.parsePsbt(brutos.p2tr.built.bytes); addField(p, p.inputs[0], 0x03, new Uint8Array([1, 0, 0, 0])); recusas.sighash_tr = reencode(p);
}
{
  const p = BTC.parsePsbt(brutos.p2wpkh.built.bytes); addField(p, p.inputs[0], 0x03, new Uint8Array([2, 0, 0, 0])); recusas.sighash_ecdsa = reencode(p);
}
{
  const p = BTC.parsePsbt(brutos.p2wpkh.built.bytes);
  const nwu = p.inputs[0].find(e => e.key[0] === 0);
  nwu.value = new Uint8Array(nwu.value);
  nwu.value[nwu.value.length - 1] ^= 1;
  recusas.prevout_errado = reencode(p);
}
{
  const p = BTC.parsePsbt(brutos.p2pkh.built.bytes);
  const wu = p.inputs[0].find(e => e.key[0] === 1);
  wu.value = new Uint8Array(wu.value);
  wu.value[0] ^= 1;
  recusas.utxos_diferentes = reencode(p);
}
recusas.ja_assinado = casos.p2wpkh.assinado.psbtBase64;

for (const [nome, base64] of Object.entries(recusas)) {
  try {
    const a = await C.analyzePsbt(BTC.psbtParseInput(base64), hd);
    recusas[nome] = { psbt: base64, erro: null, jaAssinado: a.alreadySigned };
  } catch (e) {
    recusas[nome] = { psbt: base64, erro: e.message };
  }
}

const saida = {
  mnemonic: hd.mnemonic,
  fingerprint: hd.fingerprint,
  passphrase: '',
  casos,
  recusas
};
writeFileSync(new URL('./psbt-vectors.json', import.meta.url), JSON.stringify(saida, null, 2) + '\n');
console.log('casos:', Object.keys(casos).join(', '));
console.log('recusas:', Object.fromEntries(Object.entries(recusas).map(([k, v]) => [k, v.erro])));
