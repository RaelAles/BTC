/* Integridade dos subrecursos do index e ausência de origem externa.

   Duas garantias, sem depender de esbuild nem de node_modules:

   1. Todo `<script src>` e `<link rel="stylesheet">` do index aponta para um
      arquivo que existe em public/ e leva `integrity` igual ao sha384 dos
      bytes publicados. O SRI é a única coisa que prende o navegador ao
      arquivo do repositório.
   2. Nenhum `<link>`/`<script>` do index (script, folha, preload, ícone) e
      nenhum do Cofre aponta para fora do host. O Cofre é standalone e o
      index não pode voltar a buscar CDN por acidente. Tags de mídia
      (`img`/`video`/`audio`) não são lidas aqui; hoje nenhuma tem `src`
      nas páginas publicadas.

   E mais duas invariantes da postura de rede: a CSP do próprio Cofre (sem
   `unsafe-eval`/wasm) segue literal, o arquivo não chama API de rede nenhuma
   e nenhum script publicado executa código dinâmico (eval/new Function).

   O teste de "dist em dia com as fontes" continua em
   test/build/assets-build.test.mjs, que precisa de esbuild e não roda no
   `npm test`. Aqui não se minifica nada: só se confere o que está commitado.

   node test/sri-integrity.test.mjs */
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { attribute, findTag } from '../scripts/html-tags.mjs';

const root = path.join(path.dirname(fileURLToPath(import.meta.url)), '..');
const read = (name) => fs.readFileSync(path.join(root, name));

const SRI = /^sha(256|384|512)-[A-Za-z0-9+/]+={0,2}$/;

function expectedSRI(bytes) {
  return 'sha384-' + createHash('sha384').update(bytes).digest('base64');
}

/* Resolve o caminho do subrecurso dentro de public/. Só caminho absoluto do
   próprio host é aceito; data: é inline e não busca nada. */
function localFile(url, onde) {
  assert.ok(url.startsWith('/') && !url.startsWith('//'),
    onde + ' aponta para fora do host: ' + url);
  return path.join(root, 'public', url.replace(/^\/+/, '').split('?')[0].split('#')[0]);
}

function subresources(html) {
  const out = [];
  for (let tag = findTag(html, 0); tag; tag = findTag(html, tag.end)) {
    const rel = (attribute(tag.tag, 'rel') || '').toLowerCase();
    const href = attribute(tag.tag, 'href');
    const src = attribute(tag.tag, 'src');
    const url = tag.name === '<script' ? src : href;
    if (!url) continue; // script inline
    out.push({ name: tag.name, rel, url, tag: tag.tag, where: tag.name + ' ' + url });
  }
  return out;
}

/* ---------------- 1. SRI de cada subrecurso local do index ---------------- */
{
  const html = read('public/index.html').toString('utf8');
  const lista = subresources(html);
  assert.ok(lista.length >= 4, 'index declara os bundles e as folhas');
  let conferidos = 0;
  for (const item of lista) {
    if (item.url.startsWith('data:')) continue;
    const file = localFile(item.url, 'index.html');
    assert.ok(fs.existsSync(file), 'subrecurso existe: ' + item.url);
    const integrity = attribute(item.tag, 'integrity');
    /* Preload de fonte e manifesto não são script/folha: o SRI não se aplica
       (o @font-face busca a face, e o manifesto é lido pelo navegador). */
    const precisa = item.name === '<script' || item.rel === 'stylesheet';
    if (!precisa) {
      assert.equal(integrity, null,
        'tag sem script/folha não pode levar integrity: ' + item.url);
      continue;
    }
    assert.ok(integrity, 'falta integrity em ' + item.url);
    assert.match(integrity, SRI, 'integrity tem forma de SRI: ' + item.url);
    assert.equal(integrity, expectedSRI(fs.readFileSync(file)),
      'integrity de ' + item.url + ' confere com os bytes publicados');
    conferidos += 1;
  }
  assert.ok(conferidos >= 4, 'index confere o SRI de ' + conferidos + ' subrecursos');
  console.log('ok   SRI do index confere com ' + conferidos + ' arquivos de public/');
}

/* ---------------- 2. nenhuma tag aponta para fora do host ---------------- */
for (const arquivo of ['public/index.html', 'public/cofre-btc.html']) {
  const html = read(arquivo).toString('utf8');
  for (const item of subresources(html)) {
    assert.ok(!/^[a-z][a-z0-9+.-]*:/i.test(item.url) || item.url.startsWith('data:'),
      arquivo + ': subrecurso com esquema externo: ' + item.url);
    assert.ok(!item.url.startsWith('//'),
      arquivo + ': subrecurso com URL absoluta de outro host: ' + item.url);
    if (item.url.startsWith('data:')) continue;
    localFile(item.url, arquivo);
  }
  /* O Cofre é arquivo único: fora `data:`, nenhum subrecurso. */
  if (arquivo.endsWith('cofre-btc.html')) {
    const deRede = subresources(html).filter((item) => !item.url.startsWith('data:'));
    assert.deepEqual(deRede.map((item) => item.url), [],
      'o Cofre standalone não carrega subrecurso de rede');
  }
  console.log('ok   ' + arquivo + ' não busca nada fora do próprio host');
}

/* -------------- 3. o Cofre não tem como falar com a rede -------------- */
{
  const html = read('public/cofre-btc.html').toString('utf8');
  /* A CSP do próprio arquivo é a segunda barreira, depois do arquivo não
     carregar subrecurso: `default-src 'none'` e nada de eval/wasm. Se alguém
     afrouxar esta linha (por exemplo para encaixar um `.wasm`), o teste cai. */
  const meta = html.match(/<meta http-equiv="Content-Security-Policy" content="([^"]*)">/);
  assert.ok(meta, 'o Cofre declara a CSP no próprio arquivo');
  assert.equal(meta[1],
    "default-src 'none'; style-src 'unsafe-inline'; script-src 'unsafe-inline'; " +
    "img-src data:; font-src data:; base-uri 'none'; form-action 'none'",
    'a CSP do Cofre é a de arquivo único, sem eval e sem wasm');
  const REDE = [/\bfetch\s*\(/, /\bXMLHttpRequest\b/, /\bWebSocket\b/, /\bsendBeacon\b/,
    /\bimportScripts\b/, /\bnavigator\.serviceWorker\b/, /\bEventSource\b/];
  for (const api of REDE) {
    assert.doesNotMatch(html, api, 'o Cofre standalone não chama ' + api);
  }
  assert.doesNotMatch(html, /<form\b/i, 'o Cofre não tem formulário que possa postar');
  console.log('ok   CSP do Cofre intacta e nenhuma API de rede no arquivo');
}

/* -------- 4. nenhuma execução dinâmica nos scripts publicados ------- */
{
  for (const arquivo of ['public/cofre-btc.html', 'public/app.js', 'public/wallet-local.js']) {
    const texto = read(arquivo).toString('utf8');
    /* Sem eval/new Function: código que só existe em runtime não passa por SRI
       nem pela revisão do arquivo, e o index publicado não libera `unsafe-eval`. */
    assert.doesNotMatch(texto, /\beval\s*\(/, arquivo + ' não usa eval');
    assert.doesNotMatch(texto, /\bnew\s+Function\b/, arquivo + ' não usa new Function');
    assert.doesNotMatch(texto, /document\.write\s*\(/, arquivo + ' não usa document.write');
  }
  console.log('ok   nenhum script publicado executa código dinâmico');
}
