/* Servidor de desenvolvimento sem Cloudflare e sem rede: sobe um servidor
   Electrum falso em 127.0.0.1 com um cenário fixo, injeta o transporte no
   lugar de `cloudflare:sockets` e serve o Worker + a UI.

   O cenário usa uma carteira de teste conhecida (bip44) para que o Cofre BTC
   consiga assinar os PSBTs baixados. Ele cobre as ações do histórico: RBF,
   CPFP e nenhuma ação. O servidor falso também simula o envio: ao receber
   `blockchain.transaction.broadcast`, atualiza o mempool, remove a transação
   substituída e notifica os scripthashes afetados.

   node test/dev-server.mjs  →  http://127.0.0.1:8787/ */
import http from 'node:http';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import worker from '../src/worker-proxy.js';
import { SECURITY_HEADERS } from '../src/config.js';
import { deriveAddress, parseXpub } from '../src/derivation.js';
import { scripthash, setConnectOverride } from '../src/electrum.js';
import { startFakeElectrum, nodeConnect } from './fake-electrum.mjs';
import { makeTx } from './tx-fixture.mjs';
import BTC from '../src/btc-core.js';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const pub = path.join(__dirname, '..', 'public');

/* Carteira de teste: 256 bits zerados. A frase é a conhecida "abandon ... art".
   É só para o dev-server; nunca use para fundos reais. */
const HD_BITS = '0'.repeat(256);
const hd = await BTC.deriveHD(HD_BITS);
const USER = hd.accounts.bip44.xpub;
const account = parseXpub(USER);

const recv = [];
const change = [];
for (let i = 0; i < 14; i++) {
  recv.push(await deriveAddress('bip44', account, 0, i));
  change.push(await deriveAddress('bip44', account, 1, i));
}

const externalA = BTC.scriptFromAddress(BTC.derive('10' + '0'.repeat(254)).addresses.p2wpkh);
const externalB = BTC.scriptFromAddress(BTC.derive('01' + '0'.repeat(254)).addresses.p2wpkh);

/* Galeria de rótulos curtos de recusa. Fica só no dev-server e mostra as
   legendas que substituem a ação quando o botão é desabilitado. */
const DEV_ERRORS = [
  { label: 'taxa já coberta', full: 'a transação já paga a taxa alvo; não há o que substituir' },
  { label: 'troco insuficiente', full: 'o troco não cobre a taxa extra da substituição' },
  { label: 'entrada pendente', full: 'a transação tem entrada ainda não confirmada; use o CPFP' },
  { label: 'saída já gasta', full: 'há uma saída própria já gasta; substituir o pai invalidaria a transação filha' },
  { label: 'histórico incompleto', full: 'histórico incompleto (faltou transação do servidor); atualize a carteira e tente de novo' },
  { label: 'sem saída sua', full: 'não há saída própria ainda não gasta para acelerar' },
  { label: 'já confirmada', full: 'a transação já foi confirmada; RBF só vale para pendente' },
  { label: 'entradas externas', full: 'nem todas as entradas da transação são desta carteira; não é possível assinar a substituição' },
  { label: 'indisponível', full: 'não foi possível montar o psbt' }
];
const devErrorsScript = [
  '(function () {',
  '  var errors = ' + JSON.stringify(DEV_ERRORS) + ';',
  '  function mount() {',
  '    var host = document.getElementById("screen-historico");',
  '    if (!host || document.getElementById("dev-error-gallery")) return;',
  '    var section = document.createElement("section");',
  '    section.className = "app-block";',
  '    var title = document.createElement("p");',
  '    title.className = "note";',
  '    title.textContent = "exemplos de recusa (dev)";',
  '    var wrap = document.createElement("div");',
  '    wrap.className = "history-actions";',
  '    wrap.id = "dev-error-gallery";',
  '    errors.forEach(function (item) {',
  '      var b = document.createElement("button");',
  '      b.type = "button";',
  '      b.disabled = true;',
  '      b.setAttribute("aria-disabled", "true");',
  '      b.textContent = item.label;',
  '      b.title = item.full;',
  '      wrap.appendChild(b);',
  '    });',
  '    section.appendChild(title);',
  '    section.appendChild(wrap);',
  '    host.appendChild(section);',
  '  }',
  '  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", mount);',
  '  else mount();',
  '})();'
].join('\n');

const inputId = n => (n < 16 ? '0' : '') + n.toString(16) + '00'.repeat(31);

/* Saídas confirmadas que financiam os casos pendentes. A última fica livre
   para testar um envio normal depois. */
const fundingValues = [50000, 40000, 30000, 20000, 15000, 12000, 7000, 9000];
const funding = fundingValues.map((value, i) => makeTx(
  [{ txid: inputId(i + 1), vout: 0 }],
  [{ value, script: recv[i].script }]
));

/* Pendentes:
   - RBF sinalizado: entradas confirmadas + troco -> "substituir".
   - CPFP sem sinal: entradas confirmadas + troco -> "acelerar".
   - Sem troco, com saída de recebimento própria -> só CPFP.
   - Só destinos externos -> nenhuma ação.
   - Parente com troco já gasto -> nenhuma ação.
   - Filha com entrada ainda no mempool -> só CPFP.
   - Mais de um destino externo + troco -> só CPFP.
   - RBF sem cobertura + saída grande -> CPFP baixa sozinho (fallback).
   - CPFP sem cobertura + troco suficiente -> RBF baixa sozinho (fallback). */
const txRbf = makeTx(
  [{ txid: funding[0].txid, vout: 0, sequence: 0xfffffffd }],
  [
    { value: 30000, script: externalA },
    { value: 19000, script: change[0].script }
  ]
);
const txCpfp = makeTx(
  [{ txid: funding[1].txid, vout: 0, sequence: 0xffffffff }],
  [
    { value: 25000, script: externalA },
    { value: 14000, script: change[1].script }
  ]
);
const txNoChange = makeTx(
  [{ txid: funding[2].txid, vout: 0, sequence: 0xfffffffd }],
  [
    { value: 12000, script: externalA },
    { value: 17000, script: recv[8].script }
  ]
);
const txNoOwn = makeTx(
  [{ txid: funding[3].txid, vout: 0, sequence: 0xfffffffd }],
  [
    { value: 9500, script: externalA },
    { value: 9500, script: externalB }
  ]
);
const txChainParent = makeTx(
  [{ txid: funding[4].txid, vout: 0, sequence: 0xfffffffd }],
  [
    { value: 8000, script: externalA },
    { value: 6000, script: change[2].script }
  ]
);
const txChainChild = makeTx(
  [{ txid: txChainParent.txid, vout: 1, sequence: 0xfffffffd }],
  [
    { value: 2500, script: externalA },
    { value: 2500, script: change[3].script }
  ]
);
const txMulti = makeTx(
  [{ txid: funding[5].txid, vout: 0, sequence: 0xfffffffd }],
  [
    { value: 4000, script: externalA },
    { value: 4000, script: externalB },
    { value: 3000, script: change[4].script }
  ]
);
/* Taxa alta de propósito: o clique em substituir encontra a taxa-alvo atual
   já coberta e desabilita a ação com o motivo. */
const txRbfRefused = makeTx(
  [{ txid: funding[6].txid, vout: 0, sequence: 0xfffffffd }],
  [
    { value: 2000, script: externalA },
    { value: 2000, script: change[5].script }
  ]
);
/* Troco mínimo: o clique em substituir não consegue cobrir a taxa extra. */
const txTinyChange = makeTx(
  [{ txid: funding[7].txid, vout: 0, sequence: 0xfffffffd }],
  [
    { value: 8000, script: externalA },
    { value: 547, script: change[6].script }
  ]
);
const freeFunding = makeTx(
  [{ txid: inputId(30), vout: 0 }],
  [{ value: 5000, script: recv[10].script }]
);
/* Fallback: o troco mínimo não cobre o RBF, mas a saída de recebimento
   grande cobre o CPFP. O clique em substituir deve baixar a filha. */
const fallbackFunding = makeTx(
  [{ txid: inputId(31), vout: 0 }],
  [{ value: 100000, script: recv[9].script }]
);
const txFallback = makeTx(
  [{ txid: fallbackFunding.txid, vout: 0, sequence: 0xfffffffd }],
  [
    { value: 50000, script: externalA },
    { value: 547, script: change[7].script },
    { value: 49000, script: recv[11].script }
  ]
);
/* O caminho inverso: sem sinal e sem cobertura para o CPFP, mas com troco
   suficiente para a substituição. O clique em acelerar deve baixar o RBF. */
const fallbackRbfFunding = makeTx(
  [{ txid: inputId(32), vout: 0 }],
  [{ value: 100000, script: recv[12].script }]
);
const txFallbackRbf = makeTx(
  [{ txid: fallbackRbfFunding.txid, vout: 0, sequence: 0xffffffff }],
  [
    { value: 96800, script: externalA },
    { value: 2200, script: change[8].script }
  ]
);

const scenario = [
  ...funding.map((item, i) => ({
    txid: item.txid, tx: item.tx, raw: item.raw, height: 700000 + i, label: 'funding ' + (i + 1)
  })),
  { txid: freeFunding.txid, tx: freeFunding.tx, raw: freeFunding.raw, height: 700100, label: 'funding livre' },
  { txid: fallbackFunding.txid, tx: fallbackFunding.tx, raw: fallbackFunding.raw, height: 700101, label: 'funding fallback' },
  { txid: fallbackRbfFunding.txid, tx: fallbackRbfFunding.tx, raw: fallbackRbfFunding.raw, height: 700102, label: 'funding fallback RBF' },
  { txid: txRbf.txid, tx: txRbf.tx, raw: txRbf.raw, height: 0, label: 'RBF sinalizado' },
  { txid: txCpfp.txid, tx: txCpfp.tx, raw: txCpfp.raw, height: 0, label: 'CPFP sem sinal' },
  { txid: txNoChange.txid, tx: txNoChange.tx, raw: txNoChange.raw, height: 0, label: 'CPFP sem troco' },
  { txid: txNoOwn.txid, tx: txNoOwn.tx, raw: txNoOwn.raw, height: 0, label: 'sem ação: só externos' },
  { txid: txChainParent.txid, tx: txChainParent.tx, raw: txChainParent.raw, height: 0, label: 'sem ação: troco gasto pela filha' },
  { txid: txChainChild.txid, tx: txChainChild.tx, raw: txChainChild.raw, height: 0, label: 'CPFP: entrada ainda pendente' },
  { txid: txMulti.txid, tx: txMulti.tx, raw: txMulti.raw, height: 0, label: 'CPFP: dois destinos externos' },
  { txid: txRbfRefused.txid, tx: txRbfRefused.tx, raw: txRbfRefused.raw, height: 0, label: 'RBF recusado: taxa já coberta' },
  { txid: txTinyChange.txid, tx: txTinyChange.tx, raw: txTinyChange.raw, height: 0, label: 'RBF recusado: troco insuficiente' },
  { txid: txFallback.txid, tx: txFallback.tx, raw: txFallback.raw, height: 0, label: 'RBF recusa, CPFP acelera' },
  { txid: txFallbackRbf.txid, tx: txFallbackRbf.tx, raw: txFallbackRbf.raw, height: 0, label: 'CPFP recusa, RBF substitui' }
];

const byTxid = new Map(scenario.map(item => [item.txid, item]));
const txs = Object.fromEntries(scenario.map(item => [item.txid, item.raw]));

function scriptsTouched(tx) {
  const out = new Set();
  for (const inp of tx.inputs) {
    const prev = byTxid.get(inp.txid);
    const prevOut = prev && prev.tx.outputs[inp.vout];
    if (prevOut) out.add(scripthash(prevOut.script));
  }
  for (const output of tx.outputs) out.add(scripthash(output.script));
  return out;
}

const histories = {};
function addHistory(script, txid, height) {
  const sh = scripthash(script);
  const list = histories[sh] || (histories[sh] = []);
  if (!list.some(e => e.tx_hash === txid)) list.push({ height, tx_hash: txid });
}
for (const item of scenario) {
  for (const inp of item.tx.inputs) {
    const prev = byTxid.get(inp.txid);
    const prevOut = prev && prev.tx.outputs[inp.vout];
    if (prevOut) addHistory(prevOut.script, item.txid, item.height);
  }
  for (const out of item.tx.outputs) addHistory(out.script, item.txid, item.height);
}

const pendingTxs = new Map();
const txScripts = new Map();
const labels = new Map();
for (const item of scenario) {
  labels.set(item.txid, item.label);
  txScripts.set(item.txid, scriptsTouched(item.tx));
  if (item.height === 0) pendingTxs.set(item.txid, { tx: item.tx, raw: item.raw, label: item.label });
}

let broadcastError = '';
let fake;

function removePending(txid) {
  const shs = txScripts.get(txid) || new Set();
  for (const sh of shs) {
    const hist = fake.histories.get(sh) || [];
    fake.histories.set(sh, hist.filter(e => e.tx_hash !== txid));
    const mem = fake.mempool.get(sh) || [];
    fake.mempool.set(sh, mem.filter(e => e.tx_hash !== txid));
  }
  fake.txs.delete(txid);
  pendingTxs.delete(txid);
  txScripts.delete(txid);
  labels.delete(txid);
  return shs;
}

/* Uma substituição conflita não só com a original, mas com toda filha dela. */
function withDescendants(ids) {
  const removed = new Set(ids);
  let changed = true;
  while (changed) {
    changed = false;
    for (const [txid, item] of pendingTxs) {
      if (removed.has(txid)) continue;
      if (item.tx.inputs.some(inp => removed.has(inp.txid))) {
        removed.add(txid);
        changed = true;
      }
    }
  }
  return removed;
}

function onBroadcast({ hex, txid, tx }) {
  const affected = new Set();
  const inputs = new Set(tx.inputs.map(inp => inp.txid + ':' + inp.vout));
  const conflicts = [];
  for (const [id, item] of pendingTxs) {
    if (item.tx.inputs.some(inp => inputs.has(inp.txid + ':' + inp.vout))) conflicts.push(id);
  }
  for (const id of withDescendants(conflicts)) {
    for (const sh of removePending(id)) affected.add(sh);
  }

  byTxid.set(txid, { tx, raw: hex });
  fake.txs.set(txid, hex);
  const shs = scriptsTouched(tx);
  txScripts.set(txid, shs);
  for (const sh of shs) {
    const hist = fake.histories.get(sh) || [];
    if (!hist.some(e => e.tx_hash === txid)) hist.push({ height: 0, tx_hash: txid });
    fake.histories.set(sh, hist);
    const mem = fake.mempool.get(sh) || [];
    if (!mem.some(e => e.tx_hash === txid)) mem.push({ height: 0, tx_hash: txid });
    fake.mempool.set(sh, mem);
    affected.add(sh);
  }
  pendingTxs.set(txid, { tx, raw: hex, label: 'transmitida' });
  labels.set(txid, 'transmitida');
  for (const sh of affected) fake.notify(sh);
}

function confirmPending(txid, height) {
  const item = pendingTxs.get(txid);
  if (!item) return false;
  const h = Number(height) || 800000;
  const shs = txScripts.get(txid) || new Set();
  for (const sh of shs) {
    const hist = fake.histories.get(sh) || [];
    for (const entry of hist) if (entry.tx_hash === txid) entry.height = h;
    const mem = fake.mempool.get(sh) || [];
    fake.mempool.set(sh, mem.filter(e => e.tx_hash !== txid));
  }
  pendingTxs.delete(txid);
  labels.set(txid, 'confirmada');
  for (const sh of shs) fake.notify(sh);
  return true;
}

fake = await startFakeElectrum({
  histories,
  txs,
  onBroadcast: event => onBroadcast(event)
});
setConnectOverride(nodeConnect);

const env = {
  ELECTRUM_SERVERS: '127.0.0.1:' + fake.port + ':tcp',
  ELECTRUM_TIMEOUT_MS: '5000'
};
const types = {
  '.html': 'text/html; charset=utf-8',
  '.css': 'text/css; charset=utf-8',
  '.js': 'text/javascript; charset=utf-8',
  '.json': 'application/json; charset=utf-8',
  '.txt': 'text/plain; charset=utf-8'
};

function json(res, status, data) {
  res.writeHead(status, Object.assign({}, SECURITY_HEADERS, {
    'Content-Type': 'application/json; charset=utf-8'
  }));
  res.end(JSON.stringify(data));
}

async function bodyOf(req) {
  let body = '';
  for await (const chunk of req) body += chunk;
  return body;
}

function devState() {
  return {
    xpub: USER,
    mnemonic: hd.mnemonic,
    electrum_port: fake.port,
    pending: [...pendingTxs].map(([txid, item]) => ({ txid, label: item.label })),
    broadcasts: fake.broadcasts.map(item => ({ txid: item.txid })),
    broadcast_error: broadcastError
  };
}

const server = http.createServer(async (req, res) => {
  try {
    const u = new URL(req.url, 'http://localhost');
    if (u.pathname.startsWith('/api/')) {
      const body = await bodyOf(req);
      if (u.pathname === '/api/dev/state') return json(res, 200, devState());
      if (u.pathname === '/api/dev/broadcast-error') {
        let data = {};
        try { data = body ? JSON.parse(body) : {}; } catch (e) {}
        broadcastError = String(data.error || '');
        fake.setBroadcastError(broadcastError);
        return json(res, 200, devState());
      }
      if (u.pathname === '/api/dev/confirm') {
        let data = {};
        try { data = body ? JSON.parse(body) : {}; } catch (e) {}
        const ok = confirmPending(String(data.txid || ''), data.height);
        return json(res, ok ? 200 : 404, Object.assign({ ok }, devState()));
      }
      const headers = {};
      if (body) headers['Content-Type'] = req.headers['content-type'] || 'application/json';
      const request = new Request('http://localhost' + u.pathname + u.search, {
        method: req.method, headers, body: body || undefined
      });
      const response = await worker.fetch(request, env);
      const respostaHeaders = {};
      for (const [name, value] of response.headers) respostaHeaders[name] = value;
      res.writeHead(response.status, respostaHeaders);
      res.end(await response.text());
      return;
    }
    if (u.pathname === '/dev-errors.js') {
      res.writeHead(200, Object.assign({}, SECURITY_HEADERS, {
        'Content-Type': 'text/javascript; charset=utf-8',
        'Cache-Control': 'no-store'
      }));
      res.end(devErrorsScript);
      return;
    }
    const file = u.pathname === '/' ? '/index.html' : u.pathname;
    const full = path.join(pub, file);
    if (!full.startsWith(pub + path.sep) || !fs.existsSync(full)) {
      res.writeHead(404, Object.assign({ 'Content-Type': 'text/plain; charset=utf-8' }, SECURITY_HEADERS));
      res.end('not found');
      return;
    }
    if (file === '/index.html') {
      const html = fs.readFileSync(full, 'utf8')
        .replace('</body>', '<script src="/dev-errors.js" defer></script>\n</body>');
      res.writeHead(200, Object.assign({}, SECURITY_HEADERS, {
        'Content-Type': 'text/html; charset=utf-8',
        'Cache-Control': 'no-store'
      }));
      res.end(html);
      return;
    }
    res.writeHead(200, Object.assign({}, SECURITY_HEADERS, {
      'Content-Type': types[path.extname(full)] || 'application/octet-stream'
    }));
    fs.createReadStream(full).pipe(res);
  } catch (e) {
    console.error(e);
    res.writeHead(500, SECURITY_HEADERS);
    res.end('erro interno');
  }
});

server.listen(8787, '127.0.0.1', () => {
  console.log('dev http://127.0.0.1:8787/ (electrum falso na porta ' + fake.port + ')');
  console.log('xpub: ' + USER);
  console.log('mnemonic: ' + hd.mnemonic);
  console.log('pendentes: ' + [...pendingTxs.values()].map(item => item.label).join(' · '));
});
