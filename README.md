<p align="left"><sub><b>EN</b> · <a href="README.pt-BR.md">PT</a></sub></p>

<p align="right"><a href="https://raelales.com/apoiar" title="Support Rael Ales and his projects"><img src=".github/assets/support-en.svg" alt="Support me — help keep Monitor BTC up to date"></a></p>

# Monitor BTC

<!-- English · [Português (Brasil)](README.pt-BR.md) -->

Watch-only Bitcoin wallet on Cloudflare Workers. The browser reads the
account **xpub** (or `zpub`/`ypub`), derives addresses and **scripthashes**
locally and queries histories/transactions through the Worker, which only acts
as an **Electrum** proxy. The browser computes balance, history, UTXOs, PSBT and
CPFP and RBF; the Worker only broadcasts the signed transaction that comes back from
the offline **Cofre BTC** signer.

Nothing is stored: no wallet data in the browser, no database in Cloudflare,
and the xpub is not sent to the Worker.

## What it is

- A **watch-only** wallet: it never sees a private key and cannot spend on its
  own.
- A **single-page interface** with three main screens: wallet, history and
  about, plus the language picker and the 404 screen. The interface is
  translated into Portuguese, English, Spanish, French,
  Italian, German, Dutch, Catalan and Galician. The automatic choice follows
  the browser; a manual choice lasts only for the session.
- A **browser PSBT builder**: amount, destination and the live fee estimate
  are enough to produce an unsigned PSBT v0 with change, without the server
  choosing coins.
- A **history viewer**: a table with the wallet addresses taking part in
  each transaction, grouped by transaction, from the mempool to the most
  recent block, with the start of the txid (link to mempool.space), the
  address and the signed value. A pending transaction can be replaced with
  RBF (own send) or accelerated with CPFP (own send or incoming payment).
- A **broadcast gate**: the signed PSBT is checked against the wallet before
  anything reaches the network. Publishing only happens after the explicit
  confirmation.

It is not a full node, not a custody wallet, and it does not keep a
background watch with the page closed.

## What the screen shows

1. **Available balance** below the xpub field, in BTC, with the time of the
   last update. It includes confirmed unspent outputs plus the change of your
   own pending transaction, because that change is spendable before
   confirmation. Third-party payments still in the mempool do not count until
   they confirm. The `pending +…/-…` line shows what is outside that number.
2. **One receive address per type**, all four, including the zeroed ones:
   the first unused index of each branch (`last used + 1`), so the payer can
   choose the address format. The label is only the BIP (`bip86`, `bip84`,
   `bip49`, `bip44`), and the address has a copy button.
3. **History grouped by transaction**, newest first, with one line per wallet
   address in the same layout as the receiving addresses: the start of the
   txid as the row label (link to mempool.space), the address and the signed
   value where the copy button sits. The mempool rows show `mempool` instead
   of the txid (the word `pending` stays in the accessible label), and a
   dotted rule separates them from the confirmed ones. There is no received,
   sent or change label: the sign and colour of the value already show what
   came in and what went out, and the fee stays only in the summary because
   it has no address. The sign
   follows the wallet flow: `+` for money in and `−` for money out. Above the
   list, the summary shows the unique addresses used and the totals of
   received, sent and fees. The value on each line is what passed through that
   address in the transaction, gross: on an input, the previous output in
   full, fee included (the fee appears separately in the summary). The same
   address can appear twice in one transaction when it takes part as an input
   and as change; each role becomes its own line, with the matching sign. The
   summary counts received and sent by transaction direction — a transaction
   that only moves funds inside the wallet does not enter those totals —,
   while the list shows each address flow, including change; that is why the
   `+` on change may not appear in the received total. The fee total follows
   the same rule: it sums only transactions that spend something of this
   wallet, so an incoming payment's fee — the payer's fee, resolved only after
   a CPFP — never inflates the summary. The list is paginated,
   with the page size fitted to the visible area. An eligible pending
   transaction gets a single action, **speed up**. Underneath, the system
   chooses between replacing the transaction (RBF) and creating a child
   (CPFP); RBF is preferred when the original signals BIP125 and, without a
   signal, CPFP is preferred when available.
4. **Send BTC**: amount, destination and the fee calculated live from the
   primary source (2-block target), refreshed every 60 seconds. The screen does not show the source host.
   There is no fee picker. The amount uses a BTC mask: digits only, with the
   decimal point moving right to left. The note below the field shows the
   maximum sendable amount for that destination and fee. A valid request
   builds the PSBT automatically; below dust (0.00000546 BTC) or above the
   maximum, the note explains why.
5. **Broadcast**: importing the signed PSBT does not publish it. The browser
   checks that every input belongs to this wallet, that the values match, and
   that all inputs are finalized. Only then the review and the **confirm**
   button appear. Only that click sends the final transaction to the proxy.

## How it works

### Browser scanner

- The **xpub** is read and derived only in the browser. The scanner walks the
  four account types and both chains (`/0` receive, `/1` change), with the same
  **50 consecutive unused addresses per branch** rule and next address
  `last used + 1`.
- The browser computes **scripthashes**, sends only them to the proxy and gets
  histories and raw transactions back. It then computes balance, history,
  UTXOs, fee, change, PSBT, CPFP and RBF locally.
- The Worker never receives the xpub or the derived address/script/pubkey
  list; it keeps no wallet state and does not choose coins. The raw
  transactions it returns contain their public scripts.

### Electrum proxy

`POST /api/proxy` accepts a batch of up to 2,500 Electrum JSON-RPC calls from
a closed allowlist: `blockchain.scripthash.get_history`,
`blockchain.scripthash.get_mempool`, `blockchain.transaction.get`,
`blockchain.estimatefee`, `mempool.get_info`, `blockchain.relayfee` and
`blockchain.transaction.broadcast`. Parameters are
validated (64-hex scripthash/txid, transaction hex under a cap). Without a
session, the Worker opens the connection, relays the calls and closes it; with
a session, the Durable Object reuses the connection. With more than one
configured server, the connections are opened in parallel and the first to
answer wins. It stores nothing.

Electrum sees the scripthashes, txids, IP and timing. Speeding up a pending
incoming payment also asks for the history of the address that funded it (one
per spent script) and for its previous transactions: the same set already
visible in the transaction's hex, nothing beyond it. The Worker sees the same
plus raw transactions and the signed transaction at broadcast; raw
transactions include their public scripts. There is no Esplora, database,
D1/KV/R2 or private key.

### Real time

The `ProxyWatcher` Durable Object keeps the reused Electrum connection for the
proxy and stores only the **scripthash** set subscribed by the screen. When Electrum notifies a change it sends
`{ "type": "scripthash", "scripthash": "..." }`; the browser re-queries the
proxy and recomputes everything. When the last screen closes, the object drops
the connection and subscriptions after a short idle period. The object holds
no xpub, addresses or scanner.

### Fee

`GET /api/fees` queries all configured servers in parallel and uses the first
complete set (estimate, relay floor and replacement margin); the JSON does not
show the host (only `sources`), with a short cache so the race is not repeated
every minute. The RBF margin is queried, not fixed: `mempool.get_info`
(protocol 1.6) carries bitcoind's `incrementalrelayfee`; without it,
`blockchain.relayfee` (1.4) returns the server's relay floor; without either,
the project uses the 100 sat/kvB default. The final fee and PSBT are still
computed in the browser. The Worker remains a data source and can lie.

### PSBT, CPFP and RBF

- The browser selects confirmed UTXOs and its own pending change, computes
  vsize, fee, change and dust, and writes the PSBT v0.
- Every input carries `witness_utxo`, the BIP32 origin and the full previous
  transaction (`non_witness_utxo`); the Cofre requires the previous
  transaction, checks value, script, destination and fee, and refuses an
  input without it.
- Sends signal RBF (`sequence` 0xfffffffd). For a pending transaction with
  all inputs confirmed and unspent change, the system may choose **replacement**:
  the new transaction keeps the inputs and external destinations and takes the
  extra fee from the change. It pays a higher absolute fee and a higher fee per
  vbyte than the original.
- CPFP is also built in the browser: it adds the parent and pending ancestors,
  computes the child fee and sends the remainder to the next change address.
  It works for an own send and for a **pending incoming payment**: the child
  spends one of your outputs of the parent, so the payer signs nothing.
- The package fee needs the parent's fee. On an incoming payment the inputs
  belong to the payer, the summary keeps the fee as `null` and it is resolved
  on the click from the values of the spent outputs. For that the browser asks
  the proxy, once and only on that click, for the missing previous
  transactions — the txids already visible in the payer's inputs, the same
  kind of request a send already makes for its own inputs. If the server does
  not return one of them, CPFP is refused instead of estimating over the
  payer's value. The hex stays only in session memory, like everything else.
- A pending parent outside the wallet changes the math: the miner sees the
  whole package, not just parent+child. That ancestor's height comes from a
  `scripthash.get_history` on the script its input spends (the payer's source
  address, already visible in the transaction's hex); if it is still in the
  mempool, it joins the package with the fee it already pays and the target is
  recomputed. Without an answer about the height, CPFP is refused. The chain
  stops at 24 pending transactions including the parent: the mempool's ancestor
  limit counts the child itself, so those 24 are already the 24 ancestors it
  can have, plus itself at the 25-transaction limit. That count and the
  ancestor **size** limit (101 kvB) are node defaults (`limitancestorcount`,
  `limitancestorsize`), not protocol constants: the package also stops when the
  sum of the pending vsizes passes the size limit, instead of letting the relay
  reject it with a technical message.
  A pending transaction of this wallet that descends into a third-party input
  also keeps the extra-request warning on: `parent_fee_known` only says whether
  the fee has been computed, and the warning follows the requests the click
  will still make (`external_inputs`), not the fee already known.
  `parent_fee_known` stays in the payload as an API field documented here and
  covered by the tests; the screen itself reads `external_inputs`.
- The screen shows a single action, labelled **speed up**. RBF is preferred
  when the original signals BIP125; without a signal, CPFP is preferred when
  available, because it does not depend on full RBF. If CPFP does not fit, replacement remains
  available with a warning. If the chosen path is refused, the other
  eligible path is tried on its own and its PSBT downloads in the same
  click; only when both fail does the reason replace the button. A transient
  refusal (fee or network) brings the button back on its own. There is no
  success message — the PSBT simply downloads. An older transaction without
  BIP125 signaling can only be replaced on full-RBF nodes; without a signal,
  the screen already prefers CPFP when it fits.
- The signed file returns to the screen; input, value, finalization and fee
  checks are local. Only then is the final hex sent to the proxy for
  `blockchain.transaction.broadcast`.
- An imported xpub is one account, and each row type derives its own
  addresses from that same account. The Cofre signs an input whose key and
  script match the derivation even when the address format differs from the
  xpub version: it signs an address of the account, not only of its native
  type. The types share the key of each index, so spending a p2pkh/p2wpkh
  output of an index reveals the same public key used as the Taproot internal
  key of that index, which links the addresses. There is no theft risk, only
  a privacy loss; BIP341 recommends never reusing Taproot output keys.

## The Cofre BTC

The Cofre is a single standalone HTML file, `public/cofre-btc.html`, served
as a download at `/cofre-btc` (or `/cofre-btc.html`). It runs offline, in the
browser, without a server. The **generate** screen records 256 bits of entropy
using the method you choose; the two buttons enter `1` and `0` directly, and
rolling a die is just one suggestion (1–3 = `0`, 4–6 = `1`). The bits become a
24-word phrase and derive the four accounts. Once the 256 bits are in, the
Cofre asks for the phrase language and offers the ten official BIP39 lists
(English, Japanese, Korean, Spanish, Chinese simplified and traditional,
French, Italian, Czech and Portuguese); the chosen list is what encodes the
entropy into the phrase and defines the seed. The Japanese phrase uses an
ASCII space, which is what the Cofre expects when reimporting the 24 words one
per field; other wallets may show the ideographic space (U+3000), which gives
the same seed.
The **key** screen also accepts the 24 words typed by hand and infers the
list from the words themselves, with no language selector, to restore a
phrase from any of the ten lists: each field only keeps what can still become
a word of a list compatible with the phrase already filled in, and the
suggestion list shows every word that matches the prefix, with no cap,
scrolling when it does not fit. While the words fit more than one of the ten
lists, all of them stay in play; the BIP39 checksum decides the list when the
phrase closes. While a field is being edited, its word is only a prefix and
does not choose the list; it starts to count when the field is committed
(Enter, Tab or leaving the field), which is when the suggestion and the
derivation use the phrase's list. A phrase whose words do not all belong to a
single list does not close the checksum and produces no key. When a PSBT is
imported, it checks the account, the derivation, the public key, the script,
the outputs and the fee before signing. It refuses the file on import when
there is more than one external destination, an own output without a BIP32
origin (the change cannot be identified) or an output with a non-standard
script — including when the PSBT already carries a signature. Without those
problems, a signed PSBT is display-only. The private key never reaches the
Monitor. It requires the
previous transaction (`non_witness_utxo`) for every input; an external PSBT
that carries only `witness_utxo` is rejected on purpose. That anchors the
value to the txid, but does not prove the outpoint exists on-chain. The fee
is computed from the PSBT values (inputs minus outputs); zero fee refuses the
file on import, and a fee outside 0.1–500 sat/vB is accepted with a marker on
the summary's fee label. The Cofre does not compare it with `estimatefee` or
an
independent source.

`signPsbt(bytes, hd, auxRand)` accepts either 32 fixed bytes or a generator
function that returns 32 fresh bytes for each Taproot input; omitting
`auxRand` uses 32 zero bytes, and any other value is rejected. With a
generator, signing the same Taproot PSBT twice produces different but valid
signatures, while the txid of a key-path-only transaction stays the same;
ECDSA inputs remain deterministic. The same rule is enforced inside
`bip340Sign`, which is exported by the core.

**Threat model.** Cofre is not a hardware wallet: the intended use is an
isolated or trusted machine, with the tab open only during the operation. The
secp256k1 arithmetic is written without value-dependent branching — scalar
multiplication runs 66 fixed 4-bit windows (264 doublings and 66 additions)
with the window entering only as an arithmetic selection over a precomputed
table, addition is the same in every case (exceptions come out of an arithmetic
select) and modular inversion uses a public exponent instead of the extended
Euclidean algorithm — but the runtime does not promise constant time:
`BigInt` spends value-dependent time inside the engine, the JIT may rewrite
loops and the garbage collector may pause. PSBT analysis derives keys from the
account public key (`ckdPub`); the private key is opened only when signing, for
the exact input path, and is checked against the public key the analysis already
validated against the script. Erasing is what JavaScript allows: Cofre zeroes
the buffers it controls and drops the references, without promising to
overwrite everything.

Before opening it, compare the published hash: the sha256 of the published
file is `7478d66d99f2795e853d960f5f198ca6446d92ebbdbd0cc0a2fd20dbfb1dc17e` —
run `sha256sum cofre-btc.html` on the downloaded file; the release asset
always has this fixed name. The Cofre's about
screen asks for the same check. Any edit to the Cofre requires updating this
value; `npm test` fails when the hash is out of date.

The “key” screen has an optional **secret phrase** field: it goes into the
BIP39 PBKDF2 after the 24 words, does not change the phrase, and changes the
seed, the accounts and the addresses. Editing or clearing the field reruns
the derivation; empty, it is the empty passphrase. Whoever loses the secret
phrase loses the wallet it defines.

## Requirements

- Node.js **22 or newer** and npm.
- A Cloudflare account for the Worker, the assets and the Durable Object.
- Access to Electrum servers over TLS. The default list is
  `electrum.jhoenicke.de:50002`, `e.keff.org:50002`, `fulcrum.grey.pw:51002`
  and `electrum.diynodes.com:50022`. The connection is opened in parallel
  with all of them and the first to answer wins.
- A modern browser for the interface and the Cofre. The Cofre works offline.

## Development

```bash
npm install
npm run dev             # build + wrangler dev, with the real Electrum configuration
npm test                # test/*.test.mjs, no network
npm run build           # minify into public/dist and update the index.html SRI
npm run check:assets    # check dist and SRI without writing (needs esbuild)
npm run test:build      # run test/build (the only test that needs esbuild)
npm run oracle:vetores  # rewrite test/vectors from the oracle (new cases only)
npm run icons           # render the PWA icons from icon.svg (needs Chromium)
npm run sync:cofre-css  # re-inject the embedded style into the Cofre (maintainer)
npm run sync:browser-core # generate the local derivation used by the screen
```

`sync:cofre-css` reads the ascii-ui skill's `estilo.css` by default; pass a
path to use another file. It rewrites only the marked block and its hash in
`public/cofre-btc.html`, and `npm test` fails when the copy is out of sync.
`sync:browser-core` generates `public/wallet-local.js` from the `src/` modules
listed in `scripts/sync-browser-core.mjs`; after running it, run
`npm run build` to regenerate `public/dist` and the SRI. `npm run test:build`
fails on a stale bundle or hash.

`npm test` installs and imports nothing: `test/no-third-party.test.mjs` walks
the imports from the test entry points and fails if any reachable file starts
depending on npm (including side-effect imports, `require(...)` and
`createRequire(...)`). The only test that needs esbuild is
`test/build/assets-build.test.mjs`, outside the `npm test` glob. The test
oracle lives in `scripts/gen-oracle-vectors.mjs`: it imports
`@noble/curves`, `@scure/bip32` and `bitcoinjs-lib`, runs by hand and only
writes `test/vectors/oracle-core.json`; `test/core-oracle.test.mjs` checks the
`src/` core and the one embedded in the Cofre against that JSON, importing
nothing.

The official vectors live apart: `test/vectors/official-bip.json` holds values
transcribed by hand from the BIPs (BIP39, BIP49, BIP84, BIP86) and
`test/official-bip.test.mjs` runs both copies of the core against them with no
third-party oracle in between — the specification against the code. What no BIP
publishes (the BIP44 account, index `i`, the change branch) is checked against
Bitcoin Core: `npm run check:core` starts a networkless `bitcoind` on regtest,
asks for the addresses with `deriveaddresses` and compares byte by byte. It is
not part of `npm test` because Core is an external binary.

The terminal signer (`tui-cli/`) gets the same treatment: `cargo test
--locked` runs the official vectors and the reference-crate differentials
against the Rust core; it is not part of `npm test`. The binary is exclusively
a TUI (no CLI subcommands or arguments), now reviews and signs PSBT v0
(analysis and signing match the Cofre byte for byte in `tests/psbt.rs`), and
has a Bitcoin Core regtest cross-sign harness in
`tui-cli/tests/psbt_core_regtest.rs` that runs when `bitcoind`/`bitcoin-cli`
are in PATH (it was skipped on the machine that did not have Core installed).

For a fully offline UI with a fake Electrum and a fixed scenario:

```bash
node test/dev-server.mjs
# http://127.0.0.1:8787/
```

The scenario uses a bip44 test wallet and prints the xpub and the 24-word
phrase in the terminal. The phrase is for signing the PSBTs in Cofre BTC; it
is test-only, never use it for real funds. The scenario covers the history
actions: RBF, CPFP and no action, plus a child with an unconfirmed input and a
transaction whose change was already spent. The fake Electrum accepts
broadcasts, removes the replaced transaction, updates the mempool and
notifies the scripthashes. There are specific pending transactions for testing
“fee already covered”, “insufficient change” and both fallback directions.

Development-only routes:

- `GET /api/dev/state` — xpub, pending transactions, broadcasts and error.
- `POST /api/dev/broadcast-error` with `{"error":"txn-mempool-conflict"}` —
  forces the next refusal; use `{"error":""}` to accept again.
- `POST /api/dev/confirm` with `{"txid":"..."}` — confirms a pending
  transaction and updates the history.

The optional `test/cdp-ui.mjs` drives a headless Chromium (it expects
Chromium installed and the dev server running) and writes a screenshot to
`/tmp/cloud-ui.png`.

### Assets and performance

`npm run build` minifies `public/app.js`, `public/wallet-local.js`,
`public/style.css` and `public/fontes.css` into `public/dist/`, extracts the
three faces of `fontes.css` into `public/fontes/*.woff2` and rewrites the SRI
in `public/index.html`. The published page points only to the `dist` bundles
and to the extracted faces; the sources in `public/` stay versioned.

The `@font-face` CSS is linked in the `<head>` before the stylesheet, as in
the ASCII UI system. `font-display: block` hides the text only while the woff2
loads, instead of painting the system monospace and changing the apparent size
later; the regular face is preloaded, so it travels next to the stylesheet
instead of after it. The `fontes.css` source keeps the data URIs (the
standalone Cofre copies that text), but the published CSS only points to
`/fontes/`. The frame rulers already come drawn in `index.html`, so the
largest text enters at the first paint instead of after
`app.min.js`; `fillFrames()` rewrites the same content on startup.

## Deploy

```bash
npx wrangler login
npm run deploy
```

`npm run deploy` runs `npm run build` before `wrangler deploy`.

The repository root is the Worker project: `wrangler.jsonc`, `src/`,
`public/`, `test/`. There is no database or schema. The production entry is
`src/worker-proxy.js`; `wrangler.jsonc` declares the `WalletWatcher` class
(implemented by `ProxyWatcher`) in migration `v1`.

For **Workers Builds**, leave the root directory empty (the repository root),
use `npm ci && npm run build` as the build command and
`npx wrangler deploy` as the deploy command (or `npm run deploy`, which runs
the build first). `routes` declares the project's custom domain, and
`workers_dev` and `preview_urls` are disabled, so the Worker responds only on
that domain. Observability is disabled to avoid keeping invocation logs in
Cloudflare.

### Configuration

| Variable | Default | Effect |
| --- | --- | --- |
| `ELECTRUM_SERVERS` | `electrum.jhoenicke.de:50002:tls, e.keff.org:50002:tls, fulcrum.grey.pw:51002:tls, electrum.diynodes.com:50022:tls` | `host:port[:tls\|:tcp]` list. All are tried in parallel and the first to complete the version check wins (lowest round-trip time). `off` disables Electrum and the API answers 503. |
| `ELECTRUM_TIMEOUT_MS` | `8000` | Per-request timeout in milliseconds. A non-positive or invalid value answers 503. |

The `WATCH` binding points to `WalletWatcher` (the exported `ProxyWatcher`);
migration `v1` declares it as a SQLite-backed Durable Object class, the only
backend available on the free plan. The object does not call `storage`; it
keeps only scripthashes in memory.

## API

Routes return JSON. Errors use `{ "error": "..." }`; common statuses are 400
(invalid request), 404/405 (unknown route or method), 429 (rate limit), 500
(unexpected failure), 502 (Electrum failure) and 503 (service off or
misconfigured).

| Route | Function |
| --- | --- |
| `POST /api/proxy` | Allowed Electrum JSON-RPC batch (scripthash/txid/fee/broadcast). |
| `GET /api/fees` | Estimate from the primary source, with levels and a short cache. |
| `POST /api/session` | Create the proxy/notification Durable Object id. |
| `GET /api/events?session=…` | WebSocket that returns only changed scripthashes. |
| `GET /api/health` | Effective configuration and proxy flags. |

### `POST /api/proxy`

```json
{ "items": [
  { "method": "blockchain.scripthash.get_history", "params": ["<64 hex>"] },
  { "method": "blockchain.transaction.get", "params": ["<txid>"] }
] }
```

A single item is also accepted without `items`. An optional `session` field
routes the batch through the Durable Object that holds the reused connection.
A batch accepts at most 2,500 items. The response is
`{ "results": [...], "errors": [null|"..."] }`, in request order. Allowed
methods: `blockchain.scripthash.get_history`,
`blockchain.scripthash.get_mempool`, `blockchain.transaction.get`,
`blockchain.estimatefee`, `mempool.get_info`, `blockchain.relayfee` and
`blockchain.transaction.broadcast`. Broadcast must
be alone in the batch and requires valid hex under the size cap.

The proxy does not accept an xpub, addresses, scripts, pubkeys or wallet
routes.

### `GET /api/fees`

Returns `levels`, `targets`, `sat_per_vb`, `sat_per_kvb`, `floored`,
`relay_min_kvb`, `incremental_relay_kvb`, `relay_source`, `unit`,
`sources[]` and `updated_at`. The Worker path caches
the answer for 30 seconds; `?session=…` uses the Durable Object's reused
connection. The screen uses `levels.next` and does not show the source host. An
unavailable level comes back as `null`; a failed Electrum request returns 502.

### `POST /api/session`

Returns `{ "session": "<64 hex>" }`; it is the Durable Object id that keeps
the reused proxy connection and notifications. It contains no wallet.

### `GET /api/events?session=…`

WebSocket upgrade. The client sends
`{ "type": "subscribe", "scripthashes": ["<64 hex>", ...] }` with up to 2,500
scripthashes; the object subscribes on Electrum and answers
`{ "type": "subscribed", "count": n }`. Each change then arrives as
`{ "type": "scripthash", "scripthash": "..." }`, and a failure as
`{ "type": "error", "error": "..." }`. There is no wallet payload, xpub,
addresses or values.

### `GET /api/health`

Returns `{ "ok": true, "service": "monitor-btc-proxy", "source": "electrum",
"storage": "nenhum", "realtime": true, "electrum": [...], "time": "..." }`.

## Security

- The xpub is watch-only. **Never paste an `xprv`/`yprv`/`zprv`.** A leaked
  xpub costs privacy, not funds.
- The xpub lives only in the tab's memory. The Worker receives
  **scripthashes**, txids, raw transactions and the signed transaction at
  broadcast; never the extended key or the derived address/pubkey list. Raw
  transactions contain their public scripts. It does not log that data, put
  it in a URL or keep a database.
- **The screen code also comes from the Worker.** A compromised Worker can
  serve altered `index.html`/`app.js` and capture the xpub before any local
  derivation; SRI and CSP do not help when the page itself is replaced.
  Local derivation protects against a server that receives requests, not
  against a server that controls the delivered code. That guarantee would
  require a client downloaded and verified outside the Worker.
- The session id is a proxy/notification capability: whoever holds it while
  the screen is open can query scripthashes/txids and subscribe to changes,
  not read balance, addresses or PSBT. It is random and disappears when the
  last screen closes.
- The Monitor never sees a private key. The PSBT leaves unsigned and the Cofre
  BTC performs the authoritative check before signing.
- The send PSBT, the CPFP child and the RBF replacement are built in the browser from the raw
  transactions; the Worker does not choose coins or change. The Worker
  still supplies the raw transactions and the estimate, and can omit data or
  lie; the local sum is checked against the balance and the Cofre checks the
  PSBT before signing.
- The broadcast summary is computed in the browser: it checks wallet inputs,
  values, destinations and fee, but the network validates the signatures. The
  Cofre check before signing is the one that matters.
- All responses carry HSTS, CSP, `X-Frame-Options`, `X-Content-Type-Options`,
  `Referrer-Policy`, `Permissions-Policy`, COOP, COEP and CORP. The static
  `public/_headers` and `SECURITY_HEADERS` in `src/config.js` keep those nine
  values identical; a test enforces it.
- `Permissions-Policy` allows the camera for this origin only
  (`camera=(self)`), for the QR reader of the public key and of the
  destination. The camera opens only after clicking the field's “qr” button,
  the frame is downscaled and decoded in the page itself (`public/qr-local.js`,
  no third-party library), and the stream stops when the read finishes, the
  reader is closed, the screen changes, the tab is hidden, the window loses
  focus or 45 seconds pass without a read. No frame, decoded text or image
  leaves the device.
- The `public/dist/app.min.js`, `wallet-local.min.js`, `qr-local.min.js`,
  `fontes.min.css` and `style.min.css` bundles use SRI in `public/index.html`.
  The faces under `/fontes/*.woff2` carry no SRI because the `@font-face`
  fetches them; SRI covers the stylesheets and the scripts. Run `npm run build`
  after editing `app.js`, `qr-local.js`, `style.css` or `fontes.css` (or after
  running `sync:browser-core`); `npm run test:build` fails on a stale bundle or
  hash.
  Keep Cloudflare minification and Rocket Loader off for the same reason.
- Supply chain: the published pages load no third-party library. The
  `index.html` points only at `/dist/*`, `/fontes/*` and icons on its own host,
  with SRI; the Cofre is a single file and has no network `<link>`/`<script>`
  subresource (a test checks both). Versions in `devDependencies` are exact,
  every package in `package-lock.json` carries `integrity`, and CI installs
  with `npm ci --ignore-scripts`. `npm test` imports nothing, so the Cofre
  release job needs no third-party code — it does not even use npm: it checks
  the committed file's sha256 against the one published in both READMEs with
  plain shell and publishes.

## Tests

```bash
npm test
```

The suite runs without network, using a fake Electrum server and the project's
own BTC core. Production is covered by `proxy.test.mjs`,
`proxy-watcher.test.mjs`, `browser-core.test.mjs` and `hardening.test.mjs`.

| File | Covers |
| --- | --- |
| `electrum.test.mjs` | Protocol, pipelining, timeouts and errors. |
| `address-totals.test.mjs` | Confirmed, own pending change and third-party mempool accounting. |
| `coin-selection.test.mjs` | Selection rule over randomized wallets. |
| `rbf.test.mjs` | Replacement with the same inputs, extra fee from change, fallback to CPFP, CPFP for a pending incoming payment (with the payer's pending chain), replacement and CPFP on a Taproot account signed by the Cofre's embedded core, and refusals. |
| `app-boost.test.mjs` | RBF/CPFP preference, fallback order and transient refusals. |
| `cofre-ui.test.mjs` | Cofre screens, the inference of the phrase language, the nine i18n columns and the embedded CSS hash. |
| `proxy.test.mjs` | Proxy: allowed batch, broadcast, fees and no wallet routes. |
| `proxy-watcher.test.mjs` | New Durable Object: scripthashes only, no wallet. |
| `browser-core.test.mjs` | `wallet-local.js` up to date and derivation/PSBT/CPFP parity with the Node modules. |
| `core-oracle.test.mjs` | The `src/` core and the Cofre's embedded core against `test/vectors/oracle-core.json` (BIP39, BIP32, ECDSA, BIP340, Taproot, addresses, transaction, the three sighashes and PSBT). |
| `official-bip.test.mjs` | Both copies of the core against the vectors published in BIPs 39, 49, 84 and 86 (accounts, addresses, Taproot internal/output key), with no third-party oracle in between. |
| `no-third-party.test.mjs` | No npm import on the `npm test` path, exact versions and lockfile `integrity`, oracle only in the generator. |
| `sri-integrity.test.mjs` | `index.html` SRI matches the bytes in `public/`, no `<link>`/`<script>` loads from another host, the Cofre CSP stays literal and no published script executes dynamic code. |
| `build/assets-build.test.mjs` | `public/dist` and the `index.html` SRI up to date with the sources. Needs esbuild; runs under `npm run test:build`. |
| `hardening.test.mjs` | Batch caps, abuse brake, WebSocket Origin and Electrum config. |
| `security-headers.test.mjs` | Header parity, CSP, bundle SRI and the Cofre hash in both READMEs. |
| `http-surface.test.mjs` | 404 status for unknown paths and the read-only asset surface. |
| `well-known-manifest.test.mjs` | ARD/ai-catalog manifests, `rel="ard"` and the `.well-known` route. |
| `cofre-core.test.mjs` / `cofre-core-parity.test.mjs` | The embedded Cofre core and its parity with `src/btc-core.js`. |

## Structure

```text
.github/assets/          support buttons used by this README
.github/workflows/       CI and Cofre release automation
public/
  app.js                 browser client (bundle source)
  wallet-local.js        generated browser derivation, UTXOs and PSBT (bundle source)
  apple-touch-icon.png   iOS home-screen icon
  cofre-btc.html         standalone offline key generator and PSBT signer
  fontes.css             embedded @font-face (bundle source)
  index.html             published page
  llms.txt               guidance for language models
  manifest.webmanifest   installable PWA metadata
  icon.svg               icon source (round seal the PNGs are rendered from)
  icon-*.png             app icons
  LICENCAS-FONTES.txt    font license (Liberation Mono)
  og-image.png           link preview image
  robots.txt             crawler rules (the API is blocked)
  style.css              interface styles (bundle source)
  _headers               security headers for static assets
  dist/
    app.min.js           minified app.js (SRI)
    wallet-local.min.js  minified wallet-local.js (SRI)
    style.min.css        minified style.css (SRI)
    fontes.min.css       minified @font-face (SRI, before the stylesheet)
  fontes/
    ascii-mono-400.woff2         regular face (preloaded in the index)
    ascii-mono-700.woff2         bold face
    ascii-mono-400-italic.woff2  italic face
  .well-known/
    ard.json             ARD manifest (empty agent catalog)
    ai-catalog.json      previous name, same manifest
scripts/
  build-assets.mjs       minifies into public/dist, extracts the faces and updates the index.html SRI
  build-icons.mjs        renders the PWA icons from icon.svg
  sync-cofre-core.mjs    extracts the Cofre core for parity tests
  sync-cofre-css.mjs     reinjects the skill's style.css into the Cofre
  sync-browser-core.mjs  generates public/wallet-local.js from the core
src/
  btc-core.js            BTC core (keys, addresses, tx, PSBT, signing helpers)
  derivation.js          CKDpub, xpub parsing and the four address types
  electrum.js            Electrum JSON-RPC client over cloudflare:sockets
  address-totals.js      UTXO accounting per script
  psbt.js                coin selection, fee, change and send PSBT (source of the local bundle)
  broadcast.js           signed PSBT checks and broadcast
  wallet-sync.js         local scanner: derivation, gap, balance, PSBT, CPFP and RBF
  worker-proxy.js        production: Electrum proxy + session + fees + assets
  proxy-watcher.js       production: scripthash-only Durable Object
  proxy-rpc.js           shared proxy batch validation and execution
  config.js              environment, security headers and helpers
test/
  *.test.mjs             automated tests
  fake-electrum.mjs      fake Electrum server with notifications
  tx-fixture.mjs         raw transactions built with the BTC core
  dev-server.mjs         offline UI server with a fixed scenario
  cdp-ui.mjs             optional headless Chromium check
wrangler.jsonc
package.json
```

## Known limitations

- **Full scan on every opening.** Without durable storage, each new session
  scans the gap of 50 again and downloads the used transactions. While the
  session is alive, later queries and notifications reuse memory.
- **Browser CPU.** Opening the screen derives about 400 addresses (8 branches
  × 50) locally and is CPU-heavy on the tab; the Worker only queries the
  scripthashes. The Durable Object only stays awake while a screen is open.
- **Gap limit.** Addresses after 50 consecutive unused ones are invisible; an
  interrupted scan shows "incomplete search" instead of a final balance.
- **Mnemonic shown in NFC.** The Cofre displays the phrase composed (NFC) and
  folds both the phrase and the secret phrase to NFKD for the seed, as BIP39
  requires. A phrase copied into a wallet that does not normalize would not
  produce the same seed.
- **Subscriptions cover used scripthashes and the gap tail**, not the whole
  wallet. A payment beyond the tail only appears in a new scan.
- **No 24/7 watch.** Closing the page ends the session; there is no monitoring
  or notification with the screen closed.
- **Change reserved per downloaded PSBT.** An undownloaded preview returns
  the address; only the downloaded file keeps the reservation. Each pending
  downloaded PSBT keeps its own address up to the scan gap (50 by default,
  configurable); once that margin is full, the oldest downloaded PSBT's
  address is reused so the gap does not grow. The reservation lives only in
  memory: after reloading the page, a pending PSBT and a new one may reuse
  the address. A preview still on screen occupies one of those reservations;
  a downloaded and abandoned PSBT keeps its reservation until the session
  ends; at the 51st, two pending PSBTs may share the same address. If the
  change tail has not been derived yet, the address may be unavailable. This
  is a privacy limitation, not a balance one.
- **PSBT is a snapshot.** There is no coin reservation. If another wallet
  spends an input before signing/broadcasting, the network refuses the
  transaction and a new PSBT is needed.
- **Safety polling.** The screen rechecks the state every 30 seconds, with or
  without a working WebSocket; each recheck updates the history and extends
  the scan if a newly used address appears.
  Real time makes the notice faster but does not replace this recheck.
- **Fee estimator.** `estimatefee` is historical: it may be above or below the
  current queue. The screen uses the primary source and a short cache; there is
  no histogram or economic floor; only the relay floor is shown as a warning.
- **Abuse brake.** A per-IP token bucket refills at 120 requests per minute
  and 20,000 proxy items per minute. The bucket lives in the isolate's memory
  and is not a global quota: it contains bursts per instance. A batch is capped
  at 2,500 items, and a large scan batch may be refused with 429; the screen
  retries after `Retry-After`.
- **Electrum sees the queried scripthashes** (TLS hides them from the network
  path, not from the server) — including, on a **speed up** click for a pending
  incoming payment, the payer's source address. The Cofre remains the
  authoritative signer.
- **The Worker sees scripthashes, txids, raw transactions and the signed
  transaction at broadcast**; raw transactions contain their public scripts.
  It does not receive the xpub or the derived address/pubkey list. A
  compromised Worker can still lie about data, fee or censor; the
  Cofre check is the final defense before signing.
- **Data availability and confirmation.** The browser checks UTXOs from the
  raw transactions returned by the Worker, but has no node of its own. If the
  server omits a transaction the screen already knows, the local balance does
  not reconcile: the address is marked incomplete and the PSBT is refused.
  If it omits an address's entire history, the omission can be silent.
  "Confirmed" is only the height reported by Electrum: there is no header,
  Merkle proof, PoW or second-source check. A Worker that omits a spend and
  adjusts the balance can still induce an invalid PSBT, which the network
  rejects.
- **Incoming CPFP checks the parent and its pending chain.** The child makes
  the package the miner sees reach the target fee: parent, plus the ancestors
  still in the mempool (whose height is queried on the script they spend, one
  request per level), plus the child. When the server does not say whether a
  transaction is already in a block, CPFP is refused instead of estimating.
  And when the parent is large and your output is small, the child's own fee
  becomes high; some servers refuse the broadcast because of a fee cap.
- **Mainnet only.** The project works with Bitcoin mainnet keys and addresses.
- **RBF.** New transactions signal BIP125. The **replacement** path is only
  used for a pending transaction with confirmed inputs and unspent change;
  when the original does not signal and CPFP fits, the screen prefers CPFP.
  The replacement keeps the inputs and external destinations, takes the extra
  fee from the change and pays a higher absolute fee and a higher fee per
  vbyte. Older transactions without signaling depend on full RBF. The Cofre
  does not keep the original transaction: it checks and signs the replacement.
  Signaling does not stop third parties from replacing under full RBF.

## Support

If this project helps you, you can support the work: https://raelales.com/apoiar
