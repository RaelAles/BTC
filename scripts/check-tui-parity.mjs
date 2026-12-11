#!/usr/bin/env node
/* Paridade entre o assinador em terminal (tui-cli) e o Cofre.

   Roda o binário `cofre-tui derivar --json`, deriva as mesmas quatro contas
   com as duas cópias do núcleo JavaScript (src/btc-core.js e o núcleo embutido
   em public/cofre-btc.html) e compara byte a byte: impressão digital, xprv,
   xpub, primeiro endereço de recebimento e primeiro de troco.

   Também confere a impressão digital contra os vetores oficiais
   (test/vectors/official-bip.json): se os três lados concordarem — BIP,
   Cofre e TUI —, a derivação está presa nas duas pontas.

   Não roda no `npm test`: precisa de um binário compilado. Uso:

     cargo build --release --locked --manifest-path tui-cli/Cargo.toml
     npm run check:tui

   O caminho do binário pode ser trocado com --bin <caminho>. Sai com 2 se
   ele não existir, 1 em divergência, 0 quando tudo concorda. */
import { spawnSync } from 'node:child_process';
import { existsSync, readFileSync } from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import BTC from '../src/btc-core.js';
import { loadCofreCore } from '../test/cofre-core-fixture.mjs';

const root = path.join(path.dirname(fileURLToPath(import.meta.url)), '..');
const C = loadCofreCore();
const CORES = [
  ['src/btc-core.js', BTC],
  ['public/cofre-btc.html', C]
];
const hex = (b) => Buffer.from(b).toString('hex');

/* ---------------------------------------------------------------- binário */
const opcao = (nome) => {
  const i = process.argv.indexOf('--' + nome);
  return i < 0 ? null : process.argv[i + 1];
};
const CANDIDATOS = [
  opcao('bin'),
  path.join(root, 'tui-cli/target/release/cofre-tui'),
  path.join(root, 'tui-cli/target/debug/cofre-tui')
].filter(Boolean);
const binario = CANDIDATOS.find((c) => existsSync(c));
if (!binario) {
  console.error('binário do TUI não encontrado. Compile antes:');
  console.error('  cargo build --release --locked --manifest-path tui-cli/Cargo.toml');
  process.exit(2);
}

/* ------------------------------------------------------------ vetores */
const oficial = JSON.parse(readFileSync(path.join(root, 'test/vectors/official-bip.json'), 'utf8'));

/* Dois casos: a frase dos vetores oficiais (12 palavras, sem frase secreta) e
   um caso de 256 bits com frase secreta, que é o caminho real do keygen. */
const CASOS = [
  {
    nome: 'oficial (BIP84/86, 12 palavras)',
    frase: oficial.bip84.mnemonic,
    passphrase: '',
    bits: null,
    fingerprint: '73c5da0a'
  },
  {
    nome: 'keygen de 256 bits + frase secreta',
    bits: '0000000000000000000000000000000000000000000000000000000000000000',
    passphrase: 'teste de paridade',
    fingerprint: null
  }
];

/* --------------------------------------------------------- lado do TUI */
function derivarNoTui(caso) {
  const entrada = `${caso.frase}\n${caso.passphrase}\n`;
  const r = spawnSync(binario, ['derivar', '--json'], { input: entrada, encoding: 'utf8' });
  if (r.error) throw new Error('não consegui executar o binário: ' + r.error.message);
  if (r.status !== 0) {
    throw new Error('o binário recusou o caso "' + caso.nome + '":\n' + String(r.stderr).trim());
  }
  try {
    return JSON.parse(String(r.stdout));
  } catch {
    throw new Error('saída do binário não é JSON:\n' + String(r.stdout).slice(0, 400));
  }
}

/* ------------------------------------------------------- lado do Cofre */
async function derivarNoCofre(K, caso) {
  if (caso.bits) {
    /* O `deriveHD` do Cofre recebe os 256 bits como texto de '0' e '1'. */
    const bitsTexto = [...Buffer.from(caso.bits, 'hex')]
      .map((b) => b.toString(2).padStart(8, '0')).join('');
    const hd = await K.deriveHD(bitsTexto, caso.passphrase, 'english');
    const contas = {};
    for (const conta of K.HD_ACCOUNTS) {
      const acc = hd.accounts[conta.id];
      const rec = await K.derivePath(acc.node, 'm/0/0');
      const tro = await K.derivePath(acc.node, 'm/1/0');
      contas[conta.id] = {
        id: conta.id,
        xprv: acc.xprv,
        xpub: acc.xpub,
        recebimento: K.addressFor(conta.kind, K.pointFromD(rec.d)),
        troco: K.addressFor(conta.kind, K.pointFromD(tro.d))
      };
    }
    return { fingerprint: hd.fingerprint, contas };
  }

  /* Frase de 12 palavras: o Cofre exige 256 bits para `deriveHD`, então o
     caminho é o mesmo que ele usa por dentro, sem a porta de 256 bits. */
  const seed = await K.bip39Seed(caso.frase, caso.passphrase);
  const mestre = await K.masterFromSeed(seed);
  const contas = {};
  for (const conta of K.HD_ACCOUNTS) {
    const no = await K.derivePath(mestre, conta.path);
    const rec = await K.derivePath(no, 'm/0/0');
    const tro = await K.derivePath(no, 'm/1/0');
    contas[conta.id] = {
      id: conta.id,
      xprv: K.extendedKey(conta.xprv, no, true),
      xpub: K.extendedKey(conta.xpub, no, false, K.pubCompressed(K.pointFromD(no.d))),
      recebimento: K.addressFor(conta.kind, K.pointFromD(rec.d)),
      troco: K.addressFor(conta.kind, K.pointFromD(tro.d))
    };
  }
  const fp = hex(K.hash160(K.pubCompressed(K.pointFromD(mestre.d))).subarray(0, 4));
  return { fingerprint: fp, contas };
}

/* ------------------------------------------------------------- confronto */
const CAMPOS = ['xprv', 'xpub', 'recebimento', 'troco'];
let conferidos = 0;
const falhas = [];

for (const caso of CASOS) {
  /* Marca do caso, não do acumulado: uma divergência no caso 1 não pode
     etiquetar o caso 2 como FALHA na linha de saída (o resumo final já soma
     todas). */
  const falhasAntes = falhas.length;
  /* Quando o caso vem de bits, o TUI não gera: a frase é a do Cofre. */
  if (!caso.frase) {
    const gerado = spawnSync(binario, ['gerar', '--hex', caso.bits, '--passphrase', caso.passphrase, '--json'],
      { encoding: 'utf8' });
    if (gerado.status !== 0) {
      throw new Error('o binário falhou ao gerar:\n' + String(gerado.stderr).trim());
    }
    caso.frase = JSON.parse(String(gerado.stdout)).frase;
  }

  const tui = derivarNoTui(caso);
  const referencia = await derivarNoCofre(BTC, caso);

  if (tui.fingerprint !== referencia.fingerprint) {
    falhas.push({ caso: caso.nome, campo: 'fingerprint', tui: tui.fingerprint, cofre: referencia.fingerprint });
  }
  if (caso.fingerprint && referencia.fingerprint !== caso.fingerprint) {
    falhas.push({ caso: caso.nome, campo: 'fingerprint x oficial', tui: referencia.fingerprint, cofre: caso.fingerprint });
  }

  const porId = new Map(tui.contas.map((c) => [c.id, c]));
  for (const id of BTC.HD_ACCOUNTS.map((c) => c.id)) {
    const a = porId.get(id);
    const b = referencia.contas[id];
    if (!a) {
      falhas.push({ caso: caso.nome, campo: id, tui: '(ausente)', cofre: 'presente' });
      continue;
    }
    for (const campo of CAMPOS) {
      conferidos += 1;
      if (a[campo] !== b[campo]) {
        falhas.push({ caso: caso.nome, campo: id + '.' + campo, tui: a[campo], cofre: b[campo] });
      }
    }
  }

  /* O outro núcleo do JavaScript tem de concordar com o primeiro. */
  const outro = await derivarNoCofre(C, caso);
  for (const id of BTC.HD_ACCOUNTS.map((c) => c.id)) {
    for (const campo of CAMPOS) {
      if (outro.contas[id][campo] !== referencia.contas[id][campo]) {
        falhas.push({ caso: caso.nome, campo: id + '.' + campo + ' (public/cofre-btc.html)', tui: outro.contas[id][campo], cofre: referencia.contas[id][campo] });
      }
    }
  }

  const marca = falhas.length > falhasAntes ? 'FALHA' : 'ok   ';
  console.log(marca + ' ' + caso.nome + '  fp ' + tui.fingerprint
    + '  ' + tui.contas.length + ' contas');
}

console.log('');
if (falhas.length) {
  console.error(falhas.length + ' divergência(s) entre o TUI e o Cofre:');
  for (const f of falhas) {
    console.error('  [' + f.caso + '] ' + f.campo);
    console.error('    tui  : ' + f.tui);
    console.error('    cofre: ' + f.cofre);
  }
  process.exit(1);
}
console.log('ok   ' + conferidos + ' campos conferidos (xprv, xpub, recebimento e troco de '
  + BTC.HD_ACCOUNTS.length + ' contas, nos dois casos)');
console.log('ok   o TUI, o Cofre do src/ e o núcleo embutido concordam byte a byte');
