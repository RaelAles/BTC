#!/usr/bin/env node
/* Concordância com o Bitcoin Core (o juiz oficial que existe em software).

   test/official-bip.test.mjs cobre o que a especificação publica: BIP39,
   BIP49, BIP84 e BIP86. Falta o resto da derivação que o Cofre usa e nenhum BIP
   publica — a conta BIP44, o índice i de recebimento, o índice i de troco e a
   chave pública de cada índice. Quem publica isso é o Bitcoin Core, com
   deriveaddresses.

   Este script sobe um bitcoind em regtest (sem rede: -listen=0, -dnsseed=0,
   sem conexões), pede ao Core os endereços pelos descriptors, extrai o
   scriptPubKey de cada endereço com validateaddress e compara byte a byte com
   as duas cópias do código de uso — src/btc-core.js e o núcleo embutido em
   public/cofre-btc.html. Qualquer divergência é falha.

   Ele NÃO roda no `npm test`: bitcoind é binário externo, e o projeto mantém a
   suíte sem dependência de terceiro. Aqui é ao contrário: o Core é a
   autoridade, e o script existe para ser rodado à mão quando alguém mexe na
   derivação, no endereço ou na versão das chaves estendidas.

   Uso:
     npm run check:core              # 4 endereços por conta e por ramo
     npm run check:core -- --range 9 # 10 endereços
     npm run check:core -- --keep    # não apaga o datadir temporário

   Requer `bitcoind` e `bitcoin-cli` no PATH, com `deriveaddresses` (0.17+) e
   o descriptor `tr()` (22.0+). Sai com 2 se não houver. */
import { spawn, spawnSync } from 'node:child_process';
import { mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import net from 'node:net';
import BTC from '../src/btc-core.js';
import { loadCofreCore } from '../test/cofre-core-fixture.mjs';

/* Mnemônico de teste, o mesmo dos vetores oficiais. Nunca use um real aqui. */
const MNEMONIC = 'abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about';
const PASSPHRASE = '';

/* O descriptor de cada conta, na forma que o Core entende. Em regtest o Core
   exige a versão de chave estendida da própria rede (tpub, 0x043587cf): não
   aceita xpub de mainnet, zpub (BIP84) nem ypub (BIP49) no descriptor. */
const VERSAO_TPUB = 0x043587cf;
const DESCRIPTOR = {
  bip44: (xpub) => 'pkh(' + xpub + '/0/*)',
  bip49: (xpub) => 'sh(wpkh(' + xpub + '/0/*))',
  bip84: (xpub) => 'wpkh(' + xpub + '/0/*)',
  bip86: (xpub) => 'tr(' + xpub + '/0/*)'
};
const DESCRIPTOR_TROCO = {
  bip44: (xpub) => 'pkh(' + xpub + '/1/*)',
  bip49: (xpub) => 'sh(wpkh(' + xpub + '/1/*))',
  bip84: (xpub) => 'wpkh(' + xpub + '/1/*)',
  bip86: (xpub) => 'tr(' + xpub + '/1/*)'
};

/* `--range` exige valor: sozinho no fim da linha de comando ele não pode
   virar `Number(true) === 1`, que passaria na validação e conferiria 2
   endereços em vez de falhar. `--keep` é a única flag sem valor. */
const arg = (nome, padrao) => {
  const i = process.argv.indexOf('--' + nome);
  if (i < 0) return padrao;
  const v = process.argv[i + 1];
  return v && !v.startsWith('--') ? v : true;
};
const rangeArg = arg('range', 0);
if (rangeArg === true) {
  console.error('--range precisa de um valor (ex.: --range 9)');
  process.exit(2);
}
const RANGE = Number(rangeArg);
const MANTER = Boolean(arg('keep', false));
if (!Number.isInteger(RANGE) || RANGE < 0 || RANGE > 1000) {
  console.error('--range precisa ser um inteiro entre 0 e 1000');
  process.exit(2);
}

/* ------------------------------------------------------------ pré-requisitos */
/* `null` só para ENOENT (não está no PATH). Timeout, EPERM ou saída diferente
   de zero são falha de execução e têm mensagem própria: dizer "não encontrado
   no PATH" para um binário que existe esconderia o problema real. */
function exigirBinario(nome) {
  const r = spawnSync(nome, ['--version'], { encoding: 'utf8', timeout: 20000 });
  if (r.error && r.error.code === 'ENOENT') return null;
  if (r.error) throw new Error('não consegui executar ' + nome + ': ' + r.error.message);
  if (r.status !== 0) {
    throw new Error(nome + ' --version falhou (código ' + r.status + '): '
      + String(r.stderr || r.stdout).trim());
  }
  return String(r.stdout || '').split('\n')[0].trim();
}

let versaoBitcoind, versaoCli;
try {
  versaoBitcoind = exigirBinario('bitcoind');
  versaoCli = exigirBinario('bitcoin-cli');
} catch (erro) {
  console.error('erro: ' + erro.message);
  process.exit(2);
}
if (!versaoBitcoind && !versaoCli) {
  console.error('bitcoind/bitcoin-cli não encontrados no PATH.');
  console.error('Instale o Bitcoin Core e rode de novo. Este script não roda no `npm test`.');
  process.exit(2);
}
if (!versaoBitcoind) {
  console.error('bitcoind não encontrado no PATH (bitcoin-cli existe: ' + versaoCli + ').');
  process.exit(2);
}
if (!versaoCli) {
  console.error('bitcoin-cli não encontrado no PATH (bitcoind existe: ' + versaoBitcoind + ').');
  process.exit(2);
}
console.log('bitcoind  ' + versaoBitcoind);

/* ------------------------------------------------------------- porta livre */
async function portaLivre() {
  return new Promise((ok, erro) => {
    const srv = net.createServer();
    srv.on('error', erro);
    srv.listen(0, '127.0.0.1', () => {
      const { port } = srv.address();
      srv.close(() => ok(port));
    });
  });
}

/* ------------------------------------------------------------------- RPC */
const espera = (ms) => new Promise((ok) => setTimeout(ok, ms));

function montar(porta) {
  const datadir = mkdtempSync(join(tmpdir(), 'core-concordancia-'));
  const conn = ['-regtest', '-datadir=' + datadir, '-rpcport=' + porta,
    '-rpcuser=concordancia', '-rpcpassword=concordancia'];
  const args = ['-regtest', '-datadir=' + datadir, '-server=1', '-listen=0',
    '-dnsseed=0', '-discover=0', '-maxconnections=0', '-rpcbind=127.0.0.1',
    '-rpcallowip=127.0.0.1', '-rpcport=' + porta, '-rpcuser=concordancia',
    '-rpcpassword=concordancia', '-printtoconsole=0', '-logtimestamps=0'];
  return { datadir, conn, args };
}

function cli(conn, ...comando) {
  const r = spawnSync('bitcoin-cli', [...conn, ...comando], { encoding: 'utf8', timeout: 60000 });
  if (r.error) throw new Error('bitcoin-cli falhou: ' + r.error.message);
  if (r.status !== 0) {
    throw new Error('bitcoin-cli ' + comando[0] + ': ' + String(r.stderr || r.stdout).trim());
  }
  const saida = String(r.stdout).trim();
  if (!saida) return null;
  try { return JSON.parse(saida); } catch { return saida; }
}

async function subir(datadir, args, conn) {
  const proc = spawn('bitcoind', args, { stdio: ['ignore', 'pipe', 'pipe'] });
  let saida = '';
  proc.stdout.on('data', (d) => { saida += d; });
  proc.stderr.on('data', (d) => { saida += d; });
  let saiu = false;
  proc.on('exit', () => { saiu = true; });

  for (let i = 0; i < 240; i++) {
    if (saiu) throw new Error('bitcoind saiu antes de responder:\n' + saida.trim().slice(-2000));
    try {
      await cli(conn, 'getblockchaininfo');
      return proc;
    } catch {
      await espera(250);
    }
  }
  proc.kill('SIGKILL');
  throw new Error('bitcoind não respondeu em 60s:\n' + saida.trim().slice(-2000));
}

/* ------------------------------------------------------- derivação do Cofre */
const C = loadCofreCore();
const CORES = [
  ['src/btc-core.js', BTC],
  ['public/cofre-btc.html', C]
];

async function contaDoCofre(K, conta) {
  const seed = await K.bip39Seed(MNEMONIC, PASSPHRASE);
  const master = await K.masterFromSeed(seed);
  const node = await K.derivePath(master, conta.path);
  const pub = K.pubCompressed(K.pointFromD(node.d));
  return { node, xpub: K.extendedKey(VERSAO_TPUB, node, false, pub) };
}

/* ------------------------------------------------------------------ conferir */
async function conferir(conn, nome, conta) {
  const falhas = [];
  let conferidos = 0;

  /* Cada núcleo deriva a própria conta a partir da seed: se o caminho, o
     chain code ou o byte de versão divergirem, a diferença aparece aqui e não
     fica escondida atrás de um nó emprestado. */
  const nos = new Map();
  const xpubs = new Map();
  for (const [rotulo, K] of CORES) {
    const { node, xpub } = await contaDoCofre(K, conta);
    nos.set(rotulo, node);
    xpubs.set(rotulo, xpub);
  }
  const xpub = xpubs.get(CORES[0][0]);
  for (const [rotulo, x] of xpubs) {
    if (x !== xpub) {
      falhas.push({ caminho: conta.path, rotulo, nosso: x, core: xpub, campo: 'xpub' });
    }
  }

  for (const [ramo, montarDescriptor] of [[0, DESCRIPTOR], [1, DESCRIPTOR_TROCO]]) {
    const bruto = montarDescriptor[conta.id](xpub);
    const { descriptor } = cli(conn, 'getdescriptorinfo', bruto);
    const doCore = cli(conn, 'deriveaddresses', descriptor, JSON.stringify([0, RANGE]));
    if (!Array.isArray(doCore) || doCore.length !== RANGE + 1) {
      throw new Error('deriveaddresses devolveu ' + JSON.stringify(doCore) + ' para ' + bruto);
    }
    for (let i = 0; i <= RANGE; i++) {
      const caminho = conta.path + '/' + ramo + '/' + i;
      const enderecoCore = doCore[i];
      const infoCore = cli(conn, 'validateaddress', enderecoCore);
      if (!infoCore || infoCore.isvalid !== true || typeof infoCore.scriptPubKey !== 'string') {
        throw new Error('validateaddress não devolveu scriptPubKey para ' + enderecoCore);
      }
      const scriptCore = infoCore.scriptPubKey;
      for (const [rotulo, K] of CORES) {
        const filho = await K.derivePath(nos.get(rotulo), 'm/' + ramo + '/' + i);
        const nosso = K.bytesToHex(K.scriptForKind(conta.kind, K.pointFromD(filho.d)));
        conferidos += 1;
        if (nosso !== scriptCore) {
          falhas.push({
            caminho, rotulo, nosso, core: scriptCore,
            campo: 'scriptPubKey de ' + enderecoCore
          });
        }
      }
    }
  }

  const marca = falhas.length ? 'FALHA' : 'ok   ';
  console.log(marca + ' ' + nome.padEnd(28) + conferidos + ' endereços  ' + descricao(conta));
  for (const f of falhas.slice(0, 5)) {
    console.error('     ' + f.rotulo + ' ' + f.caminho + ' (' + f.campo + ')');
    console.error('       nosso: ' + f.nosso);
    console.error('       core : ' + f.core);
  }
  return { falhas, conferidos };
}

function descricao(conta) {
  return conta.path + '  ' + conta.kind + '  xpub ' + conta.xpub.toString(16).padStart(8, '0');
}

/* --------------------------------------------------------------------- main */
const porta = await portaLivre();
const { datadir, conn, args } = montar(porta);
let bitcoind = null;
let codigo = 0;

try {
  console.log('subindo bitcoind em regtest (sem rede) na porta ' + porta + '…');
  bitcoind = await subir(datadir, args, conn);
  const info = cli(conn, 'getblockchaininfo');
  console.log('regtest no ar, altura ' + info.blocks + ', ' + info.chain + '\n');

  let total = 0;
  const problemas = [];
  for (const conta of BTC.HD_ACCOUNTS) {
    const { falhas, conferidos } = await conferir(conn, conta.id, conta);
    total += conferidos;
    problemas.push(...falhas);
  }

  console.log('');
  if (problemas.length) {
    console.error(problemas.length + ' divergência(s) contra o Bitcoin Core:');
    for (const f of problemas) {
      console.error('  ' + f.rotulo + '  ' + f.caminho);
      console.error('    nosso: ' + f.nosso);
      console.error('    core : ' + f.core);
    }
    codigo = 1;
  } else {
    console.log('ok   ' + total + ' endereços conferidos contra o Bitcoin Core, '
      + BTC.HD_ACCOUNTS.length + ' contas, ramos 0 e 1, índices 0..' + RANGE);
    console.log('ok   nenhuma divergência: as duas cópias do Cofre concordam com o Core');
  }
} catch (erro) {
  console.error('erro: ' + erro.message);
  codigo = 1;
} finally {
  if (bitcoind) {
    try { cli(conn, 'stop'); } catch { /* o node já pode ter saído */ }
    const limite = Date.now() + 20000;
    while (bitcoind.exitCode === null && Date.now() < limite) await espera(200);
    if (bitcoind.exitCode === null) bitcoind.kill('SIGKILL');
  }
  if (MANTER) console.log('datadir mantido: ' + datadir);
  else rmSync(datadir, { recursive: true, force: true });
}

process.exit(codigo);
