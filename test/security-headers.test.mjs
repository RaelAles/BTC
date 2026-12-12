/* Cabeçalhos de segurança: as duas cópias (Worker e public/_headers) têm
   que sair iguais, o hash do script inline do tema, o SRI (integrity) de
   app.js/folhas de estilo e o sha256 do Cofre publicado no README têm que
   estar em dia e nenhuma resposta pode escapar sem os nove cabeçalhos.

   node test/security-headers.test.mjs */
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { createHash } from 'node:crypto';
import { fileURLToPath } from 'node:url';
import worker from '../src/worker-proxy.js';
import { SECURITY_HEADERS } from '../src/config.js';

const root = path.join(path.dirname(fileURLToPath(import.meta.url)), '..');
const read = p => fs.readFileSync(path.join(root, p), 'utf8');
const NOMES = [
  'strict-transport-security',
  'content-security-policy',
  'x-frame-options',
  'x-content-type-options',
  'referrer-policy',
  'permissions-policy',
  'cross-origin-opener-policy',
  'cross-origin-embedder-policy',
  'cross-origin-resource-policy'
];

/* Lê todos os blocos de public/_headers (formato do Cloudflare: linha de
   caminho, depois cabeçalhos indentados; `#` é comentário). */
function blocosDeHeaders(text) {
  const out = {};
  let atual = null;
  for (const raw of text.split(/\r?\n/)) {
    const line = raw.trim();
    if (!line || line.startsWith('#')) continue;
    if (line.startsWith('/')) { atual = out[line] = {}; continue; }
    const m = line.match(/^([A-Za-z0-9-]+):\s*(.+)$/);
    assert.ok(m, 'linha inválida em public/_headers: ' + line);
    assert.ok(atual, 'cabeçalho sem caminho em public/_headers: ' + line);
    atual[m[1].toLowerCase()] = m[2].trim();
  }
  return out;
}

/* Lê o bloco `/*` de public/_headers (o que vale para todo caminho). */
function blocoDeHeaders(text) {
  return blocosDeHeaders(text)['/*'];
}

/* Valor esperado de um cabeçalho, direto de SECURITY_HEADERS. */
const ESPERADO = {};
for (const [nome, valor] of Object.entries(SECURITY_HEADERS)) ESPERADO[nome.toLowerCase()] = valor;

/* ---------------- 1. as duas cópias batem ---------------- */
{
  const arquivo = blocoDeHeaders(read('public/_headers'));
  assert.deepEqual(
    Object.keys(SECURITY_HEADERS).map(k => k.toLowerCase()).sort(),
    [...NOMES].sort(),
    'SECURITY_HEADERS tem exatamente os nove cabeçalhos'
  );
  for (const nome of NOMES) {
    assert.equal(arquivo[nome], ESPERADO[nome], 'public/_headers e src/config.js iguais em ' + nome);
  }
  console.log('ok   public/_headers e SECURITY_HEADERS iguais nos nove cabeçalhos');
}

/* ---------------- 2. hash do script inline do tema ---------------- */
{
  const html = read('public/index.html');
  /* Sem regex de tag: o script inline é delimitado por indexOf, então o
     teste não depende de um filtro de HTML escrito à mão. */
  const abre = '<script>';
  const fecha = '</script>';
  const inicio = html.indexOf(abre);
  const fim = inicio < 0 ? -1 : html.indexOf(fecha, inicio + abre.length);
  assert.ok(inicio >= 0 && fim > inicio, 'index.html mantém o script inline do tema');
  const hash = createHash('sha256')
    .update(html.slice(inicio + abre.length, fim), 'utf8').digest('base64');
  const csp = SECURITY_HEADERS['Content-Security-Policy'];
  assert.ok(csp.includes("'sha256-" + hash + "'"),
    'o hash da CSP acompanha o script inline do tema');
  assert.ok(!/style-src[^;]*'unsafe-inline'/.test(csp),
    "style-src dispensa 'unsafe-inline'");
  assert.ok(!/script-src[^;]*'unsafe-(inline|eval)'/.test(csp),
    "script-src dispensa 'unsafe-inline' e 'unsafe-eval'");
  assert.ok(!/\sstyle="/.test(html), 'index.html não usa atributo style=');
  assert.ok(!/<style[\s>]/.test(html), 'index.html não usa <style> inline');
  console.log('ok   hash do tema, sem unsafe-inline e sem style inline no HTML');
}

/* ---------------- 3. todas as respostas levam os cabeçalhos ---------------- */
{
  const env = {
    ELECTRUM_SERVERS: 'off',
    ASSETS: {
      fetch: async () => new Response('<!doctype html>', {
        status: 200, headers: { 'Content-Type': 'text/html; charset=utf-8' }
      })
    }
  };
  const confere = (r, rotulo) => {
    for (const nome of NOMES) {
      assert.equal(r.headers.get(nome), ESPERADO[nome], rotulo + ' leva ' + nome);
    }
  };
  const asset = await worker.fetch(new Request('https://x/'), env);
  confere(asset, 'estático');
  assert.equal(asset.headers.get('Content-Type'), 'text/html; charset=utf-8', 'preserva o Content-Type');
  assert.equal(await asset.text(), '<!doctype html>', 'preserva o corpo');
  const api = await worker.fetch(new Request('https://x/api/health'), env);
  confere(api, 'API');
  const erro = await worker.fetch(new Request('https://x/api/nada'), env);
  confere(erro, 'erro');
  console.log('ok   estático, API e erro levam os nove cabeçalhos');
}

/* ---------------- 4. SRI nos scripts e folhas de estilo ---------------- */
{
  const html = read('public/index.html');
  const alvos = [];
  /* Varre as tags com indexOf em vez de um regex de HTML: o teste só precisa
     achar as tags de script/link do próprio index.html, e um regex de tag
     deixaria a porta aberta para as variações que o navegador aceita. */
  let cursor = 0;
  for (;;) {
    const inicio = html.indexOf('<', cursor);
    if (inicio < 0) break;
    const seguinte = html.charAt(inicio + 1);
    if (!/[A-Za-z/!]/.test(seguinte)) { cursor = inicio + 1; continue; }
    const fim = html.indexOf('>', inicio + 1);
    if (fim < 0) break;
    const tag = html.slice(inicio, fim + 1);
    cursor = fim + 1;
    const nome = tag.slice(1).split(/[\s/>]/, 1)[0].toLowerCase();
    if (nome !== 'script' && nome !== 'link') continue;
    const src = /\ssrc="([^"]+)"/.exec(tag);
    const href = /\shref="([^"]+)"/.exec(tag);
    const rel = /\srel="([^"]+)"/.exec(tag);
    const url = src ? src[1]
      : (rel && rel[1] === 'stylesheet' && href ? href[1] : '');
    // só recursos da própria origem; data:, manifest e ícones não levam SRI
    if (!url || !url.startsWith('/') || url.startsWith('//')) continue;
    alvos.push({ tag, url });
  }
  const ESPERADOS = [
    '/dist/fontes.min.css',
    '/dist/style.min.css',
    '/dist/wallet-local.min.js',
    '/dist/qr-local.min.js',
    '/dist/app.min.js'
  ];
  assert.deepEqual(
    new Set(alvos.map(a => a.url)),
    new Set(ESPERADOS),
    'SRI cobre exatamente os recursos da própria origem: ' + alvos.map(a => a.url).join(', ')
  );
  for (const { tag, url } of alvos) {
    const file = path.join(root, 'public', url.slice(1));
    assert.ok(fs.existsSync(file), 'SRI: arquivo existe ' + url);
    const esperado = 'sha384-' +
      createHash('sha384').update(fs.readFileSync(file)).digest('base64');
    const m = /\sintegrity="([^"]+)"/.exec(tag);
    assert.ok(m, 'SRI: ' + url + ' tem integrity na tag');
    assert.equal(m[1], esperado,
      'SRI: integrity de ' + url + ' acompanha o arquivo (novo hash: ' + esperado + ')');
  }
  console.log('ok   SRI confere em wallet-local.js, qr-local.js, app.js, fontes.css e style.css');
}

/* ---------------- 5. o 101 do WebSocket passa intacto ---------------- */
{
  const upgrade = { status: 101, webSocket: null };
  const env = {
    WATCH: {
      idFromString: () => ({}),
      get: () => ({ fetch: async () => upgrade })
    }
  };
  const r = await worker.fetch(new Request(
    'https://x/api/events?session=' + 'a'.repeat(64)), env);
  assert.equal(r, upgrade, 'o handshake 101 não é recriado');
  console.log('ok   handshake 101 do WebSocket passa intacto');
}

/* ---------------- 6. o Cofre é servido em /cofre-btc ---------------- */
{
  const blocos = blocosDeHeaders(read('public/_headers'));
  for (const rota of ['/cofre-btc', '/cofre-btc.html']) {
    assert.ok(blocos[rota], 'public/_headers tem bloco para ' + rota);
    assert.equal(blocos[rota]['content-disposition'],
      'attachment; filename="cofre-btc.html"', rota + ' continua baixando o arquivo');
    for (const nome of NOMES) {
      assert.equal(blocos[rota][nome] || blocos['/*'][nome], ESPERADO[nome],
        rota + ' recebe ' + nome + ' do bloco /*');
    }
  }
  /* A rota sem extensão só serve o HTML enquanto o asset layer faz
     /cofre-btc → cofre-btc.html; o valor explícito prende esse comportamento. */
  assert.match(read('wrangler.jsonc'), /"html_handling":\s*"auto-trailing-slash"/,
    'wrangler.jsonc mantém html_handling auto-trailing-slash');
  /* Todo caminho precisa passar pelo Worker: o asset layer devolve o
     index.html com 200 para caminho desconhecido (SPA fallback), e é o
     Worker quem troca o status para 404. */
  const rwf = read('wrangler.jsonc').match(/"run_worker_first":\s*\[([^\]]*)\]/);
  assert.ok(rwf, 'wrangler.jsonc declara run_worker_first');
  /* A lista exata importa: um `!/api/*` junto de `/*` desviaria a API do
     Worker em produção, embora o `includes` antigo ainda passasse. */
  assert.deepEqual(JSON.parse('[' + rwf[1].trim() + ']'), ['/*'],
    'run_worker_first é exatamente ["/*"], sem negações');
  /* O Worker não reescreve caminho de estático: o asset layer vê a rota crua,
     e é ele quem aplica o Content-Disposition de public/_headers. */
  const vistos = [];
  const env = {
    ASSETS: {
      fetch: async (r) => {
        vistos.push(new URL(r.url).pathname);
        return new Response('<!doctype html>', {
          status: 200, headers: { 'Content-Type': 'text/html; charset=utf-8' }
        });
      }
    }
  };
  for (const rota of ['/cofre-btc', '/cofre-btc.html', '/']) {
    const r = await worker.fetch(new Request('https://x' + rota), env);
    assert.equal(r.status, 200, rota + ' é servido pelo asset layer');
    for (const nome of NOMES) {
      assert.equal(r.headers.get(nome), ESPERADO[nome], rota + ' leva ' + nome);
    }
  }
  assert.deepEqual(vistos, ['/cofre-btc', '/cofre-btc.html', '/'],
    'o caminho chega ao asset layer sem reescrita');
  console.log('ok   /cofre-btc e /cofre-btc.html servidos sem reescrita e com os cabeçalhos');
}

/* ---------------- 7. privacidade dos logs ---------------- */
{
  /* Com `run_worker_first: ["/*"]`, qualquer log de invocação ou console.*
     deixaria de cobrir só a API e passaria a registrar o site inteiro,
     inclusive query strings e assets. A postura é de logs desligados e
     nenhum console do Worker com URL, caminho, cabeçalho, IP ou sessão. */
  const wrangler = read('wrangler.jsonc');
  const bloco = wrangler.match(/"observability"\s*:\s*\{([\s\S]*?)\}/);
  assert.ok(bloco, 'wrangler.jsonc declara observability');
  assert.match(bloco[1], /"enabled"\s*:\s*false/,
    'observability.enabled continua false');
  assert.doesNotMatch(bloco[1], /"enabled"\s*:\s*true/,
    'observability não pode ser ligada sem revisar a privacidade dos logs');

  const proibido = /(request|url|pathname|searchparams|headers?|clientip|session|query)/i;
  for (const arquivo of fs.readdirSync(path.join(root, 'src')).filter(n => n.endsWith('.js'))) {
    /* Olha a chamada inteira, não só a linha do `console.*`: um argumento
       quebrado na linha seguinte também seria registrado. */
    const chamadas = read('src/' + arquivo).match(/console\.[a-z]+\([\s\S]*?\);/g) || [];
    chamadas.forEach((chamada) => {
      assert.ok(!proibido.test(chamada),
        'src/' + arquivo + ' não pode registrar URL, caminho, cabeçalhos, IP, ' +
        'sessão ou query: ' + chamada.trim());
    });
  }
  console.log('ok   observability desligada e nenhum log de URL/cabeçalho no Worker');
}

/* ---------------- 8. sha256 do Cofre publicado nos READMEs ---------------- */
{
  /* A tela “sobre” do Cofre manda conferir o sha256 do arquivo antes de
     abrir, então o valor precisa estar publicado e em dia nos dois idiomas:
     o leitor de língua portuguesa confere o mesmo arquivo, e o aviso é "se o
     hash não bater, não abra". O bloco `>` do README é removido para a busca
     não depender da quebra de linha. */
  const hash = createHash('sha256')
    .update(fs.readFileSync(path.join(root, 'public/cofre-btc.html')))
    .digest('hex');
  for (const arquivo of ['README.md', 'README.pt-BR.md']) {
    const texto = read(arquivo).replace(/^>\s?/gm, '');
    const m = texto.match(/sha256 (?:do arquivo publicado é|of the published\s+file is)\s*`([0-9a-f]{64})`/);
    assert.ok(m, arquivo + ' publica o sha256 do Cofre');
    assert.equal(m[1], hash,
      'sha256 do Cofre em ' + arquivo + ' está em dia (mexeu em public/cofre-btc.html?): ' + hash);
  }
  console.log('ok   sha256 do Cofre nos READMEs confere com o arquivo');
}

console.log('\ntestes dos cabeçalhos de segurança passaram');
