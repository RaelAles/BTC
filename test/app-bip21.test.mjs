/* Endereço de pagamento do QR (BIP21) lido por public/app.js.

   O leitor preenche o destino com o endereço e a quantidade com o `amount`
   quando ele existe. As três funções puras são extraídas do app e
   exercitadas sem browser, como em test/app-boost.test.mjs.

   node test/app-bip21.test.mjs */
import assert from 'node:assert/strict';
import fs from 'node:fs';

const app = fs.readFileSync(new URL('../public/app.js', import.meta.url), 'utf8');

function extract(name) {
  const re = new RegExp('  function ' + name + '\\([^)]*\\) \\{[\\s\\S]*?\\n  \\}');
  const match = app.match(re);
  assert.ok(match, 'função ' + name + ' está presente em public/app.js');
  return match[0];
}

const source = ['parseBip21', 'addressLooksValid', 'parseBtcSats'].map(extract).join('\n');
const { parseBip21 } = new Function(source + '\nreturn { parseBip21 };')();

const BECH32 = 'bc1qar0srrr7xfkvy5l643lydnw9re59gtzzwf5mdq';
const LEGADO = '1BoatSLRHtKNngkdXEeobR76b53LETtpyT';

/* ---------------- 1. forma completa e opcional ---------------- */
assert.deepEqual(
  parseBip21('bitcoin:' + BECH32 + '?amount=0.00123456'),
  { address: BECH32, sats: 123456 },
  'esquema, endereço e valor'
);
assert.deepEqual(
  parseBip21(BECH32),
  { address: BECH32, sats: null },
  'endereço puro, sem esquema nem valor'
);
assert.deepEqual(
  parseBip21('bitcoin:' + BECH32),
  { address: BECH32, sats: null },
  'esquema sem parâmetros não inventa valor'
);
assert.deepEqual(
  parseBip21('  bitcoin:' + LEGADO + '  '),
  { address: LEGADO, sats: null },
  'espaço em volta é aparado, endereço legado passa'
);
assert.deepEqual(
  parseBip21('BITCOIN:' + BECH32 + '?amount=1'),
  { address: BECH32, sats: 100000000 },
  'esquema em caixa alta'
);

/* ---------------- 2. parâmetros ---------------- */
assert.deepEqual(
  parseBip21('bitcoin:' + BECH32 + '?label=x&amount=0.5&message=oi'),
  { address: BECH32, sats: 50000000 },
  'valor no meio dos parâmetros, rótulo e mensagem ignorados'
);
assert.deepEqual(
  parseBip21('bitcoin:' + BECH32 + '?amount='),
  { address: BECH32, sats: null },
  'amount vazio não vira zero'
);
assert.deepEqual(
  parseBip21('bitcoin:' + BECH32 + '?amount=abc'),
  { address: BECH32, sats: null },
  'amount inválido não vira valor'
);
assert.deepEqual(
  parseBip21('bitcoin:' + BECH32 + '?amount=1.123456789'),
  { address: BECH32, sats: null },
  'valor com mais de oito casas é recusado'
);
assert.deepEqual(
  parseBip21('bitcoin:' + BECH32 + '?amount=0'),
  { address: BECH32, sats: null },
  'zero não é valor de pagamento'
);
assert.deepEqual(
  parseBip21('bitcoin:' + BECH32 + '?AMOUNT=0.25'),
  { address: BECH32, sats: 25000000 },
  'nome do parâmetro em caixa alta'
);

/* ---------------- 3. recusas ---------------- */
assert.equal(parseBip21(''), null, 'texto vazio');
assert.equal(parseBip21(null), null, 'sem texto');
assert.equal(parseBip21('bitcoin:'), null, 'esquema sem endereço');
assert.equal(parseBip21('bitcoin:nao-e-endereco?amount=1'), null, 'endereço inválido');
/* O formato deixa passar endereço com checksum errado: quem confere é o
   servidor, como no campo digitado (ver updateSendAvailability). */
assert.deepEqual(
  parseBip21(BECH32.slice(0, -1) + 'x'),
  { address: BECH32.slice(0, -1) + 'x', sats: null },
  'bech32 com checksum errado passa no formato e é recusado depois pelo servidor'
);
assert.equal(parseBip21('xpub6BosfCnifzxcFwrSzQiqu2DBVTshkCXacvNsWGYJVVhhawA7d4R5WSWGFNbi8Aw6ZRc1brxMyWMzG3DSSSSoekkudhUd9yLb6qx39T9nMdj'), null,
  'chave pública não é endereço');
assert.equal(parseBip21('https://exemplo.com/' + BECH32), null, 'URL não é pagamento BIP21');

console.log('ok   BIP21: endereço, valor opcional, parâmetros e recusas');
