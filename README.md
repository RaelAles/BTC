<p align="right"><a href="https://raelales.com/apoiar" title="Support Rael Ales and his projects"><img src=".github/assets/support-en.svg" alt="Support me"></a></p>

# BTC

Watch-only Bitcoin wallet on Cloudflare Workers: paste an xpub to see balance, receive addresses and history via Electrum, build PSBTs, accelerate transactions with CPFP, and broadcast only transactions signed offline in Cofre BTC. No database, no private keys. The repository contains two complementary experiences: a JavaScript wallet service with browser-facing assets, and `cofre-btc`, a Rust terminal signer. Homepage: [btc.raelales.com](https://btc.raelales.com).

## Features

- **Watch-only wallet** — paste an xpub to view balance, receive addresses and transaction history; no private keys and no database.
- **Electrum-backed sync** — chain queries and history retrieval through an Electrum client, with a Worker proxy layer that monitors Electrum servers and exposes proxy RPC.
- **PSBT workflow** — build PSBTs in the web wallet and review/parse/finalize them in the Rust signer.
- **CPFP acceleration** — accelerate unconfirmed transactions via child-pays-for-parent.
- **Offline signing boundary** — the web service broadcasts only transactions signed offline in Cofre BTC.
- **Rust terminal signer (`cofre-btc`)** — terminal UI with themes and QR display, entropy/mnemonic handling (BIP39), HD derivation (BIP32; BIP44/49/84/86), address encoding, and a self-contained Bitcoin core (hash/KDF, secret memory, secp256k1 curve, ECDSA signatures, transaction encoding, sighash).
- **Browser wallet runtime** — local wallet module, key derivation, Bitcoin primitives, address totals, PSBT operations and transaction broadcast.
- **Extensive test suite** — Node tests for wallet, proxy, RBF, coin selection, cross-type signing, QR, HTTP surface, security headers, SRI integrity and build/assets; Rust tests with BIP39/BIP32/BIP341/PSBT vectors, differential and conformance tests.

## Architecture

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

The system is split into two runtimes connected only by PSBTs. The **Rust signer** (`cofre-btc`) is a terminal application: the UI layer renders screens and themes, drives the signer state in `app.rs`, and displays QRs; the state validates mnemonics (BIP39), derives accounts and HD keys (BIP32), encodes addresses, and hands PSBTs to the PSBT module, which parses, finalizes and signs them using the in-crate Bitcoin core (secp256k1 arithmetic, ECDSA, hashing/KDF and secret memory protection). The **JavaScript wallet runtime** runs in the browser and on Cloudflare Workers: `wallet-local.js` requests synchronization from `wallet-sync.js`, which derives addresses, computes address totals, and queries the chain through the Electrum client; `psbt.js` builds PSBT data for offline signing, and `broadcast.js` broadcasts signed transactions via Electrum. The **Worker proxy** fronts Electrum access using the client, a server watcher and an RPC layer, and forwards only offline-signed transactions to the network.

## Project structure

```
.
├── cofre-btc/            # Rust terminal signer crate
│   ├── Cargo.toml
│   ├── src/              # app.rs, ui.rs, tela.rs, tema.rs, term.rs, psbt.rs, qr.rs, ...
│   │   └── nucleo/       # bip32, bip39, contas, endereco, psbt, tx, sighash, hash, segredo, secp/
│   ├── tests/            # BIP/PSBT vectors, differential and conformance tests
│   └── tools/            # reproducible build and vector-generation scripts
├── public/               # browser assets, wallet-local.js, qr-local.js, PWA/icons, dist/
├── src/                  # JS runtime: wallet-sync, btc-core, derivation, psbt, broadcast, electrum, proxy
├── scripts/              # asset/icon builds, core concordance check, oracle vector generation
├── test/                 # Node test suite and fixtures
├── wrangler.jsonc        # Cloudflare Workers configuration
├── package.json
└── LICENSE
```

## Requirements

- **Node.js `>=22.19.0`** (enforced in `package.json`).
- **Rust toolchain (Cargo)** to build or test the `cofre-btc` crate.
- **Wrangler** (installed as a dev dependency) for local Worker development and deployment.
- Access to an **Electrum server** for chain data and broadcast.

## Installation

```bash
npm install
```

This installs the dev toolchain used by the build, test and development scripts: `wrangler`, `esbuild`, `bitcoinjs-lib`, `@noble/curves` and `@scure/bip32`.

## Usage

All commands come from `package.json`:

| Command | Description |
| --- | --- |
| `npm run build` | Build browser assets into `public/dist/` via `scripts/build-assets.mjs`. |
| `npm run dev` | Build assets (`predev`) and start the Worker locally with `wrangler dev`. |
| `npm run deploy` | Build assets (`predeploy`) and deploy the Worker with `wrangler deploy`. |
| `npm test` | Run the Node test suite (`test/*.test.mjs`). |
| `npm run test:build` | Run the build tests (`test/build/*.test.mjs`). |
| `npm run check:assets` | Verify built assets are up to date (`build-assets.mjs --check`). |
| `npm run check:core` | Check core concordance between Rust and JavaScript implementations. |
| `npm run icons` | Regenerate PWA icons. |
| `npm run oracle:vetores` | Generate oracle test vectors. |
| `npm run sync:browser-core` | Synchronize the browser core from source modules. |

## Configuration

Cloudflare Workers settings live in `wrangler.jsonc`, consumed by Wrangler. Build and sync behavior is driven by the scripts under `scripts/`. The repository context documents no environment variables.

## License

MIT License — Copyright (c) 2026 Rael Ales. See [`LICENSE`](LICENSE).
