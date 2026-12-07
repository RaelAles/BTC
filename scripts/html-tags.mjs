/* Leitor de tags <link>/<script> sem dependência externa.

   O build e o teste de SRI precisam achar a mesma tag da mesma forma. Um
   regex de tag corta errado um atributo que contenha ">" e ignora variações
   aceitas pelo navegador, então o leitor vai até o ">" fora de aspas e só
   então extrai os atributos.

   Este módulo é o único do build que não importa nada: é o que permite o
   teste de SRI rodar sem node_modules. */

export function tagEnd(html, start) {
  let quote = '';
  for (let i = start + 1; i < html.length; i += 1) {
    const char = html[i];
    if (quote) {
      if (char === quote) quote = '';
    } else if (char === '"' || char === "'") {
      quote = char;
    } else if (char === '>') {
      return i + 1;
    }
  }
  return -1;
}

export function findTag(html, from) {
  const lower = html.toLowerCase();
  let best = -1;
  let name = '';
  for (const candidate of ['<link', '<script']) {
    let at = lower.indexOf(candidate, from);
    /* <linkage> e <scriptsrc> não são as tags que interessam. */
    while (at >= 0 && /[a-z0-9-]/.test(lower[at + candidate.length] || '')) {
      at = lower.indexOf(candidate, at + candidate.length);
    }
    if (at >= 0 && (best < 0 || at < best)) {
      best = at;
      name = candidate;
    }
  }
  if (best < 0) return null;
  const end = tagEnd(html, best);
  if (end < 0) return null;
  return { start: best, end, name, tag: html.slice(best, end) };
}

const ATTRIBUTE = /([^\s"'=<>/]+)\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s"'=<>`]+))/g;

export function attribute(tag, name) {
  ATTRIBUTE.lastIndex = 0;
  let match;
  while ((match = ATTRIBUTE.exec(tag)) !== null) {
    if (match[1].toLowerCase() === name) return match[2] ?? match[3] ?? match[4];
  }
  return null;
}
