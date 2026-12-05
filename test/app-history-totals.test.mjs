/* Resumo do extrato: o total de taxas soma só as transações que gastam algo
   desta carteira. Num recebimento a taxa apurada é a do pagador — ela só
   passa a existir no payload depois do CPFP — e não pode inflar o total.
   As duas funções são extraídas de public/app.js e exercitadas sem browser;
   a conferência final é sobre o HTML de `#history-summary`, para o teste
   também pegar `renderHistoryTotals` deixando de chamar `historyFee`.

   node test/app-history-totals.test.mjs */
import assert from 'node:assert/strict';
import fs from 'node:fs';

const app = fs.readFileSync(new URL('../public/app.js', import.meta.url), 'utf8');

function extract(name) {
  const match = app.match(new RegExp('  function ' + name + '\\([^)]*\\) \\{[\\s\\S]*?\\n  \\}'));
  assert.ok(match, 'função ' + name + ' está presente em public/app.js');
  return match[0];
}

let lastHtml = '';
const { historyFee, renderHistoryTotals } = new Function(
  't', 'fmtInt', 'signedBtc', 'esc', '$',
  extract('historyFee') + '\n' + extract('renderHistoryTotals') +
    '\nreturn { historyFee, renderHistoryTotals };'
)(
  key => key,
  value => String(value),
  (value, dir) => dir + ':' + value,
  value => String(value),
  () => ({
    set innerHTML(value) { lastHtml = value; },
    get innerHTML() { return lastHtml; }
  })
);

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

/* ---------------- 3. o resumo desenhado usa historyFee ---------------- */
renderHistoryTotals({
  transactions: [
    {
      direction: 'out', fee_sats: 2000, sent_sats: 60000,
      addresses: [{ address: 'destino' }]
    },
    {
      direction: 'self', fee_sats: 300,
      addresses: [{ address: 'troco' }]
    },
    {
      direction: 'in', fee_sats: 100, received_sats: 5000,
      addresses: [{ address: 'recebimento' }]
    },
    {
      direction: 'in', fee_sats: null, received_sats: 7000,
      addresses: [{ address: 'recebimento' }]
    }
  ]
});
assert.match(lastHtml, /<dl class="history-totals"/,
  'o resumo é montado em #history-summary');
assert.match(lastHtml, /<dt>taxas<\/dt><dd>out:2300<\/dd>/,
  'o total de taxas no HTML soma só saídas e auto-envios');
assert.match(lastHtml, /<dt>enviado<\/dt><dd>out:60000<\/dd>/,
  'o enviado soma as transações de saída');
assert.match(lastHtml, /<dt>recebido<\/dt><dd>in:12000<\/dd>/,
  'o recebido soma os recebimentos');
assert.match(lastHtml, /<dt>endereços<\/dt><dd>3<\/dd>/,
  'a contagem usa endereços únicos');

renderHistoryTotals({
  transactions: [
    { direction: 'in', fee_sats: 1200, received_sats: 5000, addresses: [] }
  ]
});
assert.match(lastHtml, /<dt>taxas<\/dt><dd>out:0<\/dd>/,
  'só recebimentos, a taxa do pagador não entra no HTML do resumo');
console.log('ok   renderHistoryTotals publica o total sem a taxa do pagador');

console.log('\ntestes do resumo do extrato passaram');
