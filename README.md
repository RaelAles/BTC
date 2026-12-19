<p align="right"><a href="https://raelales.com/apoiar" title="Support Rael Ales and his projects"><img src=".github/assets/support-en.svg" alt="Support me"></a></p>

# BTC

A watch-only Bitcoin wallet that never stores private keys. Paste a public wallet key to see balances, receive addresses and history, prepare transactions, and broadcast only transactions signed offline.

## Technical description

### Commands

- Install build/validation dependencies without lifecycle scripts: `npm ci --ignore-scripts`.
- Run the JavaScript test suite without installing dependencies: `npm test` (CI runs this before `npm ci`; `test/no-third-party.test.mjs` enforces the no-third-party boundary).
- Run a single JavaScript test file: `node --test test/<name>.test.mjs`.
- Rebuild and verify minified assets and SRI: `npm run test:build` (requires esbuild from `npm ci`).
- Audit high-severity dependencies: `npm audit --audit-level=high`.
- Validate the Worker bundle/config without publishing: `npx wrangler deploy --dry-run --outdir /tmp/wrangler-dist`.
- Run the Rust signer tests: `cargo test --manifest-path cofre-btc/Cargo.toml`.
- Run one Rust integration test: `cargo test --manifest-path cofre-btc/Cargo.toml --test psbt`.
- Run the ignored Bitcoin Core regtest cross-signing test: `cargo test --manifest-path cofre-btc/Cargo.toml --test psbt_core_regtest -- --ignored --nocapture` (requires `bitcoind` and `bitcoin-cli` in `PATH`).
- Reproducible release tooling: `cofre-btc/tools/build-repro.sh` and `cofre-btc/tools/verificar-build-repro.sh`.

### Architecture

#### JavaScript watch-only wallet

The web wallet runs on Cloudflare Workers with a browser frontend and an Electrum proxy for chain access. The browser code lives in `public/` (`app.js`, `wallet-local.js`, local QR support), while shared runtime logic lives in `src/` for key derivation, Bitcoin primitives, address totals, PSBT handling, broadcasting, wallet synchronization, and Electrum communication. The Worker proxy layer (`src/worker-proxy.js`, `proxy-rpc.js`, `proxy-watcher.js`) handles Electrum access.

The wallet is watch-only: it derives and monitors addresses from a pasted public wallet key, queries chain history through Electrum, builds PSBTs, and can accelerate transactions with CPFP. It has no database and no private keys; it only broadcasts transactions signed offline.

Minified browser assets under `public/dist` and their SRI values are build outputs checked by `npm run test:build`; edit the source assets, not generated outputs.

#### Rust offline signer (Cofre BTC)

`cofre-btc/` is a separate terminal-only signer for offline PSBT v0 signing. It has no CLI subcommands or arguments: all input comes from the terminal UI. State lives in `src/app.rs`, with terminal rendering and interaction in `ui.rs`, `tela.rs`, `tema.rs`, and `term.rs`; PSBT review/signing is in `src/psbt.rs`.

The signer implements its own Bitcoin primitives in `src/nucleo/`: hashing/KDF, base58/base64/bech32, BIP39/BIP32, account derivation, address encoding, secp256k1, sighash, transaction encoding, PSBT parsing/finalizing, and secret-memory handling. ECDSA (RFC 6979) and Schnorr (BIP 340) signing are done locally. The process is amnesic: it reads and writes no wallet files, and secrets are kept in memory and cleared when no longer needed.

#### Dependency and compatibility invariants

- `cofre-btc` intentionally has empty `[dependencies]`; `tests/nucleo_sem_dependencias.rs` and CI enforce that no runtime third-party code enters the signer. Crate dev-dependencies (`bitcoin`, `secp256k1`, `bip39`, `serde_json`) are only test oracles for differential and vector tests.
- Rust release builds are reproducible with a pinned toolchain and locked dependencies; the release workflow uses Rust 1.100.1 and the `x86_64-unknown-linux-musl` target.
- JavaScript tests must not import third-party packages; CI runs `npm test` before installing dependencies, and vector/oracle data lives under `test/vectors/` and `cofre-btc/tests/data/`.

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
