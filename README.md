<p align="right"><a href="https://raelales.com/apoiar" title="Support Rael Ales and his projects"><img src=".github/assets/support-en.svg" alt="Support me"></a></p>

# BTC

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
npm run dev / npm run deploy              # wrangler dev / deploy
npm run sync:browser-core                 # sync browser core
npm run oracle:vetores                    # regenerate oracle vectors

cd cofre-btc
cargo test                                # full Rust suite (includes telas.rs)
cargo test --test psbt                    # one Rust test target
cargo test --test psbt_core_regtest -- --ignored --nocapture  # requires bitcoind/bitcoin-cli
tools/build-repro.sh                      # reproducible binary build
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
