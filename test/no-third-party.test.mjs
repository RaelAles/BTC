/* Trava da fronteira com terceiros.

   O projeto tem uma promessa concreta: o que roda no `npm test` — e portanto
   no job de CI — não executa código de terceiro. Isso só vale
   se alguém vigiar, porque a forma natural de "resolver rápido" é importar um
   pacote no teste. Aqui três coisas falham o build:

   1. qualquer `import`/`require` que não seja `node:`, especificador de
      ambiente (`cloudflare:sockets`) ou caminho relativo do projeto, fora da
      lista abaixo — inclusive import de efeito colateral (sem `from`), a
      forma sem espaço antes de `from` e require literal;
   2. qualquer arquivo que importa terceiro e é alcançável a partir de
      `npm test` (rastreando os imports relativos);
   3. `dependencies` de produção, ou `devDependencies` fora da lista exata e
      sem versão travada.

   A lista é curta de propósito. Para acrescentar algo, o diff deste arquivo é
   a revisão. O gerador de vetores é o único que pode importar oráculo, e ele
   fica fora do alcance do `npm test`.

   node test/no-third-party.test.mjs */
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const root = path.join(path.dirname(fileURLToPath(import.meta.url)), '..');
const read = (name) => fs.readFileSync(path.join(root, name), 'utf8');

/* Especificadores de ambiente: quem fornece é o runtime, não o npm. */
const AMBIENTE = new Set(['cloudflare:sockets']);

/* Únicos arquivos que podem importar npm, e o que cada um pode importar. */
const PERMITIDO = new Map([
  ['scripts/build-assets.mjs', new Set(['esbuild'])],
  ['scripts/gen-oracle-vectors.mjs', new Set(['@noble/curves/secp256k1.js', '@scure/bip32', 'bitcoinjs-lib'])]
]);

/* Nenhum arquivo pode montar require dinâmico. */
const REQUIREDINAMICO = new Set();

/* npm test = `node --test test/*.test.mjs`. */
const ENTRADAS = fs.readdirSync(path.join(root, 'test'))
  .filter((nome) => /\.test\.mjs$/.test(nome))
  .map((nome) => 'test/' + nome);

const ESCOPO = [
  ...fs.readdirSync(path.join(root, 'src')).filter((n) => n.endsWith('.js')).map((n) => 'src/' + n),
  ...fs.readdirSync(path.join(root, 'public')).filter((n) => n.endsWith('.js')).map((n) => 'public/' + n),
  ...fs.readdirSync(path.join(root, 'scripts')).filter((n) => n.endsWith('.mjs')).map((n) => 'scripts/' + n),
  ...fs.readdirSync(path.join(root, 'test')).filter((n) => n.endsWith('.mjs')).map((n) => 'test/' + n),
  ...fs.readdirSync(path.join(root, 'test/build')).filter((n) => n.endsWith('.mjs')).map((n) => 'test/build/' + n)
];

/* O nome da função que monta require dinâmico é partido para este arquivo
   não casar com a própria varredura textual. */
const CR = 'create' + 'Require';
const USA_REQUIRE_DINAMICO = new RegExp('\\b' + CR + '\\b');

/* Formas que a fronteira precisa enxergar: import de efeito colateral,
   import/export com ou sem espaço antes de `from`, import dinâmico literal,
   require literal e o require montado por `node:module`. */
const IMPORTAR = [
  /(?:^|[;\s])import(?![\w$])\s*['"]([^'"]+)['"]/g,
  /(?:^|[;\s])(?:import|export)(?![\w$])[^'"]*?\bfrom\s*['"]([^'"]+)['"]/g,
  /(?:^|[;\s])import\s*\(\s*['"]([^'"]+)['"]\s*\)/g,
  /(?:^|[^\w$])require\s*(?:\.\s*resolve\s*)?\(\s*['"]([^'"]+)['"]\s*\)/g,
  new RegExp(String.raw`(?:^|[^\w$])` + CR + String.raw`\s*\([^)]*\)\s*\(\s*['"]([^'"]+)['"]\s*\)`, 'g')
];

export function importsDe(texto) {
  const fora = new Set();
  for (const regra of IMPORTAR) {
    regra.lastIndex = 0;
    let m;
    while ((m = regra.exec(texto)) !== null) fora.add(m[1]);
  }
  return [...fora];
}

/* Auto-teste do scanner: as formas que já furaram a fronteira. Os literais
   são montados por concatenação para o próprio arquivo não se autodenunciar. */
{
  const IM = 'im' + 'port';
  const RQ = 're' + 'quire';
  assert.deepEqual(importsDe(IM + " 'x';"), ['x'], 'import de efeito colateral');
  assert.deepEqual(importsDe(IM + "{x}from'x';"), ['x'], 'import sem espaço antes de from');
  assert.deepEqual(importsDe(IM + "('x');"), ['x'], 'import dinâmico literal');
  assert.deepEqual(importsDe(RQ + "('x');"), ['x'], 'require literal');
  assert.deepEqual(importsDe(CR + "(import.meta.url)('x');"), ['x'], 'require montado por node:module');
  console.log('ok   scanner reconhece import/require literais');
}

/* ---------------- 1. nenhum import de npm fora da lista ---------------- */
{
  let vistos = 0;
  for (const arquivo of ESCOPO) {
    const texto = read(arquivo);
    const permitidos = PERMITIDO.get(arquivo) || new Set();
    /* Um require dinâmico pode esconder o especificador numa variável e é
       recusado em todo o escopo do npm test. */
    if (!REQUIREDINAMICO.has(arquivo)) {
      assert.doesNotMatch(texto, USA_REQUIRE_DINAMICO,
        arquivo + ' monta require dinâmico; nenhum arquivo do npm test pode fazer isso');
    }
    assert.doesNotMatch(texto, /\brequire\s*\(/,
      arquivo + ' chama require; o npm test só aceita import de node:/projeto');
    for (const spec of importsDe(texto)) {
      if (spec.startsWith('.') || spec.startsWith('node:') || AMBIENTE.has(spec)) continue;
      assert.ok(permitidos.has(spec),
        arquivo + ' importa ' + spec + ', que não é `node:`, caminho do projeto ' +
        'nem está na lista de PERMITIDO deste teste');
      vistos += 1;
    }
  }
  assert.ok(vistos >= 1, 'a varredura achou os imports permitidos');
  console.log('ok   só ' + vistos + ' imports de terceiro, todos na lista (build/oráculo)');
}

/* ------- 2. nada de terceiro alcançável a partir de `npm test` ------- */
{
  const fila = [...ENTRADAS];
  const vistos = new Set();
  while (fila.length) {
    const arquivo = fila.pop();
    if (vistos.has(arquivo)) continue;
    vistos.add(arquivo);
    assert.ok(!PERMITIDO.has(arquivo),
      'npm test alcança ' + arquivo + ', que precisa de npm; mova o teste para ' +
      'test/build/ ou tire o import daqui');
    const dir = path.dirname(path.join(root, arquivo));
    for (const spec of importsDe(read(arquivo))) {
      if (!spec.startsWith('.')) {
        assert.ok(spec.startsWith('node:') || AMBIENTE.has(spec),
          arquivo + ' é alcançável pelo npm test e importa ' + spec);
        continue;
      }
      const alvo = path.relative(root, path.resolve(dir, spec));
      assert.ok(fs.existsSync(path.join(root, alvo)), arquivo + ' importa ' + spec + ' (não existe)');
      fila.push(alvo);
    }
  }
  console.log('ok   npm test alcança ' + vistos.size + ' arquivos e nenhum importa npm');
}

/* ---------------- 3. dependências travadas e sem produção ---------------- */
{
  const pkg = JSON.parse(read('package.json'));
  assert.equal(pkg.dependencies, undefined, 'não há dependência de produção');
  const ESPERADO = {
    '@noble/curves': '2.5.0',
    '@scure/bip32': '2.5.0',
    'bitcoinjs-lib': '7.0.5',
    esbuild: '0.28.2',
    wrangler: '4.173.1'
  };
  assert.deepEqual(pkg.devDependencies, ESPERADO,
    'devDependencies exatas: acrescentar dependência exige revisar este teste');
  for (const [nome, versao] of Object.entries(pkg.devDependencies)) {
    assert.match(versao, /^\d+\.\d+\.\d+$/,
      nome + ' precisa de versão exata (sem ^, ~ ou intervalo)');
  }
  /* O lockfile trava o conteúdo do pacote, não só a versão. */
  const lock = JSON.parse(read('package-lock.json'));
  const semIntegrity = Object.entries(lock.packages)
    .filter(([chave, meta]) => chave && meta.resolved && !meta.integrity)
    .map(([chave]) => chave);
  assert.deepEqual(semIntegrity, [], 'todo pacote do lockfile tem integrity (sha512 do tarball)');
  console.log('ok   sem dependência de produção, versões exatas e lockfile com integrity');
}

/* ---------------- 4. o JSON do oráculo existe e é coerente ---------------- */
{
  const vetores = JSON.parse(read('test/vectors/oracle-core.json'));
  for (const secao of ['bip39', 'bip32', 'ecdsa', 'schnorr', 'taproot', 'tweak', 'address', 'tx', 'sighash', 'psbt']) {
    assert.ok(Array.isArray(vetores[secao]) && vetores[secao].length > 0,
      'test/vectors/oracle-core.json tem a seção ' + secao);
  }
  assert.ok(vetores.geradoPor['@noble/curves'] && vetores.geradoPor['bitcoinjs-lib'],
    'os vetores registram a versão do oráculo que os gerou');
  /* O crate tem a própria cópia do JSON; sem esta igualdade, um merge ou
     edição manual deixaria JS e Rust validando contra vetores diferentes. */
  assert.deepEqual(
    fs.readFileSync(path.join(root, 'cofre-btc/tests/data/oracle-core.json')),
    fs.readFileSync(path.join(root, 'test/vectors/oracle-core.json')),
    'a cópia dos vetores dentro do crate é a mesma de test/vectors/oracle-core.json');
  console.log('ok   vetores do oráculo presentes, com as dez seções e cópia do crate idêntica');
}
