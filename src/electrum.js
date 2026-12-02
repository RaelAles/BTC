/* Cliente mínimo do protocolo Electrum (JSON-RPC 1.4) sobre TCP/TLS.
   Usa `connect()` de `cloudflare:sockets`; o transporte é injetável
   (setConnectOverride) para os testes rodarem em Node.

   Sem chave privada: a consulta é por scripthash = sha256(scriptPubKey)
   com os bytes invertidos. Métodos usados:
     server.version
     server.ping
     blockchain.scripthash.get_history
     blockchain.scripthash.get_mempool
     blockchain.scripthash.subscribe
     blockchain.estimatefee
     blockchain.transaction.get
     blockchain.transaction.broadcast (só no proxy, com a transação já
       conferida pelo navegador)
   Uma conexão responde a muitas consultas (pipelining), então não há o
   limite de subrequests do fetch. */
import BTC from './btc-core.js';

/* Verificados em 2026-12: respondem `server.version` por TLS, têm
   certificado válido e todos entregam estimativa, piso e incremento
   (`mempool.get_info`). O TLS é o padrão; o texto puro só entra quando pedido
   explicitamente com `:tcp` (o caminho da rede vê os endereços consultados).
   A ordem não decide nada: `openElectrum` abre todas em paralelo e fica com a
   que responder primeiro (o menor tempo de ida e volta). */
export const DEFAULT_SERVERS = [
  { host: 'electrum.jhoenicke.de', port: 50002, secure: true },
  { host: 'e.keff.org', port: 50002, secure: true },
  { host: 'fulcrum.grey.pw', port: 51002, secure: true },
  { host: 'electrum.diynodes.com', port: 50022, secure: true }
];

const DEFAULT_TIMEOUT = 8000;
const DEFAULT_CONNECT_TIMEOUT = 6000;
const DEFAULT_CONCURRENCY = 20;
const MAX_BUFFER = 8 * 1024 * 1024;
/* O runtime do Workers limita conexões de saída simultâneas (6); abrir uma
   lista longa de uma vez faria o `connect()` falhar por limite, não por rede. */
const MAX_PARALLEL_CONNECTS = 4;

export function scripthash(script) {
  if (!script || typeof script.length !== 'number' || !script.length) {
    throw new Error('script inválido para scripthash');
  }
  const bytes = script instanceof Uint8Array ? script : new Uint8Array(script);
  const h = BTC.sha256(bytes);
  let out = '';
  for (let i = h.length - 1; i >= 0; i--) out += h[i].toString(16).padStart(2, '0');
  return out;
}

/* "host:porta[:tls|:tcp],..." — TLS por padrão; texto puro só com `:tcp`
   explícito. IPv6 entra entre colchetes: "[::1]:50002:tls". */
export function parseServerList(text) {
  const out = [];
  for (const raw of String(text || '').split(',')) {
    const item = raw.trim();
    if (!item) continue;
    let host, portText, modeText;
    if (item[0] === '[') {
      const close = item.indexOf(']');
      if (close < 0) throw new Error('servidor Electrum inválido: ' + item);
      host = item.slice(1, close);
      const rest = item.slice(close + 1);
      const parts = rest[0] === ':' ? rest.slice(1).split(':') : [];
      if (!parts.length || parts.length > 2) {
        throw new Error('servidor Electrum inválido: ' + item);
      }
      portText = parts[0];
      modeText = parts[1];
    } else {
      const parts = item.split(':');
      if (parts.length > 3) throw new Error('servidor Electrum inválido: ' + item);
      host = parts[0];
      portText = parts[1];
      modeText = parts[2];
    }
    const port = Number(portText);
    if (!host || !portText || !Number.isInteger(port) || port <= 0 || port > 65535) {
      throw new Error('servidor Electrum inválido: ' + item);
    }
    const mode = String(modeText || 'tls').toLowerCase();
    if (mode !== 'tls' && mode !== 'tcp') {
      throw new Error('transporte inválido em ' + item + ' (use tls ou tcp)');
    }
    out.push({ host, port, secure: mode === 'tls' });
  }
  if (!out.length) throw new Error('lista de servidores Electrum vazia');
  return out;
}

let connectOverride = null;
/* Seam de teste: em Node não existe `cloudflare:sockets`. */
export function setConnectOverride(fn) { connectOverride = fn || null; }

async function loadConnect() {
  if (connectOverride) return connectOverride;
  const mod = await import('cloudflare:sockets');
  return mod.connect;
}

function withDeadline(promise, ms, message) {
  let timer = null;
  const timeout = new Promise((_, reject) => {
    timer = setTimeout(() => reject(new Error(message)), ms);
  });
  return Promise.race([promise, timeout]).finally(() => {
    if (timer !== null) clearTimeout(timer);
  });
}

export class ElectrumClient {
  constructor(socket, info, opts) {
    const o = opts || {};
    this.socket = socket;
    this.server = { host: info.host, port: info.port, secure: !!info.secure };
    this.timeoutMs = Number(o.timeoutMs) || DEFAULT_TIMEOUT;
    this.version = null;
    this.nextId = 0;
    this.pending = new Map();
    this.buffer = '';
    this.dead = null;
    this.decoder = new TextDecoder();
    this.encoder = new TextEncoder();
    this.writer = socket.writable.getWriter();
    this.reader = socket.readable.getReader();
    this.writeQueue = Promise.resolve();
    this.onNotification = null;
    this.connectMs = null;
    this.pump = this._read();
  }

  get name() { return this.server.host + ':' + this.server.port; }

  _fail(err) {
    if (this.dead) return;
    this.dead = err instanceof Error ? err : new Error('' + err);
    for (const [, p] of this.pending) {
      clearTimeout(p.timer);
      p.reject(this.dead);
    }
    this.pending.clear();
    try { if (this.socket.close) this.socket.close(); } catch (e) {}
    try { this.reader.cancel().catch(() => {}); } catch (e) {}
    try { this.writer.close().catch(() => {}); } catch (e) {}
  }

  _line(line) {
    let msg;
    try { msg = JSON.parse(line); } catch (e) { return this._fail(new Error('resposta não-JSON do Electrum')); }
    const list = Array.isArray(msg) ? msg : [msg];
    for (const m of list) {
      if (!m || typeof m !== 'object') continue;
      if (m.method && m.id === undefined) {
        if (this.onNotification) {
          try { this.onNotification(m.method, m.params || []); } catch (e) {}
        }
        continue; // notificação (scripthash.subscribe, headers.subscribe)
      }
      const p = this.pending.get(m.id);
      if (!p) continue; // notificação ou resposta já expirada
      this.pending.delete(m.id);
      clearTimeout(p.timer);
      if (m.error) {
        p.reject(new Error((p.method || 'electrum') + ': ' + (m.error.message || JSON.stringify(m.error))));
      } else {
        p.resolve(m.result);
      }
    }
  }

  async _read() {
    try {
      for (;;) {
        const chunk = await this.reader.read();
        if (chunk.done) break;
        this.buffer += this.decoder.decode(chunk.value, { stream: true });
        if (this.buffer.length > MAX_BUFFER) throw new Error('resposta grande demais do Electrum');
        let cut;
        while ((cut = this.buffer.indexOf('\n')) >= 0) {
          const line = this.buffer.slice(0, cut).trim();
          this.buffer = this.buffer.slice(cut + 1);
          if (line) this._line(line);
        }
      }
      this._fail(new Error('conexão Electrum encerrada pelo servidor'));
    } catch (e) {
      this._fail(e);
    }
  }

  _write(text) {
    const data = this.encoder.encode(text);
    this.writeQueue = this.writeQueue.then(() => this.writer.write(data));
    return this.writeQueue;
  }

  request(method, params) {
    if (this.dead) return Promise.reject(this.dead);
    const id = ++this.nextId;
    const promise = new Promise((resolve, reject) => {
      const timer = setTimeout(() => {
        /* só este pedido falha: derrubar a conexão por um timeout de
           consulta matava todos os pedidos em voo de um lote. O socket
           continua válido; uma resposta atrasada cai no `pending` vazio.
           Falha de socket é outra coisa: _read/_write chamam _fail. */
        this.pending.delete(id);
        reject(new Error('timeout de ' + this.timeoutMs + ' ms em ' + method));
      }, this.timeoutMs);
      this.pending.set(id, { resolve, reject, timer, method });
    });
    this._write(JSON.stringify({ id, method, params: params || [] }) + '\n')
      .catch(e => this._fail(e));
    return promise;
  }

  /* Pipelining com janela: mantém `concurrency` pedidos em voo, devolve na ordem. */
  async requestMany(items, concurrency) {
    const limit = Math.max(1, Number(concurrency) || DEFAULT_CONCURRENCY);
    const out = new Array(items.length);
    let cursor = 0;
    const worker = async () => {
      for (;;) {
        const i = cursor++;
        if (i >= items.length) return;
        out[i] = await this.request(items[i].method, items[i].params);
      }
    };
    const workers = [];
    for (let k = 0; k < Math.min(limit, items.length); k++) workers.push(worker());
    await Promise.all(workers);
    return out;
  }

  async serverVersion(label) {
    this.version = await this.request('server.version', [label || 'btc/1.0', '1.4']);
    return this.version;
  }

  async ping() {
    return await this.request('server.ping', []);
  }

  async close() {
    if (this.dead) {
      this.dead = this.dead || new Error('fechado');
      return;
    }
    this.dead = new Error('conexão Electrum fechada pelo cliente');
    for (const [, p] of this.pending) {
      clearTimeout(p.timer);
      p.reject(this.dead);
    }
    this.pending.clear();
    try { await this.socket.close(); } catch (e) {}
  }
}

/* Abre conexões com os servidores em rodadas de até MAX_PARALLEL_CONNECTS e
   fica com a que terminar primeiro o `server.version` — o "ping" medido do
   Worker (handshake TLS + versão), não do navegador. As perdedoras são
   fechadas assim que respondem; sem lista, sem conexão. */
export async function openElectrum(opts) {
  const o = opts || {};
  const servers = o.servers || DEFAULT_SERVERS;
  const connectTimeoutMs = Number(o.connectTimeoutMs) || DEFAULT_CONNECT_TIMEOUT;
  const timeoutMs = Number(o.timeoutMs) || DEFAULT_TIMEOUT;
  const label = o.label || 'btc/1.0';

  let connectFn;
  try {
    connectFn = await loadConnect();
  } catch (e) {
    throw new Error('TCP indisponível neste runtime (cloudflare:sockets): ' +
      (e && e.message ? e.message : e));
  }
  if (typeof connectFn !== 'function') throw new Error('connect() TCP indisponível neste runtime');
  if (!servers.length) throw new Error('nenhum servidor Electrum configurado');

  const failures = [];

  const attempt = async (server) => {
    const started = Date.now();
    let socket = null;
    let client = null;
    try {
      socket = connectFn({ hostname: server.host, port: server.port },
        server.secure ? { secureTransport: 'on' } : {});
      await withDeadline(Promise.resolve(socket.opened), connectTimeoutMs,
        'timeout de conexão com ' + server.host + ':' + server.port);
      client = new ElectrumClient(socket, server, { timeoutMs });
      await client.serverVersion(label);
      client.connectMs = Date.now() - started;
      return client;
    } catch (e) {
      failures.push(server.host + ':' + server.port + ' → ' + (e && e.message ? e.message : e));
      if (client) { try { await client.close(); } catch (_) {} }
      else if (socket) { try { await socket.close(); } catch (_) {} }
      return null;
    }
  };

  /* Corre em rodadas: a próxima só começa se todas as desta falharem. */
  let winner = null;
  for (let start = 0; start < servers.length && !winner; start += MAX_PARALLEL_CONNECTS) {
    const round = servers.slice(start, start + MAX_PARALLEL_CONNECTS);
    winner = await new Promise((resolve) => {
      let pending = round.length;
      let settled = false;
      const finish = (client) => {
        if (settled) {
          /* Chegou depois do vencedor: fecha para não deixar conexão solta. */
          if (client) client.close().catch(() => {});
          return;
        }
        if (client) { settled = true; resolve(client); return; }
        if (--pending === 0) { settled = true; resolve(null); }
      };
      for (const server of round) {
        attempt(server).then(finish, () => finish(null));
      }
    });
  }
  if (winner) return winner;
  const err = new Error('nenhum servidor Electrum respondeu: ' + failures.join('; '));
  err.failures = failures;
  throw err;
}

/* Histórico + mempool de vários scripts numa conexão só.
   Devolve, por script, um Map txid → altura (0 = mempool). */
export async function historiesMany(client, scripts, opts) {
  const o = opts || {};
  const shs = scripts.map(s => scripthash(s));
  const items = [];
  for (const sh of shs) {
    items.push({ method: 'blockchain.scripthash.get_history', params: [sh] });
    items.push({ method: 'blockchain.scripthash.get_mempool', params: [sh] });
  }
  const out = await client.requestMany(items, o.concurrency);
  return shs.map((sh, i) => {
    const heights = new Map();
    for (const h of (out[i * 2] || [])) {
      if (h && h.tx_hash) heights.set(h.tx_hash, Number(h.height) > 0 ? Number(h.height) : 0);
    }
    for (const m of (out[i * 2 + 1] || [])) {
      if (m && m.tx_hash && !heights.has(m.tx_hash)) heights.set(m.tx_hash, 0);
    }
    return { scripthash: sh, heights, txids: [...heights.keys()], txCount: heights.size };
  });
}

/* Transações cruas (hex) em lote. Tolera txid que sumiu (mempool que caiu,
   reorg): devolve o que veio e o erro por txid, sem derrubar o lote. */
export async function transactionsMany(client, txids, opts) {
  const o = opts || {};
  const limit = Math.max(1, Number(o.concurrency) || 8);
  const raw = new Map();
  const errors = new Map();
  if (typeof client.requestManySettled === 'function') {
    const settled = await client.requestManySettled(txids.map(txid => ({
      method: 'blockchain.transaction.get', params: [txid]
    })));
    settled.forEach((item, i) => {
      const txid = txids[i];
      if (item.status === 'fulfilled') raw.set(txid, item.value);
      else errors.set(txid, item.reason && item.reason.message ? item.reason.message : '' + item.reason);
    });
    return { raw, errors };
  }
  let cursor = 0;
  const worker = async () => {
    for (;;) {
      const i = cursor++;
      if (i >= txids.length) return;
      const txid = txids[i];
      try { raw.set(txid, await client.request('blockchain.transaction.get', [txid])); }
      catch (e) { errors.set(txid, e && e.message ? e.message : '' + e); }
    }
  };
  const workers = [];
  for (let k = 0; k < Math.min(limit, txids.length); k++) workers.push(worker());
  await Promise.all(workers);
  return { raw, errors };
}

/* Taxa ao vivo: só o `blockchain.estimatefee` do Bitcoin Core.

   O valor vem em BTC/kvB e é usado como veio, sem histograma, mediana,
   corte de fila ou passo de arredondamento. O alvo é 2 blocos porque o Core
   se recusa a estimar 1 ("It's not possible to get reasonable estimates for
   confTarget of 1").

   O estimador é histórico: olha o que os blocos já minerados cobraram, não a
   fila atual. Por isso pode ficar acima da fila quando ela está baixa e
   abaixo quando ela sobe. É a única fonte de taxa do projeto; não há
   fallback para histograma.

   O valor NÃO é arredondado: BTC/kvB × 1e8 dá sat/kvB inteiro exato (é a
   unidade em que o servidor de fato responde: 1926, 970, 112), e `sat_per_vb`
   é só a leitura ÷1000. Arredondar a taxa antes de multiplicar pela vsize
   erra sempre para cima, então o PSBT recebe o valor exato e arredonda
   apenas a taxa final, em satoshis (ver `feeSats` em psbt.js).

   `levels` (o que a tela escolhe e o PSBT usa) pode ficar abaixo de 1 sat/vB:
   não há piso econômico na carteira, só o piso de relay. `floored` marca o
   nível abaixo do piso padrão atual do Bitcoin Core (`-minrelaytxfee` =
   0,1 sat/vB desde a v30) e a tela mostra o aviso para o nível escolhido. */
export const ESTIMATE_TARGETS = { next: 2 };

/* Piso de relay padrão do Bitcoin Core (`-minrelaytxfee`): 100 sat/kvB =
   0,1 sat/vB desde a v30 (nas versões anteriores era 1000 sat/kvB). É também
   o `-incrementalrelayfee` padrão da v30 (o incremento do RBF) e o valor de
   reserva quando o servidor não responde à consulta da margem. */
export const RELAY_MIN_KVB = 100;

/* Teto para o piso/margem vindos do servidor. O RBF usa o incremento como
   taxa extra tirada do troco; sem teto, uma resposta não autenticada de
   `incrementalrelayfee` (ex. 0,001 BTC/kvB = 100 sat/vB) faria o usuário
   pagar muito mais do que a taxa alvo escolhida. Acima do teto o valor é
   descartado e vale o padrão do projeto. */
export const MAX_RELAY_KVB = 10000;

export async function estimateFees(client) {
  const keys = Object.keys(ESTIMATE_TARGETS);
  // um nível que o servidor não estima vira null (a tela desabilita aquele
  // nível); não há outra fonte de taxa.
  const [values, relay] = await Promise.all([
    Promise.all(keys.map(k =>
      client.request('blockchain.estimatefee', [ESTIMATE_TARGETS[k]]).catch(() => null)
    )),
    estimateRelayFees(client)
  ]);
  const levels = {};
  const satPerKvb = {};
  const satPerVb = {};
  const floored = {};
  keys.forEach((k, i) => {
    const v = Number(values[i]);
    // × 1e8 em vez de × 1e5: sat/kvB é inteiro e exato; 0.0000097 * 1e5 daria
    // 0.9700000000000001, e sat/vB só existe para a tela
    const kvb = Number.isFinite(v) && v > 0 ? Math.round(v * 1e8) : null;
    satPerKvb[k] = kvb;
    satPerVb[k] = kvb === null ? null : kvb / 1000;
    floored[k] = kvb !== null && kvb < relay.minRelayKvb;
    levels[k] = kvb === null ? null : kvb / 1000;
  });
  return {
    levels,
    targets: { ...ESTIMATE_TARGETS },
    sat_per_kvb: satPerKvb,
    sat_per_vb: satPerVb,
    floored,
    relay_min_kvb: relay.minRelayKvb,
    incremental_relay_kvb: relay.kvb,
    relay_source: relay.source,
    unit: 'sat/vB',
    source: 'electrum',
    updated_at: new Date().toISOString()
  };
}

/* BTC/kvB (o formato do Electrum/Core para taxa) → sat/kvB inteiro, a unidade
   do projeto. null/ausente não vira 0: um campo que o servidor não mandou não
   é uma margem zero. Valor acima de MAX_RELAY_KVB também vira null: é
   resposta absurda de servidor não autenticado, não taxa de mercado. */
function satKvbOf(btcPerKvb) {
  if (btcPerKvb == null || btcPerKvb === '') return null;
  const n = Number(btcPerKvb);
  if (!Number.isFinite(n) || n < 0) return null;
  const kvb = Math.round(n * 1e8);
  return kvb <= MAX_RELAY_KVB ? kvb : null;
}

/* Consulta as taxas em todos os servidores ao mesmo tempo e devolve o
   primeiro conjunto completo (estimativa + piso + incremento), sem esperar os
   demais. Cada servidor usa a própria conexão; quem responde primeiro vence e
   as outras são fechadas. `reuse` aceita clientes já abertos (o do Durable
   Object), que não são fechados aqui. Sem resposta de nenhum, o erro lista as
   falhas. */
export async function estimateFeesFirst(servers, opts) {
  const o = opts || {};
  const list = Array.isArray(servers) ? servers : [];
  if (!list.length) throw new Error('nenhum servidor Electrum configurado');
  const timeoutMs = Number(o.timeoutMs) || DEFAULT_TIMEOUT;
  const connectTimeoutMs = Number(o.connectTimeoutMs) || DEFAULT_CONNECT_TIMEOUT;
  const reuse = o.reuse instanceof Map ? o.reuse : new Map();
  const failures = [];
  let pending = list.length;
  let settled = false;
  let partial = null;

  /* O erro de `openElectrum` já lista cada servidor; repassar as falhas
     evita repetir o host duas vezes na mensagem final. */
  const noteFailure = (server, e) => {
    if (e && Array.isArray(e.failures) && e.failures.length) failures.push(...e.failures);
    else failures.push(server.host + ':' + server.port + ' → ' + (e && e.message ? e.message : e));
  };

  const closeQuietly = (client) => {
    try { Promise.resolve(client.close()).catch(() => {}); } catch (e) {}
  };
  const closeIfOwned = (result) => {
    if (result && !result.borrowed) closeQuietly(result.client);
  };
  const hasEstimate = (fees) => {
    const levels = (fees && fees.levels) || {};
    return Object.keys(levels).some(k => levels[k] != null);
  };

  const attempt = async (server) => {
    const key = server.host + ':' + server.port;
    let client = reuse.get(key) || null;
    const borrowed = !!client;
    try {
      if (!client) client = await openElectrum({ servers: [server], timeoutMs, connectTimeoutMs });
      const fees = await estimateFees(client);
      return { fees, client, borrowed };
    } catch (e) {
      noteFailure(server, e);
      if (client && !borrowed) closeQuietly(client);
      return null;
    }
  };

  /* Resposta sem estimativa (servidor que não estima) não encerra a corrida:
     fica guardada como reserva e vale o primeiro com estimativa. Se nenhum
     estimar, vale a primeira resposta — a tela mostra "taxa indisponível". */
  const race = new Promise((resolve) => {
    for (const server of list) {
      attempt(server).then((result) => {
        pending--;
        if (settled) { closeIfOwned(result); return; }
        if (result && hasEstimate(result.fees)) {
          settled = true;
          if (result !== partial) closeIfOwned(partial);
          resolve(result);
          return;
        }
        if (result) {
          if (!partial) partial = result;
          else closeIfOwned(result);
        }
        if (pending === 0) { settled = true; resolve(partial); }
      }, (e) => {
        /* Defesa: exceção dentro do callback não pode virar unhandled
           rejection nem deixar a corrida pendurada. */
        noteFailure(server, e);
        pending--;
        if (settled) return;
        if (pending === 0) { settled = true; resolve(partial); }
      });
    }
  });

  /* Prazo global: cada tentativa já tem timeout de conexão e de consulta,
     mas sem teto a corrida inteira pode passar do prazo do navegador. O piso
     de relay pode exigir duas consultas (mempool.get_info e depois
     blockchain.relayfee), daí 2 × timeoutMs. */
  const deadlineMs = connectTimeoutMs + 2 * timeoutMs;
  let winner = null;
  try {
    winner = await withDeadline(race, deadlineMs, 'timeout ao consultar as taxas');
  } catch (e) {
    settled = true;
    if (!partial && !failures.length) failures.push(e && e.message ? e.message : '' + e);
    winner = partial;
  }

  if (winner) {
    closeIfOwned(winner);
    return winner.fees;
  }
  const err = new Error('nenhum servidor Electrum respondeu: ' + failures.join('; '));
  err.failures = failures;
  throw err;
}

/* Piso de relay e margem de substituição do servidor, consultados e não
   decididos no projeto. `mempool.get_info` (protocolo 1.6, implementado pelo
   Fulcrum) devolve `minrelaytxfee` e `incrementalrelayfee` do bitcoind — o
   piso do aviso e o incremento que o RBF precisa pagar. Sem esse método,
   `blockchain.relayfee` (1.4) devolve o piso de relay do servidor, usado
   também como margem (na v30 os dois padrões coincidem). Sem nenhum dos dois,
   fica o valor de reserva; a tela não impede o RBF por falta de resposta. */
export async function estimateRelayFees(client) {
  const info = await client.request('mempool.get_info', []).catch(() => null);
  const minRelay = satKvbOf(info && info.minrelaytxfee);
  const incremental = satKvbOf(info && info.incrementalrelayfee);
  if (minRelay !== null || incremental !== null) {
    const min = minRelay !== null ? minRelay : incremental;
    return {
      kvb: incremental !== null ? incremental : min,
      minRelayKvb: min,
      source: 'mempool.get_info'
    };
  }
  const relay = satKvbOf(await client.request('blockchain.relayfee', []).catch(() => null));
  if (relay !== null) return { kvb: relay, minRelayKvb: relay, source: 'blockchain.relayfee' };
  return { kvb: RELAY_MIN_KVB, minRelayKvb: RELAY_MIN_KVB, source: 'default' };
}
