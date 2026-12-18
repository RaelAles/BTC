#!/usr/bin/env node
/* Gera os vetores de referência em test/vectors/oracle-core.json e na cópia
   versionada dentro do crate (cofre-btc/tests/data/oracle-core.json).

   Este é o ÚNICO arquivo do repositório que importa biblioteca de terceiro no
   caminho de teste, e ele NÃO roda no `npm test`: roda à mão, offline, quando
   alguém quiser acrescentar casos. O teste que consome o JSON
   (test/core-oracle.test.mjs) importa só `node:` e o próprio projeto, então o
   `npm test` continua sem node_modules e o job de CI não executa código de
   terceiro.

   As bibliotecas aqui são oráculo, não implementação: elas não entram em
   public/ nem em src/. Cada seção usa a linhagem mais adequada — noble/curves
   para a curva (ECDSA, Schnorr, Taproot e BIP32 via @scure/bip32) e
   bitcoinjs-lib para serialização/endereço/sighash/PSBT — e o gerador ancora
   a referência em vetores oficiais conhecidos (BIP340 vetor 0, BIP86 e BIP32
   vetores 1 e 2) e aborta se a própria referência estiver errada.

   Uso:
     npm run oracle:vetores           # grava o JSON
     npm run oracle:vetores -- --check  # falha se o JSON estiver desatualizado */
import { createHash, pbkdf2Sync } from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { secp256k1, schnorr } from '@noble/curves/secp256k1.js';
import { HDKey } from '@scure/bip32';
import * as bitcoin from 'bitcoinjs-lib';

const root = path.join(path.dirname(fileURLToPath(import.meta.url)), '..');
const outFiles = [
  path.join(root, 'test/vectors/oracle-core.json'),
  path.join(root, 'cofre-btc/tests/data/oracle-core.json')
];
const Point = secp256k1.Point;
const N = Point.CURVE().n;

/* --------------------------------------------------------------- bytes */
const hex = (b) => Buffer.from(b).toString('hex');
const bytes = (h) => Uint8Array.from(Buffer.from(h, 'hex'));
const pad32 = (v) => bytes(v.toString(16).padStart(64, '0'));
const sha256 = (b) => createHash('sha256').update(b).digest();

/* PRNG determinístico (xorshift32): as entradas ficam presas no arquivo, e
   quem regenerar chega exatamente nos mesmos casos. Nada de Math.random. */
function rng(seed) {
  let s = (seed >>> 0) || 1;
  return () => {
    s ^= (s << 13) >>> 0; s >>>= 0;
    s ^= s >>> 17;
    s ^= (s << 5) >>> 0; s >>>= 0;
    return s;
  };
}
function randBytes(seed, len) {
  const next = rng(seed);
  const out = Buffer.alloc(len);
  for (let i = 0; i < len; i += 1) out[i] = next() & 0xff;
  return out;
}
function randScalar(seed) {
  let d = BigInt('0x' + hex(randBytes(seed, 32))) % (N - 1n) + 1n;
  return d;
}
function scalarBytes(d) {
  return pad32(d);
}
const pointFromPrivate = (d) => Point.BASE.multiply(typeof d === 'bigint' ? d : Point.Fn.fromBytes(d));

/* --------------------------------------------------- taproot (BIP341) */
const tagged = (tag, data) => {
  const t = sha256(Buffer.from(tag, 'utf8'));
  return sha256(Buffer.concat([t, t, Buffer.from(data)]));
};
const tweakOf = (xonly, merkleRoot) =>
  BigInt('0x' + hex(tagged('TapTweak', Buffer.concat([Buffer.from(xonly), Buffer.from(merkleRoot || [])]))));

/* Saída key-path com noble fazendo a aritmética e o node:crypto fazendo o
   hash — duas peças independentes do núcleo do projeto (BigInt + SHA-256
   escritos à mão). */
function taprootOutput(xonly, merkleRoot) {
  const t = tweakOf(xonly, merkleRoot);
  const P = Point.fromHex('02' + hex(xonly));
  const Q = P.add(Point.BASE.multiply(t)).toAffine();
  return pad32(Q.x);
}
function tweakPrivate(d, merkleRoot) {
  const pub = pointFromPrivate(d).toAffine();
  const xonly = pad32(pub.x);
  const base = (pub.y & 1n) ? N - d : d;
  const out = (base + tweakOf(xonly, merkleRoot)) % N;
  /* A chave privada ajustada tem de gerar a chave de saída: é o que impede o
     JSON de congelar duas metades que não fecham. */
  const esperado = taprootOutput(xonly, merkleRoot);
  const obtido = pad32(pointFromPrivate(out).toAffine().x);
  if (hex(esperado) !== hex(obtido)) throw new Error('tweak taproot inconsistente');
  return { d: out, xonly, out: esperado };
}

/* ------------------------------------------- autoconferência da referência */
{
  /* BIP340, vetor 0: se isto quebrar, a referência não serve de oráculo. */
  const sig = schnorr.sign(new Uint8Array(32), scalarBytes(3n), new Uint8Array(32));
  const esperado = 'e907831f80848d1069a5371b402410364bdf1c5f8307b0084c55f1ce2dca821525f66a4a85ea8b71e482a74f382d2ce5ebeee8fdb2172f477df4900d310536c0';
  if (hex(sig) !== esperado) throw new Error('BIP340 vetor 0 não bate: referência inválida');

  /* BIP86: mnemônica de teste oficial, conta 0, recepção 0. */
  const mnemonic = 'abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about';
  const seed = pbkdf2Sync(Buffer.from(mnemonic, 'utf8'), Buffer.from('mnemonic', 'utf8'), 2048, 64, 'sha512');
  const leaf = HDKey.fromMasterSeed(seed).derive("m/86'/0'/0'/0/0");
  const xonly = leaf.publicKey.subarray(1);
  const address = bitcoin.address.toBech32(taprootOutput(xonly), 1, 'bc');
  if (address !== 'bc1p5cyxnuxmeuwuvkwfem96lqzszd02n6xdcjrs20cac6yqjjwudpxqkedrcr') {
    throw new Error('BIP86 não bate: referência inválida (' + address + ')');
  }
}

/* -------------------------------------------------------------- BIP32 */
const SEEDS = [
  '000102030405060708090a0b0c0d0e0f',
  'fffcf9f6f3f0edeae7e4e1dedbd8d5d2cfccc9c6c3c0bdbab7b4b1aeaba8a5a29f9c999693908d8a8784817e7b7875726f6c696663605d5a5754514e4b484542',
  hex(randBytes(0x5eed, 32))
];
const PATHS = ['m', "m/0'", "m/0'/1/2'", "m/44'/0'/0'/0/0", "m/84'/0'/0'/0/7", "m/86'/0'/0'/0/3", "m/49'/0'/0'/0/1"];
const bip32 = [];
for (const seed of SEEDS) {
  const master = HDKey.fromMasterSeed(bytes(seed));
  for (const p of PATHS) {
    const node = master.derive(p);
    bip32.push({
      seed,
      path: p,
      xprv: node.privateExtendedKey,
      xpub: node.publicExtendedKey,
      fingerprint: node.fingerprint.toString(16).padStart(8, '0')
    });
  }
}

/* BIP32, vetores oficiais 1 e 2 (path `m`): se a referência regredir, o
   gerador aborta em vez de gravar um JSON novo com o mesmo erro. */
for (const [seed, xprv, xpub] of [
  [SEEDS[0],
    'xprv9s21ZrQH143K3QTDL4LXw2F7HEK3wJUD2nW2nRk4stbPy6cq3jPPqjiChkVvvNKmPGJxWUtg6LnF5kejMRNNU3TGtRBeJgk33yuGBxrMPHi',
    'xpub661MyMwAqRbcFtXgS5sYJABqqG9YLmC4Q1Rdap9gSE8NqtwybGhePY2gZ29ESFjqJoCu1Rupje8YtGqsefD265TMg7usUDFdp6W1EGMcet8'],
  [SEEDS[1],
    'xprv9s21ZrQH143K31xYSDQpPDxsXRTUcvj2iNHm5NUtrGiGG5e2DtALGdso3pGz6ssrdK4PFmM8NSpSBHNqPqm55Qn3LqFtT2emdEXVYsCzC2U',
    'xpub661MyMwAqRbcFW31YEwpkMuc5THy2PSt5bDMsktWQcFF8syAmRUapSCGu8ED9W6oDMSgv6Zz8idoc4a6mr8BDzTJY47LJhkJ8UB7WEGuduB']
]) {
  const caso = bip32.find((c) => c.seed === seed && c.path === 'm');
  if (!caso || caso.xprv !== xprv || caso.xpub !== xpub) {
    throw new Error('BIP32 oficial não bate: referência inválida');
  }
}

/* --------------------------------------------------------- BIP39 (PBKDF2) */
const bip39 = [
  ['abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about', ''],
  ['abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about', 'TREZOR'],
  ['あいこくしん あいこくしん あいこくしん あいこくしん あいこくしん あいこくしん あいこくしん あいこくしん あいこくしん あいこくしん あいこくしん あおぞら', '㍍ガバヴァぱばぐゞちぢ十人十色']
].map(([mnemonic, passphrase]) => ({
  mnemonic,
  passphrase,
  seed: hex(pbkdf2Sync(
    Buffer.from(mnemonic.normalize('NFKD'), 'utf8'),
    Buffer.from(('mnemonic' + passphrase).normalize('NFKD'), 'utf8'),
    2048, 64, 'sha512'
  ))
}));

/* -------------------------------------------------------------- ECDSA */
const DIGESTS = [
  hex(new Uint8Array(32)),
  hex(new Uint8Array(32).fill(0xff)),
  hex(randBytes(0xd1, 32)),
  hex(randBytes(0xd2, 32)),
  hex(sha256(Buffer.from('monitor-btc', 'utf8')))
];
const ecdsa = [];
for (let i = 0; i < DIGESTS.length; i += 1) {
  const d = i === 0 ? 1n : randScalar(0xe0 + i);
  const digest = DIGESTS[i];
  const sigBytes = secp256k1.sign(bytes(digest), scalarBytes(d), { prehash: false, format: 'recovered' });
  const sig = secp256k1.Signature.fromBytes(sigBytes, 'recovered');
  const pub = secp256k1.getPublicKey(scalarBytes(d), true);
  if (!secp256k1.verify(sig.toBytes('compact'), bytes(digest), pub, { prehash: false })) {
    throw new Error('referência ECDSA não verifica o próprio caso ' + i);
  }
  ecdsa.push({
    d: hex(scalarBytes(d)),
    digest,
    pub: hex(pub),
    pubUncompressed: hex(secp256k1.getPublicKey(scalarBytes(d), false)),
    r: hex(pad32(sig.r)),
    s: hex(pad32(sig.s)),
    der: hex(sig.toBytes('der')),
    /* r||s||recid, como o compacto de 65 bytes usado no projeto */
    compact: hex(Buffer.concat([Buffer.from(sig.toBytes('compact')), Buffer.from([sig.recovery])])),
    recid: sig.recovery
  });
}

/* ------------------------------------------------------------ Schnorr */
const schnorrCasos = [];
for (let i = 0; i < 4; i += 1) {
  const d = i === 0 ? 3n : randScalar(0xf0 + i);
  const msg = hex(i === 0 ? new Uint8Array(32) : randBytes(0xa0 + i, 32));
  const aux = hex(i === 0 ? new Uint8Array(32) : randBytes(0xb0 + i, 32));
  const sig = schnorr.sign(bytes(msg), scalarBytes(d), bytes(aux));
  const px = schnorr.getPublicKey(scalarBytes(d));
  if (!schnorr.verify(sig, bytes(msg), px)) throw new Error('referência Schnorr não verifica ' + i);
  schnorrCasos.push({ d: hex(scalarBytes(d)), msg, aux, px: hex(px), sig: hex(sig) });
}

/* ------------------------------------------------------------ Taproot */
const taproot = [];
for (let i = 0; i < 4; i += 1) {
  const d = randScalar(0xc0 + i);
  const pub = pointFromPrivate(scalarBytes(d)).toAffine();
  const xonly = hex(pad32(pub.x));
  /* Key path sem árvore: o caso com merkleRoot vive em `tweak` e é conferido
     por tweakPrivate, que também valida a chave de saída. */
  taproot.push({ xonly, merkleRoot: '', out: hex(taprootOutput(bytes(xonly))) });
}

const tweak = [];
for (let i = 0; i < 4; i += 1) {
  const d = randScalar(0x90 + i);
  const t = tweakPrivate(d, i === 1 ? bytes(randBytes(0x81, 32)) : new Uint8Array(0));
  tweak.push({
    d: hex(scalarBytes(d)),
    merkleRoot: i === 1 ? hex(randBytes(0x81, 32)) : '',
    outD: hex(scalarBytes(t.d)),
    outX: hex(t.out)
  });
}

/* ----------------------------------------------------------- Endereços */
const address = [];
for (let i = 0; i < 3; i += 1) {
  const d = randScalar(0x40 + i);
  const pubkey = Buffer.from(secp256k1.getPublicKey(scalarBytes(d), true));
  const xonly = pubkey.subarray(1);
  const p2pkh = bitcoin.payments.p2pkh({ pubkey });
  const p2wpkh = bitcoin.payments.p2wpkh({ pubkey });
  const p2sh = bitcoin.payments.p2sh({ redeem: p2wpkh });
  const trOut = taprootOutput(xonly);
  const tr = bitcoin.address.toBech32(trOut, 1, 'bc');
  /* payments.p2tr/toOutputScript exigem uma lib de curva (ecc), que este
     gerador não usa: o script do P2TR é OP_1 <32 bytes>, montado aqui. */
  const trScript = Buffer.concat([Buffer.from([0x51, 0x20]), Buffer.from(trOut)]);
  address.push({
    d: hex(scalarBytes(d)),
    pub: hex(pubkey),
    p2pkh: p2pkh.address,
    p2pkhScript: hex(p2pkh.output),
    p2sh: p2sh.address,
    p2shScript: hex(p2sh.output),
    p2wpkh: p2wpkh.address,
    p2wpkhScript: hex(p2wpkh.output),
    p2tr: tr,
    p2trScript: hex(trScript)
  });
}

/* ------------------------------------------------------- Transação/sighash */
const SCRIPT_A = bytes(address[0].p2pkhScript);
const SCRIPT_B = bytes(address[1].p2wpkhScript);
const SCRIPT_C = bytes(address[2].p2trScript);

function montarTx() {
  const tx = new bitcoin.Transaction();
  tx.version = 2;
  tx.locktime = 0;
  tx.addInput(Buffer.from('11'.repeat(32), 'hex'), 3, 0xfffffffd);
  tx.addInput(Buffer.from('22'.repeat(32), 'hex'), 7, 0xffffffff);
  tx.addOutput(Buffer.from(SCRIPT_A), 150000n);
  tx.addOutput(Buffer.from(SCRIPT_C), 90000n);
  tx.setWitness(1, [Buffer.from('30'.repeat(70), 'hex'), Buffer.from('02'.repeat(33), 'hex')]);
  return tx;
}
const txRef = montarTx();
const txHex = txRef.toHex();
const tx = bitcoin.Transaction.fromHex(txHex);

const PREVOUTS = [
  { script: hex(SCRIPT_A), value: 200000 },
  { script: hex(SCRIPT_B), value: 160000 }
];

const sighash = [
  {
    tipo: 'legacy',
    tx: txHex,
    index: 0,
    scriptCode: hex(SCRIPT_A),
    hashType: 1,
    out: hex(tx.hashForSignature(0, Buffer.from(SCRIPT_A), 1))
  },
  {
    tipo: 'v0',
    tx: txHex,
    index: 1,
    scriptCode: hex(SCRIPT_B),
    amount: PREVOUTS[1].value,
    hashType: 1,
    out: hex(tx.hashForWitnessV0(1, Buffer.from(SCRIPT_B), BigInt(PREVOUTS[1].value), 1))
  },
  {
    tipo: 'taproot',
    tx: txHex,
    index: 1,
    prevouts: PREVOUTS,
    hashType: 0,
    out: hex(tx.hashForWitnessV1(1, PREVOUTS.map((p) => Buffer.from(bytes(p.script))), PREVOUTS.map((p) => BigInt(p.value)), 0))
  },
  {
    tipo: 'taproot',
    tx: txHex,
    index: 0,
    prevouts: PREVOUTS,
    hashType: 1,
    out: hex(tx.hashForWitnessV1(0, PREVOUTS.map((p) => Buffer.from(bytes(p.script))), PREVOUTS.map((p) => BigInt(p.value)), 1))
  }
];

/* ---------------------------------------------------------------- PSBT */
const psbtRef = new bitcoin.Psbt({ network: bitcoin.networks.bitcoin });
psbtRef.addInput({
  hash: 'ab'.repeat(32),
  index: 2,
  sequence: 0xfffffffd,
  witnessUtxo: { script: Buffer.from(SCRIPT_B), value: 120000n }
});
psbtRef.addOutput({ script: Buffer.from(SCRIPT_C), value: 110000n });
psbtRef.addOutput({ script: Buffer.from(SCRIPT_A), value: 5000n });
const psbt = [{ base64: psbtRef.toBase64(), txid: psbtRef.__CACHE.__TX.getId(), inputs: 1, outputs: 2 }];

/* --------------------------------------------------------------- gravar */
const saida = {
  aviso: 'Gerado por scripts/gen-oracle-vectors.mjs; não edite à mão. As libs de terceiro são oráculo e só rodam nesse script.',
  geradoPor: {
    node: process.version,
    '@noble/curves': JSON.parse(fs.readFileSync(path.join(root, 'node_modules/@noble/curves/package.json'), 'utf8')).version,
    '@scure/bip32': JSON.parse(fs.readFileSync(path.join(root, 'node_modules/@scure/bip32/package.json'), 'utf8')).version,
    'bitcoinjs-lib': JSON.parse(fs.readFileSync(path.join(root, 'node_modules/bitcoinjs-lib/package.json'), 'utf8')).version
  },
  bip39,
  bip32,
  ecdsa,
  schnorr: schnorrCasos,
  taproot,
  tweak,
  address,
  tx: [{ hex: txHex, txid: tx.getId(), outputs: tx.outs.length, inputs: tx.ins.length }],
  sighash,
  psbt
};

const texto = JSON.stringify(saida, null, 2) + '\n';
/* A versão do Node é metadado: o --check compara os vetores e as versões das
   libs, não o patch do runtime que gerou os mesmos bytes. */
const semVersaoDoNode = (obj) => {
  const copia = { ...obj, geradoPor: { ...obj.geradoPor } };
  delete copia.geradoPor.node;
  return copia;
};
if (process.argv.includes('--check')) {
  for (const outFile of outFiles) {
    let atual = null;
    try {
      atual = JSON.parse(fs.readFileSync(outFile, 'utf8'));
    } catch {
      /* arquivo ausente ou inválido: o check abaixo acusa desatualizado */
    }
    const rel = path.relative(root, outFile);
    if (!atual ||
        JSON.stringify(semVersaoDoNode(atual)) !== JSON.stringify(semVersaoDoNode(saida))) {
      console.error(rel + ' está desatualizado; rode npm run oracle:vetores');
      process.exit(1);
    }
  }
  console.log('ok   vetores do oráculo em dia');
} else {
  for (const outFile of outFiles) {
    fs.mkdirSync(path.dirname(outFile), { recursive: true });
    fs.writeFileSync(outFile, texto);
    const rel = path.relative(root, outFile);
    console.log('ok   ' + rel + ' gravado (' + (texto.length / 1024).toFixed(1) + ' KiB)');
  }
}
