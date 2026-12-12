#!/usr/bin/env node
/* Gera os assets minificados de public/dist e atualiza o SRI no index.html.

   O index publicado aponta para os arquivos de dist. A folha de fontes é
   ligada antes da folha de estilo, como no sistema ASCII UI.

   fontes.css guarda os recortes em data URI (o Cofre standalone copia o
   mesmo texto), mas o index publicado não precisa carregar ~63 KiB de base64
   no caminho crítico: o build extrai as faces para public/fontes/*.woff2 e
   deixa no dist/fontes.min.css só o @font-face apontando para elas. Assim o
   CSS render-blocking fica pequeno e o index pré-carrega a face regular.

   Uso:
     node scripts/build-assets.mjs
     node scripts/build-assets.mjs --check */
import { createHash } from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { transformSync } from 'esbuild';
import { attribute, findTag } from './html-tags.mjs';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const publicDir = path.join(root, 'public');
const distDir = path.join(publicDir, 'dist');
const fontsDir = path.join(publicDir, 'fontes');
const indexPath = path.join(publicDir, 'index.html');

const assets = [
  { source: 'fontes.css', out: 'fontes.min.css', loader: 'css', kind: 'style' },
  { source: 'style.css', out: 'style.min.css', loader: 'css', kind: 'style' },
  { source: 'wallet-local.js', out: 'wallet-local.min.js', loader: 'js', kind: 'script' },
  { source: 'qr-local.js', out: 'qr-local.min.js', loader: 'js', kind: 'script' },
  { source: 'app.js', out: 'app.min.js', loader: 'js', kind: 'script' }
];

function minify(source, loader) {
  return transformSync(source, {
    loader,
    minify: true,
    legalComments: 'none',
    ...(loader === 'js' ? { target: 'es2020' } : {})
  }).code;
}

function sriOf(text) {
  return 'sha384-' + createHash('sha384').update(text).digest('base64');
}

function read(file) {
  return fs.readFileSync(path.join(publicDir, file), 'utf8');
}

const FACE_BLOCK = /@font-face\s*\{[\s\S]*?\}/g;
const INLINE_FONT = /url\(data:font\/woff2;base64,([A-Za-z0-9+/=]+)\)/;

/* Troca cada src em data URI pela face equivalente em /fontes/, nomeada pelo
   peso e estilo declarados no próprio bloco. O retorno separa o CSS das faces
   para o build gravar os dois lados a partir da mesma fonte. */
function externalizeFonts(css) {
  const fonts = new Map();
  const out = css.replace(FACE_BLOCK, (block) => {
    const inline = INLINE_FONT.exec(block);
    if (!inline) return block;
    const weight = (/font-weight:\s*(\d+)/.exec(block) || [])[1];
    const style = (/font-style:\s*(\w+)/.exec(block) || [])[1];
    if (!weight || (style !== 'normal' && style !== 'italic')) {
      throw new Error('@font-face de fontes.css sem font-weight/font-style suportados');
    }
    const name = 'ascii-mono-' + weight + (style === 'italic' ? '-italic' : '') + '.woff2';
    if (fonts.has(name)) throw new Error('face duplicada em fontes.css: ' + name);
    const bytes = Buffer.from(inline[1], 'base64');
    if (bytes.subarray(0, 4).toString('latin1') !== 'wOF2') {
      throw new Error('data URI de ' + name + ' não é um woff2 (base64 truncado?)');
    }
    fonts.set(name, bytes);
    const next = block.replace(inline[0], `url(/fontes/${name})`);
    if (next.includes('data:font/')) {
      throw new Error('@font-face com mais de um data URI: ' + name);
    }
    return next;
  });
  if (!fonts.size) throw new Error('fontes.css não tem faces embutidas para extrair');
  return { css: out, fonts };
}

function buildOutputs() {
  const outputs = new Map();
  const fonts = new Map();
  for (const asset of assets) {
    let source = read(asset.source);
    if (asset.source === 'fontes.css') {
      const extracted = externalizeFonts(source);
      for (const [name, bytes] of extracted.fonts) fonts.set(name, bytes);
      source = extracted.css;
    }
    outputs.set(asset.out, minify(source, asset.loader));
  }
  return { outputs, fonts };
}

function tagFor(asset, outputs) {
  if (asset.kind === 'remove') return '';
  const url = '/dist/' + asset.out;
  const integrity = sriOf(outputs.get(asset.out));
  if (asset.kind === 'style') {
    return `<link rel="stylesheet" href="${url}" integrity="${integrity}">`;
  }
  return `<script src="${url}" defer integrity="${integrity}"></script>`;
}

function buildIndex(html, outputs) {
  let out = '';
  let at = 0;
  const lower = html.toLowerCase();
  for (let tag = findTag(html, 0); tag; tag = findTag(html, tag.end)) {
    const url = attribute(tag.tag, 'href') ?? attribute(tag.tag, 'src');
    const base = url ? path.posix.basename(url) : '';
    const asset = assets.find((item) => base === item.source || base === item.out);
    if (!asset) continue;
    /* tagFor já devolve o </script>: só o script vazio, como antes. */
    if (tag.name === '<script' && lower.slice(tag.end, tag.end + 9) !== '</script>') continue;

    const replacement = tagFor(asset, outputs);
    let from = tag.start;
    let to = tag.name === '<script' ? tag.end + 9 : tag.end;
    if (!replacement) {
      /* Tag removida sozinha na linha: leva o recuo e a quebra junto. */
      while (from > 0 && (html[from - 1] === ' ' || html[from - 1] === '\t')) from -= 1;
      if (from > 0 && html[from - 1] !== '\n') from = tag.start;
      while (to < html.length && (html[to] === ' ' || html[to] === '\t')) to += 1;
      if (html.startsWith('\r\n', to)) to += 2;
      else if (html[to] === '\n') to += 1;
    }
    out += html.slice(at, from) + replacement;
    at = to;
  }
  return out + html.slice(at);
}

const { outputs, fonts } = buildOutputs();
const currentIndex = fs.readFileSync(indexPath, 'utf8');
const nextIndex = buildIndex(currentIndex, outputs);
const check = process.argv.includes('--check');

if (check) {
  let ok = true;
  for (const [name, code] of outputs) {
    const file = path.join(distDir, name);
    if (!fs.existsSync(file) || fs.readFileSync(file, 'utf8') !== code) {
      console.error('desatualizado: public/dist/' + name);
      ok = false;
    }
  }
  for (const [name, bytes] of fonts) {
    const file = path.join(fontsDir, name);
    if (!fs.existsSync(file) || !fs.readFileSync(file).equals(bytes)) {
      console.error('desatualizado: public/fontes/' + name);
      ok = false;
    }
  }
  if (nextIndex !== currentIndex) {
    console.error('desatualizado: public/index.html (caminhos ou SRI)');
    ok = false;
  }
  if (!ok) {
    console.error('rode npm run build');
    process.exit(1);
  }
  console.log('ok   public/dist e SRI do index em dia');
} else {
  fs.mkdirSync(distDir, { recursive: true });
  for (const [name, code] of outputs) {
    fs.writeFileSync(path.join(distDir, name), code);
  }
  fs.mkdirSync(fontsDir, { recursive: true });
  for (const [name, bytes] of fonts) {
    fs.writeFileSync(path.join(fontsDir, name), bytes);
  }
  /* Face retirada de fontes.css não pode ficar publicada como sobra. */
  for (const name of fs.readdirSync(fontsDir)) {
    if (name.startsWith('ascii-mono-') && name.endsWith('.woff2') && !fonts.has(name)) {
      fs.unlinkSync(path.join(fontsDir, name));
    }
  }
  fs.writeFileSync(indexPath, nextIndex);
  console.log('ok   public/dist e public/fontes gerados, SRI do index atualizado');
}
