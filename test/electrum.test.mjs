/* Testes do cliente Electrum: scripthash, lista de servidores, histórico em
   lote, transações cruas, fallback, timeout e erros.
   Roda sem rede e sem Cloudflare: node test/electrum.test.mjs */
import assert from 'node:assert/strict';
import {
  scripthash, parseServerList, openElectrum, setConnectOverride,
  historiesMany, transactionsMany, estimateFeesFirst
} from '../src/electrum.js';
import { startFakeElectrum, nodeConnect, deadPort } from './fake-electrum.mjs';
import { makeTx } from './tx-fixture.mjs';

let passed = 0;
function ok(label) { passed++; console.log('ok   ' + label); }

/* 1. scripthash do p2pkh do endereço 1BER6NT4aokSqpPXeWookR9z95huQ2qHwy
   (script 76a914…88ac). Vetor gerado localmente, sem relação com carteira real. */
{
  const script = Uint8Array.from(Buffer.from('76a914703ac6dd730e73588b200570a39d37db62321c5e88ac', 'hex'));
  assert.equal(scripthash(script), '7db075455a711aea13f16bdb7ba3a99b6ef82a40eff1273ec75d9e25ef44c9a4');
  ok('scripthash p2pkh = sha256(script) invertido');
}

/* 2. Lista de servidores. */
{
  const s = parseServerList('a.example:50002,b.example:50001:tcp,c.example:5010:tcp,d.example:50002:tls');
  assert.deepEqual(s, [
    { host: 'a.example', port: 50002, secure: true },
    { host: 'b.example', port: 50001, secure: false },
    { host: 'c.example', port: 5010, secure: false },
    { host: 'd.example', port: 50002, secure: true }
  ]);
  assert.deepEqual(parseServerList('sem-sufixo.example:50001'),
    [{ host: 'sem-sufixo.example', port: 50001, secure: true }],
    'sem sufixo o transporte é TLS, mesmo na 50001');
  assert.throws(() => parseServerList(''));
  assert.throws(() => parseServerList('sem-porta'));
  assert.throws(() => parseServerList('a:50002:ssl'));
  ok('parseServerList aceita host:porta[:tls|:tcp] e recusa inválidos');
}

/* 3. historiesMany: histórico + mempool por script, numa conexão. */
{
  const s1 = Uint8Array.from([0x76, 0xa9, 0x14, ...new Array(20).fill(1), 0x88, 0xac]);
  const s2 = Uint8Array.from([0x00, 0x14, ...new Array(20).fill(2)]);
  const s3 = Uint8Array.from([0x51, 0x20, ...new Array(32).fill(3)]);
  const [sh1, sh2, sh3] = [s1, s2, s3].map(scripthash);
  const txA = makeTx([{ txid: '11'.repeat(32), vout: 0 }], [{ value: 1000, script: s1 }]);
  const txB = makeTx([{ txid: txA.txid, vout: 0 }], [{ value: 900, script: s2 }]);
  const txC = makeTx([{ txid: '22'.repeat(32), vout: 1 }], [{ value: 5000, script: s1 }]);

  const fake = await startFakeElectrum({
    histories: {
      [sh1]: [{ height: 700000, tx_hash: txA.txid }, { height: 700100, tx_hash: txB.txid }],
      [sh2]: [{ height: 700100, tx_hash: txB.txid }]
    },
    mempool: {},
    txs: { [txA.txid]: txA.raw, [txB.txid]: txB.raw }
  });
  // txC entra no histórico e no mempool do s1: tem que contar uma vez só
  fake.histories.get(sh1).push({ height: 0, tx_hash: txC.txid });
  fake.mempool.set(sh1, [{ height: 0, tx_hash: txC.txid }]);
  fake.txs.set(txC.txid, txC.raw);

  setConnectOverride(nodeConnect);
  const client = await openElectrum({
    servers: [{ host: fake.host, port: fake.port, secure: false }], timeoutMs: 4000
  });
  const hist = await historiesMany(client, [s1, s2, s3]);
  assert.equal(hist[0].txCount, 3);
  assert.equal(hist[0].heights.get(txA.txid), 700000);
  assert.equal(hist[0].heights.get(txB.txid), 700100);
  assert.equal(hist[0].heights.get(txC.txid), 0, 'mempool entra com altura 0');
  assert.equal(hist[1].txCount, 1);
  assert.equal(hist[2].txCount, 0);
  assert.deepEqual(hist[2].txids, []);

  const raw = await transactionsMany(client, [txA.txid, txB.txid, 'ff'.repeat(32)]);
  assert.equal(raw.raw.get(txA.txid), txA.raw);
  assert.equal(raw.raw.get(txB.txid), txB.raw);
  assert.ok(raw.errors.has('ff'.repeat(32)), 'txid ausente vira erro do item, não do lote');

  await client.close();
  await fake.close();
  ok('historiesMany junta histórico e mempool; transactionsMany tolera txid ausente');
}

/* 4. Um servidor morto não impede o outro de responder. */
{
  const port = await deadPort();
  const fake = await startFakeElectrum({});
  setConnectOverride(nodeConnect);
  const client = await openElectrum({
    servers: [
      { host: '127.0.0.1', port, secure: false },
      { host: fake.host, port: fake.port, secure: false }
    ],
    timeoutMs: 3000, connectTimeoutMs: 2000
  });
  assert.equal(client.server.port, fake.port);
  await client.close();
  await fake.close();
  ok('servidor morto na lista não impede a conexão com o que responde');
}

/* 4b. A corrida fica com o servidor que responde primeiro. */
{
  const slow = await startFakeElectrum({ silent: true });
  const fast = await startFakeElectrum({});
  setConnectOverride(nodeConnect);
  const t0 = Date.now();
  const client = await openElectrum({
    servers: [
      { host: slow.host, port: slow.port, secure: false },
      { host: fast.host, port: fast.port, secure: false }
    ],
    timeoutMs: 5000, connectTimeoutMs: 5000
  });
  const ms = Date.now() - t0;
  assert.equal(client.server.port, fast.port, 'quem responde primeiro vence');
  assert.ok(ms < 2000, 'não espera o silencioso: ' + ms + ' ms');
  assert.ok(client.connectMs >= 0 && client.connectMs <= ms, 'tempo medido do vencedor');
  await client.close();
  await slow.close();
  await fast.close();
  ok('a corrida escolhe o servidor com o menor tempo de resposta');
}

/* 4c. Taxas: todos consultados ao mesmo tempo, vale o primeiro completo. */
{
  const slow = await startFakeElectrum({ fees: { 2: 0.000050 }, estimateDelayMs: 900 });
  const fast = await startFakeElectrum({ fees: { 2: 0.000020 } });
  setConnectOverride(nodeConnect);
  const t0 = Date.now();
  const fees = await estimateFeesFirst([
    { host: slow.host, port: slow.port, secure: false },
    { host: fast.host, port: fast.port, secure: false }
  ], { timeoutMs: 5000, connectTimeoutMs: 5000 });
  const ms = Date.now() - t0;
  assert.equal(fees.levels.next, 2, 'usa a estimativa de quem respondeu primeiro');
  assert.equal(fees.sat_per_kvb.next, 2000);
  assert.ok(ms < 900, 'não espera o servidor lento: ' + ms + ' ms');
  assert.equal(fast.count('blockchain.estimatefee'), 1);
  await new Promise(resolve => setTimeout(resolve, 250));
  assert.equal(slow.count('blockchain.estimatefee'), 1,
    'o lento também é consultado, em paralelo');
  await slow.close();
  await fast.close();
  ok('estimateFeesFirst fica com a primeira resposta completa');
}

/* 4d. Resposta sem estimativa não vence uma resposta com estimativa. */
{
  const empty = await startFakeElectrum({ fees: {} });
  const good = await startFakeElectrum({ fees: { 2: 0.000030 }, estimateDelayMs: 300 });
  setConnectOverride(nodeConnect);
  const t0 = Date.now();
  const fees = await estimateFeesFirst([
    { host: empty.host, port: empty.port, secure: false },
    { host: good.host, port: good.port, secure: false }
  ], { timeoutMs: 5000, connectTimeoutMs: 5000 });
  assert.equal(fees.levels.next, 3, 'vale a resposta com estimativa');
  assert.ok(Date.now() - t0 >= 300, 'não usa o null rápido');
  await empty.close();
  await good.close();
  ok('resposta sem estimativa fica de reserva e não vence a com estimativa');
}

/* 4e. Piso/margem absurdo do servidor cai no padrão do projeto. */
{
  const fake = await startFakeElectrum({
    fees: { 2: 0.000020 },
    /* 0,001 BTC/kvB = 100 sat/vB: acima do teto de 10 sat/vB. */
    mempoolInfo: { incrementalrelayfee: 0.001, minrelaytxfee: 0.001 }
  });
  setConnectOverride(nodeConnect);
  const fees = await estimateFeesFirst([
    { host: fake.host, port: fake.port, secure: false }
  ], { timeoutMs: 5000, connectTimeoutMs: 5000 });
  assert.equal(fees.relay_source, 'default', 'valor absurdo não é aceito como margem');
  assert.equal(fees.incremental_relay_kvb, 100);
  assert.equal(fees.relay_min_kvb, 100);
  await fake.close();
  ok('piso e incremento acima do teto caem no padrão');
}

/* 4f. `reuse` usa o cliente já aberto e não fecha o cliente emprestado. */
{
  const fake = await startFakeElectrum({
    fees: { 2: 0.000030 },
    mempoolInfo: { incrementalrelayfee: 0.000005, minrelaytxfee: 0.00001 }
  });
  setConnectOverride(nodeConnect);
  const client = await openElectrum({
    servers: [{ host: fake.host, port: fake.port, secure: false }], timeoutMs: 5000
  });
  const fees = await estimateFeesFirst([
    { host: fake.host, port: fake.port, secure: false }
  ], { reuse: new Map([[client.name, client]]), timeoutMs: 5000, connectTimeoutMs: 5000 });
  assert.equal(fees.levels.next, 3);
  assert.equal(fees.incremental_relay_kvb, 500);
  assert.equal(client.dead, null, 'o cliente emprestado continua aberto');
  assert.equal(await client.ping(), null, 'e continua respondendo');
  await client.close();
  await fake.close();
  ok('estimateFeesFirst reaproveita o cliente de `reuse` sem fechá-lo');
}

/* 5. Timeout, erro de método e uso depois de close. */
{
  const silent = await startFakeElectrum({ silent: true });
  const fake = await startFakeElectrum({});
  setConnectOverride(nodeConnect);
  const none = await openElectrum({
    servers: [{ host: silent.host, port: silent.port, secure: false }],
    timeoutMs: 300, connectTimeoutMs: 2000
  }).catch(() => null);
  assert.equal(none, null, 'server.version sem resposta deve estourar o timeout');

  const c2 = await openElectrum({
    servers: [{ host: fake.host, port: fake.port, secure: false }], timeoutMs: 300
  });
  await assert.rejects(() => c2.request('server.banner', []), /método desconhecido/);
  await assert.rejects(() => c2.request('blockchain.transaction.broadcast', ['00']), /TX decode failed/);
  await c2.close();
  await assert.rejects(() => c2.request('server.ping', []), /fechada/);
  await silent.close();
  await fake.close();
  ok('timeout, erro de método e uso após close são erros claros');
}

/* 6. Sem transporte disponível (Node sem override) → erro claro, sem crash. */
{
  setConnectOverride(null);
  const err = await openElectrum({ servers: [{ host: '127.0.0.1', port: 1, secure: false }] })
    .then(() => null, e => e);
  assert.ok(err instanceof Error);
  assert.match(err.message, /TCP indisponível|nenhum servidor Electrum/);
  ok('sem cloudflare:sockets o erro é explícito');
}

console.log('\n' + passed + ' grupos de teste passaram');
