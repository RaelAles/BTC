/* Percentual da taxa: um formatador só para o formulário, o resumo do PSBT
   e o resumo do transmitir, e uma base só (saídas sem troco, incluindo envio
   para endereço de recebimento da própria carteira). As funções são extraídas
   de public/app.js e exercitadas sem browser, como nos outros testes do app.

   node test/app-fee-pct.test.mjs */
import assert from 'node:assert/strict';
import fs from 'node:fs';

const app = fs.readFileSync(new URL('../public/app.js', import.meta.url), 'utf8');

function extract(name) {
  const match = app.match(new RegExp('  function ' + name + '\\([^)]*\\) \\{[\\s\\S]*?\\n  \\}'));
  assert.ok(match, 'função ' + name + ' está presente em public/app.js');
  return match[0];
}

assert.equal(app.includes('fmtPercent'), false,
  'fmtPercent foi eliminado; há um só formatador de percentual');
console.log('ok   um formatador só para o percentual');

/* ---------------- 1. regra de casas e piso ---------------- */
const { feePctText, feePct, naoTroco } = new Function(
  ['feePctText', 'feePct', 'naoTroco'].map(extract).join('\n') +
    '\nreturn { feePctText, feePct, naoTroco };'
)();

assert.equal(feePctText(12500, 100000), '12.5', '>=10% leva uma casa');
assert.equal(feePctText(10000, 100000), '10.0', '10% ainda leva uma casa');
assert.equal(feePctText(9000, 100000), '9.00', '>=1% leva duas casas');
assert.equal(feePctText(1000, 100000), '1.00', '1% leva duas casas');
assert.equal(feePctText(500, 100000), '0.500', '<1% leva três casas');
assert.equal(feePctText(1, 100000000), '<0.001', 'taxa minúscula usa o piso');
assert.equal(feePctText(0, 100000), '', 'taxa zero não exibe percentual');
assert.equal(feePctText(100, 0), '', 'sem base não exibe percentual');
assert.equal(feePctText(100, null), '', 'base ausente não exibe percentual');
console.log('ok   casas adaptativas, piso e ausência de taxa/base');

/* ---------------- 2. HTML do resumo escapa o piso ---------------- */
const html = new Function(
  'esc', 'dec',
  extract('feePctText') + '\n' + extract('feePct') +
    '\nreturn { feePct };'
)(s => String(s).replace(/</g, '&lt;'), s => String(s)).feePct;
assert.match(html(12500, 100000), /12\.5%/);
assert.match(html(1, 100000000), /&lt;0\.001%/,
  'o `<` do piso é escapado antes de entrar em innerHTML');
assert.equal(html(0, 100000), '', 'sem taxa não há separador nem 0%');
assert.equal(html(100, 0), '', 'sem base não há separador nem 0%');
console.log('ok   HTML do percentual escapa o piso e omite taxa/base ausente');

/* ---------------- 3. base: saídas sem troco ---------------- */
const outputs = [
  { own: 'externo', value: 50000 },
  { own: 'recebimento', value: 50000 },
  { own: 'troco', value: 90000 }
];
assert.equal(naoTroco(outputs), 100000,
  'inclui externo e recebimento da própria carteira; exclui troco');
assert.equal(naoTroco([{ own: 'troco', value: 90000 }]), 0, 'só troco não tem base');
assert.equal(naoTroco(null), 0, 'saídas ausentes não quebram a base');
console.log('ok   base do percentual é a soma das saídas sem troco');

/* ---------------- 4. formulário usa o mesmo arredondamento ---------------- */
{
  const line = { textContent: '' };
  const renderFeeLine = new Function(
    '$', 'feeRateNow', 'feeQuotes', 'amountSats', 't', 'dec', 'feePctText',
    extract('renderFeeLine') + '\nreturn renderFeeLine;'
  )(
    sel => sel === '#fee-line' ? line : null,
    () => 5,
    () => ({ 5: 12500 }),
    () => 100000,
    (key, vars) => key.replace(/\{(\w+)\}/g, (_, k) => vars[k]),
    value => String(value),
    feePctText
  );
  renderFeeLine();
  assert.match(line.textContent, /12\.5%/,
    'o formulário mostra o mesmo 12.5% do resumo');
  assert.doesNotMatch(line.textContent, /12\.50%|13%/);
  console.log('ok   formulário e resumo usam o mesmo arredondamento');
}

/* ---------------- 5. resumo do PSBT e do transmitir ---------------- */
let feeElement = { innerHTML: '' };
const common = {
  $: sel => sel === '#send-meta-fee' || sel === '#broadcast-meta-fee'
    ? feeElement
    : null,
  t: key => key,
  dec: value => String(value),
  esc: value => String(value),
  signedBtc: (sats, dir) => dir + ':' + sats,
  feePct: html,
  naoTroco,
  metaRow: () => null
};

const sendDeps = {
  ...common,
  psbtFileName: () => 'psbt.psbt',
  amountSats: () => 50000,
  state: { fees: null }
};
const broadcastDeps = {
  ...common,
  fmtInt: value => String(value),
  broadcastCell: () => {},
  state: { broadcastName: '' },
  updateScroll: () => {}
};

function renderFee(fnName, deps, payload) {
  feeElement = { innerHTML: '' };
  const fn = new Function(
    ...Object.keys(deps),
    extract(fnName) + '\nreturn ' + fnName + ';'
  )(...Object.values(deps));
  fn(payload);
  return feeElement.innerHTML;
}

const payload = {
  txid: 'abc12345',
  fee_sats: 12500,
  vsize: 200,
  locktime: 0,
  sequences: [],
  outputs,
  inputs: [],
  recipient: { address: 'destino', value: 50000 },
  warnings: []
};
const sendHtml = renderFee('renderSendMeta', sendDeps, payload);
assert.match(sendHtml, /12\.5%/,
  'resumo do PSBT calcula sobre externo + recebimento, sem o troco');

const broadcastHtml = renderFee('renderBroadcast', broadcastDeps, payload);
assert.match(broadcastHtml, /12\.5%/,
  'resumo do transmitir calcula sobre externo + recebimento, sem o troco');
console.log('ok   resumo do PSBT e broadcast usam a mesma base e formato');

/* ---------------- 6. sem taxa/sem base, sem `| 0%` ---------------- */
for (const [name, deps] of [['renderSendMeta', sendDeps], ['renderBroadcast', broadcastDeps]]) {
  const zeroFee = renderFee(name, deps, {
    txid: 'abc12345', fee_sats: 0, vsize: 0, outputs: [{ own: 'externo', value: 1 }]
  });
  assert.equal(zeroFee, 'out:0', name + ': taxa zero não vira | 0%');
  const onlyChange = renderFee(name, deps, {
    txid: 'abc12345', fee_sats: 1000, vsize: 200,
    outputs: [{ own: 'troco', value: 1000 }]
  });
  assert.equal(onlyChange, 'out:1000', name + ': só troco não vira | 0%');
}
console.log('ok   taxa zero ou sem base omite o percentual');

console.log('\ntestes do percentual da taxa passaram');
