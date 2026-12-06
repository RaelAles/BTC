/* Teste do RBF: a transação pendente pode ser substituída pelas mesmas
   entradas, com a taxa extra tirada do troco. Sem rede: servidor Electrum
   falso, e a substituição e a filha do CPFP são assinadas pelos dois núcleos
   — o do projeto e o embutido no Cofre, que é quem assina na vida real.

   node test/rbf.test.mjs */
import assert from 'node:assert/strict';
import { deriveAddress, parseXpub } from '../src/derivation.js';
import { scripthash, openElectrum, setConnectOverride } from '../src/electrum.js';
import { WalletScanner } from '../src/wallet-sync.js';
import BTC from '../src/btc-core.js';
import { startFakeElectrum, nodeConnect } from './fake-electrum.mjs';
import { makeTx } from './tx-fixture.mjs';
import { loadCofreCore } from './cofre-core-fixture.mjs';

setConnectOverride(nodeConnect);

/* O núcleo do Cofre, extraído do HTML, assina as mesmas transações: é ele que
   aplica as regras mais estritas (SIGHASH_DEFAULT no Taproot, sem campo
   parcial, UTXO anterior inteiro). Comparar o hex dos dois prova que o PSBT
   do Monitor é legível pelo Cofre, e não só pelo núcleo do projeto. */
const C = loadCofreCore();

const bits = '1' + '0'.repeat(255);
const hd = await BTC.deriveHD(bits);
const ehd = await C.deriveHD(bits);
const zeros = new Uint8Array(32);
const account = parseXpub(hd.accounts.bip84.xpub);
const receive = await deriveAddress('bip84', account, 0, 0);
const receive2 = await deriveAddress('bip84', account, 0, 1);
const change = await deriveAddress('bip84', account, 1, 0);
const change1 = await deriveAddress('bip84', account, 1, 1);
const destination = BTC.derive('10' + '0'.repeat(254)).addresses.p2wpkh;
const externalScript = BTC.scriptFromAddress(destination);
const externalScript2 = BTC.scriptFromAddress(BTC.derive('01' + '0'.repeat(254)).addresses.p2wpkh);

const funding = makeTx(
  [{ txid: 'a1'.repeat(32), vout: 0 }],
  [{ value: 100000, script: receive.script }]
);

function txFrom(inputs, outputs, opts = {}) {
  const tx = {
    version: 2,
    inputs: inputs.map(i => ({
      txid: i.txid, vout: i.vout,
      scriptSig: new Uint8Array(0), sequence: i.sequence
    })),
    outputs: outputs.map(o => ({ value: BigInt(o.value), script: o.script })),
    witnesses: [], locktime: opts.locktime || 0, segwit: false
  };
  return { tx, raw: BTC.bytesToHex(BTC.writeTx(tx, false)), txid: BTC.txidOf(tx) };
}

function spend(sequence, outputs, opts = {}) {
  const inputs = opts.inputs || [{ txid: funding.txid, vout: 0, sequence }];
  return txFrom(inputs, outputs, opts);
}

async function scanWith(parent, opts = {}) {
  const histories = {
    [scripthash(receive.script)]: [
      { height: opts.fundingHeight == null ? 800000 : opts.fundingHeight, tx_hash: funding.txid },
      { height: 0, tx_hash: parent.txid }
    ]
  };
  if (parent.change) {
    histories[scripthash(change.script)] = [{ height: 0, tx_hash: parent.txid }];
  }
  for (const [script, entries] of (opts.histories || [])) {
    const key = scripthash(script);
    histories[key] = (histories[key] || []).concat(entries);
  }
  const txs = {
    [funding.txid]: funding.raw,
    [parent.txid]: parent.raw,
    ...(opts.txs || {})
  };
  const fake = await startFakeElectrum({ histories, txs });
  const client = await openElectrum({
    servers: [{ host: '127.0.0.1', port: fake.port, secure: false }],
    timeoutMs: 5000
  });
  const scanner = await new WalletScanner({
    xpub: hd.accounts.bip84.xpub, account, client
  }).init();
  await scanner.fullSync();
  return { fake, client, scanner };
}

/* ---------------- 1. substituição válida ---------------- */
{
  const parent = spend(0xfffffffd, [
    { value: 60000, script: externalScript },
    { value: 39000, script: change.script }
  ]);
  parent.change = true;
  const { fake, client, scanner } = await scanWith(parent);
  const row = (await scanner.payload()).transactions.find(t => t.txid === parent.txid);
  assert.ok(row, 'a transação pendente está no extrato');
  assert.equal(row.rbf.eligible, true, 'a transação sinaliza RBF e tem troco');
  assert.equal(row.rbf.signals, true);

  await assert.rejects(scanner.prepareRbf({ txid: funding.txid, feeRate: 20 }),
    /já foi confirmada/);
  await assert.rejects(scanner.prepareRbf({ txid: 'ff'.repeat(32), feeRate: 20 }),
    /não encontrada nesta carteira/);

  const target = 20;
  const j = await scanner.prepareRbf({ txid: parent.txid, feeRate: target });
  assert.equal(j.old_txid, parent.txid);
  assert.equal(j.rbf, true, 'a substituição sinaliza BIP125');
  assert.ok(j.fee_sats > 1000, 'a substituição paga mais taxa absoluta');
  assert.ok(j.fee_sats >= 1000 + Math.ceil(j.vsize / 10),
    'a taxa extra cobre ao menos o piso de relay (0,1 sat/vB) da vsize');
  assert.ok(j.fee_rate >= target - 1e-9,
    'a substituição atinge a taxa alvo: ' + j.fee_rate);

  const psbt = BTC.parsePsbt(BTC.psbtParseInput(j.psbt));
  assert.equal(psbt.tx.inputs.length, 1);
  assert.equal(psbt.tx.inputs[0].txid, funding.txid);
  assert.equal(psbt.tx.inputs[0].vout, 0);
  assert.equal(psbt.tx.inputs[0].sequence, 0xfffffffd);
  assert.equal(psbt.tx.outputs.length, 2);
  assert.equal(psbt.tx.outputs[0].value, 60000n, 'o destino externo não muda');
  assert.equal(psbt.tx.outputs[1].value, BigInt(39000 - (j.fee_sats - 1000)),
    'a taxa extra sai do troco');
  assert.ok(psbt.outputs[1].some(e => e.key[0] === 0x02),
    'o troco mantém a origem BIP32');
  const review = await BTC.analyzePsbt(BTC.psbtParseInput(j.psbt), hd);
  assert.equal(review.outputs[0].own, 'externo');
  assert.equal(review.outputs[1].own, 'troco');

  const signed = await BTC.signPsbt(BTC.psbtParseInput(j.psbt), hd, zeros);
  assert.equal(signed.txid, j.txid);
  /* Mesma substituição, assinada pelo núcleo do Cofre: mesma chave, mesma
     assinatura. É a prova de que o PSBT montado aqui é assinável lá. */
  const byCofre = await C.signPsbt(BTC.psbtParseInput(j.psbt), ehd, zeros);
  assert.equal(byCofre.txHex, signed.txHex, 'o Cofre assina a substituição igual');
  assert.equal(byCofre.txid, signed.txid, 'o txid da substituição confere no Cofre');
  const final = BTC.readTx(BTC.hexToBytes(signed.txHex));
  assert.equal(final.inputs[0].sequence, 0xfffffffd);
  assert.equal(final.outputs[0].value, 60000n);
  assert.equal(Number(final.outputs[1].value), 39000 - (j.fee_sats - 1000));

  /* A regra BIP125 3/4 é conferida na transação ASSINADA, com a vsize real,
     e não contra a mesma estimativa que calculou a taxa. */
  const actualFee = 100000n - final.outputs.reduce((sum, out) => sum + out.value, 0n);
  const actualVsize = BTC.vsizeOf(final);
  const parentVsize = BTC.vsizeOf(parent.tx);
  assert.equal(actualFee, BigInt(j.fee_sats), 'a taxa montada é a taxa assinada');
  assert.ok(actualFee >= 1000n + BigInt(Math.ceil(actualVsize / 10)),
    'a taxa assinada cobre a original + o piso de relay da vsize real');
  assert.ok(Number(actualFee) / actualVsize > 1000 / parentVsize,
    'a taxa por vbyte assinada é maior que a da original');

  await client.close();
  await fake.close();
  console.log('ok   RBF monta, assina e mantém o destino; a taxa sai do troco');
}

/* ---------------- 2. transação antiga, sem sinal BIP125 ---------------- */
{
  const parent = spend(0xffffffff, [
    { value: 60000, script: externalScript },
    { value: 39000, script: change.script }
  ]);
  parent.change = true;
  const { fake, client, scanner } = await scanWith(parent);
  const row = (await scanner.payload()).transactions.find(t => t.txid === parent.txid);
  assert.equal(row.rbf.eligible, true, 'a substituição também é oferecida sem sinal');
  assert.equal(row.rbf.signals, false);
  const j = await scanner.prepareRbf({ txid: parent.txid, feeRate: 20 });
  assert.equal(j.rbf, true, 'a substituição sinaliza BIP125');
  await client.close();
  await fake.close();
  console.log('ok   transação antiga sem sinal também pode ser substituída (full RBF)');
}

/* ---------------- 3. sem troco para pagar a taxa extra ---------------- */
{
  const parent = spend(0xfffffffd, [
    { value: 99000, script: externalScript }
  ]);
  const { fake, client, scanner } = await scanWith(parent);
  const row = (await scanner.payload()).transactions.find(t => t.txid === parent.txid);
  assert.equal(row.rbf.eligible, false, 'sem troco não há botão de RBF');
  await assert.rejects(scanner.prepareRbf({ txid: parent.txid, feeRate: 20 }),
    /não tem troco/);
  await client.close();
  await fake.close();
  console.log('ok   RBF recusa transação sem troco');
}

/* ---------------- 4. troco pequeno demais para a taxa extra ---------------- */
{
  const parent = spend(0xfffffffd, [
    { value: 99000, script: externalScript },
    { value: 547, script: change.script }
  ]);
  parent.change = true;
  const { fake, client, scanner } = await scanWith(parent);
  await assert.rejects(scanner.prepareRbf({ txid: parent.txid, feeRate: 20 }),
    /faltam \d+ sats para \d+ sats a 20 sat\/vB/);
  await client.close();
  await fake.close();
  console.log('ok   RBF recusa troco que não cobre a taxa extra');
}

/* ---------------- 5. a original já paga a taxa alvo ---------------- */
{
  const parent = spend(0xfffffffd, [
    { value: 50000, script: externalScript },
    { value: 48000, script: change.script }
  ]);
  parent.change = true;
  const { fake, client, scanner } = await scanWith(parent);
  await assert.rejects(scanner.prepareRbf({ txid: parent.txid, feeRate: 10 }),
    /já paga a taxa alvo; não há o que substituir/);
  await client.close();
  await fake.close();
  console.log('ok   RBF recusa substituição sem ganho de taxa');
}

/* ---------------- 5b. a margem é o piso de relay ---------------- */
/* A original paga 1 sat (taxa por vbyte baixíssima). Pedido logo acima dela:
   a taxa extra tem de cobrir o piso de relay (0,1 sat/vB = ceil(vsize/10)
   sats) e não mais 1 sat/vB (ceil(vsize) sats), como antes. */
{
  const parent = spend(0xfffffffd, [
    { value: 60000, script: externalScript },
    { value: 39999, script: change.script }
  ]);
  parent.change = true;
  const { fake, client, scanner } = await scanWith(parent);
  const j = await scanner.prepareRbf({ txid: parent.txid, feeRate: 0.01 });
  assert.equal(j.old_fee_sats, 1);
  assert.equal(j.fee_sats, 1 + Math.ceil(j.vsize / 10),
    'a taxa extra é o piso de relay sobre a vsize');
  assert.ok(j.fee_sats < 1 + j.vsize, 'a margem é menor que 1 sat/vB');
  assert.ok(j.fee_rate > j.old_fee_rate, 'a taxa por vbyte sobe');
  /* A margem é parâmetro: o servidor respondeu 500 sat/kvB (0,5 sat/vB) e o
     alvo passa a ser a original + ceil(vsize/2). */
  const j2 = await scanner.prepareRbf({
    txid: parent.txid, feeRate: 0.01, minIncrementKvb: 500
  });
  assert.equal(j2.fee_sats, 1 + Math.ceil(j2.vsize / 2),
    'a margem segue o valor consultado no servidor');
  assert.ok(j2.fee_sats > j.fee_sats, 'margem maior cobra mais');
  /* Acima do teto do projeto (10 sat/vB) a margem cai no padrão em vez de
     virar taxa extra tirada do troco. */
  const j3 = await scanner.prepareRbf({
    txid: parent.txid, feeRate: 0.01, minIncrementKvb: 200000
  });
  assert.equal(j3.fee_sats, j.fee_sats, 'margem acima do teto cai no padrão');
  await client.close();
  await fake.close();
  console.log('ok   RBF cobra a margem do piso de relay, não 1 sat/vB');
}

/* ---------------- 6. mais de um destino externo ---------------- */
{
  const parent = spend(0xfffffffd, [
    { value: 30000, script: externalScript },
    { value: 30000, script: externalScript2 },
    { value: 39000, script: change.script }
  ]);
  parent.change = true;
  const { fake, client, scanner } = await scanWith(parent);
  const row = (await scanner.payload()).transactions.find(t => t.txid === parent.txid);
  assert.equal(row.rbf.eligible, false, 'dois externos não ganham botão de RBF');
  await assert.rejects(scanner.prepareRbf({ txid: parent.txid, feeRate: 20 }),
    /mais de um destino externo/);
  await client.close();
  await fake.close();
  console.log('ok   RBF recusa transação com mais de um destino externo');
}

/* ---------------- 7. entrada ainda não confirmada ---------------- */
{
  const parent = spend(0xfffffffd, [
    { value: 60000, script: externalScript },
    { value: 39000, script: change.script }
  ]);
  parent.change = true;
  const { fake, client, scanner } = await scanWith(parent, { fundingHeight: 0 });
  await assert.rejects(scanner.prepareRbf({ txid: parent.txid, feeRate: 20 }),
    /entrada ainda não confirmada; use o CPFP/);
  await client.close();
  await fake.close();
  console.log('ok   RBF manda a entrada não confirmada para o CPFP');
}

/* ---------------- 8. saída própria já gasta ---------------- */
{
  const parent = spend(0xfffffffd, [
    { value: 60000, script: externalScript },
    { value: 39000, script: change.script }
  ]);
  parent.change = true;
  const child = txFrom(
    [{ txid: parent.txid, vout: 1, sequence: 0xffffffff }],
    [{ value: 38000, script: externalScript }]
  );
  const { fake, client, scanner } = await scanWith(parent, {
    histories: [[change.script, [{ height: 0, tx_hash: child.txid }]]],
    txs: { [child.txid]: child.raw }
  });
  await assert.rejects(scanner.prepareRbf({ txid: parent.txid, feeRate: 20 }),
    /saída própria já gasta/);
  await client.close();
  await fake.close();
  console.log('ok   RBF recusa pai com troco já gasto por uma filha');
}

/* ---------------- 9. entrada de terceiro ---------------- */
{
  const foreignFunding = makeTx(
    [{ txid: 'b2'.repeat(32), vout: 0 }],
    [{ value: 50000, script: externalScript }]
  );
  const parent = spend(0xfffffffd, [
    { value: 60000, script: externalScript },
    { value: 89000, script: change.script }
  ], {
    inputs: [
      { txid: funding.txid, vout: 0, sequence: 0xfffffffd },
      { txid: foreignFunding.txid, vout: 0, sequence: 0xfffffffd }
    ]
  });
  parent.change = true;
  const { fake, client, scanner } = await scanWith(parent, {
    histories: [[externalScript, [{ height: 800000, tx_hash: foreignFunding.txid }]]],
    txs: { [foreignFunding.txid]: foreignFunding.raw }
  });
  await assert.rejects(scanner.prepareRbf({ txid: parent.txid, feeRate: 20 }),
    /nem todas as entradas .* substituição/);
  await client.close();
  await fake.close();
  console.log('ok   RBF recusa transação com entrada que não é desta carteira');
}

/* ---------------- 10. locktime da original é mantido ---------------- */
{
  const parent = spend(0xfffffffd, [
    { value: 60000, script: externalScript },
    { value: 39000, script: change.script }
  ], { locktime: 500000001 });
  parent.change = true;
  const { fake, client, scanner } = await scanWith(parent);
  const j = await scanner.prepareRbf({ txid: parent.txid, feeRate: 20 });
  assert.equal(j.locktime, 500000001);
  const psbt = BTC.parsePsbt(BTC.psbtParseInput(j.psbt));
  assert.equal(psbt.tx.locktime, 500000001, 'a substituição não desagenda a original');
  await client.close();
  await fake.close();
  console.log('ok   RBF preserva o locktime da original');
}

/* ---------------- 11. histórico incompleto ---------------- */
{
  const parent = spend(0xfffffffd, [
    { value: 60000, script: externalScript },
    { value: 39000, script: change.script }
  ]);
  parent.change = true;
  const { fake, client, scanner } = await scanWith(parent);
  scanner.errors = new Map([['ff'.repeat(32), 'transação ilegível']]);
  await assert.rejects(scanner.prepareRbf({ txid: parent.txid, feeRate: 20 }),
    /histórico incompleto/);
  await client.close();
  await fake.close();
  console.log('ok   RBF recusa histórico incompleto');
}

/* ---------------- 12. RBF recusado, CPFP cobre ---------------- */
{
  const parent = spend(0xfffffffd, [
    { value: 50000, script: externalScript },
    { value: 600, script: change.script },
    { value: 49000, script: receive2.script }
  ]);
  parent.change = true;
  const { fake, client, scanner } = await scanWith(parent, {
    histories: [[receive2.script, [{ height: 0, tx_hash: parent.txid }]]]
  });
  const row = (await scanner.payload()).transactions.find(t => t.txid === parent.txid);
  assert.equal(row.rbf.eligible, true, 'o troco pequeno ainda torna o RBF elegível');
  assert.equal(row.rbf.signals, true);
  assert.equal(row.cpfp.eligible, true, 'a saída grande também torna o CPFP elegível');

  await assert.rejects(scanner.prepareRbf({ txid: parent.txid, feeRate: 100 }),
    /faltam \d+ sats/);
  const j = await scanner.prepareCpfp({ txid: parent.txid, feeRate: 100 });
  assert.equal(j.input.txid, parent.txid);
  assert.equal(j.input.vout, 2, 'o CPFP usa a maior saída própria');
  assert.ok(j.fee_sats > 0, 'a filha paga a taxa que faltava');
  assert.ok(j.package.fee_rate >= 100 - 1e-9,
    'o pacote atinge a taxa alvo: ' + j.package.fee_rate);
  assert.ok(j.output.value >= 546, 'o retorno fica acima do pó');
  await client.close();
  await fake.close();
  console.log('ok   RBF sem cobertura cede lugar ao CPFP');
}

/* ---------------- 13. CPFP recusado, RBF cobre ---------------- */
{
  const parent = spend(0xffffffff, [
    { value: 84000, script: externalScript },
    { value: 15000, script: change.script }
  ]);
  parent.change = true;
  const { fake, client, scanner } = await scanWith(parent);
  const row = (await scanner.payload()).transactions.find(t => t.txid === parent.txid);
  assert.equal(row.rbf.eligible, true);
  assert.equal(row.rbf.signals, false);
  assert.equal(row.cpfp.eligible, true);
  assert.equal(row.cpfp.external_inputs, false,
    'envio próprio com entradas confirmadas não pede histórico ao servidor');

  await assert.rejects(scanner.prepareCpfp({ txid: parent.txid, feeRate: 100 }),
    /não cobre a taxa necessária/);
  const j = await scanner.prepareRbf({ txid: parent.txid, feeRate: 100 });
  assert.equal(j.old_fee_sats, 1000);
  assert.ok(j.fee_sats > 1000, 'a substituição paga mais taxa absoluta');
  assert.ok(j.fee_rate >= 100 - 1e-9,
    'a substituição atinge a taxa alvo: ' + j.fee_rate);
  const psbt = BTC.parsePsbt(BTC.psbtParseInput(j.psbt));
  assert.equal(psbt.tx.outputs[0].value, 84000n, 'o destino externo não muda');
  await client.close();
  await fake.close();
  console.log('ok   CPFP sem cobertura cede lugar ao RBF');
}

/* ---------------- 14. RBF reparte a taxa entre dois trocos ---------------- */
{
  const parent = spend(0xfffffffd, [
    { value: 60000, script: externalScript },
    { value: 20000, script: change.script },
    { value: 19000, script: change1.script }
  ]);
  parent.change = true;
  const { fake, client, scanner } = await scanWith(parent, {
    histories: [[change1.script, [{ height: 0, tx_hash: parent.txid }]]]
  });
  const row = (await scanner.payload()).transactions.find(t => t.txid === parent.txid);
  assert.equal(row.rbf.eligible, true, 'dois trocos ainda deixam o RBF elegível');

  const j = await scanner.prepareRbf({ txid: parent.txid, feeRate: 200 });
  const psbt = BTC.parsePsbt(BTC.psbtParseInput(j.psbt));
  assert.equal(psbt.tx.outputs.length, 3);
  assert.equal(psbt.tx.outputs[0].value, 60000n, 'o destino externo fica intacto');
  const changeA = Number(psbt.tx.outputs[1].value);
  const changeB = Number(psbt.tx.outputs[2].value);
  assert.ok(changeA >= 546 && changeB >= 546, 'nenhum troco fica abaixo do pó');
  assert.ok(changeA <= 20000 && changeB <= 19000, 'a taxa extra sai dos trocos');
  assert.ok(changeA < 20000 || changeB < 19000, 'pelo menos um troco diminui');
  assert.equal(changeA + changeB, 39000 - (j.fee_sats - 1000),
    'a soma dos trocos paga exatamente a taxa extra');
  await client.close();
  await fake.close();
  console.log('ok   RBF reparte a taxa extra entre dois trocos');
}

/* ---------------- 15. recebimento pendente: CPFP sem tocar no envio ---------------- */
/* A transação que paga a carteira não tem entrada nossa: a taxa dela não está
   no resumo. O CPFP vale assim mesmo, porque a filha gasta uma saída NOSSA do
   pai. A transação anterior do pagador só é pedida no clique, e só ela; a
   altura dela vem do histórico do script gasto. */
{
  const payerFunding = makeTx(
    [{ txid: 'c3'.repeat(32), vout: 0 }],
    [{ value: 50000, script: externalScript }]
  );
  const parent = txFrom(
    [{ txid: payerFunding.txid, vout: 0, sequence: 0xffffffff }],
    [{ value: 49900, script: receive2.script }]
  );
  const { fake, client, scanner } = await scanWith(parent, {
    histories: [[receive2.script, [{ height: 0, tx_hash: parent.txid }]]]
  });
  const asked = () => fake.requests
    .filter(r => r.method === 'blockchain.transaction.get')
    .map(r => r.params[0]);
  const historiesAsked = () => fake.requests
    .filter(r => r.method === 'blockchain.scripthash.get_history')
    .length;

  const row = (await scanner.payload()).transactions.find(t => t.txid === parent.txid);
  assert.ok(row, 'o recebimento pendente está no extrato');
  assert.equal(row.direction, 'in');
  assert.equal(row.fee_sats, null, 'sem as entradas do pagador a taxa não é exibida');
  assert.equal(row.rbf.eligible, false, 'recebimento não ganha RBF: as entradas não são nossas');
  assert.equal(row.cpfp.eligible, true, 'a saída nossa no pai libera o CPFP');
  assert.equal(row.cpfp.parent_fee_known, false, 'a taxa do pagador ainda não é conhecida');
  assert.equal(row.cpfp.external_inputs, true,
    'o clique pede o histórico do script que a entrada do pagador gasta');
  assert.equal(asked().includes(payerFunding.txid), false,
    'a varredura não pede transação do pagador: só o clique pede');

  const syncAsked = asked();
  const syncHist = historiesAsked();
  await assert.rejects(scanner.prepareCpfp({ txid: parent.txid, feeRate: 20 }),
    /transação anterior da entrada .* não encontrada/);
  assert.deepEqual(asked().slice(syncAsked.length), [payerFunding.txid],
    'a tentativa recusada pediu só a transação do pagador, uma vez');

  /* O servidor passa a ter a transação do pagador, mas ainda não diz se ela já
     está em bloco: sem isso, o pacote não fecha e o CPFP recusa. */
  fake.txs.set(payerFunding.txid, payerFunding.raw);
  await assert.rejects(scanner.prepareCpfp({ txid: parent.txid, feeRate: 20 }),
    /transação anterior da entrada .* não encontrada/);
  assert.equal(historiesAsked() - syncHist, 1,
    'a altura do pagador é conferida no histórico do script gasto');

  /* Agora o histórico diz que a transação do pagador está no bloco 800000. */
  fake.histories.set(scripthash(externalScript), [{ height: 800000, tx_hash: payerFunding.txid }]);
  const beforeRaw = asked().length;
  const beforeHist = historiesAsked();
  const j = await scanner.prepareCpfp({ txid: parent.txid, feeRate: 20 });
  assert.equal(j.input.txid, parent.txid);
  assert.equal(j.input.vout, 0, 'a filha gasta a saída que paga a carteira');
  assert.equal(j.input.value, 49900);
  assert.equal(j.parent.fee_sats, 100, 'a taxa do pagador é apurada pelas entradas dele');
  const parentVsize = BTC.vsizeOf(parent.tx);
  assert.equal(j.fee_sats, Math.ceil(20 * (parentVsize + j.vsize)) - 100,
    'a filha paga o que falta para o pacote atingir a taxa alvo');
  assert.ok(j.package.fee_rate >= 20 - 1e-9,
    'o pacote atinge a taxa alvo: ' + j.package.fee_rate);
  assert.ok(j.output.value >= 546, 'o retorno fica acima do pó');
  const after = (await scanner.payload()).transactions.find(t => t.txid === parent.txid);
  assert.equal(after.fee_sats, 100,
    'depois do clique a taxa do pagador sai do cache da sessão');
  assert.equal(after.cpfp.parent_fee_known, true,
    'a taxa do pagador já está apurada');
  assert.equal(after.cpfp.external_inputs, true,
    'o aviso continua: o clique ainda pede histórico do script que a entrada gasta');
  assert.deepEqual(asked().slice(beforeRaw), [],
    'a transação do pagador já está na sessão: o clique que dá certo não pede hex de novo');
  assert.equal(historiesAsked() - beforeHist, 1,
    'um histórico por clique: o do script que a entrada gasta');
  assert.deepEqual([...new Set(asked())].sort(),
    [funding.txid, parent.txid, payerFunding.txid].sort(),
    'nenhum txid além do necessário é pedido ao servidor');

  const psbt = BTC.parsePsbt(BTC.psbtParseInput(j.psbt));
  assert.equal(psbt.tx.inputs.length, 1);
  assert.equal(psbt.tx.inputs[0].txid, parent.txid);
  assert.ok(psbt.inputs[0].some(e => e.key[0] === 0x00),
    'a filha leva o non_witness_utxo do pai para o Cofre conferir');
  const signed = await BTC.signPsbt(BTC.psbtParseInput(j.psbt), hd, zeros);
  const byCofre = await C.signPsbt(BTC.psbtParseInput(j.psbt), ehd, zeros);
  assert.equal(byCofre.txHex, signed.txHex, 'o Cofre assina a filha do CPFP igual');
  assert.equal(byCofre.txid, signed.txid, 'o txid da filha confere no Cofre');
  const final = BTC.readTx(BTC.hexToBytes(signed.txHex));
  assert.equal(final.inputs[0].txid, parent.txid);
  assert.equal(Number(final.outputs[0].value), j.output.value);
  assert.equal(49900 - Number(final.outputs[0].value), j.fee_sats,
    'a taxa montada é a taxa assinada');

  /* Recebimento não vira RBF nem com a taxa na mão: a substituta teria de
     reassinar entradas do pagador. */
  await assert.rejects(scanner.prepareRbf({ txid: parent.txid, feeRate: 20 }),
    /não é um envio desta carteira/);

  await client.close();
  await fake.close();
  console.log('ok   recebimento pendente ganha CPFP e a taxa do pagador é apurada no clique');
}

/* ---------------- 16. recebimento cuja saída já foi gasta ---------------- */
{
  const parent = txFrom(
    [{ txid: 'c4'.repeat(32), vout: 0, sequence: 0xffffffff }],
    [{ value: 49900, script: receive2.script }]
  );
  const child = txFrom(
    [{ txid: parent.txid, vout: 0, sequence: 0xffffffff }],
    [{ value: 48000, script: change.script }]
  );
  const { fake, client, scanner } = await scanWith(parent, {
    histories: [
      [receive2.script, [{ height: 0, tx_hash: parent.txid }]],
      [change.script, [{ height: 0, tx_hash: child.txid }]]
    ],
    txs: { [child.txid]: child.raw }
  });
  const row = (await scanner.payload()).transactions.find(t => t.txid === parent.txid);
  assert.equal(row.cpfp.eligible, false, 'saída própria já gasta não ganha botão');
  await assert.rejects(scanner.prepareCpfp({ txid: parent.txid, feeRate: 20 }),
    /não há saída própria ainda não gasta para acelerar/);
  await client.close();
  await fake.close();
  console.log('ok   recebimento com a saída já gasta não ganha CPFP');
}

/* ---------------- 18. o pai do pagador também está pendente ---------------- */
/* Se o pagador gastou uma saída ainda no mempool, o pacote real é maior do que
   pai+filha. A altura desse ancestral sai do histórico do script que ele gasta;
   pendente, ele entra no pacote com a taxa que já paga — senão a filha pagaria
   de menos e a confirmação demoraria mais que o alvo. */
{
  const externalScript3 = BTC.scriptFromAddress(
    BTC.derive('11' + '0'.repeat(254)).addresses.p2wpkh);
  const grand = makeTx(
    [{ txid: 'd1'.repeat(32), vout: 0 }],
    [{ value: 200000, script: externalScript3 }]
  );
  const payerFunding = makeTx(
    [{ txid: grand.txid, vout: 0 }],
    [
      { value: 50000, script: externalScript },
      { value: 149000, script: externalScript2 }
    ]
  );
  const parent = txFrom(
    [{ txid: payerFunding.txid, vout: 0, sequence: 0xffffffff }],
    [{ value: 49000, script: receive2.script }]
  );
  const { fake, client, scanner } = await scanWith(parent, {
    histories: [
      [receive2.script, [{ height: 0, tx_hash: parent.txid }]],
      [externalScript, [{ height: 0, tx_hash: payerFunding.txid }]],
      [externalScript3, [{ height: 800000, tx_hash: grand.txid }]]
    ],
    txs: {
      [payerFunding.txid]: payerFunding.raw,
      [grand.txid]: grand.raw
    }
  });
  const histAsked = () => fake.requests
    .filter(r => r.method === 'blockchain.scripthash.get_history').length;
  const before = histAsked();

  const j = await scanner.prepareCpfp({ txid: parent.txid, feeRate: 20 });
  const parentVsize = BTC.vsizeOf(parent.tx);
  const ancestorVsize = BTC.vsizeOf(payerFunding.tx);
  assert.equal(j.package.ancestors, 2,
    'os dois pendentes (pai e o anterior do pagador) são ancestrais da filha');
  assert.equal(j.package.vsize, parentVsize + ancestorVsize + j.vsize,
    'a vsize do pacote soma o pai, o ancestral pendente e a filha');
  assert.equal(j.fee_sats,
    Math.ceil(20 * (parentVsize + ancestorVsize + j.vsize)) - 2000,
    'a filha paga o que falta descontando a taxa dos dois pendentes');
  assert.ok(j.package.fee_rate >= 20 - 1e-9,
    'o pacote atinge a taxa alvo: ' + j.package.fee_rate);
  assert.equal(histAsked() - before, 2,
    'uma consulta de histórico por nível pendente: o do pagador e o do avô');
  const signed = await BTC.signPsbt(BTC.psbtParseInput(j.psbt), hd, zeros);
  assert.equal(signed.txid, j.txid);
  const byCofre = await C.signPsbt(BTC.psbtParseInput(j.psbt), ehd, zeros);
  assert.equal(byCofre.txHex, signed.txHex, 'o Cofre assina a filha do pacote igual');
  await client.close();
  await fake.close();
  console.log('ok   ancestral pendente do pagador entra no pacote do CPFP');
}

/* ---------------- 19. hex de ancestral que não corresponde ao txid ---------------- */
/* O hex de um ancestral não entra no PSBT, então um servidor que devolva
   outra transação poderia deflacionar as entradas e inflar a taxa da filha.
   A validação do txid derruba o pacote antes de qualquer conta. */
{
  const payerFunding = makeTx(
    [{ txid: 'c6'.repeat(32), vout: 0 }],
    [{ value: 50000, script: externalScript }]
  );
  const parent = txFrom(
    [{ txid: payerFunding.txid, vout: 0, sequence: 0xffffffff }],
    [{ value: 49900, script: receive2.script }]
  );
  const { fake, client, scanner } = await scanWith(parent, {
    histories: [[receive2.script, [{ height: 0, tx_hash: parent.txid }]]],
    txs: { [payerFunding.txid]: parent.raw }
  });
  await assert.rejects(scanner.prepareCpfp({ txid: parent.txid, feeRate: 20 }),
    /transação anterior da entrada .* não encontrada/);
  await client.close();
  await fake.close();
  console.log('ok   hex de ancestral com txid errado é recusado');
}

/* ---------------- 20. teto de ancestrais: o limite exato ---------------- */
/* O pacote conta o pai e para no limite de ancestrais do mempool. A filha
   conta a si mesma, então 24 pendentes no pacote já são 25 com ela — o teto.
   Com 25 pendentes a cadeia não propaga: o pacote recusa em vez de descer
   mais um nível e devolver o erro técnico do servidor. */
function chainOf(n) {
  let prev = { txid: funding.txid, vout: 0 };
  const chain = [];
  for (let i = 0; i < n; i++) {
    const tx = txFrom(
      [{ txid: prev.txid, vout: prev.vout, sequence: 0xffffffff }],
      [{ value: 90000 - i * 1000, script: receive.script }]
    );
    chain.push(tx);
    prev = { txid: tx.txid, vout: 0 };
  }
  return chain;
}

async function cpfpOverChain(chain) {
  const last = chain[chain.length - 1];
  const ctx = await scanWith(last, {
    histories: [[receive.script, chain.map(tx => ({ height: 0, tx_hash: tx.txid }))]],
    txs: Object.fromEntries(chain.map(tx => [tx.txid, tx.raw]))
  });
  try {
    const job = await ctx.scanner.prepareCpfp({ txid: last.txid, feeRate: 20 });
    return { ctx, job };
  } catch (error) {
    return { ctx, error };
  }
}

{
  const { ctx, job, error } = await cpfpOverChain(chainOf(24));
  assert.equal(error, undefined, 'pacote de 24 pendentes é aceito: ' + (error && error.message));
  assert.equal(job.package.ancestors, 24,
    'os 24 pendentes do pacote são os ancestrais da filha');
  await ctx.client.close();
  await ctx.fake.close();
  console.log('ok   pacote no teto de ancestrais (24 pendentes, 25 com a filha)');
}
{
  const { ctx, error } = await cpfpOverChain(chainOf(25));
  assert.match(error && error.message, /pendentes demais na cadeia/,
    'um pendente acima do teto é recusado');
  await ctx.client.close();
  await ctx.fake.close();
  console.log('ok   cadeia acima do teto de ancestrais é recusada');
}

/* ---------------- 21. irmão aproveita o hex baixado pelo clique ---------------- */
/* Dois pendentes nossos gastam saídas do mesmo pai de terceiro. O clique de
   CPFP num deles baixa o hex do pai; o irmão, que estava com a taxa em branco
   por falta desse hex, passa a apuá-la sem pedido novo. */
{
  const funding2 = makeTx(
    [{ txid: 'c7'.repeat(32), vout: 0 }],
    [
      { value: 50000, script: externalScript },
      { value: 40000, script: externalScript2 }
    ]
  );
  const first = txFrom(
    [{ txid: funding2.txid, vout: 0, sequence: 0xffffffff }],
    [{ value: 49900, script: receive2.script }]
  );
  const sibling = txFrom(
    [{ txid: funding2.txid, vout: 1, sequence: 0xffffffff }],
    [{ value: 39500, script: receive2.script }]
  );
  const { fake, client, scanner } = await scanWith(first, {
    histories: [
      [receive2.script, [{ height: 0, tx_hash: sibling.txid }]],
      [externalScript, [{ height: 800000, tx_hash: funding2.txid }]]
    ],
    txs: { [sibling.txid]: sibling.raw, [funding2.txid]: funding2.raw }
  });
  const payloadRow = async id =>
    (await scanner.payload()).transactions.find(t => t.txid === id);
  assert.equal((await payloadRow(sibling.txid)).fee_sats, null,
    'sem o hex do pai o irmão não mostra taxa');
  await scanner.prepareCpfp({ txid: first.txid, feeRate: 20 });
  const after = await payloadRow(sibling.txid);
  assert.equal(after.fee_sats, 500, 'o irmão aproveita o hex baixado pelo clique');
  assert.equal(after.cpfp.parent_fee_known, true, 'a taxa do irmão já está apurada');
  assert.equal(after.cpfp.external_inputs, true,
    'o irmão continua avisando o pedido de histórico da entrada de terceiro');
  await client.close();
  await fake.close();
  console.log('ok   irmão aproveita o hex baixado no clique do CPFP');
}

/* ---------------- 22. hex da varredura com txid errado ---------------- */
/* A conferência do hex fica na inserção do cache, não só no consumidor do
   CPFP: a varredura também recusa o hex de outra transação, em vez de indexar
   valores dela e deixar o RBF assinar sobre eles. */
{
  const parent = spend(0xfffffffd, [
    { value: 60000, script: externalScript },
    { value: 39000, script: change.script }
  ]);
  parent.change = true;
  const { fake, client, scanner } = await scanWith(parent, {
    txs: { [funding.txid]: parent.raw }
  });
  assert.equal(scanner.txCache.has(funding.txid), false,
    'hex de outra transação não é gravado no cache');
  await assert.rejects(scanner.prepareRbf({ txid: parent.txid, feeRate: 20 }),
    /histórico incompleto/);
  await client.close();
  await fake.close();
  console.log('ok   hex de outra transação na varredura não vira valor nem PSBT');
}

/* ---------------- 23. teto de tamanho dos ancestrais ---------------- */
/* A contagem de ancestrais cabe (uma pendente), mas a vsize dela passa do
   `limitancestorsize` do relay: o pacote recusa antes de o relay devolver a
   mensagem técnica. */
{
  const bigFunding = makeTx(
    [{ txid: 'd1'.repeat(32), vout: 0 }],
    [{ value: 10000000, script: receive.script }]
  );
  const outputs = [
    { value: 4000000, script: externalScript },
    { value: 100000, script: receive2.script }
  ];
  for (let i = 0; i < 3600; i++) outputs.push({ value: 546, script: externalScript2 });
  const huge = txFrom(
    [{ txid: bigFunding.txid, vout: 0, sequence: 0xfffffffd }],
    outputs
  );
  assert.ok(BTC.vsizeOf(huge.tx) > 101000,
    'a transação do teste passa de 101 kvB de vsize: ' + BTC.vsizeOf(huge.tx));
  const { fake, client, scanner } = await scanWith(huge, {
    histories: [
      [receive.script, [{ height: 800000, tx_hash: bigFunding.txid }]],
      [receive2.script, [{ height: 0, tx_hash: huge.txid }]]
    ],
    txs: { [bigFunding.txid]: bigFunding.raw }
  });
  await assert.rejects(scanner.prepareCpfp({ txid: huge.txid, feeRate: 20 }),
    /tamanho máximo de ancestrais/);
  await client.close();
  await fake.close();
  console.log('ok   pacote acima do limite de tamanho de ancestrais é recusado');
}

/* ---------------- 24. clique recusado ainda invalida o irmão ---------------- */
/* O clique baixa o hex do pai de terceiro e só então falha, ao não achar a
   entrada anterior dele. O irmão que gasta outra saída do mesmo pai tem de
   recalcular a taxa com o hex já baixado — a invalidação não pode ficar só no
   caminho de sucesso. */
{
  const funding2 = makeTx(
    [{ txid: 'd2'.repeat(32), vout: 0 }],
    [
      { value: 50000, script: externalScript },
      { value: 40000, script: externalScript2 }
    ]
  );
  const first = txFrom(
    [{ txid: funding2.txid, vout: 0, sequence: 0xffffffff }],
    [{ value: 49900, script: receive2.script }]
  );
  const sibling = txFrom(
    [{ txid: funding2.txid, vout: 1, sequence: 0xffffffff }],
    [{ value: 39500, script: receive2.script }]
  );
  const { fake, client, scanner } = await scanWith(first, {
    histories: [
      [receive2.script, [{ height: 0, tx_hash: sibling.txid }]],
      /* o pai de terceiro está no mempool: a caminhada desce até a entrada
         anterior dele, que o servidor não tem */
      [externalScript, [{ height: 0, tx_hash: funding2.txid }]]
    ],
    txs: { [sibling.txid]: sibling.raw, [funding2.txid]: funding2.raw }
  });
  const payloadRow = async id =>
    (await scanner.payload()).transactions.find(t => t.txid === id);
  assert.equal((await payloadRow(sibling.txid)).fee_sats, null,
    'sem o hex do pai o irmão não mostra taxa');
  await assert.rejects(scanner.prepareCpfp({ txid: first.txid, feeRate: 20 }),
    /transação anterior da entrada/);
  assert.equal((await payloadRow(sibling.txid)).fee_sats, 500,
    'o irmão recalcula a taxa mesmo com o clique recusado');
  await client.close();
  await fake.close();
  console.log('ok   clique recusado invalida o resumo do irmão');
}

/* ---------------- 25. RBF e CPFP em conta Taproot, assinados pelo Cofre ---------------- */
/* A conta padrão do Cofre é a bip86 (p2tr), e é nela que as regras estritas
   pesam: SIGHASH_DEFAULT obrigatório, chave interna no mapa da entrada e
   script path recusado. Os blocos acima usam bip84, então só exercitam
   ECDSA. Aqui a substituição e a filha são montadas para p2tr e assinadas
   pelo núcleo embutido no Cofre. */
{
  const account86 = parseXpub(hd.accounts.bip86.xpub);
  const receive86 = await deriveAddress('bip86', account86, 0, 0);
  const change86 = await deriveAddress('bip86', account86, 1, 0);
  const funding86 = makeTx([{ txid: 'b1'.repeat(32), vout: 0 }],
    [{ value: 100000, script: receive86.script }]);
  const parent86 = makeTx([{ txid: funding86.txid, vout: 0, sequence: 0xfffffffd }],
    [{ value: 60000, script: externalScript }, { value: 39000, script: change86.script }]);
  const fake86 = await startFakeElectrum({
    histories: {
      [scripthash(receive86.script)]: [
        { height: 800000, tx_hash: funding86.txid },
        { height: 0, tx_hash: parent86.txid }
      ],
      [scripthash(change86.script)]: [{ height: 0, tx_hash: parent86.txid }]
    },
    txs: { [funding86.txid]: funding86.raw, [parent86.txid]: parent86.raw }
  });
  let client86 = null;
  try {
    client86 = await openElectrum({
      servers: [{ host: '127.0.0.1', port: fake86.port, secure: false }],
      timeoutMs: 5000
    });
    const scanner86 = await new WalletScanner({
      xpub: hd.accounts.bip86.xpub, account: account86, client: client86
    }).init();
    await scanner86.fullSync();

    /* RBF: um destino externo e o troco, como o Cofre espera. */
    const rbf86 = await scanner86.prepareRbf({ txid: parent86.txid, feeRate: 20 });
    const review86 = await C.analyzePsbt(BTC.psbtParseInput(rbf86.psbt), ehd);
    assert.ok(review86.inputs.every(i => i.kind === 'p2tr'),
      'as entradas da substituição são p2tr');
    assert.deepEqual(review86.outputs.map(o => o.own), ['externo', 'troco'],
      'o Cofre reconhece destino e troco na substituição Taproot');
    const signedRbf86 = await C.signPsbt(BTC.psbtParseInput(rbf86.psbt), ehd, zeros);
    const byCoreRbf86 = await BTC.signPsbt(BTC.psbtParseInput(rbf86.psbt), hd, zeros);
    assert.equal(signedRbf86.txHex, byCoreRbf86.txHex,
      'o núcleo do projeto assina a substituição Taproot igual ao Cofre');
    assert.equal(signedRbf86.txid, rbf86.txid,
      'a substituição Taproot assinada tem o txid que o Monitor montou');
    const finalRbf86 = BTC.readTx(BTC.hexToBytes(byCoreRbf86.txHex));
    assert.equal(finalRbf86.inputs[0].sequence, 0xfffffffd,
      'a substituição Taproot preserva a sequence da original');

    /* CPFP: só troco na saída, e o pai pendente como UTXO anterior. */
    const cpfp86 = await scanner86.prepareCpfp({ txid: parent86.txid, feeRate: 25 });
    const reviewCpfp86 = await C.analyzePsbt(BTC.psbtParseInput(cpfp86.psbt), ehd);
    assert.equal(reviewCpfp86.inputs[0].kind, 'p2tr', 'a filha gasta o troco p2tr do pai');
    assert.deepEqual(reviewCpfp86.outputs.map(o => o.own), ['troco'],
      'o Cofre reconhece a filha Taproot como gasto próprio');
    const signedCpfp86 = await C.signPsbt(BTC.psbtParseInput(cpfp86.psbt), ehd, zeros);
    const byCoreCpfp86 = await BTC.signPsbt(BTC.psbtParseInput(cpfp86.psbt), hd, zeros);
    assert.equal(signedCpfp86.txHex, byCoreCpfp86.txHex,
      'o núcleo do projeto assina a filha Taproot igual ao Cofre');
    assert.equal(signedCpfp86.txid, cpfp86.txid,
      'a filha Taproot assinada tem o txid que o Monitor montou');
    assert.ok(cpfp86.fee_sats > 0, 'a filha paga taxa');
    console.log('ok   RBF e CPFP em conta Taproot: o Cofre lê, confere e assina');
  } finally {
    if (client86) await client86.close();
    await fake86.close();
  }
}

console.log('\ntestes de RBF passaram');
