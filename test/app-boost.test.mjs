/* Preferência e fallback de RBF/CPFP: as funções puras de public/app.js são
   extraídas e exercitadas sem browser. A ordem importa: a ação clicada é a
   primeira tentativa e a outra elegível vem em seguida; só as recusas
   transitórias devolvem o botão sozinhas.

   node test/app-boost.test.mjs */
import assert from 'node:assert/strict';
import fs from 'node:fs';

const app = fs.readFileSync(new URL('../public/app.js', import.meta.url), 'utf8');

function extract(name) {
  const re = new RegExp('  function ' + name + '\\([^)]*\\) \\{[\\s\\S]*?\\n  \\}');
  const match = app.match(re);
  assert.ok(match, 'função ' + name + ' está presente em public/app.js');
  return match[0];
}

const source = ['boostPlan', 'boostOrder', 'boostTransientKey'].map(extract).join('\n');
const { boostPlan, boostOrder, boostTransientKey } = new Function(
  source + '\nreturn { boostPlan, boostOrder, boostTransientKey };'
)();

function tx(rbf, cpfp, signals) {
  return { rbf: { eligible: rbf, signals: signals }, cpfp: { eligible: cpfp } };
}

/* ---------------- 1. escolha da ação preferida ---------------- */
assert.deepEqual(boostPlan(tx(true, true, true)), { first: 'rbf', other: 'cpfp' },
  'com sinal, RBF vem primeiro e CPFP fica como alternativa');
assert.deepEqual(boostPlan(tx(true, true, false)), { first: 'cpfp', other: 'rbf' },
  'sem sinal, CPFP vem primeiro e RBF fica como alternativa');
assert.deepEqual(boostPlan(tx(true, false, false)), { first: 'rbf', other: '' },
  'sem CPFP, a substituição continua disponível');
assert.deepEqual(boostPlan(tx(false, true, true)), { first: 'cpfp', other: '' },
  'sem RBF, só o CPFP aparece');
assert.equal(boostPlan(tx(false, false, true)), null, 'sem ação elegível não há botão');
assert.equal(boostPlan(null), null, 'transação ausente não quebra a escolha');
console.log('ok   preferência RBF/CPFP e alternativas');

/* ---------------- 2. ordem do fallback ---------------- */
assert.deepEqual(boostOrder(tx(true, true, true), 'rbf'), ['rbf', 'cpfp'],
  'RBF com sinal tenta RBF e depois CPFP');
assert.deepEqual(boostOrder(tx(true, true, false), 'cpfp'), ['cpfp', 'rbf'],
  'CPFP sem sinal tenta CPFP e depois RBF');
assert.deepEqual(boostOrder(tx(true, true, false), 'rbf'), ['rbf', 'cpfp'],
  'clique direto no RBF mantém o RBF como primeira tentativa');
assert.deepEqual(boostOrder(tx(true, false, true), 'rbf'), ['rbf'],
  'sem CPFP, não há segunda tentativa');
assert.deepEqual(boostOrder(tx(false, true, false), 'cpfp'), ['cpfp'],
  'sem RBF, não há segunda tentativa');
assert.deepEqual(boostOrder(tx(false, false, true), 'rbf'), [],
  'sem elegibilidade, a ordem fica vazia');
console.log('ok   ordem automática do fallback');

/* ---------------- 3. recusa transitória volta sozinha ---------------- */
for (const key of [
  'taxa indisponível; tente de novo.',
  'histórico incompleto (faltou transação do servidor); atualize a carteira e tente de novo',
  'carteira ainda não sincronizada',
  'carteira não carregada',
  'Electrum indisponível: conexão fechada',
  'timeout de 5000 ms em blockchain.scripthash.get_history',
  'muitos pedidos; tente de novo em 10 s',
  'transação anterior da entrada ' + 'a'.repeat(64) + ' não encontrada',
  'transação pai não encontrada para o non_witness_utxo',
  'taxa da transação original indisponível',
  'endereço de troco indisponível',
  'a transação tem pendentes demais na cadeia; não é possível conferir o pacote',
  'a transação não está mais pendente nesta carteira; atualize e tente de novo',
  'carteira em atualização; tente de novo'
]) {
  assert.equal(boostTransientKey(key), true, 'recusa transitória: ' + key);
}
for (const key of [
  'a transação já paga a taxa alvo; não há o que substituir',
  'entrada ainda não confirmada; use o CPFP',
  'o troco não cobre a taxa extra da substituição: faltam 10 sats para 20 sats a 10 sat/vB',
  'a saída do pai não cobre a taxa necessária (o retorno ficaria abaixo do pó de 546 sats)',
  'saída própria já gasta; substituir o pai invalidaria a transação filha',
  'nem todas as entradas da transação são desta carteira; não é possível assinar a filha',
  'não há saída própria ainda não gasta para acelerar'
]) {
  assert.equal(boostTransientKey(key), false, 'recusa definitiva: ' + key);
}
console.log('ok   recusas transitórias voltam e definitivas continuam bloqueadas');

/* ---------------- 4. uma legenda visível só ---------------- */
assert.match(app, /var label = t\('acelerar'\);/,
  'o botão usa a legenda única "acelerar"');
assert.doesNotMatch(app, /var label = action === 'rbf' \? t\('substituir'\)/,
  'a legenda visível não alterna entre substituir e acelerar');
console.log('ok   legenda visível única');

/* ---------------- 5. recusa do CPFP não vira "indisponível" ---------------- */
assert.match(extract('boostFailureText'), /a saída do pai não cobre[\s\S]*?t\('saída não cobre a taxa'\)/,
  'a recusa de cobertura do CPFP tem um motivo curto específico');
const failureText = new Function('t',
  extract('boostFailureText') + '\nreturn boostFailureText;')(key => key);
assert.equal(failureText({ spec: { key: 'carteira em atualização; tente de novo' } }),
  'tentar de novo', 'a recusa transitória por atualização não vira "indisponível"');
assert.equal(failureText({
  spec: { key: 'a transação não está mais pendente nesta carteira; atualize e tente de novo' }
}), 'tentar de novo', 'a transação evadida também tem rótulo transitório');
assert.equal(failureText({ spec: null }), 'indisponível',
  'sem motivo reconhecido o rótulo genérico continua');
console.log('ok   recusa de cobertura do CPFP tem motivo específico');

/* ---------------- 6. botão recusado continua focável ---------------- */
const boostSource = ['boostPlan', 'boostFailure', 'boostFailureFull',
  'boostFailureText', 'historyActionsHtml'].map(extract).join('\n');
const boostState = { boostErrors: new Map() };
const view = new Function('t', 'esc', 'state', 'specText', 'boostErrorKey',
  boostSource + '\nreturn { historyActionsHtml: historyActionsHtml };')(
  key => key,
  value => String(value).replace(/&/g, '&amp;').replace(/</g, '&lt;')
    .replace(/>/g, '&gt;').replace(/"/g, '&quot;'),
  boostState,
  spec => (spec && spec.full) || '',
  txid => String(txid || '').toLowerCase()
);
const refusedTxid = 'aa'.repeat(32);
boostState.boostErrors.set(refusedTxid, {
  action: 'cpfp',
  spec: {
    key: 'a saída do pai não cobre a taxa necessária (o retorno ficaria abaixo do pó de 546 sats)',
    full: 'a saída do pai não cobre a taxa necessária (o retorno ficaria abaixo do pó de 546 sats)'
  }
});
const withId = row => Object.assign(row, { txid: refusedTxid });
const refused = view.historyActionsHtml(withId(tx(true, true, false)));
assert.match(refused, /^<button type="button" aria-disabled="true" data-cpfp="/,
  'o botão recusado usa aria-disabled e continua focável');
assert.doesNotMatch(refused, /\sdisabled(\s|>)/,
  'o botão recusado não usa disabled');
assert.match(refused, />saída não cobre a taxa<\/button>$/,
  'o botão recusado mostra o motivo curto');
boostState.boostErrors.set(refusedTxid, { action: 'rbf', spec: null });
assert.match(view.historyActionsHtml(withId(tx(true, false, true))), />indisponível<\/button>$/,
  'sem motivo reconhecido o botão ainda tem rótulo');
boostState.boostErrors.clear();
assert.match(view.historyActionsHtml(withId(tx(true, true, true))), /data-rbf="/,
  'sem recusa, o botão volta a agir');
assert.equal(view.historyActionsHtml(withId(tx(false, false, true))), '',
  'sem ação elegível não há botão');
console.log('ok   botão recusado continua focável e mantém o motivo curto');

/* ---------------- 7. recebimento avisa do pedido extra ---------------- */
/* A taxa de um recebimento pendente não vem no resumo e o pacote desce para
   entrada de terceiro: o clique pede ao servidor o histórico e as transações
   anteriores do pagador. O aviso fica no título do botão, sem mudar a legenda
   visível, e acompanha os pedidos que o clique ainda vai fazer
   (`external_inputs`), não a taxa já apurada (`parent_fee_known`). */
const incoming = view.historyActionsHtml({
  txid: 'bb'.repeat(32),
  rbf: { eligible: false, signals: true },
  cpfp: { eligible: true, parent_fee_known: false, external_inputs: true }
});
assert.match(incoming,
  /title="acelerar recebimento \(pede ao servidor o histórico e as transações anteriores do pagador\)"/,
  'recebimento avisa do pedido antes do clique');
assert.match(incoming, /aria-label="acelerar recebimento/, 'o aviso também é lido em voz alta');
assert.match(incoming, />acelerar<\/button>$/, 'a legenda visível continua a mesma');
const knownButExternal = view.historyActionsHtml({
  txid: 'dd'.repeat(32),
  rbf: { eligible: false, signals: true },
  cpfp: { eligible: true, parent_fee_known: true, external_inputs: true }
});
assert.match(knownButExternal, /title="acelerar recebimento/,
  'com a taxa já apurada o aviso continua: o clique ainda pede histórico de terceiro');
const ownSend = view.historyActionsHtml({
  txid: 'cc'.repeat(32),
  rbf: { eligible: false, signals: true },
  cpfp: { eligible: true, parent_fee_known: true, external_inputs: false }
});
assert.doesNotMatch(ownSend, /title=/, 'envio próprio, sem entrada de terceiro, não ganha aviso');
assert.match(ownSend, />acelerar<\/button>$/, 'envio próprio mantém o botão simples');
console.log('ok   recebimento pendente avisa do pedido extra no título do botão');

console.log('\ntestes da interface de aceleração passaram');
