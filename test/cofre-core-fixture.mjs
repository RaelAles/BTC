/* Monta o núcleo embutido no Cofre num módulo .cjs temporário.

   O arquivo em /tmp é removido mesmo quando o require falha, e cada chamada
   usa um diretório próprio (o require memoriza o caminho). */
import { readFileSync, writeFileSync, mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { createRequire } from 'node:module';
import { embeddedCore } from '../scripts/sync-cofre-core.mjs';

export const COFRE_HTML = new URL('../public/cofre-btc.html', import.meta.url);

export function loadCofreCore(html = readFileSync(COFRE_HTML, 'utf8')) {
  const dir = mkdtempSync(join(tmpdir(), 'cofre-core-'));
  try {
    const coreFile = join(dir, 'core.cjs');
    writeFileSync(coreFile, embeddedCore(html));
    return createRequire(import.meta.url)(coreFile);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
}
