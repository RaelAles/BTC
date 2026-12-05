/* Resumo do extrato: o total de taxas soma só as transações que gastam algo
   desta carteira. Num recebimento a taxa apurada é a do pagador — ela só
   passa a existir no payload depois do CPFP — e não pode inflar o total.

   node test/app-history-totals.test.mjs */
import assert from 'node:assert/strict';
import fs from 'node:fs';

const app = fs.readFileSync(new URL('../public/app.js', import.meta.url), 'utf8');

const match = app.match(/  function historyFee\(txs\) \{[\s\S]*?\n  \}/);
assert.ok(match, 'função historyFee está presente em public/app.js');
const { historyFee } = new Function(match[0] + '\nreturn { historyFee };')();

/* ---------------- 1. recebimento fora do total de taxas ---------------- */
assert.equal(historyFee([
  { direction: 'out', fee_sats: 2000 },
  { direction: 'self', fee_sats: 300 },
  { direction: 'in', fee_sats: 100 },
  { direction: 'in', fee_sats: null }
]), 2300, 'a taxa do pagador não entra no total de taxas');
console.log('ok   taxa de recebimento não entra no resumo');

/* ---------------- 2. entradas ausentes e nulas ---------------- */
assert.equal(historyFee([]), 0, 'extrato vazio soma zero');
assert.equal(historyFee([{ direction: 'out', fee_sats: null }]), 0,
  'taxa ainda não apurada soma zero');
assert.equal(historyFee([{ direction: 'out' }]), 0, 'campo ausente não vira NaN');
console.log('ok   taxa ausente soma zero');

console.log('\ntestes do resumo do extrato passaram');
