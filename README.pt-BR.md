<p align="left"><sub><b>PT</b> · <a href="README.md">EN</a></sub></p>

<p align="right"><a href="https://raelales.com/apoiar" title="Apoie Rael Ales e seus projetos"><img src=".github/assets/support-pt.svg" alt="Apoie-me — ajude a manter o Monitor BTC atualizado"></a></p>

# Monitor BTC

<!-- Português (Brasil) · [English](README.md) -->

Carteira Bitcoin **watch-only** em Cloudflare Workers. O navegador lê a
**xpub** da conta (ou `zpub`/`ypub`), deriva os endereços e **scripthashes**
localmente e consulta históricos/transações pelo Worker, que só faz proxy do
**Electrum**. O navegador calcula saldo, histórico, UTXOs, PSBT, CPFP e RBF; o
Worker só transmite a transação assinada que volta do **Cofre BTC**, o
assinador offline.

Nada fica guardado: nem dados da carteira no navegador, nem banco de dados na
Cloudflare, e a xpub não é enviada ao Worker.

## O que é

- Uma carteira **watch-only**: nunca vê chave privada e não gasta sozinha.
- Uma **interface de página única** com três telas principais: carteira,
  histórico e sobre, além do seletor de idioma e da tela 404. A interface está
  traduzida em português, inglês, espanhol, francês, italiano, alemão,
  neerlandês, catalão e galego. O automático segue o navegador; a escolha
  manual vale só para a sessão.
- Um **montador de PSBT no navegador**: valor, destino e a taxa estimada ao
  vivo bastam para produzir um PSBT v0 sem assinatura, com troco, sem o
  servidor escolher moedas.
- Um **visualizador de histórico**: uma tabela com os endereços da carteira
  que participam de cada transação, agrupados por transação, do mempool para
  o bloco mais recente, com o começo do txid (link para o mempool.space),
  o endereço e o valor com sinal. Uma transação pendente pode ser substituída
  por RBF (envio próprio) ou acelerada por CPFP (envio próprio ou
  recebimento).
- Um **portão de transmissão**: o PSBT assinado é conferido contra a carteira
  antes de qualquer coisa ir para a rede. A publicação só acontece depois do
  clique explícito em **confirmar**.

Ele não é nó completo, não é carteira de custódia e não mantém vigilância
em segundo plano com a tela fechada.

## O que a tela mostra

1. **Saldo disponível** abaixo do campo da xpub, em BTC, com o horário da
   última atualização. Entram a saída confirmada ainda não gasta e o **troco
   de uma transação sua ainda no mempool**, porque esse troco pode ser gasto
   antes de confirmar. Pagamento de terceiro no mempool não entra até
   confirmar. A linha `pendente +…/-…` mostra o que está fora desse número.
2. **Um endereço de recebimento por tipo**, os quatro, inclusive os zerados:
   sempre o primeiro índice sem uso daquele ramo (`último usado + 1`), para o
   pagador escolher o formato. O rótulo é só o BIP (`bip86`, `bip84`,
   `bip49`, `bip44`), e cada endereço tem um botão de copiar.
3. **Histórico agrupado por transação**, do mais recente para o mais antigo,
   com uma linha por endereço da carteira no mesmo desenho dos endereços de
   receber: o começo do txid como rótulo da linha (link para o mempool.space),
   o endereço e o valor com sinal no lugar do botão de copiar. As linhas do
   mempool mostram `mempool` no lugar do txid (a palavra `pendente` fica no
   rótulo acessível), e um divisor de pontos as separa das confirmadas. Não há
   legenda de entrada, saída ou troco: o sinal e a cor do valor já mostram o
   que entrou e o que saiu, e a taxa fica só no resumo, porque não tem
   endereço. O sinal segue o fluxo da
   carteira: `+` no que entrou e `−` no que saiu. Acima da lista, o resumo
   mostra os endereços únicos usados e os totais de recebido, enviado e taxas.
   O valor de cada linha é o que passou por aquele endereço na transação,
   bruto: na entrada, a saída anterior inteira, taxa inclusive (a taxa aparece
   separada no resumo). O mesmo endereço pode aparecer duas vezes na mesma
   transação quando participa como entrada e como troco; cada papel vira uma
   linha, com o sinal correspondente. O resumo conta recebido e enviado pela
   direção da transação — uma transação que só move fundos dentro da carteira
   não entra nesses totais —, enquanto a lista mostra o fluxo de cada
   endereço, inclusive o troco; por isso o `+` do troco pode não aparecer no
   total de recebido. O total de taxas segue a mesma regra: soma só as
   transações que gastam algo desta carteira, então a taxa de um recebimento
   — a do pagador, apurada só depois de um CPFP — não infla o resumo. A lista
   é paginada, com o tamanho da página ajustado à
   área visível. A transação pendente elegível ganha uma única ação,
   **acelerar**. Por baixo, o sistema escolhe entre substituir a transação
   (RBF) e criar uma filha (CPFP); o RBF é preferido quando a original sinaliza
   BIP125 e, sem sinal, o CPFP é preferido quando disponível.
4. **Enviar BTC**: quantidade, destino e a taxa calculada ao vivo pela fonte
   principal (alvo de 2 blocos), reconsultada a cada 60 segundos. A tela não exibe o host da fonte. Não há escolha de taxa. A quantidade usa máscara de BTC: só
   dígitos, com o ponto entrando da direita para a esquerda. A nota abaixo do
   campo mostra o máximo enviável para aquele destino e aquela taxa. Um
   pedido válido monta o PSBT sozinho; abaixo do pó (0,00000546 BTC) ou acima
   do máximo, a nota explica o motivo.
5. **Transmitir**: importar o PSBT assinado não publica nada. O navegador
   confere que cada entrada é desta carteira, que os valores batem e que todas
   as entradas estão finalizadas. Só então aparecem o resumo e o botão
   **confirmar**. Apenas esse clique entrega a transação final ao proxy.

## Como funciona

### Scanner no navegador

- A **xpub** é lida e derivada só no navegador. O scanner percorre os quatro
  tipos e as duas cadeias (`/0` recebimento, `/1` troco), com a mesma regra de
  **50 endereços vazios por ramo** e próximo endereço `último usado + 1`.
- O navegador calcula os **scripthashes**, manda só eles ao proxy e recebe
  históricos e transações cruas. Com esses dados ele calcula saldo, histórico,
  UTXOs, taxa, troco, PSBT, CPFP e RBF localmente.
- O Worker não recebe a xpub nem a lista derivada de endereços/scripts/pubkeys;
  não mantém estado de carteira e não participa da escolha de moedas. As
  transações cruas que ele devolve contêm os scripts públicos das transações.

### Proxy do Electrum

`POST /api/proxy` aceita um lote de até 2 500 chamadas JSON-RPC do Electrum,
com uma lista fechada de métodos: `blockchain.scripthash.get_history`,
`blockchain.scripthash.get_mempool`, `blockchain.transaction.get`,
`blockchain.estimatefee`, `mempool.get_info`, `blockchain.relayfee` e
`blockchain.transaction.broadcast`. Os parâmetros
são validados (scripthash/txid de 64 hex, hex de transação com teto). Sem
sessão, o Worker abre a conexão, repassa as chamadas e fecha; com sessão, o
Durable Object reaproveita a conexão. Com mais de um servidor configurado, as
conexões são abertas em paralelo e fica a que responde primeiro. Não grava
nada.

O Electrum vê os scripthashes, txids, IP e horário. Acelerar um recebimento
pendente pede também o histórico do endereço que financiou o pagamento (um
por script gasto) e as transações anteriores dele: o mesmo conjunto que já
vinha, no hex da transação, e nada além. O Worker vê a mesma coisa
mais as transações cruas e a transação assinada no broadcast; as transações
cruas incluem os scripts públicos delas. Não há Esplora, banco, D1/KV/R2 nem
chave privada.

### Tempo real

O Durable Object `ProxyWatcher` segura a conexão Electrum reaproveitada pelo
proxy e guarda apenas o conjunto de **scripthashes** assinado pela tela. Quando o Electrum avisa uma mudança, ele envia
`{ "type": "scripthash", "scripthash": "..." }`; o navegador reconsulta o
histórico no proxy e recalcula tudo. Quando a última tela fecha, o objeto
descarta a conexão e as assinaturas depois de um curto período ocioso. Não há
xpub, endereços ou scanner no objeto.

### Taxa

`GET /api/fees` consulta todos os servidores configurados em paralelo e usa o
primeiro conjunto completo (estimativa, piso de relay e margem de substituição);
o JSON não mostra o host (só `sources`), com cache curto para não repetir a
corrida a cada minuto. A margem do RBF é
consultada, não fixada: `mempool.get_info` (protocolo 1.6) traz o
`incrementalrelayfee` do bitcoind; sem ele, `blockchain.relayfee` (1.4) traz o
piso de relay do servidor; sem os dois, o projeto usa o padrão de 100 sat/kvB.
A taxa final e o PSBT continuam sendo calculados no navegador. O Worker ainda é
uma fonte de dados e pode mentir.

### PSBT, CPFP e RBF

- O navegador escolhe UTXOs confirmados e o próprio troco pendente, calcula a
  vsize, a taxa, o troco e o pó, e escreve o PSBT v0.
- Toda entrada leva `witness_utxo`, origem BIP32 e a transação anterior inteira
  (`non_witness_utxo`); o Cofre exige a transação anterior, confere valor,
  script, destino e taxa e recusa a entrada sem ela.
- O envio sinaliza RBF (`sequence` 0xfffffffd). Para uma transação pendente
  com todas as entradas confirmadas e troco não gasto, o sistema pode escolher
  a **substituição**: a nova transação mantém as entradas e os destinos
  externos e tira a taxa extra do troco. Ela paga mais taxa absoluta e por
  vbyte que a original.
- O CPFP também é montado no navegador: ele soma pai e ancestrais pendentes,
  calcula a taxa do filho e manda o resto para o próximo troco. Vale para
  envio próprio e para **recebimento pendente**: a filha gasta uma saída sua
  do pai, então quem paga não precisa assinar nada.
- A taxa do pacote exige a taxa do pai. Num recebimento as entradas são do
  pagador, a taxa do resumo fica `null` e ela é apurada no clique, pelo valor
  das saídas gastas. Para isso o navegador pede ao proxy, uma única vez e só
  nesse clique, as transações anteriores que faltam — os txids que já
  aparecem nas entradas do pagador, o mesmo tipo de pedido que o envio faz
  para as próprias entradas. Se o servidor não entregar alguma, o CPFP é
  recusado em vez de estimar por cima. O hex fica só na memória da sessão,
  como todo o resto.
- Um pai pendente fora da carteira muda a conta: o minerador enxerga o pacote
  inteiro, não só pai+filha. A altura desse ancestral sai de um
  `scripthash.get_history` no script que a entrada dele gasta (o endereço de
  origem do pagador, que já vinha no hex da transação); se ele ainda estiver
  no mempool, entra no pacote com a taxa que já paga e o alvo é recalculado.
  Sem resposta sobre a altura, o CPFP recusa. A cadeia para em 24 transações
  pendentes contando o pai: o limite de ancestrais do mempool inclui a própria
  filha, então essas 24 já são os 24 ancestrais que ela pode ter, mais ela
  mesma no teto de 25. Esse teto de contagem e o de **tamanho** dos ancestrais
  (101 kvB) são padrões de nó (`limitancestorcount`, `limitancestorsize`), não
  constantes de protocolo: o pacote também para quando a soma das vsize
  pendentes passa do limite de tamanho, em vez de deixar o relay recusar com
  uma mensagem técnica. Um pendente desta carteira que desça
  para entrada de terceiro também mantém o aviso de pedido extra: o aviso
  acompanha os pedidos que o clique ainda vai fazer (`external_inputs`), e não
  a taxa do pai já conhecida (`parent_fee_known`). `parent_fee_known` fica no
  payload como campo de API, documentado aqui e coberto pelos testes; a tela
  lê `external_inputs`.
- A tela mostra uma ação só, com o rótulo **acelerar**. O RBF é preferido
  quando a original sinaliza BIP125; sem sinal, o CPFP é preferido quando
  disponível, porque não depende de full RBF. Se o CPFP não couber, a substituição continua disponível com o
  aviso. Se o caminho escolhido for recusado, o outro caminho elegível é
  tentado sozinho e o PSBT dele baixa no mesmo clique; só quando os dois
  falham o motivo ocupa o lugar do botão. Recusa transitória (taxa ou rede) devolve o
  botão sozinha. Não há recado de sucesso — o PSBT apenas baixa. Transação
  antiga sem sinal só é substituível em nós com full RBF; por isso, sem sinal,
  a tela já prefere o CPFP quando ele cabe.
- O arquivo assinado volta para a tela; a conferência de entradas, valores,
  finalização e taxa é feita localmente. Só então o hex final é enviado ao
  proxy para `blockchain.transaction.broadcast`.
- Uma xpub importada é uma conta, e cada tipo de linha deriva os próprios
  endereços dessa mesma conta. O Cofre assina a entrada cuja chave e script
  coincidem com a derivação mesmo quando o formato do endereço difere da
  versão da xpub: é um endereço da conta, não só do tipo nativo dela. Os
  tipos compartilham a chave de cada índice, então gastar uma saída
  p2pkh/p2wpkh de um índice revela a mesma chave pública usada como chave
  interna Taproot daquele índice, o que liga os endereços. Não há risco de
  roubo, só perda de privacidade; o BIP341 recomenda não reutilizar chaves
  em saídas Taproot.

## O Cofre BTC

O Cofre é um arquivo HTML único, `public/cofre-btc.html`, servido como
download em `/cofre-btc` (ou `/cofre-btc.html`). Ele funciona offline, no
navegador, sem servidor. A tela **gerar** registra 256 bits de entropia pelo
método que você escolher; os dois botões registram `1` e `0` diretamente, e rolar um
dado é só uma sugestão (1–3 = `0`, 4–6 = `1`). Os bits viram uma frase de 24
palavras e derivam as quatro contas. Ao completar os 256 bits, o Cofre pede o
idioma da frase e traz as dez listas oficiais do BIP39 (inglês, japonês,
coreano, espanhol, chinês simplificado e tradicional, francês, italiano,
tcheco e português); a lista escolhida é a que codifica a entropia na frase e
define a seed. A frase japonesa sai com espaço ASCII, que é o que o Cofre
espera ao reimportar as 24 palavras uma por campo; outras carteiras podem
exibir o espaço ideográfico (U+3000), que dá a mesma seed.
A tela **chave** também aceita as 24 palavras digitadas à mão e deduz a
lista pelas próprias palavras, sem seletor de idioma, para restaurar uma
frase de qualquer uma das dez listas: cada campo só guarda o que ainda pode
virar palavra de uma lista compatível com a frase já preenchida, e a lista de
sugestões mostra todas as palavras que casam com o prefixo, sem teto, com
rolagem quando não cabe. Enquanto as palavras couberem em mais de uma das dez
listas, todas continuam valendo; é a checagem do BIP39 que decide a lista
quando a frase fecha. Enquanto o campo está em edição, a palavra é só prefixo
e não escolhe a lista; ela passa a contar quando a posição é encerrada
(Enter, Tab ou saída do campo), que é quando a sugestão e a derivação usam a
lista da frase. Uma frase com palavras que não pertencem todas à mesma lista
não fecha a checagem e não gera chave.
Ao importar um
PSBT, ele confere a conta, a derivação, a chave pública, o script, as saídas e
a taxa antes de assinar. Ele recusa o arquivo na importação quando há mais
de um destino externo, uma saída própria sem origem BIP32 (o troco não pode
ser identificado) ou uma saída com script não padronizado — inclusive
quando o PSBT já vem assinado. Sem esses problemas, um PSBT já assinado é só
exibido. A chave privada nunca passa pelo Monitor. Ele
exige a transação anterior (`non_witness_utxo`) em todas as entradas; um
PSBT externo que traga só
`witness_utxo` é recusado de propósito. Isso ancora o valor ao txid, mas não
prova que o outpoint existe on-chain. A taxa é calculada a partir dos valores
do próprio PSBT (entradas menos saídas); taxa zero recusa o arquivo na
importação, e taxa fora da faixa de 0,1 a 500 sat/vB é aceita com a marca na
legenda da linha “taxa” do resumo. O Cofre não compara com o `estimatefee`
nem com uma fonte independente.

`signPsbt(bytes, hd, auxRand)` aceita 32 bytes fixos ou uma função geradora
que devolve 32 bytes novos por entrada Taproot; sem `auxRand`, valem 32 bytes
zerados, e qualquer outro valor é recusado. Com a função, assinar o mesmo
PSBT Taproot duas vezes gera assinaturas diferentes, todas válidas, enquanto
o txid de uma transação só-keypath não muda; entradas ECDSA continuam
determinísticas. A mesma regra é aplicada dentro de `bip340Sign`, exportado
pelo núcleo.

**Modelo de ameaça.** O Cofre não é uma carteira de hardware: o uso previsto é
uma máquina isolada ou de confiança, com a aba aberta só durante a operação.
A aritmética da secp256k1 é escrita sem ramo dependente de valor — a
multiplicação escalar tem 66 janelas fixas de 4 bits (264 dobras e 66 somas)
com a janela entrando só por seleção aritmética sobre uma tabela precomputada,
a adição é a mesma em todos os casos (as exceções saem de uma seleção
aritmética) e a inversão modular usa expoente público, não o Euclides
estendido —, mas o runtime não promete tempo constante: `BigInt` gasta tempo
dependente do valor dentro da engine, o JIT pode reescrever laços e o coletor
de lixo pode pausar. A análise de um PSBT deriva chaves da chave pública da
conta (`ckdPub`); a chave privada só é aberta ao assinar, no caminho exato da
entrada, e é conferida contra a chave pública que a análise já validou contra
o script. O apagamento é o possível em JavaScript: o Cofre zera os buffers que
controla e corta as referências, sem prometer sobrescrever tudo.

Antes de abrir, confira o hash publicado: sha256 do arquivo publicado é
`7478d66d99f2795e853d960f5f198ca6446d92ebbdbd0cc0a2fd20dbfb1dc17e` — rode
`sha256sum cofre-btc.html` no arquivo baixado; o asset do release tem sempre
esse nome fixo. A tela “sobre” do Cofre
pede a mesma conferência. Qualquer edição no Cofre exige atualizar este
valor; o `npm test` acusa hash vencido.

A tela “chave” tem um campo opcional **passphrase**: ele entra no PBKDF2
do BIP39 depois das 24 palavras, não muda a frase e muda a seed, as contas e
os endereços. Editar ou apagar o campo refaz a derivação; vazio, vale a
passphrase vazia. Quem perder a passphrase perde a carteira que ela
define.

## Requisitos

- Node.js **22 ou mais novo** e npm.
- Uma conta Cloudflare para o Worker, os assets e o Durable Object.
- Acesso a servidores Electrum por TLS. A lista padrão é
  `electrum.jhoenicke.de:50002`, `e.keff.org:50002`, `fulcrum.grey.pw:51002`
  e `electrum.diynodes.com:50022`. A conexão é aberta em paralelo com todos e
  fica a que responder primeiro.
- Um navegador moderno para a interface e o Cofre. O Cofre funciona offline.

## Desenvolvimento

```bash
npm install
npm run dev             # build + wrangler dev, com a configuração real do Electrum
npm test                # test/*.test.mjs, sem rede
npm run build           # minifica em public/dist e atualiza o SRI do index.html
npm run check:assets    # confere dist e SRI sem gravar (precisa de esbuild)
npm run test:build      # roda test/build (é o único teste que precisa de esbuild)
npm run oracle:vetores  # regrava test/vectors do oráculo (só quando acrescentar caso)
npm run icons           # gera os ícones da PWA a partir do icon.svg (precisa do Chromium)
npm run sync:cofre-css  # reinjeta o estilo embutido no Cofre (mantenedor)
npm run sync:browser-core # gera a derivação local usada pela tela
```

O `sync:cofre-css` lê por padrão o `estilo.css` da skill ascii-ui; passe um
caminho para usar outro arquivo. Ele regrava só o bloco marcado e o hash em
`public/cofre-btc.html`, e o `npm test` acusa a cópia fora de sincronia.
O `sync:browser-core` gera `public/wallet-local.js` a partir dos módulos de
`src/` usados por `scripts/sync-browser-core.mjs`; depois de rodar, rode
`npm run build` para regerar `public/dist` e o SRI. O `npm run test:build`
acusa bundle ou hash vencido.

O `npm test` não instala nem importa pacote: `test/no-third-party.test.mjs`
percorre os imports a partir dos testes e falha se algum arquivo alcançável
passar a depender de npm (inclusive import de efeito colateral, `require(...)`
e `createRequire(...)`). O único teste que precisa de esbuild é
`test/build/assets-build.test.mjs`, fora do glob do `npm test`. O oráculo de
testes vive em `scripts/gen-oracle-vectors.mjs`: ele importa
`@noble/curves`, `@scure/bip32` e `bitcoinjs-lib`, roda à mão e só grava
`test/vectors/oracle-core.json`; o `test/core-oracle.test.mjs` confere o
núcleo do `src/` e o embutido no Cofre contra esse JSON sem importar nada.

Os vetores oficiais ficam separados: `test/vectors/official-bip.json` guarda
valores transcritos à mão dos BIPs (BIP39, BIP49, BIP84, BIP86) e
`test/official-bip.test.mjs` roda as duas cópias do núcleo contra eles sem
oráculo de terceiro no meio — é a especificação contra o código. O que nenhum
BIP publica (conta BIP44, índice `i`, ramo de troco) é conferido pelo Bitcoin
Core: `npm run check:core` sobe um `bitcoind` em regtest sem rede, pede os
endereços por `deriveaddresses` e compara byte a byte. Ele não roda no
`npm test` porque o Core é binário externo.

O assinador em terminal (`tui-cli/`) tem o mesmo tratamento: `cargo test
--locked` roda os vetores oficiais e os diferenciais contra os crates de
referência no núcleo em Rust; não entra no `npm test`. O binário é
exclusivamente TUI (sem subcomandos nem argumentos de linha de comando), já lê
e assina PSBT v0 (revisão e assinatura com paridade byte a byte contra o Cofre
em `tests/psbt.rs`), e tem um harness de assinatura cruzada no Bitcoin Core em
regtest (`tui-cli/tests/psbt_core_regtest.rs`) que roda quando
`bitcoind`/`bitcoin-cli` estão no PATH (foi pulado na máquina sem o Core).

Para uma interface totalmente offline, com Electrum falso e cenário fixo:

```bash
node test/dev-server.mjs
# http://127.0.0.1:8787/
```

O cenário usa uma carteira de teste bip44 e imprime no terminal a xpub e a
frase de 24 palavras. A frase serve para assinar os PSBTs no Cofre BTC; é só
teste, nunca use para fundos reais. O cenário cobre as ações do histórico:
RBF, CPFP e nenhuma ação, além de uma filha com entrada ainda pendente e uma
transação com troco já gasto. O Electrum falso aceita broadcast, remove a
transação substituída, atualiza o mempool e notifica os scripthashes. Há
pendentes específicas para testar “taxa já coberta”, “troco insuficiente” e os
dois sentidos do fallback.

Rotas só de desenvolvimento:

- `GET /api/dev/state` — xpub, pendentes, broadcasts e erro.
- `POST /api/dev/broadcast-error` com `{"error":"txn-mempool-conflict"}` —
  força a próxima recusa; use `{"error":""}` para voltar a aceitar.
- `POST /api/dev/confirm` com `{"txid":"..."}` — confirma uma pendente e
  atualiza o histórico.

O opcional `test/cdp-ui.mjs` aciona um Chromium headless (espera o Chromium
instalado e o servidor de desenvolvimento rodando) e grava um screenshot em
`/tmp/cloud-ui.png`.

### Assets e performance

`npm run build` minifica `public/app.js`, `public/wallet-local.js`,
`public/style.css` e `public/fontes.css` em `public/dist/`, extrai as três
faces de `fontes.css` para `public/fontes/*.woff2` e reescreve o SRI
de `public/index.html`. A página publicada aponta só para os bundles de
`dist` e para as faces extraídas; os arquivos-fonte em `public/` continuam
versionados.

O CSS de `@font-face` é ligado no `<head>` antes da folha de estilo, como no
sistema ASCII UI. O `font-display: block` mantém o texto oculto só enquanto o
woff2 carrega, em vez de pintar a monoespaçada do sistema e trocar o tamanho
aparente depois; a face regular é pré-carregada, então ela viaja junto da
folha de estilo, não depois. O `fontes.css` de origem mantém os data URIs (o
Cofre standalone copia esse texto), mas o CSS publicado só aponta para
`/fontes/`. As réguas da moldura já chegam desenhadas no `index.html`,
então o maior texto entra na primeira pintura e não depois do
`app.min.js`; o `fillFrames()` reescreve o mesmo conteúdo no arranque.
Mantenha a minificação e o Rocket Loader da Cloudflare desligados: o SRI é
calculado sobre os bytes de `dist`.

## Publicação

```bash
npx wrangler login
npm run deploy
```

O `npm run deploy` roda `npm run build` antes do `wrangler deploy`.

A raiz do repositório é o projeto do Worker: `wrangler.jsonc`, `src/`,
`public/`, `test/`. Não há banco nem schema. A entrada de produção é
`src/worker-proxy.js`; o `wrangler.jsonc` declara a classe `WalletWatcher`
(implementada por `ProxyWatcher`) na migration `v1`.

Para o **Workers Builds**, deixe o diretório raiz vazio (a raiz do
repositório), use `npm ci && npm run build` como build e `npx wrangler deploy`
como deploy (ou `npm run deploy`, que já roda o build).
O `routes` declara o domínio personalizado do projeto, e
`workers_dev` e `preview_urls` estão desligados, então o Worker responde só
nesse domínio. A observabilidade fica desligada para não guardar logs de
invocação na Cloudflare.

### Configuração

| Variável | Padrão | Efeito |
| --- | --- | --- |
| `ELECTRUM_SERVERS` | `electrum.jhoenicke.de:50002:tls, e.keff.org:50002:tls, fulcrum.grey.pw:51002:tls, electrum.diynodes.com:50022:tls` | Lista `host:porta[:tls\|:tcp]`. Todos são tentados em paralelo e o primeiro a completar a versão vence (menor tempo de ida e volta). `off` desliga o Electrum e a API responde 503. |
| `ELECTRUM_TIMEOUT_MS` | `8000` | Timeout por pedido, em milissegundos. Valor inválido ou não positivo responde 503. |

O binding `WATCH` aponta para `WalletWatcher` (o `ProxyWatcher` exportado com
esse nome); a migration `v1` declara a classe como Durable Object com backend
SQLite, o único disponível no plano free. O objeto não chama `storage`; guarda
só scripthashes em memória.

## API

As rotas respondem JSON. Erros usam `{ "error": "..." }`; os status comuns são
400 (requisição inválida), 404/405 (rota ou método desconhecido), 429 (limite de
pedidos), 500 (falha inesperada), 502 (falha do Electrum) e 503 (serviço
desligado ou mal configurado).

| Rota | Função |
| --- | --- |
| `POST /api/proxy` | Lote JSON-RPC permitido do Electrum (scripthash/txid/taxa/broadcast). |
| `GET /api/fees` | Estimativa da fonte principal, com níveis e cache curto. |
| `POST /api/session` | Cria o id do proxy/notificações (Durable Object). |
| `GET /api/events?session=…` | WebSocket que devolve só scripthashes alterados. |
| `GET /api/health` | Configuração efetiva e flags do proxy. |

### `POST /api/proxy`

```json
{ "items": [
  { "method": "blockchain.scripthash.get_history", "params": ["<64 hex>"] },
  { "method": "blockchain.transaction.get", "params": ["<txid>"] }
] }
```

Também aceita um item só, sem `items`. O campo opcional `session` manda o lote
pelo Durable Object que segura a conexão reaproveitada. O lote aceita no máximo
2 500 itens. A resposta é `{ "results": [...], "errors": [null|"..."] }`, na
ordem pedida. Métodos
permitidos: `blockchain.scripthash.get_history`,
`blockchain.scripthash.get_mempool`, `blockchain.transaction.get`,
`blockchain.estimatefee`, `mempool.get_info`, `blockchain.relayfee` e
`blockchain.transaction.broadcast`. Broadcast vai
sozinho no lote e exige hex válido com teto de tamanho.

O proxy não aceita xpub, endereços, scripts, pubkeys nem rotas de carteira.

### `GET /api/fees`

Devolve `levels`, `targets`, `sat_per_vb`, `sat_per_kvb`, `floored`,
`relay_min_kvb`, `incremental_relay_kvb`, `relay_source`, `unit`,
`sources[]` e `updated_at`. O caminho do Worker guarda
a resposta por 30 segundos; `?session=…` usa a conexão reaproveitada do Durable
Object. A tela usa `levels.next` e não mostra o host da fonte. Nível
indisponível volta como `null`; falha na consulta ao Electrum responde 502.

### `POST /api/session`

Devolve `{ "session": "<64 hex>" }`; é o id do Durable Object que segura a
conexão reaproveitada do proxy e as notificações. Não contém carteira.

### `GET /api/events?session=…`

Upgrade de WebSocket. O cliente envia
`{ "type": "subscribe", "scripthashes": ["<64 hex>", ...] }` com até 2 500
scripthashes; o objeto assina no Electrum e responde
`{ "type": "subscribed", "count": n }`. Cada mudança chega depois como
`{ "type": "scripthash", "scripthash": "..." }`, e uma falha como
`{ "type": "error", "error": "..." }`. Não há payload de carteira, xpub,
endereços ou valores.

### `GET /api/health`

Devolve `{ "ok": true, "service": "monitor-btc-proxy", "source": "electrum",
"storage": "nenhum", "realtime": true, "electrum": [...], "time": "..." }`.

## Segurança

- A xpub é watch-only. **Nunca cole uma `xprv`/`yprv`/`zprv`.** Um vazamento
  da xpub custa privacidade, não fundos.
- A xpub vive só na memória da aba. O Worker recebe **scripthashes**, txids,
  transações cruas e a transação assinada no broadcast; nunca a chave
  estendida nem a lista derivada. As transações cruas contêm scripts públicos.
  Não registra esses dados em log,
  não os coloca em URL e não tem banco.
- **O código da tela também vem do Worker.** Um Worker comprometido pode
  servir `index.html`/`app.js` alterados e capturar a xpub antes de qualquer
  derivação local; SRI e CSP não ajudam quando a própria página é trocada. A
  derivação local protege contra o servidor que recebe as requisições, não
  contra o servidor que controla o código entregue. Para essa garantia seria
  preciso um cliente baixado e verificado fora do Worker.
- O id da sessão é uma capacidade temporária do proxy/notificações: quem tiver
  o id enquanto a tela estiver aberta consegue consultar scripthashes/txids e
  assinar/ver notificações, não ler saldo, endereços ou PSBT. Ele é aleatório e
  deixa de existir quando a última tela fecha.
- O Monitor nunca vê chave privada. O PSBT sai sem assinatura e o Cofre BTC
  faz a conferência que vale antes de assinar.
- O PSBT de envio, o filho de CPFP e a substituição RBF são montados no navegador com as transações
  cruas; o Worker não escolhe moedas nem troco. O Worker ainda fornece as
  transações cruas e a estimativa, e pode omitir dados ou mentir; a soma local
  é conferida contra o saldo e o Cofre confere o PSBT antes de assinar.
- O resumo da transmissão é calculado no navegador: confere entradas da
  carteira, valores, destinos e taxa, mas quem valida as assinaturas é a rede.
  A conferência do Cofre antes de assinar é a que importa.
- Toda resposta leva HSTS, CSP, `X-Frame-Options`, `X-Content-Type-Options`,
  `Referrer-Policy`, `Permissions-Policy`, COOP, COEP e CORP. O
  `public/_headers` dos estáticos e o `SECURITY_HEADERS` de `src/config.js`
  mantêm esses nove valores iguais; um teste confere.
- A `Permissions-Policy` libera a câmera só para a própria origem
  (`camera=(self)`), por causa do leitor de QR da chave pública e do destino.
  A câmera abre apenas no clique no botão “qr” do campo, o quadro é reduzido e
  decodificado na própria página (`public/qr-local.js`, sem biblioteca de
  terceiro) e a transmissão termina quando a leitura acaba, o leitor é
  fechado, a tela muda, a aba fica oculta, a janela perde o foco ou passam 45
  segundos sem leitura. Nenhum quadro, texto lido ou imagem sai do aparelho.
- Os bundles `public/dist/app.min.js`, `wallet-local.min.js`, `qr-local.min.js`,
  `fontes.min.css` e `style.min.css` usam SRI em `public/index.html`. As faces
  em `/fontes/*.woff2` não levam SRI, porque quem as busca é o `@font-face`; o
  SRI cobre as folhas de estilo e os scripts. Rode `npm run build`
  após editar `app.js`, `qr-local.js`, `style.css` ou `fontes.css` (ou depois
  de rodar `sync:browser-core`); o `npm run test:build` acusa bundle ou hash
  vencido.
  Mantenha a minificação e o Rocket Loader da Cloudflare desligados pelo mesmo
  motivo.
- Cadeia de suprimentos: as páginas publicadas não carregam biblioteca de
  terceiro. O `index.html` só aponta para `/dist/*`, `/fontes/*` e os ícones do
  próprio host, com SRI; o Cofre é arquivo único e não tem subrecurso de rede
  em `<link>`/`<script>` (um teste confere as duas coisas). As versões em
  `devDependencies` são exatas, o `package-lock.json` tem `integrity` de todos
  os pacotes e o CI instala com `npm ci --ignore-scripts`. O `npm test` não
  importa pacote, então o job de release do Cofre roda sem executar código de
  terceiro — ele nem usa npm: confere o sha256 do arquivo do commit contra o
  dos READMEs em shell puro e publica.

## Testes

```bash
npm test
```

A suíte roda sem rede, com servidor Electrum falso e o núcleo BTC do próprio
projeto. A produção é coberta por `proxy.test.mjs`, `proxy-watcher.test.mjs`,
`browser-core.test.mjs` e `hardening.test.mjs`.

| Arquivo | Cobre |
| --- | --- |
| `electrum.test.mjs` | Protocolo, pipelining, timeouts e erros. |
| `address-totals.test.mjs` | Confirmado, troco próprio pendente e pagamento de terceiro no mempool. |
| `coin-selection.test.mjs` | Regra de escolha em carteiras aleatórias. |
| `rbf.test.mjs` | Substituição com as mesmas entradas, taxa extra tirada do troco, fallback para CPFP, CPFP de recebimento pendente (com a cadeia pendente do pagador), substituição e CPFP em conta Taproot assinadas pelo núcleo embutido do Cofre e recusas. |
| `app-boost.test.mjs` | Preferência RBF/CPFP, ordem do fallback e recusas transitórias. |
| `cofre-ui.test.mjs` | Telas do Cofre, a dedução do idioma da frase, as nove colunas de i18n e o hash do CSS embutido. |
| `proxy.test.mjs` | Proxy: lote permitido, broadcast, taxas e ausência de rotas de carteira. |
| `proxy-watcher.test.mjs` | Durable Object novo: só scripthashes, sem carteira. |
| `browser-core.test.mjs` | `wallet-local.js` em dia e paridade de derivação/PSBT/CPFP com os módulos Node. |
| `core-oracle.test.mjs` | Núcleo do `src/` e núcleo embutido no Cofre contra `test/vectors/oracle-core.json` (BIP39, BIP32, ECDSA, BIP340, Taproot, endereços, transação, os três sighashes e PSBT). |
| `official-bip.test.mjs` | As duas cópias do núcleo contra os vetores publicados nos BIPs 39, 49, 84 e 86 (contas, endereços, internal/output key do Taproot), sem oráculo de terceiro no meio. |
| `no-third-party.test.mjs` | Nenhum import de npm no caminho do `npm test`, versões travadas e `integrity` no lockfile, oráculo só no gerador. |
| `sri-integrity.test.mjs` | SRI do `index.html` confere com os bytes de `public/`, nenhum `<link>`/`<script>` busca fora do host, a CSP do Cofre segue literal e nenhum script publicado executa código dinâmico. |
| `build/assets-build.test.mjs` | `public/dist` e o SRI do `index.html` em dia com as fontes. Precisa de esbuild; roda em `npm run test:build`. |
| `hardening.test.mjs` | Tetos do lote, freio de abuso, Origin do WebSocket e configuração do Electrum. |
| `security-headers.test.mjs` | Cabeçalhos iguais, CSP, SRI dos bundles e o hash do Cofre nos dois READMEs. |
| `http-surface.test.mjs` | Status 404 em caminho desconhecido e a superfície somente leitura dos estáticos. |
| `well-known-manifest.test.mjs` | Manifestos ARD/ai-catalog, `rel="ard"` e a rota `.well-known`. |
| `cofre-core.test.mjs` / `cofre-core-parity.test.mjs` | Núcleo embutido do Cofre e paridade com `src/btc-core.js`. |

## Estrutura

```text
.github/assets/          botões de apoio usados por este README
.github/workflows/       CI e publicação de releases do Cofre
public/
  app.js                 cliente do navegador (fonte do bundle)
  wallet-local.js        derivação, UTXOs e PSBT locais gerados para o navegador (fonte do bundle)
  apple-touch-icon.png   ícone da tela inicial do iOS
  cofre-btc.html         gerador de chave e assinador PSBT standalone e offline
  fontes.css             @font-face embutido (fonte do bundle)
  index.html             página publicada
  llms.txt               orientação para modelos de linguagem
  manifest.webmanifest   metadados da PWA instalável
  icon.svg               fonte do ícone (selo redondo de onde saem os PNGs)
  icon-*.png             ícones do app
  LICENCAS-FONTES.txt    licença da fonte (Liberation Mono)
  og-image.png           imagem de prévia do link
  robots.txt             regras para rastreadores (a API fica bloqueada)
  style.css              estilos da interface (fonte do bundle)
  _headers               cabeçalhos de segurança dos estáticos
  dist/
    app.min.js           app.js minificado (SRI)
    wallet-local.min.js  wallet-local.js minificado (SRI)
    style.min.css        style.css minificado (SRI)
    fontes.min.css       @font-face minificado (SRI, antes do estilo)
  fontes/
    ascii-mono-400.woff2         face regular (pré-carregada no index)
    ascii-mono-700.woff2         face negrito
    ascii-mono-400-italic.woff2  face itálico
  .well-known/
    ard.json             manifesto ARD (catálogo de agentes vazio)
    ai-catalog.json      nome anterior, mesmo manifesto
scripts/
  build-assets.mjs       minifica em public/dist, extrai as faces e atualiza o SRI do index.html
  build-icons.mjs        gera os ícones da PWA a partir do icon.svg
  sync-cofre-core.mjs    extrai o núcleo do Cofre para os testes de paridade
  sync-cofre-css.mjs     reinjeta o estilo da skill no Cofre
  sync-browser-core.mjs  gera public/wallet-local.js a partir do núcleo
src/
  btc-core.js            núcleo BTC (chaves, endereços, tx, PSBT, assinatura)
  derivation.js          CKDpub, parse da xpub e os quatro tipos de endereço
  electrum.js            cliente Electrum JSON-RPC sobre cloudflare:sockets
  address-totals.js      conta de UTXO por script
  psbt.js                escolha de entradas, taxa, troco e PSBT (fonte do bundle local)
  broadcast.js           conferência do PSBT assinado e transmissão
  wallet-sync.js         scanner local: derivação, margem, saldo, PSBT, CPFP e RBF
  worker-proxy.js        produção: proxy Electrum + sessão + fees + assets
  proxy-watcher.js       produção: Durable Object só de scripthashes
  proxy-rpc.js           validação e execução do lote do proxy (compartilhado)
  config.js              ambiente, cabeçalhos de segurança e helpers
test/
  *.test.mjs             testes automatizados
  fake-electrum.mjs      servidor Electrum falso com notificações
  tx-fixture.mjs         transações cruas montadas com o núcleo BTC
  dev-server.mjs         servidor offline da UI com cenário fixo
  cdp-ui.mjs             conferência opcional em Chromium headless
wrangler.jsonc
package.json
```

## Limites conhecidos

- **Varredura completa a cada abertura.** Sem armazenamento durável, cada
  sessão nova refaz a margem de 50 e baixa de novo as transações usadas.
  Enquanto a sessão está viva, as consultas e os avisos seguintes
  reaproveitam a memória.
- **CPU no navegador.** Abrir a tela deriva cerca de 400 endereços (8 ramos ×
  50) localmente e pesa na CPU da aba; o Worker só consulta os scripthashes.
  O Durable Object só fica acordado enquanto uma tela está aberta.
- **Limite da margem.** Endereços depois de 50 vazios seguidos ficam
  invisíveis; uma varredura interrompida mostra “busca incompleta” em vez de
  apresentar o saldo como final.
- **Mnemônica exibida em NFC.** O Cofre mostra a frase composta (NFC) e dobra a
  frase e a passphrase para NFKD na derivação da seed, como o BIP39 pede.
  Uma frase copiada para uma carteira que não normalize não gera a mesma seed.
- **As assinaturas cobrem os scripthashes usados e a cauda da margem**, não a
  carteira inteira. Um pagamento além da cauda só aparece numa nova varredura.
- **Sem vigilância 24/7.** Fechar a página encerra a sessão; não há
  monitoramento nem aviso com a tela fechada.
- **Troco reservado por PSBT baixado.** A prévia não baixada devolve o
  endereço; só o arquivo baixado mantém a reserva. Cada PSBT baixado pendente
  usa um endereço próprio até a margem da varredura (50 por padrão,
  configurável); esgotada a margem, o endereço do PSBT baixado mais antigo é
  reutilizado para não abrir um buraco maior. A reserva vive só na memória:
  depois de recarregar a página, um PSBT pendente e um novo podem repetir o
  endereço. Uma prévia ainda na tela ocupa uma dessas reservas; um PSBT
  baixado e abandonado mantém a reserva até a sessão terminar; no 51º, dois
  PSBTs pendentes podem compartilhar o mesmo endereço. Se a cauda de troco
  ainda não foi derivada, o endereço pode ficar indisponível. É um limite de
  privacidade, não de saldo.
- **O PSBT é um retrato.** Não há reserva de moeda. Se outra carteira gastar
  uma entrada antes da assinatura/transmissão, a rede recusa a transação e é
  preciso criar outro PSBT.
- **Polling de segurança.** A tela reconsulta o estado a cada 30 segundos, com
  ou sem WebSocket em funcionamento; cada reconsulta atualiza o histórico e
  estende a varredura se aparecer endereço usado novo.
  O tempo real acelera o aviso, mas não substitui essa reconsulta.
- **Estimador de taxa.** O `estimatefee` é histórico: pode ficar acima ou
  abaixo da fila atual. A tela usa a fonte principal e um cache curto; não há
  histograma nem piso econômico; só o piso de relay aparece como aviso.
- **Freio de abuso.** Um balde de fichas por IP repõe 120 pedidos por minuto e
  20 000 itens de proxy por minuto. O balde vive na memória do isolate e não é
  uma cota global: ele contém rajadas por instância. Um lote é limitado a
  2 500 itens, e um lote de varredura grande pode ser recusado com 429; a tela
  tenta de novo depois do `Retry-After`.
- **O Electrum vê os scripthashes consultados** (o TLS esconde do caminho da
  rede, não do servidor) — incluindo, num clique em **acelerar** de um
  recebimento pendente, o endereço de origem do pagador. O Cofre continua
  sendo o assinador que vale.
- **O Worker vê scripthashes, txids, transações cruas e a transação assinada
  no broadcast**; as transações cruas contêm scripts públicos. Não recebe xpub
  nem a lista derivada de endereços/pubkeys. Um Worker
  comprometido ainda pode mentir sobre dados, taxa ou censurar; a conferência
  no Cofre é a defesa final antes de assinar.
- **Disponibilidade dos dados e confirmação.** O navegador confere os UTXOs a
  partir das transações cruas que o Worker devolve, mas não tem nó próprio. Se
  o servidor omitir uma transação que a tela já conhece, o saldo local não
  fecha: o endereço fica marcado como incompleto e o PSBT é recusado. Se
  omitir o histórico inteiro de um endereço, a omissão pode ser silenciosa.
  “Confirmado” é só a altura informada pelo Electrum: não há verificação de
  cabeçalhos, prova Merkle, PoW nem segunda fonte. Um Worker que omita um
  gasto e ajuste o saldo ainda pode induzir um PSBT inválido, que a rede
  recusa.
- **CPFP de recebimento confere o pai e a cadeia pendente dele.** A filha
  acerta a taxa do pacote que o minerador enxerga: pai, mais os ancestrais
  ainda no mempool (cuja altura é consultada no script que eles gastam, um
  pedido só por nível), mais a filha. Quando o servidor não diz se uma
  transação já está em bloco, o CPFP é recusado em vez de estimar. E, quando o
  pai é grande e a saída sua é pequena, a taxa do próprio filho fica alta;
  alguns servidores recusam o broadcast por teto de taxa.
- **Só rede principal.** O projeto trabalha com chaves e endereços da mainnet
  do Bitcoin.
- **RBF.** As transações novas sinalizam BIP125. O caminho de **substituição**
  só é usado para transação pendente com entradas confirmadas e troco não
  gasto; quando a original não sinaliza e o CPFP cabe, a tela prefere o CPFP. A
  substituição mantém as entradas e os destinos externos, tira a taxa extra do
  troco e paga mais taxa absoluta e por vbyte. Transações antigas sem sinal
  dependem de full RBF. O Cofre não guarda a transação original: ele confere e
  assina a substituição. Sinalizar não impede que terceiros substituam sob
  full RBF.

## Apoie

Se este projeto te ajuda, você pode apoiar o trabalho: https://raelales.com/apoiar
