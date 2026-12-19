<p align="right"><a href="https://raelales.com/apoiar" title="Support Rael Ales and his projects"><img src=".github/assets/support-en.svg" alt="Support me"></a></p>

# Monitor BTC

A Bitcoin wallet that lets you watch balances, receive addresses, and transaction history from a public key, prepare transfers, and speed up pending ones. It never stores private keys: transactions are signed offline in a separate terminal tool before broadcast.

## Technical description

### Commands

```bash
npm test                                  # Node tests (node --test test/*.test.mjs), no install required
node --test test/electrum.test.mjs        # single test file
node --test --test-name-pattern=<name> test/file.test.mjs  # single case
npm ci --ignore-scripts                   # only build/validation tooling (esbuild, wrangler)
npm run test:build                        # minified dist + SRI in sync with sources
npm run build                             # regenerate public/dist
npm run check:assets                      # verify dist without writing
npm run check:core                        # core concordance against vectors
npm run dev                               # build + wrangler dev
npm run deploy                            # build + wrangler deploy
npm run sync:browser-core                 # sync browser core
npm run oracle:vetores                    # regenerate oracle vectors

cd cofre-btc
cargo test                                # full Rust suite (includes telas.rs)
cargo test --test psbt                    # one Rust test target
cargo test --test psbt_core_regtest -- --ignored --nocapture  # requires bitcoind/bitcoin-cli
tools/build-repro.sh                      # reproducible binary build
tools/verificar-build-repro.sh            # reproducible build check (same commit in two paths)
```

Node >= 22.19.0. CI runs `npm test` before any installation, so tests must not import third-party packages (`test/no-third-party.test.mjs` enforces this). `test/build/*.test.mjs` is excluded from `npm test` because it needs esbuild and runs in `npm run test:build`. CI then runs `npm ci --ignore-scripts`, `npm audit --audit-level=high`, and `wrangler deploy --dry-run`; a separate job runs the Rust signer suite.

### Architecture

Two independent deliverables share the repository:

- **Watch-only SPA + Cloudflare Worker (JavaScript)** — the published side has no private keys and never signs. `src/wallet-sync.js` derives addresses from the pasted xpub, queries an Electrum server through the Worker proxy (`src/worker-proxy.js`, `src/proxy-rpc.js`, `src/proxy-watcher.js`), calculates address totals, and builds PSBTs. `src/broadcast.js` can only broadcast transactions already signed offline. `src/btc-core.js` holds the Bitcoin primitives; `public/wallet-local.js` is the browser wallet, and `npm run sync:browser-core` keeps it aligned with the shared core.
- **Cofre BTC (Rust)** — a standalone offline PSBT v0 signer with a terminal-only UI and no CLI arguments. It has no runtime dependencies (`[dependencies]` is empty) and uses a self-contained `src/nucleo/` implementation of hashes/KDF, secp256k1, ECDSA/Schnorr, BIP39, BIP32, addresses, transactions, PSBT, and sighash. `src/app.rs`, `src/ui.rs`, and `src/tela.rs` drive the TUI; secrets are kept in `src/nucleo/segredo.rs`. The binary is not part of the web deployment; it signs the PSBTs produced by the watch-only side.

## Diagram

```mermaid
flowchart TD

subgraph group_rust_ui["Rust signer interface"]
  node_rust_app["Signer state<br/>[app.rs]"]
  node_rust_ui_layer["Terminal UI<br/>[ui.rs]"]
  node_rust_screen["Screen rendering<br/>[tela.rs]"]
  node_rust_theme["Theme<br/>[tema.rs]"]
  node_rust_term["Terminal I/O<br/>[term.rs]"]
end

subgraph group_rust_wallet["Rust wallet and signing"]
  node_rust_entropy["Entropy generation<br/>[entropia.rs]"]
  node_rust_bip39["Mnemonic handling<br/>[bip39.rs]"]
  node_rust_accounts["Account derivation<br/>[contas.rs]"]
  node_rust_bip32["HD key derivation<br/>[bip32.rs]"]
  node_rust_address["Address encoding<br/>[endereco.rs]"]
  node_rust_psbt_ui["PSBT review and signing<br/>[psbt.rs]"]
  node_rust_psbt_core["PSBT parsing and finalizing<br/>[psbt.rs]"]
  node_rust_qr["QR display<br/>[qr.rs]"]
end

subgraph group_rust_crypto["Rust Bitcoin core"]
  node_rust_secret["Secret memory<br/>[segredo.rs]"]
  node_rust_hash["Hash and KDF<br/>[hash.rs]"]
  node_rust_fields["Curve fields<br/>[campos.rs]"]
  node_rust_curve["secp256k1 curve<br/>[curva.rs]"]
  node_rust_signature["ECDSA signatures<br/>[assinatura.rs]"]
  node_rust_tx["Transaction encoding<br/>[tx.rs]"]
end

subgraph group_js_wallet["JavaScript wallet runtime"]
  node_js_client["Browser wallet<br/>[wallet-local.js]"]
  node_js_sync["Wallet synchronization<br/>[wallet-sync.js]"]
  node_js_core["Bitcoin primitives<br/>[btc-core.js]"]
  node_js_derivation["Key derivation<br/>[derivation.js]"]
  node_js_totals["Address totals<br/>[address-totals.js]"]
  node_js_psbt["PSBT operations<br/>[psbt.js]"]
  node_js_broadcast["Transaction broadcast<br/>[broadcast.js]"]
end

subgraph group_js_network["Network and proxy"]
  node_js_electrum["Electrum client<br/>[electrum.js]"]
  node_js_proxy["Worker proxy<br/>[worker-proxy.js]"]
  node_js_proxy_rpc["Proxy RPC<br/>[proxy-rpc.js]"]
  node_js_proxy_watch["Proxy watcher<br/>[proxy-watcher.js]"]
end

node_operator(("Wallet operator"))
node_electrum_service(("Electrum server"))

node_operator -.->|"operates"| node_rust_ui_layer
node_rust_ui_layer -->|"updates state"| node_rust_app
node_rust_ui_layer -->|"renders through"| node_rust_screen
node_rust_ui_layer -->|"uses theme"| node_rust_theme
node_rust_term -->|"draws screen"| node_rust_screen
node_rust_app -->|"validates mnemonic"| node_rust_bip39
node_rust_app -->|"derives accounts"| node_rust_accounts
node_rust_app -->|"requests signing"| node_rust_psbt_ui
node_rust_app -->|"stores secrets"| node_rust_secret
node_rust_app -->|"selects theme"| node_rust_theme
node_rust_app -.->|"generates entropy"| node_rust_entropy
node_rust_ui_layer -->|"renders QR"| node_rust_qr
node_rust_accounts -->|"derives keys"| node_rust_bip32
node_rust_accounts -->|"uses seed"| node_rust_bip39
node_rust_accounts -->|"creates addresses"| node_rust_address
node_rust_bip39 -->|"derives seed"| node_rust_hash
node_rust_bip39 -->|"protects entropy"| node_rust_secret
node_rust_bip32 -.->|"uses HMAC"| node_rust_hash
node_rust_psbt_ui -->|"parses and signs"| node_rust_psbt_core
node_rust_psbt_core -->|"reads transactions"| node_rust_tx
node_rust_psbt_core -->|"checks scripts"| node_rust_address
node_rust_psbt_core -->|"uses curve keys"| node_rust_curve
node_rust_psbt_core -->|"creates signatures"| node_rust_signature
node_rust_curve -->|"uses field arithmetic"| node_rust_fields
node_rust_signature -->|"uses curve operations"| node_rust_curve
node_rust_signature -->|"hashes messages"| node_rust_hash
node_rust_hash -->|"clears buffers"| node_rust_secret
node_operator -.->|"uses wallet"| node_js_client
node_js_client -.->|"requests sync"| node_js_sync
node_js_sync -->|"derives addresses"| node_js_derivation
node_js_sync -->|"queries chain"| node_js_electrum
node_js_sync -->|"calculates totals"| node_js_totals
node_js_sync -->|"uses PSBT data"| node_js_psbt
node_js_derivation -->|"uses primitives"| node_js_core
node_js_totals -->|"uses scripts"| node_js_core
node_js_psbt -->|"uses primitives"| node_js_core
node_js_broadcast -->|"handles PSBT"| node_js_psbt
node_js_broadcast -->|"broadcasts via"| node_js_electrum
node_js_electrum -.->|"speaks protocol"| node_electrum_service
node_js_proxy -->|"uses client"| node_js_electrum
node_js_proxy -->|"uses watcher"| node_js_proxy_watch
node_js_proxy -->|"uses RPC"| node_js_proxy_rpc
node_js_proxy_watch -->|"monitors servers"| node_js_electrum
node_js_proxy_watch -->|"uses RPC"| node_js_proxy_rpc

click node_rust_app "https://github.com/RaelAles/BTC/blob/main/cofre-btc/src/app.rs"
click node_rust_ui_layer "https://github.com/RaelAles/BTC/blob/main/cofre-btc/src/ui.rs"
click node_rust_screen "https://github.com/RaelAles/BTC/blob/main/cofre-btc/src/tela.rs"
click node_rust_theme "https://github.com/RaelAles/BTC/blob/main/cofre-btc/src/tema.rs"
click node_rust_term "https://github.com/RaelAles/BTC/blob/main/cofre-btc/src/term.rs"
click node_rust_entropy "https://github.com/RaelAles/BTC/blob/main/cofre-btc/src/entropia.rs"
click node_rust_bip39 "https://github.com/RaelAles/BTC/blob/main/cofre-btc/src/nucleo/bip39.rs"
click node_rust_accounts "https://github.com/RaelAles/BTC/blob/main/cofre-btc/src/nucleo/contas.rs"
click node_rust_bip32 "https://github.com/RaelAles/BTC/blob/main/cofre-btc/src/nucleo/bip32.rs"
click node_rust_address "https://github.com/RaelAles/BTC/blob/main/cofre-btc/src/nucleo/endereco.rs"
click node_rust_psbt_ui "https://github.com/RaelAles/BTC/blob/main/cofre-btc/src/psbt.rs"
click node_rust_psbt_core "https://github.com/RaelAles/BTC/blob/main/cofre-btc/src/nucleo/psbt.rs"
click node_rust_qr "https://github.com/RaelAles/BTC/blob/main/cofre-btc/src/qr.rs"
click node_rust_secret "https://github.com/RaelAles/BTC/blob/main/cofre-btc/src/nucleo/segredo.rs"
click node_rust_hash "https://github.com/RaelAles/BTC/blob/main/cofre-btc/src/nucleo/hash.rs"
click node_rust_fields "https://github.com/RaelAles/BTC/blob/main/cofre-btc/src/nucleo/secp/campos.rs"
click node_rust_curve "https://github.com/RaelAles/BTC/blob/main/cofre-btc/src/nucleo/secp/curva.rs"
click node_rust_signature "https://github.com/RaelAles/BTC/blob/main/cofre-btc/src/nucleo/secp/assinatura.rs"
click node_rust_tx "https://github.com/RaelAles/BTC/blob/main/cofre-btc/src/nucleo/tx.rs"
click node_js_client "https://github.com/RaelAles/BTC/blob/main/public/wallet-local.js"
click node_js_sync "https://github.com/RaelAles/BTC/blob/main/src/wallet-sync.js"
click node_js_core "https://github.com/RaelAles/BTC/blob/main/src/btc-core.js"
click node_js_derivation "https://github.com/RaelAles/BTC/blob/main/src/derivation.js"
click node_js_totals "https://github.com/RaelAles/BTC/blob/main/src/address-totals.js"
click node_js_psbt "https://github.com/RaelAles/BTC/blob/main/src/psbt.js"
click node_js_broadcast "https://github.com/RaelAles/BTC/blob/main/src/broadcast.js"
click node_js_electrum "https://github.com/RaelAles/BTC/blob/main/src/electrum.js"
click node_js_proxy "https://github.com/RaelAles/BTC/blob/main/src/worker-proxy.js"
click node_js_proxy_rpc "https://github.com/RaelAles/BTC/blob/main/src/proxy-rpc.js"
click node_js_proxy_watch "https://github.com/RaelAles/BTC/blob/main/src/proxy-watcher.js"

classDef toneNeutral fill:#f8fafc,stroke:#334155,stroke-width:1.5px,color:#0f172a
classDef toneBlue fill:#dbeafe,stroke:#2563eb,stroke-width:1.5px,color:#172554
classDef toneAmber fill:#fef3c7,stroke:#d97706,stroke-width:1.5px,color:#78350f
classDef toneMint fill:#dcfce7,stroke:#16a34a,stroke-width:1.5px,color:#14532d
classDef toneRose fill:#ffe4e6,stroke:#e11d48,stroke-width:1.5px,color:#881337
classDef toneIndigo fill:#e0e7ff,stroke:#4f46e5,stroke-width:1.5px,color:#312e81
classDef toneTeal fill:#ccfbf1,stroke:#0f766e,stroke-width:1.5px,color:#134e4a
class node_rust_app,node_rust_ui_layer,node_rust_screen,node_rust_theme,node_rust_term toneBlue
class node_rust_entropy,node_rust_bip39,node_rust_accounts,node_rust_bip32,node_rust_address,node_rust_psbt_ui,node_rust_psbt_core,node_rust_qr toneAmber
class node_rust_secret,node_rust_hash,node_rust_fields,node_rust_curve,node_rust_signature,node_rust_tx,node_electrum_service toneMint
class node_js_client,node_js_sync,node_js_core,node_js_derivation,node_js_totals,node_js_psbt,node_js_broadcast toneRose
class node_js_electrum,node_js_proxy,node_js_proxy_rpc,node_js_proxy_watch,node_operator toneIndigo
```

## Components

### Rust signer interface

- [Signer state](https://github.com/RaelAles/BTC/blob/main/cofre-btc/src/app.rs): `cofre-btc/src/app.rs`
- [Terminal UI](https://github.com/RaelAles/BTC/blob/main/cofre-btc/src/ui.rs): `cofre-btc/src/ui.rs`
- [Screen rendering](https://github.com/RaelAles/BTC/blob/main/cofre-btc/src/tela.rs): `cofre-btc/src/tela.rs`
- [Theme](https://github.com/RaelAles/BTC/blob/main/cofre-btc/src/tema.rs): `cofre-btc/src/tema.rs`
- [Terminal I/O](https://github.com/RaelAles/BTC/blob/main/cofre-btc/src/term.rs): `cofre-btc/src/term.rs`

### Rust wallet and signing

- [Entropy generation](https://github.com/RaelAles/BTC/blob/main/cofre-btc/src/entropia.rs): `cofre-btc/src/entropia.rs`
- [Mnemonic handling](https://github.com/RaelAles/BTC/blob/main/cofre-btc/src/nucleo/bip39.rs): `cofre-btc/src/nucleo/bip39.rs`
- [Account derivation](https://github.com/RaelAles/BTC/blob/main/cofre-btc/src/nucleo/contas.rs): `cofre-btc/src/nucleo/contas.rs`
- [HD key derivation](https://github.com/RaelAles/BTC/blob/main/cofre-btc/src/nucleo/bip32.rs): `cofre-btc/src/nucleo/bip32.rs`
- [Address encoding](https://github.com/RaelAles/BTC/blob/main/cofre-btc/src/nucleo/endereco.rs): `cofre-btc/src/nucleo/endereco.rs`
- [PSBT review and signing](https://github.com/RaelAles/BTC/blob/main/cofre-btc/src/psbt.rs): `cofre-btc/src/psbt.rs`
- [PSBT parsing and finalizing](https://github.com/RaelAles/BTC/blob/main/cofre-btc/src/nucleo/psbt.rs): `cofre-btc/src/nucleo/psbt.rs`
- [QR display](https://github.com/RaelAles/BTC/blob/main/cofre-btc/src/qr.rs): `cofre-btc/src/qr.rs`

### Rust Bitcoin core

- [Secret memory](https://github.com/RaelAles/BTC/blob/main/cofre-btc/src/nucleo/segredo.rs): `cofre-btc/src/nucleo/segredo.rs`
- [Hash and KDF](https://github.com/RaelAles/BTC/blob/main/cofre-btc/src/nucleo/hash.rs): `cofre-btc/src/nucleo/hash.rs`
- [Curve fields](https://github.com/RaelAles/BTC/blob/main/cofre-btc/src/nucleo/secp/campos.rs): `cofre-btc/src/nucleo/secp/campos.rs`
- [secp256k1 curve](https://github.com/RaelAles/BTC/blob/main/cofre-btc/src/nucleo/secp/curva.rs): `cofre-btc/src/nucleo/secp/curva.rs`
- [ECDSA signatures](https://github.com/RaelAles/BTC/blob/main/cofre-btc/src/nucleo/secp/assinatura.rs): `cofre-btc/src/nucleo/secp/assinatura.rs`
- [Transaction encoding](https://github.com/RaelAles/BTC/blob/main/cofre-btc/src/nucleo/tx.rs): `cofre-btc/src/nucleo/tx.rs`

### JavaScript wallet runtime

- [Browser wallet](https://github.com/RaelAles/BTC/blob/main/public/wallet-local.js): `public/wallet-local.js`
- [Wallet synchronization](https://github.com/RaelAles/BTC/blob/main/src/wallet-sync.js): `src/wallet-sync.js`
- [Bitcoin primitives](https://github.com/RaelAles/BTC/blob/main/src/btc-core.js): `src/btc-core.js`
- [Key derivation](https://github.com/RaelAles/BTC/blob/main/src/derivation.js): `src/derivation.js`
- [Address totals](https://github.com/RaelAles/BTC/blob/main/src/address-totals.js): `src/address-totals.js`
- [PSBT operations](https://github.com/RaelAles/BTC/blob/main/src/psbt.js): `src/psbt.js`
- [Transaction broadcast](https://github.com/RaelAles/BTC/blob/main/src/broadcast.js): `src/broadcast.js`

### Network and proxy

- [Electrum client](https://github.com/RaelAles/BTC/blob/main/src/electrum.js): `src/electrum.js`
- [Worker proxy](https://github.com/RaelAles/BTC/blob/main/src/worker-proxy.js): `src/worker-proxy.js`
- [Proxy RPC](https://github.com/RaelAles/BTC/blob/main/src/proxy-rpc.js): `src/proxy-rpc.js`
- [Proxy watcher](https://github.com/RaelAles/BTC/blob/main/src/proxy-watcher.js): `src/proxy-watcher.js`

### Other components

- **Wallet operator**
- **Electrum server**

## Connections

- Wallet operator → Terminal UI: operates
- Terminal UI → Signer state: updates state (evidence: `cofre-btc/src/ui.rs`)
- Terminal UI → Screen rendering: renders through (evidence: `cofre-btc/src/ui.rs`)
- Terminal UI → Theme: uses theme (evidence: `cofre-btc/src/ui.rs`)
- Terminal I/O → Screen rendering: draws screen (evidence: `cofre-btc/src/term.rs`)
- Signer state → Mnemonic handling: validates mnemonic (evidence: `cofre-btc/src/app.rs`)
- Signer state → Account derivation: derives accounts (evidence: `cofre-btc/src/app.rs`)
- Signer state → PSBT review and signing: requests signing (evidence: `cofre-btc/src/app.rs`)
- Signer state → Secret memory: stores secrets (evidence: `cofre-btc/src/app.rs`)
- Signer state → Theme: selects theme (evidence: `cofre-btc/src/app.rs`)
- Signer state → Entropy generation: generates entropy
- Terminal UI → QR display: renders QR (evidence: `cofre-btc/src/ui.rs`)
- Account derivation → HD key derivation: derives keys (evidence: `cofre-btc/src/nucleo/contas.rs`)
- Account derivation → Mnemonic handling: uses seed (evidence: `cofre-btc/src/nucleo/contas.rs`)
- Account derivation → Address encoding: creates addresses (evidence: `cofre-btc/src/nucleo/contas.rs`)
- Mnemonic handling → Hash and KDF: derives seed (evidence: `cofre-btc/src/nucleo/bip39.rs`)
- Mnemonic handling → Secret memory: protects entropy (evidence: `cofre-btc/src/nucleo/bip39.rs`)
- HD key derivation → Hash and KDF: uses HMAC
- PSBT review and signing → PSBT parsing and finalizing: parses and signs (evidence: `cofre-btc/src/psbt.rs`)
- PSBT parsing and finalizing → Transaction encoding: reads transactions (evidence: `cofre-btc/src/nucleo/psbt.rs`)
- PSBT parsing and finalizing → Address encoding: checks scripts (evidence: `cofre-btc/src/nucleo/psbt.rs`)
- PSBT parsing and finalizing → secp256k1 curve: uses curve keys (evidence: `cofre-btc/src/nucleo/psbt.rs`)
- PSBT parsing and finalizing → ECDSA signatures: creates signatures (evidence: `cofre-btc/src/nucleo/psbt.rs`)
- secp256k1 curve → Curve fields: uses field arithmetic (evidence: `cofre-btc/src/nucleo/secp/curva.rs`)
- ECDSA signatures → secp256k1 curve: uses curve operations (evidence: `cofre-btc/src/nucleo/secp/assinatura.rs`)
- ECDSA signatures → Hash and KDF: hashes messages (evidence: `cofre-btc/src/nucleo/secp/assinatura.rs`)
- Hash and KDF → Secret memory: clears buffers (evidence: `cofre-btc/src/nucleo/hash.rs`)
- Wallet operator → Browser wallet: uses wallet
- Browser wallet → Wallet synchronization: requests sync
- Wallet synchronization → Key derivation: derives addresses (evidence: `src/wallet-sync.js`)
- Wallet synchronization → Electrum client: queries chain (evidence: `src/wallet-sync.js`)
- Wallet synchronization → Address totals: calculates totals (evidence: `src/wallet-sync.js`)
- Wallet synchronization → PSBT operations: uses PSBT data (evidence: `src/wallet-sync.js`)
- Key derivation → Bitcoin primitives: uses primitives (evidence: `src/derivation.js`)
- Address totals → Bitcoin primitives: uses scripts (evidence: `src/address-totals.js`)
- PSBT operations → Bitcoin primitives: uses primitives (evidence: `src/psbt.js`)
- Transaction broadcast → PSBT operations: handles PSBT (evidence: `src/broadcast.js`)
- Transaction broadcast → Electrum client: broadcasts via (evidence: `src/broadcast.js`)
- Electrum client → Electrum server: speaks protocol
- Worker proxy → Electrum client: uses client (evidence: `src/worker-proxy.js`)
- Worker proxy → Proxy watcher: uses watcher (evidence: `src/worker-proxy.js`)
- Worker proxy → Proxy RPC: uses RPC (evidence: `src/worker-proxy.js`)
- Proxy watcher → Electrum client: monitors servers (evidence: `src/proxy-watcher.js`)
- Proxy watcher → Proxy RPC: uses RPC (evidence: `src/proxy-watcher.js`)

## Requirements

- Node.js **22.19 or newer** and npm.
- A Cloudflare account for the Worker, the assets and the Durable Object.
- Access to Electrum servers over TLS. The default list is
  `electrum.jhoenicke.de:50002`, `e.keff.org:50002`, `fulcrum.grey.pw:51002`
  and `electrum.diynodes.com:50022`. The connection is opened in parallel
  with all of them and the first to answer wins.
- A modern browser for the Monitor BTC interface. Cofre BTC works offline in the terminal.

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
npm run sync:browser-core # generate the local derivation used by the screen
```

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
`src/` core against that JSON, importing nothing.

The official vectors live apart: `test/vectors/official-bip.json` holds values
transcribed by hand from the BIPs (BIP39, BIP49, BIP84, BIP86) and
`test/official-bip.test.mjs` runs the core against them with no
third-party oracle in between — the specification against the code. What no BIP
publishes (the BIP44 account, index `i`, the change branch) is checked against
Bitcoin Core: `npm run check:core` starts a networkless `bitcoind` on regtest,
asks for the addresses with `deriveaddresses` and compares byte by byte. It is
not part of `npm test` because Core is an external binary.

The terminal signer (`cofre-btc/`) gets the same treatment: `cargo test
--locked` runs the official vectors and the reference-crate differentials
against the Rust core; it is not part of `npm test`. The binary is exclusively
a terminal program (no CLI subcommands or arguments), reviews and signs PSBT v0
(analysis and signing match the versioned vectors byte for byte in
`tests/psbt.rs`), and has a Bitcoin Core regtest cross-sign harness in
`cofre-btc/tests/psbt_core_regtest.rs` (marked `#[ignore]`; run it with
`-- --ignored` when `bitcoind`/`bitcoin-cli` are in PATH; executed and passed
against Core 32.1).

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
instead of after it. The `fontes.css` source keeps the data URIs, but the
published CSS only points to `/fontes/`. The frame rulers already come drawn in `index.html`, so the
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
- Monitor BTC never sees a private key. The PSBT leaves unsigned and Cofre BTC
  performs the authoritative check before signing.
- The send PSBT, the CPFP child and the RBF replacement are built in the browser from the raw
  transactions; the Worker does not choose coins or change. The Worker
  still supplies the raw transactions and the estimate, and can omit data or
  lie; the local sum is checked against the balance and Cofre BTC checks the PSBT
  before signing.
- The broadcast summary is computed in the browser: it checks wallet inputs,
  values, destinations and fee, but the network validates the signatures. The
  Cofre BTC check before signing is the one that matters.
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
  with SRI (a test checks it). Versions in `devDependencies` are exact, every
  package in `package-lock.json` carries `integrity`, and CI installs with
  `npm ci --ignore-scripts`. `npm test` imports nothing, so CI runs the tests
  without executing third-party code.

## Known limitations

- **Full scan on every opening.** Without durable storage, each new session
  scans the gap of 50 again and downloads the used transactions. While the
  session is alive, later queries and notifications reuse memory.
- **Browser CPU.** Opening the screen derives about 400 addresses (8 branches
  × 50) locally and is CPU-heavy on the tab; the Worker only queries the
  scripthashes. The Durable Object only stays awake while a screen is open.
- **Gap limit.** Addresses after 50 consecutive unused ones are invisible; an
  interrupted scan shows "incomplete search" instead of a final balance.
- **Mnemonic shown in NFC.** Cofre BTC and the Monitor BTC reader work with
  normalized phrases; a phrase copied into a wallet that does not normalize may
  not produce the same seed.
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
  incoming payment, the payer's source address. Cofre BTC remains the
  authoritative signer.
- **The Worker sees scripthashes, txids, raw transactions and the signed
  transaction at broadcast**; raw transactions contain their public scripts.
  It does not receive the xpub or the derived address/pubkey list. A
  compromised Worker can still lie about data, fee or censor; the
  Cofre BTC check is the final defense before signing.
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
  vbyte. Older transactions without signaling depend on full RBF. Cofre BTC
  does not keep the original transaction: it checks and signs the replacement.
  Signaling does not stop third parties from replacing under full RBF.
