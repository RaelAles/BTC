# Cofre BTC — assinador offline em terminal

Status: **assinador com interface exclusivamente de terminal (TUI), sem CLI e sem dependência externa.**
Entropia, BIP39, BIP32, as quatro contas, importação das 24 palavras (lista
deduzida, passphrase opcional), revisão do PSBT e assinatura ECDSA (RFC 6979)
/ Schnorr (BIP 340, com `aux` novo por entrada) estão no binário, sobre código
escrito no próprio crate: `[dependencies]` está vazio e o CI recusa qualquer
coisa que apareça ali. O binário não aceita subcomandos nem argumentos: um
argumento é recusado com recado e código 2, e sem argumentos abre direto o
menu, com a única entrada de dados no teclado/mouse do terminal.

A paridade do PSBT com os vetores versionados do Monitor é conferida byte a
byte em `tests/psbt.rs`; a assinatura cruzada no Bitcoin Core em regtest tem
harness em `tests/psbt_core_regtest.rs` (marcado `#[ignore]` porque exige
`bitcoind`/`bitcoin-cli` no PATH; rode com `-- --ignored --nocapture`). O
confronto com o Core 32.1
foi executado e passou; o critério de release reprodutível está em
`tools/build-repro.sh`. O binário não participa de nenhum caminho de
publicação.

## Menu

A abertura é amnésica: nada é lido nem gravado no sistema. A primeira tela
traz quatro opções, na coluna de referência do fluxo — a mesma das telas
seguintes, para o menu não pular de uma para outra:

| Item | Mouse | Teclado |
| --- | --- | --- |
| Gerar | clique | `1`, `↑↓`, `Tab`, `Enter` |
| Restaurar | clique | `2`, `↑↓`, `Tab`, `Enter` |
| Sobre | clique | `3`, `↑↓`, `Tab`, `Enter` |
| Sair | clique | `↑↓`, `Tab`, `Enter`, `Esc`, `q` |

`Sobre` abre a explicação da ferramenta; `Esc`, `Enter` ou o `voltar`
devolvem à abertura. `Sair`, `Esc` ou `q` encerram a sessão.

`Gerar` abre a escolha da lista BIP39: as dez oficiais, no próprio idioma, com
português na primeira posição e as demais em ordem alfabética. As opções ficam
numa coluna só: o bloco é centralizado no card com a largura de referência do
fluxo e os nomes alinham à esquerda dentro dele, então nomes de tamanhos
diferentes não pulam de coluna (nem a coluna muda de uma tela para outra). `↑↓`/`Tab` percorrem a ordem, `Enter`
escolhe, `1`–`9` escolhem direto pela posição (`1` é o primeiro idioma e
`9`, o nono) e `0` escolhe o décimo,
o clique escolhe e `Esc` volta sem gerar. A escolha não é lembrada:
cada geração pergunta de novo.

O **idioma da interface** é escolhido à parte, no botão do canto esquerdo do
rodapé (o código em vigor, como `PT`/`EN`), com o botão de tema no canto
direito, na outra ponta, ou pelo atalho `+`. A tela de
idiomas segue a skill ASCII UI: `automático` primeiro, os nove idiomas de
tradução completa (`català`, `deutsch`, `english`, `español`, `français`,
`galego`, `italiano`, `nederlands`, `português`) em ordem alfabética pelo nome
exibido e `voltar` por último. O automático resolve por `LC_ALL`,
`LC_MESSAGES` ou `LANG`, com português de reserva; a escolha manual vale só
para a sessão e nada é gravado. O item em vigor fica em `--support` e sai do
clique; ao abrir, o `►` fica nesse item (o automático, quando em vigor) e as
setas pulam os marcados; com o automático em vigor, o idioma efetivo também
fica marcado. A escolha, o `voltar` e o `Esc` fecham a tela e devolvem a origem ao
mesmo ponto de leitura. A escolha de idioma retraduz os recados estáticos da
confirmação de assinatura e do PSBT já assinado; erros já produzidos (leitura
do arquivo, análise do PSBT, assinatura e derivação) permanecem no idioma em
que foram gerados. A tela da lista BIP39 (`LISTA BIP39`), no fluxo do
`Gerar`, continua separada desta: aquela escolhe as dez listas oficiais de
palavras e não é lembrada.

Escolhida a lista, a tela **entropia** oferece a fonte, com setas/Tab, `1`/`2`/`3`,
`Enter` ou clique; abaixo das três vem `VOLTAR`, que fecha a tela e devolve à
lista de idiomas (setas/Tab, `Enter` ou clique; `Esc` faz o mesmo):

| Fonte | O que faz |
| --- | --- |
| Automático | 256 bits do CSPRNG do sistema, sem lançamento manual |
| Moeda | 256 lançamentos: `cara` = 0, `coroa` = 1 |
| Dado | 256 lançamentos: a sequência contínua de faces `1`–`6` passa pelo SHA-256, e os 32 bytes do hash são a entropia |

Moeda e dado abrem a coleta: cada escolha registra um lançamento, o contador
`LANÇAMENTOS  n / 256` e a barra de 32 células (oito lançamentos cada) mostram o
andamento, `backspace` desfaz o último lançamento (`DESFAZER`, inativo enquanto
não há lançamento) e `Esc` cancela a coleta (`CANCELAR`), voltando à fonte (os
lançamentos pendentes caem). Na
moeda, `cara` = 0 e `coroa` = 1 preenchem os
256 bits. No dado, cada face `1`–`6` entra numa string ASCII contínua, sem
separadores; aos 256 lançamentos o SHA-256 dessa string vira a entropia de
256 bits para o BIP39 — é o método verificável do artigo, com a mesma contagem
de 256 lançamentos do Cofre BTC. A moeda fica numa coluna (`cara`/`coroa`); o dado,
em duas (1 2 3 na primeira, 4 5 6 na segunda). Aos 256 lançamentos a frase
nasce na lista BIP39 escolhida, como no automático. `↑↓`/`Tab` percorrem os itens na
ordem da grade (1…6 e, depois, `DESFAZER` e `CANCELAR`) e `◄►` transitam
entre as colunas (no dado); `Enter` registra a face em foco — no `DESFAZER`,
desfaz o último lançamento; no `CANCELAR`, cancela a coleta —
como o clique, e no dado `1`–`6` registram direto, levando o foco à face
apertada.

Com a frase pronta (no automático ou aos 256 lançamentos), a última tela do
`Gerar` é a **passphrase** — a janela entre a entropia e a tela Chave: o campo
recebe o texto que entra no PBKDF2 junto com a frase, `[ vazio gera sem
passphrase ]` lembra o caso do campo vazio (a passphrase é opcional) e `Enter`,
o `CRIAR` ou o clique geram a chave e abrem a tela Chave. `Esc` e o
`CANCELAR` fecham a janela e devolvem à fonte de entropia, com o foco na fonte
em que a frase nasceu: a frase pendente cai (e é zerada), e gerar de novo
passa pela fonte. `↑↓`/`Tab` percorrem o campo, o `CRIAR` e o `CANCELAR`,
circulando. As duas ações ficam na coluna de referência do fluxo, alinhadas ao
`GERAR` da abertura e às ações da coleta, então a margem esquerda não pula
de uma tela para a outra; o texto só entra com o foco no campo, e `backspace`
apaga. Nada é gravado em disco: a passphrase aparece na tela Chave e no desenho
do terminal, como a frase.

`Restaurar` abre a importação das 24 palavras; `Esc` fecha sem importar.
Depois da escolha (chave em memória), a coluna da esquerda entra no lugar:

| Item | Mouse | Teclado |
| --- | --- | --- |
| Chave | clique | `1`, `↑↓`, `Tab` |
| QRCode | clique | `2`, `↑↓`, `Tab` |
| Assinar | clique | `3` |
| Sair | clique | `Esc`, `Enter`, `↑↓`, `Tab` |

Na lista de arquivos da aba Assinar, `↑`/`↓` percorrem as pastas e os arquivos e
`Enter` entra na pasta ou abre o arquivo; `←`/`→` não têm efeito ali (só giram
as contas na aba QRCode), e o `►` continua na aba Assinar do menu.

Dentro das telas: `-` troca o tema e `+` abre a tela de idiomas da interface
(os dois não agem nos campos de texto da passphrase — do keygen e da
importação —, onde os sinais são texto do campo); quando o conteúdo passa da
altura da janela,
`PgUp`/`PgDn` e as setas ▲/▼ rolam o conteúdo. A legenda do rodapé mostra
`[ + ] idioma` e `[ - ] tema` nas telas em que valem.

A aba **QRCode** mostra as chaves públicas estendidas (`xpub`) das quatro
contas, uma por vez, cada uma num QR de 41×41 módulos (versão 6, nível L,
modo byte, 111 caracteres em base58), com o título da janela no topo e os
botões dos quatro BIPs (`BIP86`, `BIP84`, `BIP49`, `BIP44`) na última linha
do painel, abaixo do código; logo abaixo do QR, separada dele por uma única
linha, fica a `xpub` da conta em foco, quebrada na largura do painel (duas
linhas a partir de 74 colunas e três linhas entre 67 e 73 colunas) e acima
dos botões. As
setas ◄/► giram entre as quatro contas (o botão da conta em vigor recebe o
`►`, e o clique no botão também escolhe) e a legenda anuncia o atalho. O QR
tem zona de silêncio de 4 módulos nos quatro lados (2 linhas em cima e
embaixo), como exige a ISO 18004, e não reduz a margem em janela baixa. O QR
é desenhado com blocos `█`, `▀` e `▄` (duas linhas de módulo por linha de
terminal, para os módulos ficarem quadrados) em preto e branco fixos,
independentes do tema e de `NO_COLOR`, porque o leitor óptico precisa de
contraste. São dados públicos: nada de frase, passphrase ou chave privada
entra no QR. A aba precisa de pelo menos 67 colunas por 37 linhas de terminal,
ou 74 colunas por 36 linhas (a `xpub` passa de duas para três linhas abaixo
de 74 colunas); abaixo disso ela mostra `[ erro ] terminal pequeno para o QR`
com o que falta em colunas e linhas, em vez de cortar o código, e sem chave na
sessão mostra o estado vazio como a tela Chave. A marca d'água ♠ fica de fora
nessa aba para não invadir a zona de silêncio.

A tela **Chave** mostra tudo o que a sessão tem, sem gesto, no molde de
seções e na ordem da derivação (`## entropia`, `## mnemonic`,
`## privadas`, `## públicas`): os bits da entropia, a frase mnemônica, a
passphrase — a seção `## passphrase` só aparece quando há passphrase, logo
após a mnemonic — e as chaves privadas e públicas das quatro contas.
O fingerprint (a impressão digital da raiz) fica no rodapé, à esquerda do
botão de tema e à direita da legenda, só com os 8 hex, e some quando não há
chave na sessão; o botão de idioma fica no canto esquerdo, antes da legenda, e
o botão de tema no canto direito.
Quando o conteúdo passa da altura da janela, `PgUp`/`PgDn` e as setas ▲/▼
rolam em vez de a tela cortar uma chave ao meio; o rodapé lembra os dois
atalhos.

`Restaurar`, na abertura, importa uma carteira existente: as 24 palavras em 24
campos, em três colunas centralizadas e próximas, numeradas de cima para baixo
(1–8, 9–16, 17–24). Logo abaixo da grade, separada por uma linha em branco, vem
a passphrase opcional (que entra no PBKDF2), com o rótulo e o valor em
linhas separadas; depois de outra linha em branco, vem o contador
`[ n de 24 palavras ]`.
As faixas ficam centralizadas, o número de cada palavra e o rótulo da
passphrase usam a cor dos botões, e o valor digitado usa a mesma cor das
palavras
da lista. O foco não desloca o rótulo nem o valor: o `►` e o cursor aparecem
nas laterais, sem mudar a posição centralizada. O bloco todo —
grade, passphrase, legendas, sugestões (até oito linhas) e botões — fica
centralizado verticalmente entre o título e a marca, com margens iguais. Os
botões ficam centralizados, um abaixo do outro e sem o atalho ao lado; eles
entram na seleção das setas, e `Enter` sobre eles confirma ou cancela. `Enter`
e `Esc` continuam no rodapé. O `IMPORTAR` fica inativo (`--dim`, fora do clique
e das setas) até as 24 palavras formarem um mnemônico BIP39 válido — palavras
conhecidas e checksum correto — e as palavras estarem confirmadas: `Enter` ou
espaço confirmam a palavra em foco, sair dela com as setas ou pelo clique
confirma uma palavra inteira, e colar marca todas as palavras coladas como
confirmadas. Com o foco na passphrase ou no botão `importar` e o mnemônico
válido, o rodapé exibe `[ enter ] importar`; `Enter` no botão ou na passphrase
confirma a importação (no `cancelar`, `Enter` cancela, e a legenda não anuncia
importar). Com o foco na lista de palavras o botão fica inativo e a legenda
some.
Esta tela não tem legenda de `[ erro ]`: tecla ou palavra recusada é
simplesmente ignorada.
Enquanto você digita, o painel abaixo oferece as palavras do BIP39 que
começam com o texto; a primeira palavra consulta as dez listas e, a partir da
segunda, só as listas em que as palavras anteriores cabem (`abacate` só existe
em português, então os campos seguintes consultam só o português). No 24º
campo, o painel mostra só as oito palavras que fecham um checksum válido com
as 23 primeiras; se essas 23 ainda não estiverem completas, aparece o aviso
`[ complete as 23 primeiras palavras ]` no lugar da lista, e se as 23 já estão
inteiras mas não pertencem à mesma lista, aparece `[ as 23 não fecham numa
lista ]`. Um caractere
só entra se o campo continuar sendo começo de alguma palavra da lista em vigor
— dígito e letra fora dela são recusados na hora, e maiúsculas entram como
minúsculas. Colar distribui as palavras a partir do campo em foco e é tudo ou
nada: se uma palavra não couber na lista, nada é alterado. `↑`/`↓` (e
`Tab`/`Shift+Tab`) percorrem as sugestões; no fim delas, com a palavra
preenchida, descem para as opções do menu (passphrase → importar →
cancelar), e `↑` faz o inverso. `←`/`→` andam entre as palavras — só as
preenchidas e a última não preenchida; com prefixo incompleto, `←` não sai; na
palavra vazia/incompleta, `→` sai para o `cancelar`
e, na primeira palavra, `←` também vai ao `cancelar`. A passphrase entra nessa
sequência como a 25ª palavra: `→` da 24ª desce a ela e, dela, para a primeira
opção do menu (`importar` quando ativo, senão `cancelar`); `←` desfaz o mesmo
caminho (`cancelar` → `importar` → passphrase → 24ª) e, com o `importar`
inativo, `←` no `cancelar` volta à palavra 01 — o mesmo limite de onde `←`
entra no `cancelar`. No fim do caminho, `→`
dá a volta ao campo em que a digitação continua — a primeira palavra não
preenchida e, com as 24 inteiras, a passphrase —, como `←` na primeira palavra
volta ao `cancelar`. Sem a lista completa a
passphrase fica fora da sequência e `←` nas opções volta à palavra de onde se
saiu. `Enter` aceita a
sugestão em destaque e avança — no campo vazio, escolhe a palavra marcada na
lista; o espaço só aceita com prefixo digitado e, no campo vazio, apenas
avança. Na passphrase, `Enter` confirma. A passphrase só é
acionada com as 24 palavras inteiras. A validação final é a mesma: a frase tem
de fechar em uma das dez listas.
Na tela **Assinar**, a lista de arquivos da pasta atual abre junto com a aba e
já recebe o foco (`3` ou o clique na aba), mantendo o `►` no item Assinar do
menu; `Esc` e `Tab` devolvem o foco ao menu sem fechar a lista; com o foco no
menu, `3`, `Enter` ou o clique numa entrada devolvem o foco à lista. Com a
lista em foco, os atalhos `1`, `2` e `3` ficam desativados; no menu Assinar
(lista sem foco), `Esc` encerra a sessão como nas telas Chave, QRCode e Sair.
Dentro da lista, as setas `↑`/`↓` percorrem as pastas e os arquivos, e o
`VOLTAR` no fim (Enter nele devolve o foco ao menu); `Enter` entra
na pasta selecionada ou abre o arquivo. `Enter` na
revisão assina e grava `assinado-<nome>`
(base64) na **mesma pasta** do PSBT importado; `9` também marca e aciona `ASSINAR`
(legenda `[ 9 ] assinar`) e, armada a confirmação, `CONFIRMAR` (legenda
`[ 9 ] confirmar`), sem tirar o `Enter` sobre o botão em foco; as setas e
`Tab` também percorrem os botões `ASSINAR` e `CANCELAR` da revisão (o `►`
marca o foco e `Enter` aciona o botão em foco); num PSBT que já chegou
assinado, `Enter` não descarta
a revisão — avisa e só `Esc` ou o clique em `CANCELAR` voltam à lista. Os
atalhos `1`, `2` e `3` não saem da revisão modal. Como o próprio `9` arma e
confirma, dois toques seguidos no `9` (repetição de tecla ou dedo duplo) já
assinam e gravam o arquivo: é o risco conhecido do atalho, que o `Enter`/
clique em dois passos não cobre. Depois
de assinar, a confirmação mostra o botão `VOLTAR` (e `Esc` ou `Enter` também
voltam à lista). `Esc`
na revisão descarta o carregamento e devolve a lista da pasta do PSBT, já
com o foco nela. A coluna
da esquerda fica sem
marca apenas enquanto a importação ou as telas do fluxo estão abertas: a lista
de arquivos mora dentro da aba Assinar.

Quatro consequências do terminal que valem saber:

- com o mouse capturado, selecionar texto no terminal passa a exigir `Shift`;
- as chaves estendidas têm 111 caracteres e quebram conforme a largura; as
  telas rolam com `PgUp`/`PgDn`, as setas ▲/▼ e a roda do mouse, então o
  conteúdo inteiro fica alcançável — a rolagem anda de linha em linha, então
  a janela pode cortar uma chave ao meio;
- o que é desenhado fica no *scrollback* do terminal. A frase e as chaves
  privadas ficam à vista o tempo todo; a frase importada aparece enquanto você
  digita — limpe o terminal ao terminar;
- o PSBT assinado é um arquivo público gravado na pasta do original; a frase e
  a passphrase nunca são gravadas em disco.

## Visual: o sistema ASCII UI no terminal

O desenho segue a skill `ascii-ui` (`SKILL.md`, `estilo.css`): um card só,
moldura de caracteres, uma monoespaçada, caixa alta só no que responde ao
clique, colchetes só em estado/metadado, tabela sem listra nem linha vertical
e a marca ♠ diluída no canto do conteúdo.

Transportado do CSS para o terminal:

| Do sistema | Aqui |
| --- | --- |
| `--bg`, `--panel`, `--fg`, `--dim`, `--fg-weak`, `--line`, `--sep`, `--accent`, `--support`, `--success`, `--error`, `--warning`, `--watermark` | `src/tema.rs`, com os valores do `:root` e a composição alfa sobre o `--panel` que o navegador faz; nada de hex solto no desenho |
| `.edge` (`+---+`) | régua em cima, entre conteúdo e rodapé, e embaixo |
| `.menu` / `.status` (`padding: 8px 16px`) | menu com uma linha em branco antes do primeiro item; rodapé em uma linha entre réguas; duas colunas de respiro nas laterais |
| `.content` (`padding: var(--content-pad)`) | uma linha em branco no topo e no fim, duas colunas em cada lado: a tela não encosta na moldura nem na régua vertical |
| `.rule` (`=`) | régua sob o título de cada tela |
| `h2` em caixa alta, centralizado | título da tela |
| `button` (caixa alta, `--accent`, sem preenchimento) | rótulo da ação, com o atalho como metadado `[ enter ]` |
| `[aria-current="page"]` (`--support`) | item do menu em vigor, com `►` |
| `button:hover` (`--fg`, VG-EFE-08) | o rótulo em `--accent` sob o ponteiro troca por `--fg`, sem a transição de .15 s (o meio não anima); o alvo é o mesmo `Mapa` do clique, então o ponteiro acende exatamente o que o clique acerta; item em vigor (`--support`) e fora de alcance (`--dim`) ficam como estão |
| `.field-box` | `+---+` em cima e embaixo do card; na importação, as 24 palavras viram células compactas de uma linha para caberem em três colunas |
| `.data-table` | contas como itens: título e endereço inteiro, sem listra |
| `.list-empty` / `[ vazio ]` | `[ vazio ] nenhuma chave nesta sessão` |
| `.status-msg.error` / `[ erro ]` | `[ erro ] não use este binário para transações reais` |
| `.watermark` (♠) | `♠` em `--watermark` no canto do conteúdo |
| `#screen-language` / `.lang-list` / `.lang-item` | duas telas em `src/ui.rs`: a da lista BIP39 (dez itens em `--accent`, foco em `--support`, menu sem marca) e a de idiomas da interface (`automático` + nove idiomas em ordem alfabética + `voltar`; escolha e resultado em `--support`, fora do clique, `►` abre no item em vigor e acompanha o foco disponível, menu sem marca) |
| `#psbt-import` / `.field-upload` | ação `escolher arquivo` e a lista de arquivos dentro da aba Assinar: pastas primeiro, `..` para voltar, foco em `--support` quando o teclado entra na lista |
| `.review-readout` / `.data-table` | revisão do PSBT: arquivo, sequência, locktime, entradas com valor e endereço na mesma linha, saídas/destino, troco/endereço e taxa; linha em branco entre o cabeçalho (arquivo) e o restante e entre o locktime e as entradas (o txid só aparece depois de assinar) |
| `.value-in` / `.value-out` (`--success`/`--error`) | valor em BTC da revisão com o sinal ao lado: `+` no que entra (entrada e troco), `-` no que sai (pagamento e taxa), no verde de sucesso e no vermelho de erro |
| `.status-msg.ok` | `[ ok ] PSBT assinado; arquivo gravado.` |
| `.scroll-arrow` (`▲`/`▼`, `--accent`) | seta na última coluna do conteúdo, só do lado em que ainda há conteúdo; o clique ou `PgUp`/`PgDn` rola 80% da área |
| botão de tema `○`/`●` | mesmo glifo, no rodapé, com `-` ou clique; fica no canto direito e o fingerprint da chave à esquerda dele |
| botão de idioma (`PT`, `EN`…) | código do idioma em vigor no canto esquerdo do rodapé, antes da legenda, com `+` ou clique; com a tela de idiomas aberta é o item em vigor (`--support`) e não age; `[ + ] idioma` e `[ - ] tema` ficam na legenda |

Não transportado, porque o meio não tem: grão (canvas), escala tipográfica,
a escala de espaço em `rem` (cada passo vira linha ou coluna inteira),
movimento e `prefers-reduced-motion`, contorno de foco (o terminal tem um
foco só) e link de salto.

Sete adaptações, e o motivo:

1. **menu em coluna** — o sistema tem menu horizontal com `·` entre itens; o
   produto pediu coluna à esquerda. Mesmo componente (caixa alta, `--accent`,
   item em vigor em `--support`), layout diferente.
2. **régua vertical** — a separação menu/conteúdo usa `|` em `--line`, o mesmo
   `.edge` girado.
3. **escuro é o padrão** (VG-FND-04). O tema do sistema é lido de `COLORFGBG`
   quando existe; `NO_COLOR` desliga a cor e mantém a moldura. O claro só entra
   por escolha da sessão, como no sistema.
4. **duas telas de idioma sem memória** — a escolha da lista BIP39 continua
   sem memória (muda a frase de 24 palavras e a derivação; o `►` do menu vira
   foco do teclado e a escolha termina quando a tela fecha). A tela de idiomas
   da interface segue a skill: `automático` primeiro (resolvido por
   `LC_ALL`/`LC_MESSAGES`/`LANG`), os nove idiomas em ordem alfabética e
   `voltar` no fim; a escolha e o resultado ficam em `--support` e fora do foco
   e do clique, a escolha manual vale só para a sessão e nada é gravado.
5. **seletor de arquivo em tela** — o Monitor usa o seletor do sistema; no
   terminal, a pasta e o arquivo viram uma lista dentro da aba Assinar, com
   `..`, pastas antes dos arquivos e o mesmo `►` de foco, mantendo o `►` na
   aba Assinar; `←`/`→` percorrem as entradas e `Enter` entra na pasta ou abre
   o arquivo. A lista já aparece quando a aba abre; `Esc` devolve o foco ao
   menu.
6. **QR em blocos** — a aba QRCode usa `█`, `▀` e `▄` (blocos Unicode) em
   preto e branco fixos, fora do repertório ASCII do resto da tela: é a
   exceção necessária para o código ser lido por câmera com módulos quadrados.
   O QR é escrito no próprio crate (`src/qr.rs`), sem dependência nova.
7. **importação em grade** — o Monitor usa campos para as 24 palavras; o
   terminal mostra um campo por palavra em três colunas centralizadas, com a
   numeração descendo por coluna, e o painel de sugestões embaixo. O `►` marca
   o campo em foco (e a sugestão em destaque), e a lista aparece já no campo
   vazio, só com palavras das listas BIP39 compatíveis com as anteriores.

## Como testar

Os testes usam os mesmos vetores oficiais que o `npm test`
(cópia versionada em `tests/data/official-bip.json`, a mesma de
`test/vectors/official-bip.json`) e, para o PSBT, `tests/psbt-vectors.json`,
um arquivo versionado com a análise e o PSBT assinado com `aux` zerado:
`tests/psbt.rs` exige os mesmos bytes, o mesmo txid e o mesmo vsize. As recusas
(taxa zero, dois destinos externos, P2WSH, script não padronizado, origem
ausente, `non_witness_utxo` ausente, time lock, `witness_script`, SIGHASH
diferente de `SIGHASH_DEFAULT` no Taproot e de `SIGHASH_ALL` fora dele, prevout
que não fecha com o txid, `witness_utxo` e `non_witness_utxo` divergentes, PSBT
já assinado, outpoint repetido e assinatura parcial existente) também são
verificadas.

Antes de qualquer build de release:

```bash
cd cofre-btc
cargo test --locked          # vetores oficiais, PSBT, telas, idiomas, tokens, clique, hover e entropia
cargo build --release --locked --offline
cargo run --locked           # Cofre BTC: abre na tela gerar / restaurar / sobre / sair
```

Não existe mais subcomando de linha de comando: a derivação, a geração, a
revisão e a assinatura só acontecem pelo Cofre BTC. Para a assinatura cruzada no
Bitcoin Core (regtest, sem rede), se `bitcoind` e `bitcoin-cli` estiverem
instalados:

```bash
cargo test --locked --test psbt_core_regtest -- --ignored --nocapture
```

O teste sobe o Core, deriva os endereços das quatro contas por descritor,
financia cada uma, assina um PSBT com o núcleo do Cofre BTC e exige que
`sendrawtransaction` aceite a transação com o mesmo txid. Ele fica marcado
`#[ignore]` no `cargo test` normal para o CI não sugerir uma cobertura que não
houve; sem `bitcoind`/`bitcoin-cli` no PATH, a execução manual falha com a
instrução do comando.

Para conferir o build reprodutível (duas cópias do checkout em caminhos
diferentes, mesmo `Cargo.lock` e mesmo toolchain):

```bash
tools/verificar-build-repro.sh
tools/build-repro.sh build   # grava build/cofre-btc e build/cofre-btc.sha256
```

## Release

O release do Cofre BTC é publicado no GitHub pelo workflow
`.github/workflows/release-cofre-btc.yml` a cada tag `vXXXXXXXXXX` (v seguido
de 10 dígitos); a versão dos assets e do título do release é a tag sem o `v`
inicial (não é a `version` de `[package]` em `Cargo.toml`, que permanece
`0.2.0`) e a tag precisa conter esta automação. O workflow fixa o
toolchain `rustc 1.100.1` com que o `Cargo.lock` foi gerado, roda os testes em
release, exige o build reprodutível em `tools/verificar-build-repro.sh` e
anexa ao release:

- `cofre-btc-<versão>-x86_64-unknown-linux-musl` — executável único, estático
  (`static-pie`, não depende da glibc), para Linux x86_64;
- `cofre-btc-<versão>-src.tar.gz` — fontes versionadas de `cofre-btc/`, com
  `Cargo.lock` e `LICENSE`, para compilar na própria máquina;
- `SHA256SUMS` — sha256 dos dois arquivos acima.

O pacote de fontes é reproduzível: extraído, ele gera o mesmo binário byte a
byte com o mesmo toolchain e o alvo musl. Para gerá-lo localmente:

```bash
VERSAO=2635533547 tools/empacotar-fontes.sh build   # versão = tag sem o `v`
```

Para compilar a partir das fontes, com Rust 1.100.1:

```bash
tar -xzf cofre-btc-<versão>-src.tar.gz
cd cofre-btc-<versão>
cargo build --release --locked          # o binário não usa dependências normais
./target/release/cofre-btc
```

O `Cargo.lock` resolve também as dev-dependencies dos testes, então o Cargo
consulta o índice do registry na primeira vez (com rede); depois
`cargo build --release --locked --offline` funciona. As dev-dependencies não
entram no binário; para rodar os testes, `cargo test --locked --release` as
baixa. Para reproduzir o binário estático do release (os scripts usam
`--offline`, por isso o `fetch` prévio):

```bash
rustup toolchain install 1.100.1 --profile minimal
rustup target add x86_64-unknown-linux-musl --toolchain 1.100.1
cargo +1.100.1 fetch --locked
RUSTUP_TOOLCHAIN=1.100.1 ALVO=x86_64-unknown-linux-musl tools/build-repro.sh build
sha256sum build/cofre-btc
```

O sha256 tem de bater com o do binário em `SHA256SUMS`. Sem `ALVO`, o
`tools/build-repro.sh` compila para o host (glibc); o `ALVO` também é aceito
pelo `tools/verificar-build-repro.sh`.

## Por que um aplicativo de terminal

O Cofre BTC existe para ter uma superfície menor que o navegador e para não carregar
código de terceiro: o binário só usa `std` e `extern "C"` do Linux (`termios`,
`poll`, `getrandom`, `prctl`, `setrlimit`). A curva secp256k1 é escrita em
Rust com seleção por máscara e conferida contra `libsecp256k1` nos testes; o
segredo usa `Segredo` com escrita volátil e zerização dos buffers principais;
o processo aplica `PR_SET_DUMPABLE=0` e `RLIMIT_CORE=0`, sem subcomandos nem
argv de segredo; e o build é reprodutível em `tools/verificar-build-repro.sh`.

O preço, e ele é real: a criptografia da curva, do hash e do BIP32 é escrita
no próprio crate, então precisa de auditoria independente; e um binário
compilado não é auditável no editor. Os testes diferenciais contra
`libsecp256k1`/`bitcoin` e os vetores oficiais são o portão, não uma prova de
ausência de bugs.

## Escopo

Entra:

- geração de chave a partir de 256 bits de entropia (dado físico com 256
  lançamentos e SHA-256, moeda com 256 lançamentos ou `getrandom(2)` do
  kernel), com as dez listas oficiais do BIP39;
- derivação das mesmas quatro contas do Monitor (`m/86'/0'/0'`, `m/84'/0'/0'`,
  `m/49'/0'/0'`, `m/44'/0'/0'`);
- importação das 24 palavras do BIP39, com a lista deduzida e a passphrase
  opcional, como na tela “chave” do Monitor;
- revisão e assinatura de **PSBT v0** montado pelo Monitor (o Monitor continua
  sendo quem monta e transmite), com o seletor de arquivo no Cofre BTC e o assinado
  gravado ao lado do original;
- **somente rede principal (mainnet)**. PSBT de testnet/regtest não é
  suportado; os endereços mostrados na revisão são sempre mainnet.

Não entra (depende de decisão explícita e de harness novo):

- testnet/regtest;
- PSBT v2, SIGHASH diferente de `SIGHASH_DEFAULT` no Taproot, script path;
- montar transação, escolher moeda, estimar taxa, falar com Electrum — nada de
  rede no assinador, em nenhuma fase;
- carteira de longa duração: o Cofre BTC é uma sessão.

## Política de dependências

Regra: **o binário não leva código de terceiro**. `[dependencies]` está vazio:
tudo o que o assinador precisa está em `src/nucleo` (primitivas, curva, BIP39,
BIP32, endereços, transação, sighash, PSBT, segredo em memória) e em
`src/term.rs` (modo bruto, eventos e ANSI, falando com `termios` por
`extern "C"`).

| Peça | De onde vem | Como é conferido |
| --- | --- | --- |
| SHA-256/512, RIPEMD-160, HMAC, PBKDF2 | `src/nucleo/hash.rs`, escrito aqui | FIPS 180-4, RFC 4231, BIP39 oficial, diferencial contra `bitcoin_hashes` |
| NFKD | `src/nucleo/nfkd.rs` + tabela gerada do UCD | o `NormalizationTest.txt` oficial (19 mil linhas) |
| base58, bech32/bech32m, base64, hex | `src/nucleo/`, escrito aqui | vetores de BIP173/BIP350 e diferencial contra os crates |
| secp256k1, ECDSA RFC 6979, Schnorr BIP340 | `src/nucleo/secp/`, escrito aqui | **vetores oficiais do BIP340** e diferencial byte a byte contra o `libsecp256k1` |
| BIP39, BIP32, endereços | `src/nucleo/`, escrito aqui | vetores oficiais dos BIPs 32/39/49/84/86 e confronto com o Monitor |
| Transação e sighash (legado, BIP143, BIP341) | `src/nucleo/tx.rs`, `sighash.rs` | vetores oficiais do BIP341 e diferencial contra o `bitcoin` |
| PSBT v0 | `src/nucleo/psbt.rs` | paridade byte a byte com os vetores versionados e as 13 recusas |
| Terminal | `src/term.rs` | testes do decodificador (teclado, mouse, colagem) e do renderizador ANSI |
| QR Code (modo byte, nível L, versões 1–10) | `src/qr.rs`, escrito aqui | matriz conferida contra implementação externa da ISO/IEC 18004 e reconstruída célula a célula a partir da tela |
| Segredo em memória | `src/nucleo/segredo.rs` | escrita volátil e barreira de compilação |

As bibliotecas de referência (`bitcoin`, `bip39`) ficam em `[dev-dependencies]`:
são os juízes dos testes e **não entram no binário**. O CI cobra o invariante:

```sh
cargo tree -e normal --prefix none | wc -l   # tem de ser 1
cargo build --release --offline              # sem registry, sem rede (cache do Cargo preenchido)
```

`tests/nucleo_sem_dependencias.rs` confere o mesmo no código: nenhum `use` nem
caminho qualificado de crate externo dentro de `src/nucleo` e `src/term.rs`.

Versões de *dev* são **exatas** (`=`) e o `Cargo.lock` está commitado; o build
de release usa `cargo --locked --offline`.

## Auditoria confrontada com implementações externas

O núcleo não é conferido apenas contra testes escritos no próprio projeto:
cada peça é confrontada com uma referência externa, e o valor esperado não é
calculado pelo nosso código.

| Peça | Referência externa | Onde |
| --- | --- | --- |
| SHA-256/512, RIPEMD-160, HMAC, PBKDF2 | `bitcoin_hashes` (crate de terceiro) e vetores FIPS/RFC | `tests/hash_vectors.rs` |
| NFKD | `NormalizationTest.txt` oficial do Unicode | `tests/nfkd_conformance.rs` |
| BIP39/BIP32/endereços | crates `bip39` e `bitcoin` (rust-bitcoin/libsecp256k1) e vetores oficiais dos BIPs | `tests/bip39_bip32_endereco.rs`, `tests/vetores.rs` |
| secp256k1, ECDSA RFC 6979, Schnorr BIP340 | `libsecp256k1` (C do Bitcoin Core, via crate `secp256k1`) e vetores oficiais BIP340 | `tests/secp_diferencial.rs` |
| ECDSA/Schnorr/Taproot/BIP32/endereços/sighash/PSBT | `@noble/curves`, `@scure/bip32` e `bitcoinjs-lib` no oráculo versionado `tests/data/oracle-core.json` | `tests/oracle_externo.rs` |
| Transação, sighash e PSBT | crate `bitcoin`/`bitcoin_hashes` e vetores oficiais BIP143/BIP341 | `tests/sighash_diferencial.rs`, `tests/psbt_diferencial.rs` |
| PSBT assinado | vetores versionados e, quando o Core está instalado, `bitcoind` em regtest | `tests/psbt.rs`, `tests/psbt_core_regtest.rs` |
| PSBT final | `verificar_final_ecdsa`/`verificar_final_schnorr` chamadas depois da finalização; txid final conferido quando o scriptSig não muda o txid | `src/nucleo/psbt.rs`, `src/psbt.rs` |

O teste `tests/oracle_externo.rs` foi o que revelou um erro real de borda no
RFC 6979: o nonce usava o digest cru em vez de `bits2octets(h1)` (reduzido
módulo `n`), então um digest `>= n` gerava uma assinatura diferente do
libsecp256k1/noble. Foi corrigido e está coberto pelo oráculo.

O que isso **não** substitui: o harness de teste e a integração são escritos no
projeto; um erro de integração ou uma omissão nos casos só aparece em revisão
humana independente. Para uma auditoria de terceiro, o material verificável é
o `Cargo.lock`, os vetores versionados, o oráculo externo e o hash do build
reprodutível. O script `scripts/check-core-concordance.mjs` do repositório
raiz pertence ao Monitor BTC (compara o núcleo JavaScript contra o Core) e não
depende do Cofre BTC; o Cofre BTC tem o próprio harness em Rust.

### Confronto funcional com a `libsecp256k1`

A referência dos testes é o C vendorizado em `secp256k1-sys 0.14.1`
(`libsecp256k1 0.8.0`, via `secp256k1 0.33.1`); o `bitcoin` continua na série
`0.32.103`, que traz a `secp256k1 0.29.100` apenas para os tipos de BIP32 e
endereço do próprio crate. Para cada peça que o Cofre BTC usa e que a
`libsecp256k1` também oferece, a decisão foi:

| Nossa peça | Referência (`libsecp256k1`) | Decisão |
| --- | --- | --- |
| `Fp` (corpo) e `Fn` (escalares) — Montgomery, soma/sub/mul/negação/`de_bytes`/`de_bytes_reduzindo` | `fe_*`, `scalar_*` | Mantida a aritmética Montgomery (diferencial contra a referência passa). Portados: máscara volátil, `de_bytes_reduzindo` sem ramo, `cmov`/`negar_condicional` e limpeza dos temporários. `safegcd` é só desempenho; ficou a exponenciação de expoente público. |
| Inversão (`Fp::inverter`/`Fn::inverter`) | `fe_inv`/`scalar_inverse` (`safegcd`) | Mantida a exponenciação (expoente público, mais simples). No ECDSA a inversão do nonce já confirmado não nulo usa `inverter_nao_zero`, sem ramo extra. |
| `Ponto` — `somar`, `dobrar`, `multiplicar`, `multiplicar_gerador`, `afim`, SEC1/x-only | `gej_*`, `ge_*`, `ecmult`, `ecmult_gen` | Mantida a janela fixa de 4 bits com seleção por máscara (sem ramo dependente de segredo). Portados `Ponto::zerar` e limpeza da tabela/acumulador. Tabela pré-computada grande e *blinding* opcional não foram portados (desempenho/DPA físico; continuam possíveis). |
| ECDSA RFC 6979 e DER | `ecdsa_sign_inner`, `ecdsa_sig_sign`, `nonce_function_rfc6979`, `ecdsa_verify` | Paridade byte a byte nos testes. Mantidos RFC 6979 e low-s; portada a limpeza do ponto R; o `Drbg` já zerava `k`/`v` no `Drop`. |
| Schnorr BIP 340 | `nonce_function_bip340`, `schnorrsig_sign_internal`, `schnorrsig_verify` | Portados: `cmov` para nonce zero, `memczero` da saída inválida, negação condicional sem ramo e zerização de `d`/`t`/`k`/etc. Corrigida a verificação para `r < p` (corpo) e `s < n` (escalar), como `fe_set_b32_limit`/`scalar_set_b32`. Mantida a autoverificação pós-assinatura (a libsecp não faz dentro de `sign`). |
| Ajuste de chave x-only/BIP341 | `keypair_xonly_tweak_add`, `xonly_pubkey_tweak_add` | Paridade com a referência nos vetores e no teste diferencial; sem alteração de lógica. |
| SHA-256/HMAC/RFC 6979 e BIP 340 tagged hash | `hash_impl.h` (`sha256`, `hmac_sha256`, `rfc6979_hmac_sha256`) | Mantidos os nossos (vetores/diferencial batem; já limpam buffers). *Midstates* pré-computados não portados (desempenho). |
| Limpeza de segredo | `scalar_clear`, `fe_clear`, `gej_clear`, `memclear_explicit`, `sha256_clear` | Portado o padrão onde o segredo passa: escalares, pontos, `ChaveDeEntrada` (`Drop`), `aux` e temporários de BIP32; limpeza volátil. Continua melhor esforço, como na própria libsecp. |
| Módulos não usados | `ecdh`, `musig`, `ellswift`, `recovery`, `silentpayments`, `scratch` | Fora do escopo do Cofre BTC; não portados. |

Evidência: `tests/secp_diferencial.rs` (somas, dobras, negação e
multiplicação de pontos; bordas de `Fn`/`Fp`; e verificação BIP340 em bordas
de `r`/`s`), `tests/psbt_diferencial.rs`, `tests/oracle_externo.rs`,
`tests/psbt.rs` e `tests/hash_vectors.rs`.

## Contrato de verificação (critério de pronto, não sugestão)

O Cofre BTC só é publicável quando passar, no mesmo commit:

1. ✅ `cargo test --locked` — os mesmos vetores dos BIPs 39/49/84/86 contra o
   binário: conta, endereço de recebimento, troco, `internal_key`,
   `output_key` e `scriptPubKey`, além da comparação das quatro contas contra
   o crate de referência;
2. ✅ `tests/psbt_core_regtest.rs` deriva os endereços das quatro contas pelo
   Bitcoin Core (`deriveaddresses`) e confere os scripts; executado contra o
   Core 32.1 em regtest;
3. ✅ paridade com os vetores versionados: `tests/psbt.rs` compara análise e
   assinatura byte a byte (com o `aux` do Schnorr fixo, zeros),
   `tests/vetores.rs` confere os vetores oficiais contra o crate de referência
   e `tests/oracle_externo.rs` confronta o núcleo com o oráculo de terceiro
   `tests/data/oracle-core.json` (noble/curves, scure/bip32, bitcoinjs-lib);
4. ✅ assinatura cruzada em regtest: o harness `tests/psbt_core_regtest.rs`
   assina PSBTs das quatro contas e exige `sendrawtransaction` aceito pelo
   Core; executado contra o Core 32.1;
5. 🔶 build reprodutível: `tools/verificar-build-repro.sh` constrói o mesmo
   commit em dois caminhos diferentes e compara o binário byte a byte;
   `tools/build-repro.sh` gera `cofre-btc.sha256` e, com
   `ALVO=x86_64-unknown-linux-musl`, o binário estático publicado. O workflow
   `.github/workflows/release-cofre-btc.yml` publica o binário, o pacote de
   fontes e o `SHA256SUMS` a cada tag `vXXXXXXXXXX`.

A auditoria independente continua pendente. Sem ela, o binário não deve ser
usado com fundos reais.

## Modelo de ameaças (resumo)

Máquina isolada, terminal aberto só para a operação, sem rede:

- o Cofre BTC roda como processo de usuário num SO de uso geral: keylogger, rootkit
  e swap veem o segredo; core dump e ptrace são desligados por
  `endurecer_processo()` (`PR_SET_DUMPABLE=0`, `RLIMIT_CORE=0`). Cada
  `Segredo` mora num `Box` estável e tenta `mlock(2)` no seu buffer, com
  `RLIMIT_MEMLOCK` elevado até o teto permitido; `mlockall` não é usado de
  propósito (travar toda a memória faria uma alocação grande do Cofre BTC falhar).
  `mlock` é melhor esforço: `String`/`Vec` que crescem podem realocar e sair
  da página travada, e se o limite do sistema negar a trava o segredo
  continua existindo sem a garantia contra swap; a mitigação principal segue
  sendo Tails sem swap + máquina dedicada;
- as cópias de renderização da frase/passphrase/chaves (`Span`, `Cell`,
  `Buffer` e a string de diff) são zeradas ao cair; a tela física e o
  histórico do terminal, não;
- binário compilado não é auditável no editor. Mitigação: build reprodutível e
  hash publicado; sem isso, o binário é uma caixa-preta;
- terminal é superfície: sequência de escape, colagem, histórico de shell. O
  PSBT entra pelo seletor de arquivo do Cofre BTC, nunca por argumento de linha de
  comando; a frase entra digitada ou colada no formulário, e não fica no
  histórico do shell;
- o Cofre BTC lê o PSBT e grava o assinado (público) na pasta do original; a frase e
  a passphrase nunca são gravadas. A frase importada aparece na tela enquanto é
  digitada.

## Fases

1. ~~**Esqueleto**~~: diretório, plano, `Cargo.toml`, `main.rs` que só dizia que
   não estava pronto.
2. ✅ **Núcleo**: entropia → BIP39 → BIP32 → as quatro contas; critérios 1 e
   3 verdes (`cargo test --locked`, com os vetores oficiais e o diferencial
   contra `bitcoin`/`bip39`). Hoje o núcleo é escrito no crate; o
   `bitcoin`/`libsecp256k1` ficou só como juiz dos testes.
   ✅ **Casca da interface** (antecipada): abertura em Gerar/Restaurar e menu
   clicável com as telas Chave, QRCode e Assinar sobre o núcleo. O desenho é conferido
   no buffer (`tests/telas.rs`), inclusive a posição de cada botão clicável.
3. ✅ **Leitura de PSBT v0 e revisão**: entradas com valor e endereço,
   saídas/destino, troco/endereço, taxa, locktime, sequência e as recusas do
   `analyzePsbt`, com `tests/psbt.rs` comparando com os vetores versionados.
4. ✅ **Assinatura**: ECDSA RFC 6979 e BIP 340 com `aux` novo por entrada,
   finalização, txid/vsize reais e o arquivo `assinado-` gravado ao lado do
   original; paridade byte a byte com os vetores versionados. O harness de
   assinatura cruzada no Core (`tests/psbt_core_regtest.rs`) foi executado e
   passou contra o Core 32.1, fechando o critério 4.
5. 🔶 **Cofre BTC e release**: interface exclusiva de terminal (TUI), sem CLI; build reprodutível em
   `tools/verificar-build-repro.sh`; release automatizado pelo workflow
   `.github/workflows/release-cofre-btc.yml`; falta a auditoria independente.

Cada fase é um commit que deixa o repositório consistente: `npm test` verde e
nenhum artefato pela metade.
