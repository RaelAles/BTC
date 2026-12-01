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
  'entrada ainda não confirmada; use o CPFP',
  'a transação já paga a taxa alvo; não há o que substituir',
  'endereço de troco indisponível'
]) {
  assert.equal(boostTransientKey(key), true, 'recusa transitória: ' + key);
}
for (const key of [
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
assert.match(app, /a saída do pai não cobre[\s\S]*?t\('saída não cobre a taxa'\)/,
  'a recusa de cobertura do CPFP tem um motivo curto específico');
console.log('ok   recusa de cobertura do CPFP tem motivo específico');

console.log('\ntestes da interface de aceleração passaram');
