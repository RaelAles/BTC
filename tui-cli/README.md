# tui-cli — assinador offline em terminal (esqueleto)

Status: **fase 2 concluída, com o menu no lugar.** Entropia, BIP39, BIP32 e as
quatro contas, derivadas com `bitcoin`/`libsecp256k1` e conferidas contra os
vetores oficiais dos BIPs 39/49/84/86 e contra o Cofre. O menu de terminal já
navega entre **Gerar**, **Chave** e **Assinar**; **Assinar** é uma tela de
aviso, porque este binário ainda **não** lê PSBT e **não** assina — isso é a
fase 3 e a fase 4. O binário não participa de nenhum caminho de publicação.

## Menu

Coluna da esquerda, clicável com o mouse, e equivalente no teclado:

| Item | Mouse | Teclado |
| --- | --- | --- |
| Gerar | clique | `1`, `↑↓`, `Tab` |
| Chave | clique | `2` |
| Assinar | clique | `3` |

Dentro das telas: `Enter` gera com o CSPRNG, `b` abre o campo de 256 bits
(só `0` e `1`, 256 deles), `r` mostra a frase, `x` mostra as `xprv`, `q` sai.

Duas consequências do terminal que valem saber:

- com o mouse capturado, selecionar texto no terminal passa a exigir `Shift`;
- o que é desenhado fica no *scrollback* do terminal. A frase nasce oculta por
  isso, mas depois de `r` ela existe na tela — limpe o terminal ao terminar.

## Como testar

Os testes são os mesmos vetores oficiais que o `npm test` roda contra o Cofre
(`test/vectors/official-bip.json`). Antes de qualquer build de release:

```bash
cd tui-cli
cargo test --locked          # 19 testes: vetores oficiais, telas, clique e entropia
cargo run --locked           # abre o menu (Gerar / Chave / Assinar)
```

Para ver a derivação de uma frase (a frase vem da entrada padrão; nada de
segredo em `argv`, que ficaria no histórico do shell):

```bash
printf 'abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about\n\n' \
  | cargo run --locked --quiet -- derivar
```

Outros comandos:

```bash
cargo run --locked --quiet -- gerar                    # 256 bits do CSPRNG do sistema
cargo run --locked --quiet -- gerar --idioma portuguese
cargo run --locked --quiet -- gerar --hex <64 hex> --passphrase <frase secreta> --json
cargo run --locked --quiet -- ajuda
```

E a conferência cruzada, que é o que trava a fase 2 na prática:

```bash
cd ..
cargo build --release --locked --manifest-path tui-cli/Cargo.toml
npm run check:tui            # TUI x Cofre x núcleo embutido, byte a byte
```

## Por que um TUI, se o `cofre-btc.html` já assina

Não por "oficialidade". A única biblioteca de Bitcoin que merece esse nome é o
`libsecp256k1` (C, do Bitcoin Core), e é ele que um binário nativo consegue
ligar. O ganho real sobre o Cofre é:

| Risco | `cofre-btc.html` | TUI nativo |
| --- | --- | --- |
| Curva sem tempo constante | `BigInt` em JS (documentado em `SECURITY.md`) | `libsecp256k1` |
| Segredo em memória | `BigInt`/string, o coletor copia e não dá para zerar | `zeroize` sobre tipos próprios |
| Superfície de entrada | HTML/CSS/fonte + motor do browser | terminal |
| Instalação | arquivo único, hash conferível | build reprodutível |

O preço, e ele é real: um TUI importa código de terceiro (crates) e passa a
depender de um toolchain. O Cofre não importa nada. Por isso o TUI **não
substitui** o Cofre: os dois ficam, e precisam concordar.

## Escopo

Entra:

- geração de chave a partir de 256 bits de entropia (dado físico, `/dev/urandom`
  ou os dois), com as dez listas oficiais do BIP39;
- derivação das mesmas quatro contas do Cofre (`m/86'/0'/0'`, `m/84'/0'/0'`,
  `m/49'/0'/0'`, `m/44'/0'/0'`);
- revisão e assinatura de **PSBT v0** montado pelo Monitor (o Monitor continua
  sendo quem monta e transmite).

Não entra (depende de decisão explícita e de harness novo):

- PSBT v2, SIGHASH diferente de `SIGHASH_DEFAULT` no Taproot, script path;
- montar transação, escolher moeda, estimar taxa, falar com Electrum — nada de
  rede no assinador, em nenhuma fase;
- carteira de longa duração: o TUI é uma sessão, como o Cofre.

## Política de dependências

Regra: **toda dependência tem de justificar o risco que remove**. Árvore rasa,
versões exatas, `Cargo.lock` commitado, `cargo --locked` em todo build,
`cargo deny`/`cargo audit` no CI e `cargo vendor` para o build de release.

| Peça | Crate | Por que | Oficialidade |
| --- | --- | --- | --- |
| Curva, ECDSA, Schnorr | `secp256k1` (liga no `libsecp256k1` do Bitcoin Core) | é a implementação de referência; o resto é reimplementação | **referência de protocolo** |
| Entropia | `getrandom` | CSPRNG do sistema, sem PRNG de usuário | plataforma |
| Higiene de memória | `zeroize`, `secrecy` | zerar segredo em tipo próprio, sem coletor | de-fato |
| Tx, PSBT, sighash | `bitcoin` | cobre BIP143/341 e PSBT v0 sem código manual | de-fato |
| Terminal | `ratatui` + `crossterm` | UI; não toca em chave | de-fato |

Versões são **exatas** (`=`) e o `Cargo.lock` está commitado. Ele foi gerado numa
compilação real (`rustc 1.100.1`, `cargo 1.100.1`); nenhuma versão foi escrita à
mão. O build de release usa `cargo --locked`.

## Contrato de verificação (critério de pronto, não sugestão)

O TUI só é publicável quando passar, no mesmo commit:

1. `test/official-bip.test.mjs` — os mesmos vetores dos BIPs 39/49/84/86, agora
   contra o binário: conta, endereço de recebimento, troco, `internal_key`,
   `output_key` e `scriptPubKey`;
2. `npm run check:core` — `deriveaddresses` do Bitcoin Core contra o binário,
   quatro contas, ramos 0 e 1;
3. paridade com o Cofre — mesma seed de teste, mesmos endereços, byte a byte;
4. assinatura cruzada: PSBT assinado pelo TUI tem de verificar no Core
   (`testmempoolaccept` em regtest, com o witness/scriptSig conferido) e o
   resultado tem de ser idêntico ao do Cofre para o mesmo PSBT — exceto o
   `aux` do Schnorr, que é aleatório por desenho;
5. build reprodutível: mesmo `Cargo.lock` + mesmo toolchain ⇒ mesmo sha256,
   com o hash publicado junto do release.

Enquanto 1–4 não passarem, o binário não assina nada de verdade.

## Modelo de ameaças (resumo; detalhar antes da fase 3)

Igual ao do Cofre no que importa: máquina isolada, aba/terminal aberto só para a
operação, sem rede. O que muda:

- o TUI roda como processo de usuário num SO de uso geral: keylogger, rootkit,
  swap e core dump veem o segredo. Mitigação: máquina dedicada, sem swap,
  `mlock`, e o alerta explícito na tela inicial;
- binário compilado não é auditável no editor. Mitigação: build reprodutível e
  hash publicado — ou o TUI é pior que o Cofre, não melhor;
- terminal é superfície: sequência de escape, colagem, histórico de shell. Não
  aceitar caminho de PSBT por argumento de linha de comando (fica no histórico);
  ler de stdin ou de arquivo digitado na TUI.

## Fases

1. ~~**Esqueleto**~~: diretório, plano, `Cargo.toml`, `main.rs` que só dizia que
   não estava pronto.
2. ✅ **Núcleo**: entropia → BIP39 → BIP32 → as quatro contas, só com
   `bitcoin`/`libsecp256k1`; critérios 1 e 3 verdes (`cargo test --locked` e
   `npm run check:tui`).
   ✅ **Casca da interface** (antecipada): menu clicável, telas Gerar e Chave
   funcionando sobre o núcleo, Assinar como aviso. O desenho é conferido no
   buffer (`tests/telas.rs`), inclusive a posição de cada botão clicável.
3. **Leitura de PSBT v0 e revisão** (próxima): o que a tela mostra (valor,
   destino, troco, taxa, avisos) tem de bater com a de `analyzePsbt` do Cofre.
4. **Assinatura**: ECDSA RFC 6979 e BIP340 com `aux` novo por entrada; testes 3
   e 4 verdes.
5. **TUI e release**: telas, confirmação, build reprodutível, hash publicado.

Cada fase é um commit que deixa o repositório consistente: `npm test` verde e
nenhum artefato pela metade.
