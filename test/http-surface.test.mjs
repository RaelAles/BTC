/* Superfície HTTP: caminho desconhecido não pode voltar 200 só porque a SPA
   fallback entrega o index.html, o site de leitura só aceita GET/HEAD no
   asset layer e cabeçalho de reescrita de caminho não é aceito do cliente.
   Tudo sem rede.

   node test/http-surface.test.mjs */
import assert from 'node:assert/strict';
import worker from '../src/worker-proxy.js';

function envComAssets(chamadas) {
  return {
    ASSETS: {
      fetch: async (request) => {
        chamadas.push(new URL(request.url).pathname);
        return new Response('<!doctype html><title>app</title>', {
          status: 200,
          headers: {
            'Content-Type': 'text/html; charset=utf-8',
            'Cache-Control': 'public, max-age=0, must-revalidate'
          }
        });
      }
    }
  };
}

/* ---------------- 1. SPA fallback vira 404 ---------------- */
{
  const chamadas = [];
  const env = envComAssets(chamadas);
  const r = await worker.fetch(new Request('https://x/qualquer'), env);
  assert.equal(r.status, 404, 'caminho desconhecido responde 404');
  assert.match(await r.text(), /<title>app<\/title>/, 'o corpo é o index.html (tela 404 do app)');
  assert.equal(r.headers.get('Content-Type'), 'text/html; charset=utf-8');
  assert.equal(r.headers.get('Cache-Control'), 'public, max-age=0, must-revalidate');
  assert.equal(r.headers.get('X-Content-Type-Options'), 'nosniff', 'cabeçalhos continuam aplicados');
  assert.deepEqual(chamadas, ['/qualquer'], 'o caminho chega ao asset layer sem reescrita');
  console.log('ok   caminho desconhecido devolve o app com status 404');
}

/* ---------------- 2. páginas publicadas continuam 200 ---------------- */
{
  for (const path of ['/', '/cofre-btc', '/cofre-btc.html', '/cofre-btc/']) {
    const env = envComAssets([]);
    const r = await worker.fetch(new Request('https://x' + path), env);
    assert.equal(r.status, 200, path + ' continua 200');
  }
  console.log('ok   /, /cofre-btc, /cofre-btc.html e /cofre-btc/ continuam 200');
}

/* ---------------- 3. só GET/HEAD chegam ao asset layer ---------------- */
{
  for (const method of ['PUT', 'PATCH', 'DELETE', 'COPY', 'LOCK', 'PROPFIND', 'OPTIONS']) {
    const chamadas = [];
    const r = await worker.fetch(new Request('https://x/qualquer', { method }), envComAssets(chamadas));
    assert.equal(r.status, 405, method + ' responde 405');
    assert.equal(r.headers.get('Allow'), 'GET, HEAD', method + ' informa os métodos aceitos');
    assert.deepEqual(chamadas, [], method + ' não chega ao asset layer');
  }
  const head = await worker.fetch(new Request('https://x/qualquer', { method: 'HEAD' }), envComAssets([]));
  assert.equal(head.status, 404, 'HEAD segue o mesmo caminho do GET');
  console.log('ok   métodos fora de GET/HEAD respondem 405 sem tocar no ASSETS');
}

/* ---------------- 4. a API mantém os próprios métodos ---------------- */
{
  const nada = await worker.fetch(new Request('https://x/api/nada'), {});
  assert.equal(nada.status, 404, 'rota de API desconhecida continua 404');
  assert.match((await nada.json()).error, /rota não encontrada/);

  const proxy = await worker.fetch(new Request('https://x/api/proxy', { method: 'GET' }), {});
  assert.equal(proxy.status, 405, 'GET em /api/proxy continua 405');
  assert.match((await proxy.json()).error, /use POST/);
  const wallet = await worker.fetch(new Request('https://x/api/wallet', { method: 'GET' }), {});
  assert.equal(wallet.status, 404, 'rota de carteira antiga não existe');
  console.log('ok   API preserva 404/405 existentes sem rotas de carteira');
}

/* ---------------- 5. cabeçalho de reescrita de caminho ---------------- */
{
  for (const name of ['x-original-url', 'x-rewrite-url', 'x-forwarded-prefix']) {
    const chamadas = [];
    const r = await worker.fetch(new Request('https://x/', {
      headers: { [name]: '/.git' }
    }), envComAssets(chamadas));
    assert.equal(r.status, 400, name + ' é recusado');
    assert.match((await r.json()).error, /reescrita/);
    assert.deepEqual(chamadas, [], name + ' não chega ao asset layer');
  }
  console.log('ok   cabeçalho de reescrita de caminho responde 400 sem tocar no ASSETS');
}

/* ---------------- 6. manifestos em /.well-known ---------------- */
{
  /* O manifesto que existe no ASSETS volta como JSON; o que não existe não
     pode voltar como o index.html (200 text/html): um validador lê esse HTML
     como "JSON malformado" em vez de ver um 404. */
  const env = {
    ASSETS: {
      fetch: async (request) => {
        const p = new URL(request.url).pathname;
        if (p === '/.well-known/ard.json') {
          return new Response('{"entries":[]}', {
            status: 200, headers: { 'Content-Type': 'application/json' }
          });
        }
        return new Response('<!doctype html><title>app</title>', {
          status: 200, headers: { 'Content-Type': 'text/html; charset=utf-8' }
        });
      }
    }
  };
  const existencia = await worker.fetch(new Request('https://x/.well-known/ard.json'), env);
  assert.equal(existencia.status, 200, 'manifesto existente continua 200');
  assert.match(existencia.headers.get('Content-Type'), /application\/json/,
    'manifesto existente continua sendo JSON');

  const ausente = await worker.fetch(new Request('https://x/.well-known/nao-existe.json'), env);
  assert.equal(ausente.status, 404, 'manifesto ausente responde 404, não 200 com HTML');
  console.log('ok   /.well-known preserva o JSON e devolve 404 no que não existe');
}

/* ---------------- 7. falha do asset layer não vira 500 JSON ---------------- */
{
  /* Com run_worker_first em todos os caminhos, o estático também passa pelo
     Worker. Uma falha do asset layer tem de responder texto e manter os
     cabeçalhos de segurança, não o JSON reservado às rotas da API. */
  const env = {
    ASSETS: { fetch: async () => { throw new Error('asset layer falhou'); } }
  };
  const r = await worker.fetch(new Request('https://x/dist/app.min.js'), env);
  assert.equal(r.status, 500, 'falha do asset layer responde 500');
  assert.match(r.headers.get('Content-Type'), /text\/plain/,
    'a falha do estático é texto, não o JSON da API');
  assert.equal(r.headers.get('X-Content-Type-Options'), 'nosniff',
    'a falha do estático mantém os cabeçalhos de segurança');
  assert.doesNotMatch(await r.text(), /^\{/,
    'a falha do estático não devolve um corpo JSON');
  console.log('ok   falha do asset layer responde texto simples com os cabeçalhos');
}

console.log('\ntestes da superfície HTTP passaram');
