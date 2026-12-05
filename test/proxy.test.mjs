/* Proxy de produção: o Worker só fala Electrum por scripthash/txid e
   transmite a transação assinada. Não há rotas de carteira. */
import assert from 'node:assert/strict';
import worker from '../src/worker-proxy.js';
import { scripthash, setConnectOverride } from '../src/electrum.js';
import { parseXpub, deriveAddress } from '../src/derivation.js';
import { startFakeElectrum, nodeConnect } from './fake-electrum.mjs';
import { makeTx } from './tx-fixture.mjs';

const USER = 'xpub6CivfTixRRqAcvALesYmkkL7JHMkbjuM3dKtgUDiWzNcmpovevhPbGUisjFXVM6pWojHnYXMs4HUM8S6qTekRWatk43dGMxCt7mdY82DzDo';
const account = parseXpub(USER);
const row = await deriveAddress('bip84', account, 0, 0);
const sh = scripthash(row.script);
const tx = makeTx([{ txid: 'aa'.repeat(32), vout: 0 }], [{ value: 10000, script: row.script }]);

setConnectOverride(nodeConnect);
const fake = await startFakeElectrum({
  histories: { [sh]: [{ height: 700000, tx_hash: tx.txid }] },
  txs: { [tx.txid]: tx.raw },
  mempoolInfo: { incrementalrelayfee: 0.000005, minrelaytxfee: 0.00001 },
  relayFee: 0.00001
});
const env = {
  ELECTRUM_SERVERS: '127.0.0.1:' + fake.port + ':tcp',
  ELECTRUM_TIMEOUT_MS: '5000'
};

async function post(path, body) {
  const r = await worker.fetch(new Request('https://x' + path, {
    method: 'POST', headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(body)
  }), env);
  return { status: r.status, j: await r.json(), headers: r.headers };
}

/* ---------------- 1. lote de leitura por scripthash/txid ---------------- */
{
  const r = await post('/api/proxy', { items: [
    { method: 'blockchain.scripthash.get_history', params: [sh] },
    { method: 'blockchain.scripthash.get_mempool', params: [sh] },
    { method: 'blockchain.transaction.get', params: [tx.txid] }
  ] });
  assert.equal(r.status, 200, JSON.stringify(r.j));
  assert.equal(r.j.results[0][0].tx_hash, tx.txid);
  assert.deepEqual(r.j.results[1], []);
  assert.equal(r.j.results[2], tx.raw);
  assert.deepEqual(r.j.errors, [null, null, null]);
  assert.ok(r.headers.get('Content-Security-Policy'), 'proxy mantém a CSP');

  const bad = await post('/api/proxy', { items: [
    { method: 'blockchain.scripthash.get_history', params: ['nao-e-hash'] }
  ] });
  assert.equal(bad.status, 400);
  const forbidden = await post('/api/proxy', { items: [
    { method: 'blockchain.transaction.get', params: [tx.txid] },
    { method: 'server.version', params: [] }
  ] });
  assert.equal(forbidden.status, 400);
  assert.match(forbidden.j.error, /método não permitido/);
  console.log('ok   proxy aceita só leitura por scripthash/txid e recusa o resto');
}

/* ---------------- 1b. consulta da margem de substituição ---------------- */
{
  const r = await post('/api/proxy', { items: [
    { method: 'mempool.get_info', params: [] },
    { method: 'blockchain.relayfee', params: [] }
  ] });
  assert.equal(r.status, 200, JSON.stringify(r.j));
  assert.deepEqual(r.j.results[0], { incrementalrelayfee: 0.000005, minrelaytxfee: 0.00001 });
  assert.equal(r.j.results[1], 0.00001);
  const bad = await post('/api/proxy', { items: [
    { method: 'mempool.get_info', params: [1] }
  ] });
  assert.equal(bad.status, 400, 'os métodos de taxa não levam parâmetro');
  console.log('ok   proxy consulta mempool.get_info e blockchain.relayfee');
}

/* ---------------- 2. broadcast assinado ---------------- */
{
  const r = await post('/api/proxy', { items: [
    { method: 'blockchain.transaction.broadcast', params: [tx.raw] }
  ] });
  assert.equal(r.status, 200, JSON.stringify(r.j));
  assert.equal(r.j.results[0], tx.txid);
  assert.equal(fake.broadcasts.length, 1);
  const bad = await post('/api/proxy', { items: [
    { method: 'blockchain.transaction.broadcast', params: ['xyz'] }
  ] });
  assert.equal(bad.status, 400);
  console.log('ok   proxy transmite só uma transação assinada e válida');
}

/* ---------------- 3. taxa de uma ou mais fontes ---------------- */
{
  const r = await worker.fetch(new Request('https://x/api/fees'), env);
  const j = await r.json();
  assert.equal(r.status, 200, JSON.stringify(j));
  assert.ok(j.levels.next > 0);
  assert.ok(Array.isArray(j.sources) && j.sources.length === 1);
  assert.equal(j.relay_source, 'mempool.get_info', 'a fonte do piso/incremento acompanha a resposta');
  assert.equal(j.relay_min_kvb, 1000);
  assert.equal(j.incremental_relay_kvb, 500);
  assert.equal(j.max_fee_kvb, 100000, 'o teto de taxa também vem do servidor');
  assert.equal(j.source, undefined, 'a taxa não publica host como legenda');
  assert.equal(j.sources[0].source, 'electrum');
  console.log('ok   taxa volta com nível e limites, sem host como legenda');
}

/* ---------------- 3c. teto de taxa declarado no deploy ---------------- */
/* O protocolo Electrum não publica o `maxfeerate` do nó; o teto sai do
   servidor do projeto (`FEE_CAP_KVB`), como os outros limites saem do
   Electrum. Valor inválido cai no padrão, que é o conservador. */
{
  const withCap = (value) => Object.assign({}, env, value === undefined ? {} : { FEE_CAP_KVB: value });
  const feesOf = async (e) => (await worker.fetch(new Request('https://x/api/fees'), e)).json();

  const j = await feesOf(withCap('50000'));
  assert.equal(j.max_fee_kvb, 50000, 'o teto declarado sai no payload');
  for (const value of ['abc', '0', '-5', '1e12']) {
    const bad = await feesOf(withCap(value));
    assert.equal(bad.max_fee_kvb, 100000, 'teto inválido cai no padrão: ' + value);
  }
  console.log('ok   teto de taxa do /api/fees segue o deploy e cai no padrão quando inválido');
}

/* ---------------- 3b. sessão roteia o lote ao Durable Object ---------------- */
{
  const session = 'c'.repeat(64);
  let chamadas = 0;
  const env2 = Object.assign({}, env, {
    WATCH: {
      newUniqueId: () => ({ toString: () => session }),
      idFromString: () => ({}),
      get: () => ({
        fetch: async (url, init) => {
          chamadas++;
          assert.equal(new URL(url).pathname, '/proxy');
          const body = JSON.parse(init.body);
          assert.equal(body.items[0].method, 'blockchain.scripthash.get_history');
          return new Response(JSON.stringify({ results: [[]], errors: [null] }), {
            headers: { 'Content-Type': 'application/json' }
          });
        }
      })
    }
  });
  const r = await worker.fetch(new Request('https://x/api/proxy', {
    method: 'POST', headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ session, items: [
      { method: 'blockchain.scripthash.get_history', params: [sh] }
    ] })
  }), env2);
  assert.equal(r.status, 200);
  assert.deepEqual(await r.json(), { results: [[]], errors: [null] });
  assert.equal(chamadas, 1);
  console.log('ok   lote com sessão vai ao Durable Object, sem I/O no Worker');
}

/* ---------------- 4. rotas de carteira não existem ---------------- */
{
  for (const rota of ['/api/wallet', '/api/raw', '/api/psbt', '/api/cpfp', '/api/broadcast']) {
    const r = await worker.fetch(new Request('https://x' + rota, {
      method: 'POST', headers: { 'Content-Type': 'application/json' }, body: '{}'
    }), env);
    assert.equal(r.status, 404, rota + ' não deve existir');
  }
  console.log('ok   rotas de carteira antigas não existem no proxy');
}

/* ---------------- 5. sessão e health ---------------- */
{
  const session = 'b'.repeat(64);
  const env2 = Object.assign({}, env, {
    WATCH: {
      newUniqueId: () => ({ toString: () => session }),
      idFromString: () => ({}),
      get: () => ({ fetch: async () => new Response(null, { status: 101 }) })
    }
  });
  const r = await worker.fetch(new Request('https://x/api/session', { method: 'POST' }), env2);
  assert.equal(r.status, 200);
  assert.equal((await r.json()).session, session);
  const health = await worker.fetch(new Request('https://x/api/health'), env2);
  const h = await health.json();
  assert.equal(h.storage, 'nenhum');
  assert.equal(h.realtime, true);
  console.log('ok   sessão do WebSocket e health sem estado');
}

assert.ok(fake.count('server.version') >= 1);
await fake.close();
console.log('ok   proxy sem sessão abre conexão avulsa; a reutilização é testada no Durable Object');
console.log('\ntestes do proxy passaram');
