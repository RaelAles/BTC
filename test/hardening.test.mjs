/* Robustez de borda do proxy de produção: tetos do lote, freio de abuso,
   Origin do WebSocket e validação da configuração do Electrum. Tudo sem rede.

   node test/hardening.test.mjs */
import assert from 'node:assert/strict';
import worker from '../src/worker-proxy.js';
import { ProxyWatcher } from '../src/proxy-watcher.js';
import { electrumConfig } from '../src/config.js';

async function post(path, body, env, ip) {
  const headers = { 'Content-Type': 'application/json' };
  if (ip) headers['cf-connecting-ip'] = ip;
  const r = await worker.fetch(new Request('https://x' + path, {
    method: 'POST', headers, body: JSON.stringify(body)
  }), env || {});
  return { status: r.status, j: await r.json(), headers: r.headers };
}

/* ---------------- 1. tetos de entrada do proxy ---------------- */
{
  /* O lote não passa de 2500 itens. */
  const tooManyItems = await post('/api/proxy', {
    items: Array.from({ length: 2501 }, () => ({ method: 'mempool.get_info', params: [] }))
  });
  assert.equal(tooManyItems.status, 400);
  assert.match(tooManyItems.j.error, /lote inválido/);

  /* O hex de transmissão tem teto antes de qualquer parse. */
  const hugeTx = await post('/api/proxy', {
    items: [{ method: 'blockchain.transaction.broadcast', params: ['aa'.repeat(200001)] }]
  });
  assert.equal(hugeTx.status, 400);
  assert.match(hugeTx.j.error, /transação inválida/);

  /* Parâmetros fora do formato permitido também são recusados. */
  const badScriptHash = await post('/api/proxy', {
    items: [{ method: 'blockchain.scripthash.get_history', params: ['nao-e-hash'] }]
  });
  assert.equal(badScriptHash.status, 400);
  assert.match(badScriptHash.j.error, /scripthash inválido/);

  const badMethod = await post('/api/proxy', {
    items: [{ method: 'server.version', params: [] }]
  });
  assert.equal(badMethod.status, 400);
  assert.match(badMethod.j.error, /método não permitido/);

  console.log('ok   lote e parâmetros têm teto e formato antes do Electrum');
}

/* ---------------- 2. configuração do Electrum ---------------- */
{
  for (const bad of ['abc', '0', '-1', 'NaN']) {
    const cfg = electrumConfig({ ELECTRUM_TIMEOUT_MS: bad });
    assert.ok(cfg.error, 'timeout inválido (' + bad + ') vira erro explícito');
    assert.match(cfg.error, /ELECTRUM_TIMEOUT_MS/);
  }
  const badList = electrumConfig({ ELECTRUM_SERVERS: 'sem-porta' });
  assert.ok(badList.error);
  assert.match(badList.error, /ELECTRUM_SERVERS/);

  const cfg = electrumConfig({});
  assert.ok(Array.isArray(cfg.servers) && cfg.servers.length > 0);
  assert.ok(cfg.servers.every(s => s.secure === true), 'fallback padrão só usa TLS');
  assert.equal(cfg.timeoutMs, 8000);
  console.log('ok   configuração inválida vira erro explícito; fallback só TLS');
}

/* ---------------- 3. freio de abuso em /api/fees ---------------- */
{
  const ip = '203.0.113.77';
  const env = { ELECTRUM_SERVERS: 'off' };
  const responses = await Promise.all(Array.from({ length: 130 }, () => (
    worker.fetch(new Request('https://x/api/fees', {
      headers: { 'cf-connecting-ip': ip }
    }), env)
  )));
  const statuses = responses.map(r => r.status);
  const limited = responses.filter(r => r.status === 429);
  assert.ok(limited.length > 0, 'o excedente do minuto recebe 429');
  assert.ok(limited.every(r => Number(r.headers.get('Retry-After')) >= 1),
    '429 traz Retry-After');
  assert.ok(statuses.includes(503), 'dentro do limite a rota segue o fluxo normal');
  console.log('ok   /api/fees respeita o freio de abuso por IP');
}

/* ---------------- 4. Origin do handshake WebSocket ---------------- */
{
  const watcher = new ProxyWatcher({}, {});
  const bad = await watcher.fetch(new Request('https://x/events', {
    headers: { Upgrade: 'websocket', Origin: 'https://outra-origem.example' }
  }));
  assert.equal(bad.status, 403);
  assert.match((await bad.json()).error, /origem não permitida/);
  console.log('ok   WebSocket recusa Origin de outra origem');
}

console.log('\ntestes de robustez de borda passaram');
