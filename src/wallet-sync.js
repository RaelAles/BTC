/* Varredura e estado de uma carteira — roda no navegador, que deriva os
   endereços da xpub localmente. O servidor nunca vê a xpub; ele recebe só
   scripthashes, txids e transações cruas.

   Fonte única: servidor Electrum, por scripthash, como Electrum e Sparrow:
   get_history + get_mempool + transaction.get (crua), parse local, conta de
   UTXO. Endereços e transações vivem só na memória desta varredura: nada é
   gravado no navegador nem no servidor. Ao fechar a tela, tudo se perde e a
   próxima abertura refaz a varredura do zero. */
import { chainNode, deriveChild, accountPathOf, TYPE_INFO } from './derivation.js';
import { historiesMany, transactionsMany, RELAY_MIN_KVB, MAX_RELAY_KVB } from './electrum.js';
import { totalsForScripts, utxosForScripts } from './address-totals.js';
import { preparePsbt, sendLimits, prepareCpfpPsbt, feeRateKvb, feeSats, DUST_SATS } from './psbt.js';
import BTC from './btc-core.js';

const DEFAULT_GAP = 50;

/* Margem de substituição em sat/kvB. Vem da consulta ao servidor; valor
   ausente, nulo ou inválido cai no padrão. 0 é válido: o servidor pode dizer
   que não cobra incremento. Acima do teto do projeto também cai no padrão:
   o valor vira taxa extra tirada do troco no RBF. */
function relayIncrementKvb(value) {
  if (value == null || value === '') return RELAY_MIN_KVB;
  const n = Number(value);
  return Number.isFinite(n) && n >= 0 && n <= MAX_RELAY_KVB ? Math.round(n) : RELAY_MIN_KVB;
}
const TYPES = ['bip86', 'bip84', 'bip49', 'bip44'];

/* A varredura não tem teto de endereços: o fim de cada ramo é a margem de
   `gap` endereços vazios. O lote limita só quanto trabalho uma requisição
   faz por vez, para a tela mostrar progresso e continuar depois. */
const SCAN_BATCH = 200;
const HIST_CONCURRENCY = 100;
const TX_CONCURRENCY = 50;
/* Teto de ancestrais do relay (`limitancestorcount`, 25 no padrão do Core —
   padrão de nó, não constante de protocolo), contando a própria transação: o
   Core exige `ancestrais + 1 <= 25`, então a filha do CPFP aceita no máximo 24
   pendentes no pacote — o pai e mais 23. Acima disso a cadeia não propaga, e o
   pacote para de descer e recusa em vez de conferir uma cadeia impossível. O
   relay também limita o tamanho dos ancestrais (`limitancestorsize`, 101 kvB no
   padrão do Core): 24 pendentes podem caber na contagem e não no tamanho, então
   a soma das vsize do pacote é conferida contra esse teto antes de montar. */
const CPFP_ANCESTOR_MAX = 25;
const CPFP_ANCESTORSIZE_MAX = 101000;

function now() { return new Date().toISOString(); }
function hex(bytes) { return BTC.bytesToHex(bytes); }

function rowKey(type, chain) { return type + ':' + chain; }

/* Altura da atividade mais recente de uma linha: o maior bloco em que o
   endereço aparece. O mempool (altura 0) é atividade pendente e vale como a
   mais recente de todas, à frente de qualquer bloco confirmado. */
function activityOf(row) {
  let height = 0;
  let pending = 0;
  for (const h of row.heights.values()) {
    if (h > 0) {
      if (h > height) height = h;
    } else {
      pending = 1;
    }
  }
  return { height, pending };
}

/* ---------- scanner ---------- */

export class WalletScanner {
  constructor({ account, client, gap, fingerprint }) {
    this.account = account;
    this.client = client;
    this.gap = Math.max(1, Number(gap) || DEFAULT_GAP);
    this.fingerprint = fingerprint || null;
    this.rows = new Map();
    this.txCache = new Map();   // txid -> hex cru conferido contra o txid
    this.txParsed = new Map();  // txid -> transação decodificada do cache
    this.infoCache = new Map(); // txid -> resumo da transação, invalidado por aviso
    this.chainNodes = new Map();
    this.byScript = new Map();
    this.bySh = new Map();
    this.shCache = new Map();
    /* Endereços de troco já reservados por PSBTs pendentes nesta sessão:
       dois PSBTs montados antes da transmissão não repetem o mesmo troco.
       Cada chave tem dono/refcount: uma prévia que reutiliza a linha de um
       PSBT baixado não pode apagar a reserva dele ao ser descartada. */
    this.changeReservations = new Map();
  }

  async init() {
    for (const type of TYPES) for (const chain of [0, 1]) {
      if (!this.rows.has(rowKey(type, chain))) this.rows.set(rowKey(type, chain), new Map());
    }
    this.fingerprint = this.account
      ? BTC.bytesToHex(BTC.hash160(this.account.pub)).slice(0, 8)
      : null;
    this.reindex();
    return this;
  }

  reindex() {
    this.byScript = new Map();
    this.bySh = new Map();
    for (const rows of this.rows.values()) {
      for (const r of rows.values()) {
        if (!r.script) continue;
        this.byScript.set(r.script, r);
        this.bySh.set(this.sh(r.script), r);
      }
    }
  }

  sh(script) {
    let sh = this.shCache.get(script);
    if (!sh) {
      sh = shOf(script);
      this.shCache.set(script, sh);
    }
    return sh;
  }

  /* Scripthashes que precisam ser observados: os usados (para detectar
     gastos) e a cauda de gap de cada ramo (para detectar novos
     recebimentos). Endereços vazios fora da cauda não são assinados. */
  scriptsForWatch() {
    const out = [];
    for (const rows of this.rows.values()) {
      const { lastUsed, maxIdx } = this.lastUsedOf(rows);
      for (const r of rows.values()) {
        if (r.used || (r.idx > lastUsed && r.idx <= maxIdx)) out.push(this.sh(r.script));
      }
    }
    return out;
  }

  /* Guarda a promessa, não o resultado: dois pedidos simultâneos do mesmo
     ramo não repetem a conta. Uma promessa rejeitada sai do cache para não
     envenenar todas as linhas daquele ramo pelo resto da sessão. */
  async chainNodeFor(chain) {
    if (!this.chainNodes.has(chain)) {
      const p = chainNode(this.account, chain);
      this.chainNodes.set(chain, p);
      p.catch(() => { if (this.chainNodes.get(chain) === p) this.chainNodes.delete(chain); });
    }
    return this.chainNodes.get(chain);
  }

  async makeRow(type, chain, idx) {
    const cn = await this.chainNodeFor(chain);
    const a = await deriveChild(type, cn, chain, idx, accountPathOf(this.account));
    return {
      account_type: type, chain, idx, address: a.address, path: a.path,
      script: BTC.bytesToHex(a.script), pub: BTC.bytesToHex(a.pub),
      kind: (TYPE_INFO[type] || {}).kind || 'p2wpkh',
      used: 0, balance: 0, received: 0, spent: 0, tx_count: 0,
      confirmed: 0, pendingIn: 0, pendingOut: 0, thirdIn: 0,
      heights: new Map(), txids: [], stale: false
    };
  }

  async queryRows(rows, concurrency) {
    if (!rows.length) return;
    const hist = await historiesMany(this.client, rows.map(r => BTC.hexToBytes(r.script)),
      { concurrency: concurrency || HIST_CONCURRENCY });
    rows.forEach((r, i) => {
      const h = hist[i];
      r.heights = h.heights;
      r.txids = h.txids;
      r.tx_count = h.txCount;
      r.used = h.txCount > 0 ? 1 : 0;
    });
  }

  lastUsedOf(rows) {
    let lastUsed = -1;
    let maxIdx = -1;
    for (const r of rows.values()) {
      if (r.idx > maxIdx) maxIdx = r.idx;
      if (r.used && r.idx > lastUsed) lastUsed = r.idx;
    }
    return { lastUsed, maxIdx };
  }

  /* Conta de UTXO a partir das transações cruas (cache em memória). */
  async recompute() {
    const heights = new Map();
    const scripts = new Set();
    for (const r of this.byScript.values()) {
      if (!r.txids.length) continue;
      scripts.add(r.script);
      for (const [txid, h] of r.heights) if (!heights.has(txid)) heights.set(txid, h);
    }

    let totals = new Map();
    const errors = new Map();
    let entries = [];
    if (heights.size) {
      const cached = new Map();
      for (const txid of heights.keys()) {
        const raw = this.txCache.get(txid);
        if (raw) cached.set(txid, raw);
      }
      const missing = [...heights.keys()].filter(t => !cached.has(t));
      const fetched = missing.length
        ? await transactionsMany(this.client, missing, { concurrency: TX_CONCURRENCY })
        : { raw: new Map(), errors: new Map() };
      /* Só entra no cache o hex que confere com o txid pedido: a conferência
         fica na inserção, não em cada consumidor. */
      for (const [txid, raw] of fetched.raw) this.cacheRaw(txid, raw);
      for (const [txid, msg] of fetched.errors) errors.set(txid, msg);
      /* transação nova muda o índice de saídas e a conta das vizinhas:
         zera o resumo em cache para o payload recalcular tudo uma vez */
      if (fetched.raw.size) this.infoCache.clear();

      for (const [txid, raw] of [...cached, ...fetched.raw]) {
        try {
          /* Hex de outra transação é tratado como transação faltando (vira
             erro e trava PSBT), nunca como os valores da transação pedida. */
          const tx = readTxChecked(txid, raw);
          if (!tx) throw new Error('transação ilegível');
          entries.push({
            txid, height: heights.get(txid) || 0, outputs: tx.outputs, inputs: tx.inputs,
            vsize: BTC.vsizeOf(tx), locktime: tx.locktime
          });
        } catch (e) {
          errors.set(txid, 'transação ilegível');
        }
      }
      /* confirmação de uma transação já conhecida muda a altura (e o
         pendente) sem baixar nada novo: o resumo em cache tem de cair */
      for (const tx of entries) {
        const info = this.infoCache.get(tx.txid);
        if (info && Number(info.height) !== (Number(tx.height) || 0)) this.infoCache.delete(tx.txid);
      }
      totals = totalsForScripts(entries, scripts);
    }
    /* UTXOs = saídas nossas que nenhuma transação conhecida gastou. Só são
       usados para montar PSBT; se faltou transação, prepare() recusa. */
    this.utxos = utxosForScripts(entries, scripts);
    /* Índices em memória para o extrato por transação e para o CPFP. O mapa
       de saídas cobre TODAS as saídas conhecidas (inclusive as externas),
       porque o valor de uma entrada nossa vem da transação anterior. */
    this.entries = entries;
    this.entryByTxid = new Map(entries.map(tx => [tx.txid, tx]));
    this.outpointIndex = new Map();
    for (const tx of entries) {
      for (let vout = 0; vout < tx.outputs.length; vout++) {
        const out = tx.outputs[vout];
        this.outpointIndex.set(tx.txid + ':' + vout, {
          txid: tx.txid, vout, value: Number(out.value) || 0,
          script: hex(out.script), height: tx.height || 0
        });
      }
    }
    this.utxoByKey = new Map(this.utxos.map(u => [u.txid + ':' + u.vout, u]));

    /* Disponível = saída confirmada não gasta + troco de transação nossa
       ainda pendente. O troco é uma saída da mesma transação do envio e some
       do saldo até confirmar, então ele entra aqui: pode ser gasto antes
       (gasto encadeado). Pagamento de terceiro no mempool (height 0, own
       false) não entra: fica como pendente de entrada e só conta depois da
       confirmação. É a mesma base que o envio usa. */
    const availableByScript = new Map();
    const thirdInByScript = new Map();
    for (const u of this.utxos) {
      if (u.height > 0 || u.own) {
        availableByScript.set(u.script, (availableByScript.get(u.script) || 0) + u.value);
      } else {
        thirdInByScript.set(u.script, (thirdInByScript.get(u.script) || 0) + u.value);
      }
    }

    for (const r of this.byScript.values()) {
      if (r.txids.some(t => errors.has(t))) {
        // sem a transação não fecha a conta: mantém o último valor calculado
        r.stale = true;
        r.used = r.txids.length ? 1 : 0;
        r.tx_count = r.txids.length;
        continue;
      }
      const t = totals.get(r.script);
      /* `received` e `spent` são o confirmado; `balance` é o disponível
         (confirmado não gasto + troco nosso ainda pendente). O mempool fica
         em pendingIn/pendingOut (brutos, para a tela do extrato) e
         thirdIn (entrada de terceiro que ainda não conta). */
      r.received = t ? t.receivedConfirmed : 0;
      r.spent = t ? t.spentConfirmed : 0;
      r.balance = availableByScript.get(r.script) || 0;
      r.tx_count = t ? t.txCount : 0;
      r.confirmed = t ? t.confirmed : 0;
      r.pendingIn = t ? t.unconfirmedIn : 0;
      r.pendingOut = t ? t.unconfirmedOut : 0;
      r.thirdIn = thirdInByScript.get(r.script) || 0;
      r.used = r.tx_count ? 1 : 0;
      r.stale = false;
    }

    if (errors.size) this.errors = errors;
    else this.errors = null;
    return totals;
  }

  /* Resumo de uma transação para o extrato por txid. `own_inputs` e
     `own_outputs` guardam a linha derivada (com pub/chave) só para o CPFP;
     `publicTransaction` remove o que não precisa ir ao navegador. O
     resultado fica em `infoCache` (por txid) até um aviso do Electrum tocar
     um scripthash dessa transação: sem isso, cada payload refazia
     `addressFromScript` para todas as saídas de todas as transações. */
  infoOf(entry) {
    let info = this.infoCache.get(entry.txid);
    if (!info) {
      info = this.transactionInfo(entry);
      this.infoCache.set(entry.txid, info);
    }
    return info;
  }

  /* Transação crua do cache, conferida contra o txid antes de qualquer valor
     sair dela. O hex de um ancestral não entra no PSBT, então essa conferência
     é o único contrapeso a um servidor que devolva valores deflacionados (o
     que reduziria a taxa do pacote e aumentaria a taxa paga pela filha). O
     parse fica memoizado por txid: `inputsValue` consulta uma saída por
     entrada e sem isso o mesmo hex seria decodificado N vezes. */
  cachedTx(txid) {
    const parsed = this.txParsed.get(txid);
    if (parsed) return parsed;
    const raw = this.txCache.get(txid);
    if (raw == null) return null;
    const tx = readTxChecked(txid, raw);
    if (!tx) return null;
    this.txParsed.set(txid, tx);
    return tx;
  }

  /* Guarda o hex no cache só depois de conferir o txid. A conferência mora na
     inserção, não em cada consumidor: todo caminho que grava hex (varredura,
     CPFP, RBF e envio) passa por aqui, então o cache inteiro é hex conferido.
     Devolve a transação decodificada, ou null sem gravar nada quando o hex é
     ilegível ou é de outra transação. */
  cacheRaw(txid, rawHex) {
    const parsed = readTxChecked(txid, rawHex);
    if (!parsed) return null;
    this.txCache.set(txid, rawHex);
    this.txParsed.set(txid, parsed);
    return parsed;
  }

  /* Os mesmos bytes que `cachedTx` conferiu, para quem precisa do hex cru: o
     `non_witness_utxo` do pai no PSBT. Hex que não corresponde ao txid não
     sai daqui. */
  cachedRaw(txid) {
    if (!this.cachedTx(txid)) return null;
    const raw = this.txCache.get(txid);
    return raw == null ? null : BTC.hexToBytes(raw);
  }

  outputOfTx(txid, vout) {
    const tx = this.cachedTx(txid);
    if (!tx) return null;
    const out = tx.outputs[vout];
    return out == null ? null : { value: Number(out.value) || 0, script: BTC.bytesToHex(out.script) };
  }

  valueOfOutputTx(txid, vout) {
    const out = this.outputOfTx(txid, vout);
    return out == null ? null : out.value;
  }

  /* O clique de CPFP pede histórico ao servidor para cada entrada de terceiro
     — a que não está no índice desta carteira —, porque a altura dela não é
     conhecida aqui, e pede o hex das anteriores que faltam. Esta caminhada
     usa só o índice local e responde o que o clique vai pedir: entrada de
     terceiro em qualquer nível do pacote, mesmo com a taxa do pai já
     apurada. */
  pendingChainHasExternalInputs(entry) {
    const seen = new Set();
    const visit = tx => {
      if (!tx || seen.has(tx.txid)) return false;
      seen.add(tx.txid);
      for (const input of tx.inputs) {
        const prev = this.entryByTxid && this.entryByTxid.get(input.txid);
        if (!prev) return true;
        if (prev.height) continue;
        if (!this.inputsAllOwn(prev)) return true;
        if (visit(prev)) return true;
      }
      return false;
    };
    return visit(entry);
  }

  inputsAllOwn(tx) {
    return tx.inputs.every(input => {
      const prev = this.outpointIndex.get(input.txid + ':' + input.vout);
      return prev && this.byScript.has(prev.script);
    });
  }

  transactionInfo(entry) {
    const addressOf = script => {
      try { return BTC.addressFromScript(script) || ''; } catch (e) { return ''; }
    };
    const ownInputs = [];
    let allPrevKnown = true;
    let allValuesKnown = true;
    let totalInSats = 0;
    for (const input of entry.inputs) {
      const prev = this.outpointIndex.get(input.txid + ':' + input.vout);
      if (!prev) {
        allPrevKnown = false;
        const cached = this.valueOfOutputTx(input.txid, input.vout);
        if (cached == null) allValuesKnown = false;
        else totalInSats += cached;
        continue;
      }
      totalInSats += Number(prev.value) || 0;
      const row = this.byScript.get(prev.script);
      if (row) ownInputs.push({
        txid: input.txid, vout: input.vout, value: prev.value,
        script: prev.script, row
      });
    }
    const outputs = entry.outputs.map((out, vout) => {
      const script = hex(out.script);
      const row = this.byScript.get(script);
      const key = entry.txid + ':' + vout;
      const value = Number(out.value) || 0;
      return {
        txid: entry.txid, vout, value, script, row,
        address: row ? row.address : addressOf(out.script),
        own: !!row,
        spendable: this.utxoByKey.has(key)
      };
    });
    const ownOutputs = outputs.filter(o => o.own);
    const externalOutputs = outputs.filter(o => !o.own);
    const allInputsOwn = allPrevKnown && ownInputs.length === entry.inputs.length;
    const totalIn = allValuesKnown ? totalInSats : null;
    const totalOut = outputs.reduce((sum, o) => sum + o.value, 0);
    const fee = totalIn == null ? null : totalIn - totalOut;
    const received = ownOutputs.reduce((sum, o) => sum + o.value, 0);
    const sent = externalOutputs.reduce((sum, o) => sum + o.value, 0);
    const direction = ownInputs.length
      ? (externalOutputs.length ? 'out' : 'self')
      : 'in';

    /* Cada endereço participa da transação como entrada (gasto) ou saída
       (recebimento ou troco); o valor é o que passa por ele nessa
       participação, somado quando o mesmo endereço aparece mais de uma vez
       no mesmo papel. Na entrada o valor é bruto (a saída anterior inteira,
       taxa inclusive). O mesmo endereço em papéis distintos vira uma linha
       por papel, de propósito; o extrato em tabela usa esse valor por
       endereço. */
    const addresses = [];
    const seen = new Map();
    const addAddress = (row, role, value) => {
      if (!row) return;
      const key = role + '\u0000' + row.address;
      const found = seen.get(key);
      if (found) { found.value += Number(value) || 0; return; }
      const item = {
        address: row.address, role, value: Number(value) || 0,
        chain: row.chain, idx: row.idx,
        account_type: row.account_type, path: row.path
      };
      seen.set(key, item);
      addresses.push(item);
    };
    ownInputs.forEach(i => addAddress(i.row, 'entrada', i.value));
    ownOutputs.forEach(o => addAddress(o.row, o.row.chain === 1 ? 'troco' : 'recebimento', o.value));

    const candidates = ownOutputs
      .filter(o => o.spendable && o.value >= DUST_SATS)
      .sort((a, b) => b.value - a.value);
    const cpfpOutput = candidates[0] || null;
    /* A taxa está no resumo sem pedido novo quando os valores das entradas já
       estão na sessão (índice local ou cache de hex). Num recebimento ela é
       apurada no clique, com as transações anteriores do pagador. São dois
       avisos diferentes: `parent_fee_known` diz só se a taxa já foi apurada,
       e `external_inputs` diz se o clique ainda vai pedir histórico de
       terceiro ao servidor — é esse pedido que a tela precisa avisar, mesmo
       depois de a taxa passar a ser conhecida. */
    const parentFeeKnown = fee != null && fee >= 0;
    /* A caminhada da cadeia é O(n) e só interessa quando há CPFP oferecido:
       transação confirmada ou sem saída própria não tem ação que peça
       histórico de terceiro, então o campo sai falso sem percorrer o grafo. */
    const externalInputs = !entry.height && cpfpOutput
      ? this.pendingChainHasExternalInputs(entry)
      : false;
    /* RBF é oferecido para qualquer transação pendente desta carteira, com
       todas as entradas confirmadas e troco próprio não gasto. A substituição
       sinaliza BIP125; a original sem sinal só é aceita por nós com full RBF
       (por isso `signals` acompanha a elegibilidade e a tela avisa). */
    const signalsRbf = entry.inputs.some(inp => (inp.sequence >>> 0) < 0xfffffffe);
    const inputsConfirmed = entry.inputs.every(inp => {
      const prev = this.outpointIndex.get(inp.txid + ':' + inp.vout);
      return prev && Number(prev.height) > 0;
    });
    const ownOutputsUnspent = outputs.every(o => !o.own || o.spendable);
    const changeOutputs = ownOutputs.filter(o => o.row.chain === 1 && o.value >= DUST_SATS);
    const rbfEligible = !entry.height && ownInputs.length > 0 && allInputsOwn &&
      fee != null && fee >= 0 && inputsConfirmed && ownOutputsUnspent &&
      changeOutputs.length > 0 && externalOutputs.length <= 1;

    return {
      txid: entry.txid,
      height: Number(entry.height) || 0,
      pending: !entry.height,
      vsize: Number(entry.vsize) || 0,
      direction,
      received_sats: received,
      sent_sats: sent,
      fee_sats: fee,
      total_in_sats: totalIn,
      total_out_sats: totalOut,
      input_count: entry.inputs.length,
      output_count: entry.outputs.length,
      addresses,
      own_inputs: ownInputs,
      own_outputs: ownOutputs,
      outputs,
      all_inputs_own: allInputsOwn,
      cpfp: {
        /* Qualquer pendente com uma saída sua ainda não gasta pode ganhar uma
           filha: no envio próprio a taxa do pai já é conhecida, no
           recebimento ela é apurada no clique (`parent_fee_known`). O RBF
           continua exigindo a transação inteira desta carteira.
           `parent_fee_known` é campo de API (documentado no README e coberto
           pelos testes), não consumido pela tela: o aviso dela segue
           `external_inputs`, que diz dos pedidos que o clique ainda fará. */
        eligible: !entry.height && !!cpfpOutput,
        parent_fee_known: parentFeeKnown,
        external_inputs: externalInputs,
        output: cpfpOutput ? {
          txid: cpfpOutput.txid, vout: cpfpOutput.vout,
          outpoint: cpfpOutput.txid + ':' + cpfpOutput.vout,
          value: cpfpOutput.value, address: cpfpOutput.address,
          path: cpfpOutput.row.path, chain: cpfpOutput.row.chain,
          idx: cpfpOutput.row.idx
        } : null
      },
      rbf: {
        eligible: rbfEligible,
        signals: signalsRbf
      }
    };
  }

  /* O que vai no payload: sem as linhas derivadas nem os Map internos. */
  publicTransaction(t) {
    return {
      txid: t.txid,
      height: t.height,
      pending: t.pending,
      vsize: t.vsize,
      direction: t.direction,
      received_sats: t.received_sats,
      sent_sats: t.sent_sats,
      fee_sats: t.fee_sats,
      total_in_sats: t.total_in_sats,
      total_out_sats: t.total_out_sats,
      input_count: t.input_count,
      output_count: t.output_count,
      addresses: t.addresses,
      cpfp: t.cpfp,
      rbf: t.rbf
    };
  }

  /* Soma taxa e vsize do pai e de todos os ancestrais pendentes que esta
     carteira conhece.

     A taxa de uma transação cujas entradas não são todas desta carteira
     (recebimento) não está no resumo: aqui ela sai do valor das saídas
     gastas, e as transações anteriores que faltam na sessão são baixadas —
     só neste caminho, que só roda no clique em “acelerar”, e só os txids que
     faltam. O hex fica no cache da sessão, como todo o resto; nada é gravado.

     Ancestral fora da carteira não tem altura em lugar nenhum aqui. Um
     `scripthash.get_history` no script gasto diz se ele já está em bloco; se
     não estiver, ele entra no pacote como os outros pendentes — sem isso a
     taxa do pacote seria calculada só sobre o pai e o alvo ficaria abaixo do
     que o minerador enxerga. O `transaction.get` do hex dele já é preciso para
     a taxa, então o script sai dele mesmo.

     A conta tem de fechar: transação anterior que o servidor não entrega, txid
     ausente do histórico do script ou taxa negativa derrubam o CPFP em vez de
     estimar por cima do que o pagador já pagou. */
  async cpfpPackage(entry) {
    const seen = new Set();
    const queue = [entry];
    const fetched = [];
    let fee = 0;
    let vsize = 0;
    let count = 0;
    let rootFee = null;
    try {
      while (queue.length) {
        const tx = queue.pop();
        if (seen.has(tx.txid)) continue;
        /* A filha também conta a si mesma (`count + 1` ancestrais com `count`
           pendentes no pacote): o teto de contagem vale para ela, não para o
           pacote. */
        if (count + 1 >= CPFP_ANCESTOR_MAX) {
          throw new Error('a transação tem pendentes demais na cadeia; não é possível conferir o pacote');
        }
        seen.add(tx.txid);
        const info = this.infoOf(tx);
        let txFee = info.all_inputs_own && info.fee_sats != null && info.fee_sats >= 0
          ? info.fee_sats
          : null;
        if (txFee == null) {
          let inputs = this.inputsValue(tx);
          if (inputs.total_sats == null) {
            const got = await transactionsMany(this.client, inputs.missing, { concurrency: 1 });
            for (const [id, raw] of got.raw) {
              if (!this.cacheRaw(id, raw)) {
                throw new Error('transação anterior da entrada ' + id + ' não encontrada');
              }
              fetched.push(id);
            }
            inputs = this.inputsValue(tx);
            if (inputs.total_sats == null) {
              throw new Error('transação anterior da entrada ' + inputs.missing[0] + ' não encontrada');
            }
          }
          txFee = inputs.total_sats - info.total_out_sats;
          if (!(txFee >= 0)) throw new Error('taxa da transação pai indisponível');
        }
        if (tx === entry) rootFee = txFee;
        fee += txFee;
        vsize += Number(tx.vsize) || 0;
        count++;
        /* O pacote inteiro são os ancestrais da filha: além da contagem, o
           relay limita a soma das vsize (`limitancestorsize`). Passar do teto
           aqui é recusar antes do relay, com motivo claro. */
        if (vsize > CPFP_ANCESTORSIZE_MAX) {
          throw new Error('o pacote de pendentes passa do tamanho máximo de ancestrais; não é possível conferir o pacote');
        }
        /* Pendentes desta carteira entram pelo índice local, sem pedido novo. */
        for (const input of tx.inputs) {
          const prev = this.entryByTxid.get(input.txid);
          if (prev && !prev.height) queue.push(prev);
        }
        /* Pendentes de terceiro: só a altura é desconhecida. Os scripts gastos
           vão numa consulta só; o que ainda está no mempool entra na fila. */
        const foreign = tx.inputs.filter(input =>
          !this.entryByTxid.has(input.txid) && !seen.has(input.txid));
        if (!foreign.length) continue;
        const scripts = [];
        const byIndex = [];
        for (const input of foreign) {
          const out = this.outputOfTx(input.txid, input.vout);
          if (out == null) {
            throw new Error('transação anterior da entrada ' + input.txid + ' não encontrada');
          }
          const script = out.script;
          let index = scripts.indexOf(script);
          if (index < 0) {
            index = scripts.length;
            scripts.push(script);
          }
          byIndex.push({ input, index });
        }
        const hist = await historiesMany(this.client, scripts.map(BTC.hexToBytes), { concurrency: 1 });
        for (const { input, index } of byIndex) {
          const heights = hist[index] ? hist[index].heights : new Map();
          if (!heights.has(input.txid)) {
            throw new Error('transação anterior da entrada ' + input.txid + ' não encontrada');
          }
          if (Number(heights.get(input.txid)) > 0) continue;
          const pending = this.externalEntry(input.txid);
          if (!seen.has(pending.txid)) queue.push(pending);
        }
      }
      return { fee_sats: fee, vsize, count, root_fee_sats: rootFee };
    } finally {
      /* O cache de hex pode ter mudado mesmo quando o pacote é recusado depois
         de baixar alguma transação: o resumo em cache das processadas (o pai e
         os ancestrais) e o dos irmãos — pendentes desta carteira que gastam um
         dos pais baixados — cai aqui, no finally, e o próximo payload recalcula
         a taxa em vez de deixar o irmão com `fee_sats: null` até um aviso do
         Electrum. A lista de `seen` também cobre entradas de terceiro que
         `infoOf` tenha resumido. */
      for (const id of [...fetched, ...seen]) this.infoCache.delete(id);
      if (fetched.length) {
        const downloaded = new Set(fetched);
        for (const [txid, tx] of this.entryByTxid) {
          if (!this.infoCache.has(txid)) continue;
          if (tx.inputs.some(input => downloaded.has(input.txid))) this.infoCache.delete(txid);
        }
      }
    }
  }

  /* Entrada mínima de uma transação pendente fora da carteira, no formato que
     o índice usa, montada do hex já baixado. */
  externalEntry(txid) {
    const tx = this.cachedTx(txid);
    if (!tx) throw new Error('transação anterior da entrada ' + txid + ' não encontrada');
    return {
      txid, height: 0, outputs: tx.outputs, inputs: tx.inputs,
      vsize: BTC.vsizeOf(tx), locktime: tx.locktime
    };
  }

  /* Valor das entradas de uma transação conhecida: o índice de saídas cobre o
     que é desta carteira, o cache de hex cobre o que o servidor já entregou.
     O que faltar vem em `missing`, isto é, os txids a pedir. */
  inputsValue(tx) {
    let total = 0;
    const missing = [];
    for (const input of tx.inputs) {
      const known = this.outpointIndex.get(input.txid + ':' + input.vout);
      if (known) { total += Number(known.value) || 0; continue; }
      const value = this.valueOfOutputTx(input.txid, input.vout);
      if (value != null) { total += value; continue; }
      if (!missing.includes(input.txid)) missing.push(input.txid);
    }
    return { total_sats: missing.length ? null : total, missing };
  }

  /* Prólogo comum de CPFP/RBF: histórico completo, carteira sincronizada e
     transação pendente desta carteira. `action` só muda as mensagens. */
  requirePending(txid, action) {
    if (this.errors && this.errors.size) {
      throw new Error('histórico incompleto (faltou transação do servidor); atualize a carteira e tente de novo');
    }
    if (!this.utxos) throw new Error('carteira ainda não sincronizada');
    const entry = this.entryByTxid && this.entryByTxid.get(String(txid || '').toLowerCase());
    if (!entry) throw new Error('transação não encontrada nesta carteira');
    if (entry.height > 0) {
      throw new Error('a transação já foi confirmada; ' +
        (action === 'rbf' ? 'RBF' : 'CPFP') + ' só vale para pendente');
    }
    return { entry, info: this.infoOf(entry) };
  }

  /* O RBF só existe quando a transação é um envio inteiro desta carteira: a
     substituta reassina as mesmas entradas. O CPFP não precisa disso — a
     filha gasta uma saída sua qualquer —, então esta guarda é do RBF. */
  requireOwnPending(txid, action) {
    const { entry, info } = this.requirePending(txid, action);
    if (!info.own_inputs.length) throw new Error('a transação não é um envio desta carteira');
    if (!info.all_inputs_own) {
      throw new Error('nem todas as entradas da transação são desta carteira; não é possível assinar ' +
        (action === 'rbf' ? 'a substituição' : 'a filha'));
    }
    if (info.fee_sats == null || info.fee_sats < 0) {
      throw new Error(action === 'rbf' ? 'taxa da transação original indisponível' : 'taxa da transação pai indisponível');
    }
    return { entry, info };
  }

  /* CPFP: monta o PSBT da filha que gasta a maior saída própria ainda não
     gasta do pai e devolve o resto para o próximo endereço de troco. A taxa
     do filho é a diferença entre a taxa-alvo do pacote e o que o pai (e os
     ancestrais pendentes) já paga. Vale para envio próprio e para recebimento
     pendente: o que a filha precisa é de uma saída sua, não das entradas. */
  async prepareCpfp({ txid, feeRate }) {
    const { entry, info } = this.requirePending(txid, 'cpfp');
    const spend = info.own_outputs
      .filter(o => o.spendable && o.value >= DUST_SATS)
      .sort((a, b) => b.value - a.value)[0];
    if (!spend) throw new Error('não há saída própria ainda não gasta para acelerar');
    /* A taxa do pacote vem antes de reservar troco: é ela que pode baixar
       transação do pagador, e só o faz quando a do pai não é conhecida. */
    const pkg = await this.cpfpPackage(entry);
    /* O pacote pode levar vários round-trips: uma varredura concorrente pode
       ter confirmado o pai ou gasto a saída escolhida. Reconfere no índice
       atual antes de reservar troco e montar o PSBT. */
    const current = this.entryByTxid && this.entryByTxid.get(entry.txid);
    if (entry.height > 0 || (current && current.height > 0)) {
      throw new Error('a transação já foi confirmada; CPFP só vale para pendente');
    }
    if (!current) {
      throw new Error('a transação não está mais pendente nesta carteira; atualize e tente de novo');
    }
    if (!this.utxoByKey.has(spend.txid + ':' + spend.vout)) {
      throw new Error('não há saída própria ainda não gasta para acelerar');
    }
    if (!(pkg.vsize > 0)) throw new Error('taxa da transação pai indisponível');
    const rateKvb = feeRateKvb(feeRate);
    const type = this.chooseType();
    const changeRow = this.takeChangeRow(type).row;
    try {
      if (!changeRow) throw new Error('endereço de troco indisponível');
      const childVsize = BTC.estimateVsize([spend.row.kind], [BTC.hexToBytes(changeRow.script)]);
      const targetFee = feeSats(rateKvb, pkg.vsize + childVsize);
      const childFee = targetFee - pkg.fee_sats;
      if (!(childFee > 0)) {
        throw new Error('a transação já paga a taxa alvo; não há o que acelerar');
      }
      const rawTxFor = async id => {
        const cached = this.cachedRaw(id);
        if (cached) return cached;
        const got = await transactionsMany(this.client, [id], { concurrency: 1 });
        const raw = got.raw.get(id);
        if (!this.cacheRaw(id, raw)) return null;
        return BTC.hexToBytes(raw);
      };
      const parent = {
        txid: entry.txid,
        vsize: Number(entry.vsize) || 0,
        fee_sats: pkg.root_fee_sats,
        fee_rate: entry.vsize ? pkg.root_fee_sats / entry.vsize : 0
      };
      const prepared = await prepareCpfpPsbt({
        fingerprint: this.fingerprint, spend, changeRow, childFee, feeRate, rawTxFor,
        parent, packageBefore: pkg
      });
      if (prepared.output) {
        prepared.output.reservation = {
          type, index: changeRow.idx, committed: false, released: false
        };
      } else {
        this.releaseChangeRow(type, changeRow);
      }
      return prepared;
    } catch (e) {
      this.releaseChangeRow(type, changeRow);
      throw e;
    }
  }

  /* RBF: monta a substituição da transação pendente com as mesmas entradas e
     os mesmos destinos, tirando a taxa extra do troco. A nova transação
     sinaliza BIP125 (sequence 0xfffffffd) e paga mais taxa absoluta e por
     vbyte que a original. A elegibilidade do payload é conservadora, mas as
     guardas se repetem aqui: chamada direta ou cache de UI velho não pode
     montar um PSBT que o Cofre recusaria. */
  async prepareRbf({ txid, feeRate, minIncrementKvb }) {
    const { entry, info } = this.requireOwnPending(txid, 'rbf');
    for (const input of entry.inputs) {
      const prev = this.outpointIndex.get(input.txid + ':' + input.vout);
      if (!prev || !(Number(prev.height) > 0)) {
        throw new Error('a transação tem entrada ainda não confirmada; use o CPFP');
      }
    }
    if (info.outputs.some(o => o.own && !o.spendable)) {
      throw new Error('há uma saída própria já gasta; substituir o pai invalidaria a transação filha');
    }
    if (info.outputs.filter(o => !o.own).length > 1) {
      throw new Error('a transação tem mais de um destino externo; não é possível montar a substituição');
    }
    const change = info.outputs
      .map((o, i) => ({ o, i }))
      .filter(({ o }) => o.row && o.row.chain === 1 && o.value >= DUST_SATS && o.spendable)
      .sort((a, b) => b.o.value - a.o.value);
    if (!change.length) throw new Error('a transação não tem troco disponível para aumentar a taxa');

    const rateKvb = feeRateKvb(feeRate);
    const vsize = BTC.estimateVsize(
      info.own_inputs.map(i => i.row.kind),
      info.outputs.map(o => BTC.hexToBytes(o.script))
    );
    /* Sem troco para pagar a diferença, a substituição tiraria sats do
       usuário sem ganho nenhum. Espelha a guarda do CPFP. */
    const oldVsize = Number(entry.vsize) || vsize;
    const oldRate = oldVsize > 0 ? info.fee_sats / oldVsize : 0;
    if (oldRate >= feeRate) {
      throw new Error('a transação já paga a taxa alvo; não há o que substituir');
    }
    /* Além de a taxa por vbyte ter de subir, a substituta paga a banda de
       relay que ocupa: o incremento é o valor consultado no servidor
       (`incremental_relay_kvb`, de mempool.get_info/blockchain.relayfee) sobre
       a vsize da nova transação, somado à taxa da original. Sem resposta do
       servidor, fica o padrão do projeto (RELAY_MIN_KVB). O +1 sat garante
       taxa absoluta maior mesmo quando o incremento é 0 e a vsize nova é
       menor que a antiga (BIP125 regra 3). */
    const targetFee = Math.max(feeSats(rateKvb, vsize),
      info.fee_sats + feeSats(relayIncrementKvb(minIncrementKvb), vsize),
      info.fee_sats + 1);
    let remaining = targetFee - info.fee_sats;

    const values = info.outputs.map(o => BigInt(o.value));
    for (const { i } of change) {
      const available = Number(values[i]) - DUST_SATS;
      if (available <= 0) continue;
      const take = Math.min(available, remaining);
      values[i] -= BigInt(take);
      remaining -= take;
      if (!remaining) break;
    }
    if (remaining > 0) {
      throw new Error('o troco não cobre a taxa extra da substituição: faltam ' +
        remaining + ' sats para ' + targetFee + ' sats a ' + feeRate + ' sat/vB');
    }

    /* Uma requisição só para as transações anteriores que faltam no cache,
       em vez de um round-trip por entrada. */
    const missing = [...new Set(info.own_inputs
      .map(input => input.txid)
      .filter(id => !this.txCache.has(id)))];
    if (missing.length) {
      const got = await transactionsMany(this.client, missing, { concurrency: TX_CONCURRENCY });
      /* Só o hex conferido contra o txid entra no cache; `rawTxFor` lê o cache
         já conferido, então a substituição não assina sobre hex de terceiro. */
      for (const [id, raw] of got.raw) this.cacheRaw(id, raw);
    }
    const rawTxFor = async id => this.cachedRaw(id);
    const inputs = [];
    for (const input of info.own_inputs) {
      const rawTx = await rawTxFor(input.txid);
      if (!rawTx) throw new Error('transação anterior da entrada ' + input.txid + ' não encontrada');
      inputs.push({
        txid: input.txid, vout: input.vout, value: input.value,
        script: BTC.hexToBytes(input.script), kind: input.row.kind,
        pub: BTC.hexToBytes(input.row.pub), path: input.row.path,
        fingerprint: this.fingerprint, rawTx, sequence: 0xfffffffd
      });
    }
    const outputs = info.outputs.map((o, i) => {
      const out = { value: values[i], script: BTC.hexToBytes(o.script) };
      if (o.row) {
        out.origin = {
          fingerprint: this.fingerprint,
          path: o.row.path,
          pub: BTC.hexToBytes(o.row.pub)
        };
      }
      return out;
    });
    const locktime = Number(entry.locktime) || 0;
    const built = BTC.buildPsbt({ inputs, outputs, version: 2, locktime });
    /* Deriva o campo do que foi montado, como as outras rotas, em vez de
       afirmar `true` mesmo se a sequence mudar. */
    const rbf = built.tx.inputs.some(i => (i.sequence >>> 0) < 0xfffffffe);
    return {
      psbt: built.base64,
      txid: built.txid,
      vsize: built.vsize,
      locktime,
      rbf,
      fee_sats: targetFee,
      fee_rate: built.vsize ? targetFee / built.vsize : 0,
      total_in: info.total_in_sats,
      total_out: info.total_in_sats - targetFee,
      old_txid: entry.txid,
      old_fee_sats: info.fee_sats,
      old_fee_rate: entry.vsize ? info.fee_sats / entry.vsize : 0
    };
  }

  /* Caminha a varredura em um lote de no máximo SCAN_BATCH endereços novos.
     Não existe teto de carteira: cada ramo só termina quando já tem `gap`
     endereços seguidos sem uso. `requery` reconsulta o que já existe (o
     primeiro passo de uma sessão nova). */
  async scanStep(requery) {
    if (requery) await this.queryRows([...this.byScript.values()]);
    const added = [];
    let budget = SCAN_BATCH;
    let extended = true;
    while (budget > 0 && extended) {
      extended = false;
      /* O plano do passo é montado antes de consultar: o estado de cada ramo
         só muda com a resposta, então as filiais são independentes. */
      const plan = [];
      for (const type of TYPES) {
        for (const chain of [0, 1]) {
          if (budget <= 0) break;
          const rows = this.rows.get(rowKey(type, chain));
          const { lastUsed, maxIdx } = this.lastUsedOf(rows);
          if (maxIdx - lastUsed >= this.gap) continue;
          const from = maxIdx + 1;
          const target = lastUsed + this.gap;
          const to = Math.min(target, from + budget - 1);
          if (from > to) continue;
          budget -= to - from + 1;
          plan.push({ type, chain, rows, from, to });
          extended = true;
        }
      }
      if (!plan.length) break;
      /* A derivação é CPU (curva elíptica): em série ou em paralelo custa o
         mesmo e rodar tudo de uma vez só emperra o progresso na tela. */
      const batches = [];
      for (const item of plan) {
        const fresh = [];
        for (let i = item.from; i <= item.to; i++) {
          const row = await this.makeRow(item.type, item.chain, i);
          item.rows.set(i, row);
          this.byScript.set(row.script, row);
          this.bySh.set(this.sh(row.script), row);
          fresh.push(row);
        }
        batches.push(fresh);
      }
      /* Todas as filiais de uma vez: o cliente do proxy junta os pedidos num
         lote só (um round trip), em vez de esperar uma filial por vez. A
         janela é compartilhada entre as filiais: 100 pedidos em voo por
         filial derrubavam a sessão do ElectrumX por custo excessivo. */
      const limit = Math.max(1, Math.floor(HIST_CONCURRENCY / batches.length));
      const results = await Promise.allSettled(
        batches.map(fresh => this.queryRows(fresh, limit)));
      const failed = results.filter(r => r.status === 'rejected');
      if (failed.length) {
        const first = failed[0].reason;
        const err = new Error('falha ao consultar ' + failed.length + ' de ' +
          batches.length + ' ramos: ' + (first && first.message ? first.message : first));
        err.errors = failed.map(r => r.reason);
        throw err;
      }
      /* endereço novo pode tornar interna uma saída antes externa */
      if (batches.some(fresh => fresh.length)) this.infoCache.clear();
      for (const fresh of batches) added.push(...fresh);
    }
    return { added, more: this.scanPending() };
  }

  /* Ainda falta derivar/consultar algum endereço para fechar a margem? */
  scanPending() {
    for (const type of TYPES) {
      for (const chain of [0, 1]) {
        const rows = this.rows.get(rowKey(type, chain));
        const { lastUsed, maxIdx } = this.lastUsedOf(rows);
        if (maxIdx - lastUsed < this.gap) return true;
      }
    }
    return false;
  }

  progress() {
    let used = 0;
    for (const r of this.byScript.values()) if (r.used) used++;
    return { scanned: this.byScript.size, used, gap: this.gap };
  }

  async fullSync() {
    let requery = true;
    let step;
    do { step = await this.scanStep(requery); requery = false; } while (step.more);
    await this.recompute();
    return this.payload();
  }

  /* Atualização incremental: só os scripthashes avisados pelo servidor. */
  async refreshServices(scriptsHash) {
    const rows = [];
    for (const sh of scriptsHash) {
      const r = this.bySh.get(sh);
      if (r) rows.push(r);
    }
    if (!rows.length) return { payload: await this.payload(), added: [] };
    /* aviso novo pode mudar o resumo dessas transações */
    for (const r of rows) for (const id of r.txids) this.infoCache.delete(id);
    await this.queryRows(rows);
    for (const r of rows) for (const id of r.txids) this.infoCache.delete(id);
    let step = await this.scanStep(false);
    const added = [...step.added];
    while (step.more) {
      step = await this.scanStep(false);
      added.push(...step.added);
    }
    await this.recompute();
    return { payload: await this.payload(), added };
  }

  branch(type, chain) {
    const rows = this.rows.get(rowKey(type, chain));
    const { lastUsed } = this.lastUsedOf(rows);
    const next = lastUsed + 1;
    const row = rows.get(next);
    return { chain, next, lastUsed, address: row ? row.address : null, path: row ? row.path : null };
  }

  changeKey(type, idx) { return rowKey(type, 1) + ':' + idx; }

  /* Próxima linha livre do ramo de troco (já derivada pela varredura).
     Reservas de PSBTs pendentes são puladas; `limits` usa esta consulta
     sem reservar, e `prepare`/`prepareCpfp` reservam antes de montar. */
  nextChangeRow(type) {
    const rows = this.rows.get(rowKey(type, 1));
    if (!rows) return null;
    const { lastUsed, maxIdx } = this.lastUsedOf(rows);
    for (let idx = lastUsed + 1; idx <= maxIdx; idx++) {
      const row = rows.get(idx);
      if (row && !this.changeReservations.has(this.changeKey(type, idx))) return row;
    }
    return null;
  }

  parseChangeKey(type, key) {
    const prefix = rowKey(type, 1) + ':';
    if (!key.startsWith(prefix)) return NaN;
    const idx = Number(key.slice(prefix.length));
    return Number.isInteger(idx) ? idx : NaN;
  }

  /* Refcount por chave: cada PSBT (prévia ou baixado) que aponta para a linha
     detém uma referência. Só a última liberação remove a reserva. */
  addChangeReservation(key) {
    const entry = this.changeReservations.get(key);
    if (entry) entry.refs++;
    else this.changeReservations.set(key, { refs: 1, committed: false });
  }

  dropChangeReservation(key) {
    const entry = this.changeReservations.get(key);
    if (!entry) return;
    entry.refs--;
    if (entry.refs <= 0) this.changeReservations.delete(key);
  }

  /* Separa a linha nova da reutilizada. As duas criam uma referência: a
     reutilizada pertence também a quem já a reservou, então liberar esta
     prévia não pode apagar a reserva do PSBT baixado. */
  takeChangeRow(type) {
    const fresh = this.nextChangeRow(type);
    if (fresh) {
      const key = this.changeKey(type, fresh.idx);
      this.addChangeReservation(key);
      return { row: fresh, key };
    }
    /* Toda a margem já está reservada. Em vez de falhar, reutiliza a reserva
       mais antiga em rodízio: um índice novo aqui abriria um buraco maior que
       a margem e o saldo poderia ficar fora da próxima varredura. */
    const branch = rowKey(type, 1);
    const rows = this.rows.get(branch);
    if (!rows) return { row: null, key: '' };
    const { lastUsed } = this.lastUsedOf(rows);
    const prefix = branch + ':';
    /* Reservas de endereços já vistos na rede não voltam ao rodízio. */
    for (const key of [...this.changeReservations.keys()]) {
      if (!key.startsWith(prefix)) continue;
      const idx = this.parseChangeKey(type, key);
      if (!Number.isInteger(idx) || idx <= lastUsed || !rows.has(idx)) {
        this.changeReservations.delete(key);
      }
    }
    /* O rodízio prefere as reservas de PSBTs baixados; uma prévia só é
       reutilizada quando não há nenhuma baixada no ramo, porque ela será
       descartada antes do download. */
    const keys = [...this.changeReservations.keys()]
      .filter(key => key.startsWith(prefix));
    if (!keys.length) return { row: null, key: '' };
    const key = keys.find(candidate => this.changeReservations.get(candidate).committed) || keys[0];
    const idx = this.parseChangeKey(type, key);
    const row = rows.get(idx);
    if (!row) return { row: null, key: '' };
    /* A ordem só muda no download (commit); prévia não mexe no rodízio. */
    this.addChangeReservation(key);
    return { row, key };
  }

  releaseChangeRow(type, row) {
    if (!row) return;
    this.dropChangeReservation(this.changeKey(type, row.idx));
  }

  changeKeyForRow(row) {
    const meta = row && row.reservation;
    if (!meta || meta.type == null || meta.index == null) return '';
    return this.changeKey(meta.type, meta.index);
  }

  /* Baixar confirma a reserva. Só aqui uma linha reutilizada vai para o fim
     do rodízio; prévias descartadas não mexem na ordem dos PSBTs baixados. */
  commitPreparedChange(prepared) {
    const row = prepared && (prepared.change || prepared.output);
    const meta = row && row.reservation;
    if (!meta || meta.committed) return;
    const key = this.changeKeyForRow(row);
    if (!key) return;
    meta.committed = true;
    const entry = this.changeReservations.get(key) || { refs: 0, committed: false };
    entry.committed = true;
    if (!entry.refs) entry.refs = 1;
    /* Sempre delete + add: uma linha reutilizada vai para o fim do rodízio
       mesmo que a chave tenha sido removida por uma liberação anterior. */
    this.changeReservations.delete(key);
    this.changeReservations.set(key, entry);
  }

  /* Prévia descartada não é PSBT pendente: devolve o troco reservado.
     O app chama isto quando o retrato sai da tela sem ter sido baixado. */
  releasePreparedChange(prepared) {
    const row = prepared && (prepared.change || prepared.output);
    const meta = row && row.reservation;
    /* Baixado mantém a reserva; a mesma prévia liberada duas vezes não pode
       apagar a reserva que outro retrato passou a usar. */
    if (!meta || meta.committed || meta.released) return;
    meta.released = true;
    this.dropChangeReservation(this.changeKeyForRow(row));
  }

  /* Monta o PSBT de envio com os UTXOs desta sessão. A transação não é
     assinada nem enviada; o resultado é o arquivo para o Cofre BTC. */
  prepareUtxos() {
    return this.utxos
      .map(u => ({ ...u, row: this.byScript.get(u.script) }))
      .filter(u => u.row);
  }

  /* Maior valor que a carteira consegue enviar para este destino e taxa.
     Com `amountSats`, devolve também a taxa (e o troco) daquele valor; com
     `quoteRates`, o custo de cada nível para esse mesmo valor. */
  limits({ address, feeRate, amountSats, quoteRates }) {
    if (this.errors && this.errors.size) {
      throw new Error('histórico incompleto (faltou transação do servidor); atualize a carteira e tente de novo');
    }
    if (!this.utxos) throw new Error('carteira ainda não sincronizada');
    const changeRow = this.nextChangeRow(this.chooseType());
    return sendLimits({
      utxos: this.prepareUtxos(),
      address,
      feeRate,
      amountSats,
      quoteRates,
      changeScript: changeRow ? BTC.hexToBytes(changeRow.script) : null
    });
  }

  async prepare({ address, amountSats, feeRate }) {
    if (this.errors && this.errors.size) {
      throw new Error('histórico incompleto (faltou transação do servidor); atualize a carteira e tente de novo');
    }
    if (!this.utxos) throw new Error('carteira ainda não sincronizada');
    const type = this.chooseType();
    const changeRow = this.takeChangeRow(type).row;
    try {
      const utxos = this.prepareUtxos();
      const rawTxFor = async txid => {
        const cached = this.cachedRaw(txid);
        if (cached) return cached;
        const got = await transactionsMany(this.client, [txid], { concurrency: 1 });
        const raw = got.raw.get(txid);
        if (!this.cacheRaw(txid, raw)) return null;
        return BTC.hexToBytes(raw);
      };
      const prepared = await preparePsbt({
        fingerprint: this.fingerprint, utxos, address, amountSats, feeRate, changeRow, rawTxFor,
        ownScripts: this.byScript
      });
      /* Sem saída de troco a reserva não é usada: devolve a linha. */
      if (!prepared.change) {
        this.releaseChangeRow(type, changeRow);
      } else {
        prepared.change.reservation = {
          type, index: changeRow.idx, committed: false, released: false
        };
      }
      return prepared;
    } catch (e) {
      this.releaseChangeRow(type, changeRow);
      throw e;
    }
  }

  typeUsed(type) {
    for (const r of this.byScript.values()) if (r.used && r.account_type === type) return true;
    return false;
  }

  chooseType() {
    const hint = this.account.versionType;
    if (hint === 'bip84' || hint === 'bip49') return hint;
    for (const type of TYPES) if (this.typeUsed(type)) return type;
    return 'bip86';
  }

  async payload() {
    const type = this.chooseType();
    const usedRows = [...this.byScript.values()].filter(r => r.used);
    const totalOf = t => usedRows.filter(r => r.account_type === t).reduce((s, r) => s + r.balance, 0);

    /* Um item por tipo de conta, na ordem de TYPES (do BIP mais alto para o
       mais baixo: a tecnologia mais recente primeiro), cada um com o saldo
       disponível do tipo e o próximo endereço livre do ramo de recebimento.
       O tipo detectado vem marcado, sem mudar de posição. A tela exibe os
       quatro no bloco receber; o saldo total é a soma das linhas. */
    const types = TYPES.map(t => {
      const br = this.branch(t, 0);
      const ch = this.branch(t, 1);
      return {
        type: t,
        label: (TYPE_INFO[t] || { label: t }).label,
        address: br.address,
        path: br.path,
        change_address: ch.address,
        change_path: ch.path,
        balance: totalOf(t),
        tx_count: usedRows.filter(r => r.account_type === t).reduce((s, r) => s + r.tx_count, 0),
        detected: t === type
      };
    });

    const detected = totalOf(type);
    const extraTotal = types.reduce((s, t) => t.type === type ? s : s + t.balance, 0);
    const availableTotal = detected + extraTotal;
    /* O que a linha "pendente" da carteira mostra é só o que ainda não está
       no disponível: entrada de terceiro que não conta (pending_in) e o que
       já saiu de fato numa transação pendente, isto é, a diferença para o
       saldo confirmado descontado o troco que volta (pending_out). O troco
       pendente já está em `total`, então não aparece como entrada. */
    const confirmedTotal = usedRows.reduce((s, r) => s + r.confirmed, 0);
    const thirdIn = usedRows.reduce((s, r) => s + r.thirdIn, 0);
    const netOut = Math.max(0, confirmedTotal - availableTotal);

    /* Extrato na ordem do uso mais recente: a altura do bloco é a data que a
       varredura já tem, sem pedir cabeçalho ao servidor, e o mempool vem
       antes de tudo. O índice (maior primeiro) desempata o mesmo bloco e,
       por último, o tipo, para a ordem não mudar entre consultas iguais. */
    const addresses = usedRows
      .map(r => ({ r, act: activityOf(r) }))
      .sort((a, b) =>
        (b.act.pending - a.act.pending) ||
        (b.act.height - a.act.height) ||
        (b.r.idx - a.r.idx) ||
        a.r.account_type.localeCompare(b.r.account_type) ||
        (a.r.chain - b.r.chain)
      )
      .map(({ r, act }) => ({
        account_type: r.account_type,
        chain: r.chain,
        idx: r.idx,
        address: r.address,
        used: r.used,
        balance: r.balance,
        received: r.received,
        spent: r.spent,
        tx_count: r.tx_count,
        last_height: act.height,
        pending: act.pending === 1,
        pending_in: r.pendingIn,
        pending_out: r.pendingOut
      }));

    /* Extrato agrupado por txid: uma linha por transação, do mempool para o
       bloco mais recente. A ordem é estável (txid desempata) para a lista não
       dançar entre duas consultas iguais. */
    const transactions = (this.entries || [])
      .map(e => this.publicTransaction(this.infoOf(e)))
      .sort((a, b) =>
        (Number(b.pending) - Number(a.pending)) ||
        (b.height - a.height) ||
        (a.txid < b.txid ? -1 : a.txid > b.txid ? 1 : 0)
      );

    const warnings = [];
    if (this.errors) {
      warnings.push('Transações não obtidas do servidor: ' + [...this.errors.keys()].join(', ') +
        '. Os endereços afetados mantêm o último valor calculado nesta sessão.');
    }
    const stale = [...this.byScript.values()].filter(r => r.stale).length;
    if (stale) warnings.push(stale + ' endereço(s) com valor antigo por falta de transação.');
    const out = {
      detected_type: type,
      balance: {
        detected,
        total: availableTotal,
        pending_in: thirdIn,
        pending_out: netOut
      },
      types,
      addresses,
      transactions,
      warnings,
      updated_at: now()
    };
    return out;
  }
}

function shOf(script) {
  const bytes = BTC.hexToBytes(script);
  const h = BTC.sha256(bytes);
  let out = '';
  for (let i = h.length - 1; i >= 0; i--) out += h[i].toString(16).padStart(2, '0');
  return out;
}

/* Decodifica o hex cru, mas só devolve a transação quando o txid calculado é o
   txid pedido. Null cobre hex ilegível e hex de outra transação: o chamador
   trata os dois como “ainda falta esta transação” e para de estimar. */
function readTxChecked(txid, rawHex) {
  if (rawHex == null) return null;
  try {
    const tx = BTC.readTx(BTC.hexToBytes(rawHex));
    return BTC.txidOf(tx) === txid ? tx : null;
  } catch (e) {
    return null;
  }
}
