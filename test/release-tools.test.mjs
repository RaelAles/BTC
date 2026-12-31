/* Cobertura das ferramentas de release: padrão de tag do workflow,
   empacotamento das fontes com e sem override de versão e leitura do hash
   pelo verificar-build-repro.sh.

   node test/release-tools.test.mjs */
import assert from 'node:assert/strict';
import { test } from 'node:test';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { spawnSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';

const root = path.join(path.dirname(fileURLToPath(import.meta.url)), '..');
const read = (name) => fs.readFileSync(path.join(root, name), 'utf8');

/* Converte o glob do gatilho YAML (`v[0-9][0-9]...`) em regex JS. */
function globParaRegex(glob) {
  let out = '^';
  for (let i = 0; i < glob.length; i++) {
    if (glob.startsWith('[0-9]', i)) {
      out += '[0-9]';
      i += 4;
    } else if ('\\^$.|?*+()[]{}'.includes(glob[i])) {
      out += '\\' + glob[i];
    } else {
      out += glob[i];
    }
  }
  return out + '$';
}

function temGnuTarESed() {
  const tar = spawnSync('tar', ['--version'], { encoding: 'utf8' });
  const sed = spawnSync('sed', ['--version'], { encoding: 'utf8' });
  return tar.status === 0 && /GNU tar/.test(tar.stdout)
    && sed.status === 0 && /GNU sed/.test(sed.stdout);
}

test('workflow de release aceita só tag vXXXXXXXXXX', () => {
  const workflow = read('.github/workflows/release-cofre-btc.yml');
  const glob = workflow.match(/tags:\s*\n\s*-\s*"([^"]+)"/);
  assert.ok(glob, 'gatilho de tag não encontrado no workflow');
  const padraoTag = workflow.match(/=~\s*(\^v[^\s]+)/);
  assert.ok(padraoTag, 'regex do passo de tag não encontrado no workflow');

  const aceita = [new RegExp(globParaRegex(glob[1])), new RegExp(padraoTag[1])];
  for (const re of aceita) {
    assert.ok(re.test('v2635533547'), `${re} deveria aceitar v2635533547`);
    for (const ruim of ['v1.2.3', 'revisão-2634109428', 'v263553354', 'v26355335470']) {
      assert.ok(!re.test(ruim), `${re} deveria recusar ${ruim}`);
    }
  }
  assert.match(workflow, /\[\[ "\$versao" == 0\* \]\]/,
    'workflow deveria recusar versão com zero à esquerda (ex.: v0000000000)');
});

test('empacotar-fontes usa VERSAO do ambiente ou Cargo.toml', (t) => {
  if (!temGnuTarESed()) return t.skip('requer GNU tar e GNU sed');
  const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'cofre-empacotar-'));
  t.after(() => fs.rmSync(tmp, { recursive: true, force: true }));
  const script = path.join(root, 'cofre-btc/tools/empacotar-fontes.sh');

  const casos = [
    ['2635533547', 'cofre-btc-2635533547'],
    [undefined, 'cofre-btc-0.2.0']
  ];
  for (const [versao, prefixo] of casos) {
    const destino = path.join(tmp, versao ?? 'fallback');
    const env = { ...process.env };
    if (versao === undefined) delete env.VERSAO;
    else env.VERSAO = versao;
    const r = spawnSync('sh', [script, destino], { cwd: root, env, encoding: 'utf8' });
    assert.equal(r.status, 0, `empacotar-fontes falhou: ${r.stderr}`);
    const arquivo = path.join(destino, `${prefixo}-src.tar.gz`);
    assert.ok(fs.existsSync(arquivo), `arquivo esperado ausente: ${arquivo}`);
    const lista = spawnSync('tar', ['-tzf', arquivo], { encoding: 'utf8' });
    assert.equal(lista.status, 0, lista.stderr);
    const linhas = lista.stdout.trim().split('\n').filter(Boolean);
    assert.equal(linhas[0].split('/')[0], prefixo);
    assert.ok(linhas.some((l) => l === `${prefixo}/Cargo.lock`), 'Cargo.lock ausente');
    assert.ok(linhas.some((l) => l === `${prefixo}/LICENSE`), 'LICENSE ausente');
  }

  const destinoInvalido = path.join(tmp, 'invalido');
  const envInvalido = { ...process.env, VERSAO: '../../tmp/x' };
  const r = spawnSync('sh', [script, destinoInvalido], {
    cwd: root, env: envInvalido, encoding: 'utf8'
  });
  assert.notEqual(r.status, 0);
  assert.match(r.stderr, /VERSAO inválida/);
  const criados = fs.existsSync(destinoInvalido) ? fs.readdirSync(destinoInvalido) : [];
  assert.deepEqual(criados, []);
});

test('verificar-build-repro lê o hash do arquivo gerado pelo build', () => {
  const script = read('cofre-btc/tools/verificar-build-repro.sh');
  assert.match(script, /cofre-btc\.sha256/);
  assert.doesNotMatch(script, /\|\s*tail\s+-n\s+1\s*\|\s*awk/);
});
