<!-- gitdiagram:start -->
<p align="right"><a href="https://raelales.com/apoiar" title="Support Rael Ales and his projects"><img src=".github/assets/support-en.svg" alt="Support me"></a></p>

## Overview

Monitor BTC is a watch-only browser wallet backed by a stateless Cloudflare Worker Electrum proxy, alongside Cofre BTC, a separate offline signer. The main flow derives wallet scripts locally, queries history and transactions, computes balances and fee-bumped spends in the browser, then gates broadcast of a signed PSBT on wallet validation and user confirmation. The graph also includes real-time refresh and the signer’s review/signing path. Some browser-to-Worker links are documented in the README; sampled excerpts do not expose every UI dispatch or implementation detail.

Main entry points: [`src/wallet-sync.js`](https://github.com/RaelAles/BTC/blob/main/src/wallet-sync.js) (Wallet scanner), [`public/app.js`](https://github.com/RaelAles/BTC/blob/main/public/app.js) (Wallet interface), [`cofre-btc/src/nucleo/contas.rs`](https://github.com/RaelAles/BTC/blob/main/cofre-btc/src/nucleo/contas.rs) (Account derivation), [`cofre-btc/src/psbt.rs`](https://github.com/RaelAles/BTC/blob/main/cofre-btc/src/psbt.rs) (PSBT review and signing)

## Diagram

```mermaid
flowchart TD

subgraph group_browser["Browser wallet"]
  node_browser_ui["Wallet interface<br/>[app.js]"]
  node_sync["Wallet scanner<br/>[wallet-sync.js]"]
  node_derivation["Address derivation<br/>[derivation.js]"]
  node_btc_core["Wallet calculations<br/>[btc-core.js]"]
  node_address_totals["Address totals<br/>[address-totals.js]"]
  node_browser_psbt["PSBT builder<br/>[psbt.js]"]
  node_broadcast_gate["Broadcast gate<br/>[broadcast.js]"]
end

subgraph group_worker["Worker proxy"]
  node_worker_api["Worker API<br/>[worker-proxy.js]"]
  node_proxy_rpc["RPC validation<br/>[proxy-rpc.js]"]
  node_proxy_watcher["Realtime watcher<br/>[proxy-watcher.js]"]
  node_electrum["Electrum client<br/>[electrum.js]"]
end

subgraph group_signer["Offline signer"]
  node_signer_ui["Signer interface<br/>[ui.rs]"]
  node_signer_app["Signer state<br/>[app.rs]"]
  node_signer_accounts["Account derivation<br/>[contas.rs]"]
  node_signer_psbt["PSBT review and signing<br/>[psbt.rs]"]
  node_signer_qr["QR exchange<br/>[qr.rs]"]
end

subgraph group_crypto["Bitcoin primitives"]
  node_bip39["Mnemonic handling<br/>[bip39.rs]"]
  node_bip32["HD key derivation<br/>[bip32.rs]"]
  node_address["Address encoding<br/>[endereco.rs]"]
  node_secp["secp256k1 arithmetic<br/>[curva.rs]"]
  node_field["Finite fields<br/>[campos.rs]"]
  node_hash["Hash primitives<br/>[hash.rs]"]
  node_secret["Secret memory<br/>[segredo.rs]"]
end

node_wallet_user(("Wallet user"))
node_electrum_server["Electrum servers"]
node_offline_operator(("Offline operator"))

node_wallet_user -->|"uses"| node_browser_ui
node_browser_ui -.->|"starts scans"| node_sync
node_sync -->|"derives scripts"| node_derivation
node_sync -->|"computes wallet data"| node_btc_core
node_sync -->|"summarizes flows"| node_address_totals
node_sync -->|"queries proxy"| node_worker_api
node_worker_api -->|"validates calls"| node_proxy_rpc
node_worker_api -->|"relays requests"| node_electrum
node_proxy_watcher -->|"maintains connection"| node_electrum
node_electrum -->|"queries"| node_electrum_server
node_electrum_server -->|"notifies changes"| node_proxy_watcher
node_browser_ui -->|"builds spend"| node_browser_psbt
node_browser_ui -->|"checks signed PSBT"| node_broadcast_gate
node_broadcast_gate -->|"broadcasts on confirm"| node_worker_api
node_offline_operator -.->|"operates"| node_signer_ui
node_signer_ui -->|"dispatches actions"| node_signer_app
node_signer_app -->|"derives accounts"| node_signer_accounts
node_signer_app -->|"requests analysis"| node_signer_psbt
node_signer_ui -->|"renders QR exchange"| node_signer_qr
node_signer_accounts -->|"derives keys"| node_bip32
node_signer_accounts -->|"encodes addresses"| node_address
node_signer_accounts -->|"uses mnemonic"| node_bip39
node_signer_psbt -->|"signs inputs"| node_secp
node_signer_psbt -->|"checks scripts"| node_address
node_bip39 -->|"checksums and derives seed"| node_hash
node_secp -->|"uses field arithmetic"| node_field
node_signer_psbt -->|"opens signing keys"| node_secret

click node_browser_ui "https://github.com/RaelAles/BTC/blob/main/public/app.js"
click node_sync "https://github.com/RaelAles/BTC/blob/main/src/wallet-sync.js"
click node_derivation "https://github.com/RaelAles/BTC/blob/main/src/derivation.js"
click node_btc_core "https://github.com/RaelAles/BTC/blob/main/src/btc-core.js"
click node_address_totals "https://github.com/RaelAles/BTC/blob/main/src/address-totals.js"
click node_browser_psbt "https://github.com/RaelAles/BTC/blob/main/src/psbt.js"
click node_broadcast_gate "https://github.com/RaelAles/BTC/blob/main/src/broadcast.js"
click node_worker_api "https://github.com/RaelAles/BTC/blob/main/src/worker-proxy.js"
click node_proxy_rpc "https://github.com/RaelAles/BTC/blob/main/src/proxy-rpc.js"
click node_proxy_watcher "https://github.com/RaelAles/BTC/blob/main/src/proxy-watcher.js"
click node_electrum "https://github.com/RaelAles/BTC/blob/main/src/electrum.js"
click node_signer_ui "https://github.com/RaelAles/BTC/blob/main/cofre-btc/src/ui.rs"
click node_signer_app "https://github.com/RaelAles/BTC/blob/main/cofre-btc/src/app.rs"
click node_signer_accounts "https://github.com/RaelAles/BTC/blob/main/cofre-btc/src/nucleo/contas.rs"
click node_signer_psbt "https://github.com/RaelAles/BTC/blob/main/cofre-btc/src/psbt.rs"
click node_signer_qr "https://github.com/RaelAles/BTC/blob/main/cofre-btc/src/qr.rs"
click node_bip39 "https://github.com/RaelAles/BTC/blob/main/cofre-btc/src/nucleo/bip39.rs"
click node_bip32 "https://github.com/RaelAles/BTC/blob/main/cofre-btc/src/nucleo/bip32.rs"
click node_address "https://github.com/RaelAles/BTC/blob/main/cofre-btc/src/nucleo/endereco.rs"
click node_secp "https://github.com/RaelAles/BTC/blob/main/cofre-btc/src/nucleo/secp/curva.rs"
click node_field "https://github.com/RaelAles/BTC/blob/main/cofre-btc/src/nucleo/secp/campos.rs"
click node_hash "https://github.com/RaelAles/BTC/blob/main/cofre-btc/src/nucleo/hash.rs"
click node_secret "https://github.com/RaelAles/BTC/blob/main/cofre-btc/src/nucleo/segredo.rs"

classDef toneNeutral fill:#f8fafc,stroke:#334155,stroke-width:1.5px,color:#0f172a
classDef toneBlue fill:#dbeafe,stroke:#2563eb,stroke-width:1.5px,color:#172554
classDef toneAmber fill:#fef3c7,stroke:#d97706,stroke-width:1.5px,color:#78350f
classDef toneMint fill:#dcfce7,stroke:#16a34a,stroke-width:1.5px,color:#14532d
classDef toneRose fill:#ffe4e6,stroke:#e11d48,stroke-width:1.5px,color:#881337
classDef toneIndigo fill:#e0e7ff,stroke:#4f46e5,stroke-width:1.5px,color:#312e81
classDef toneTeal fill:#ccfbf1,stroke:#0f766e,stroke-width:1.5px,color:#134e4a
class node_browser_ui,node_sync,node_derivation,node_btc_core,node_address_totals,node_browser_psbt,node_broadcast_gate,node_wallet_user toneBlue
class node_worker_api,node_proxy_rpc,node_proxy_watcher,node_electrum toneAmber
class node_signer_ui,node_signer_app,node_signer_accounts,node_signer_psbt,node_signer_qr,node_electrum_server toneMint
class node_bip39,node_bip32,node_address,node_secp,node_field,node_hash,node_secret toneRose
class node_offline_operator toneIndigo
```

## Components

### Browser wallet

- [Wallet interface](https://github.com/RaelAles/BTC/blob/main/public/app.js): `public/app.js`
- [Wallet scanner](https://github.com/RaelAles/BTC/blob/main/src/wallet-sync.js): `src/wallet-sync.js`
- [Address derivation](https://github.com/RaelAles/BTC/blob/main/src/derivation.js): `src/derivation.js`
- [Wallet calculations](https://github.com/RaelAles/BTC/blob/main/src/btc-core.js): `src/btc-core.js`
- [Address totals](https://github.com/RaelAles/BTC/blob/main/src/address-totals.js): `src/address-totals.js`
- [PSBT builder](https://github.com/RaelAles/BTC/blob/main/src/psbt.js): `src/psbt.js`
- [Broadcast gate](https://github.com/RaelAles/BTC/blob/main/src/broadcast.js): `src/broadcast.js`

### Worker proxy

- [Worker API](https://github.com/RaelAles/BTC/blob/main/src/worker-proxy.js): `src/worker-proxy.js`
- [RPC validation](https://github.com/RaelAles/BTC/blob/main/src/proxy-rpc.js): `src/proxy-rpc.js`
- [Realtime watcher](https://github.com/RaelAles/BTC/blob/main/src/proxy-watcher.js): `src/proxy-watcher.js`
- [Electrum client](https://github.com/RaelAles/BTC/blob/main/src/electrum.js): `src/electrum.js`

### Offline signer

- [Signer interface](https://github.com/RaelAles/BTC/blob/main/cofre-btc/src/ui.rs): `cofre-btc/src/ui.rs`
- [Signer state](https://github.com/RaelAles/BTC/blob/main/cofre-btc/src/app.rs): `cofre-btc/src/app.rs`
- [Account derivation](https://github.com/RaelAles/BTC/blob/main/cofre-btc/src/nucleo/contas.rs): `cofre-btc/src/nucleo/contas.rs`
- [PSBT review and signing](https://github.com/RaelAles/BTC/blob/main/cofre-btc/src/psbt.rs): `cofre-btc/src/psbt.rs`
- [QR exchange](https://github.com/RaelAles/BTC/blob/main/cofre-btc/src/qr.rs): `cofre-btc/src/qr.rs`

### Bitcoin primitives

- [Mnemonic handling](https://github.com/RaelAles/BTC/blob/main/cofre-btc/src/nucleo/bip39.rs): `cofre-btc/src/nucleo/bip39.rs`
- [HD key derivation](https://github.com/RaelAles/BTC/blob/main/cofre-btc/src/nucleo/bip32.rs): `cofre-btc/src/nucleo/bip32.rs`
- [Address encoding](https://github.com/RaelAles/BTC/blob/main/cofre-btc/src/nucleo/endereco.rs): `cofre-btc/src/nucleo/endereco.rs`
- [secp256k1 arithmetic](https://github.com/RaelAles/BTC/blob/main/cofre-btc/src/nucleo/secp/curva.rs): `cofre-btc/src/nucleo/secp/curva.rs`
- [Finite fields](https://github.com/RaelAles/BTC/blob/main/cofre-btc/src/nucleo/secp/campos.rs): `cofre-btc/src/nucleo/secp/campos.rs`
- [Hash primitives](https://github.com/RaelAles/BTC/blob/main/cofre-btc/src/nucleo/hash.rs): `cofre-btc/src/nucleo/hash.rs`
- [Secret memory](https://github.com/RaelAles/BTC/blob/main/cofre-btc/src/nucleo/segredo.rs): `cofre-btc/src/nucleo/segredo.rs`

### Other components

- **Wallet user**
- **Electrum servers**
- **Offline operator**

## Connections

- Wallet user → Wallet interface: uses (evidence: `README.md`)
- Wallet interface → Wallet scanner: starts scans
- Wallet scanner → Address derivation: derives scripts (evidence: `src/wallet-sync.js`)
- Wallet scanner → Wallet calculations: computes wallet data (evidence: `README.md`)
- Wallet scanner → Address totals: summarizes flows (evidence: `src/wallet-sync.js`)
- Wallet scanner → Worker API: queries proxy (evidence: `README.md`)
- Worker API → RPC validation: validates calls (evidence: `src/worker-proxy.js`)
- Worker API → Electrum client: relays requests (evidence: `src/worker-proxy.js`)
- Realtime watcher → Electrum client: maintains connection (evidence: `src/proxy-watcher.js`)
- Electrum client → Electrum servers: queries (evidence: `README.md`)
- Electrum servers → Realtime watcher: notifies changes (evidence: `README.md`)
- Wallet interface → PSBT builder: builds spend (evidence: `README.md`)
- Wallet interface → Broadcast gate: checks signed PSBT (evidence: `README.md`)
- Broadcast gate → Worker API: broadcasts on confirm (evidence: `README.md`)
- Offline operator → Signer interface: operates
- Signer interface → Signer state: dispatches actions (evidence: `cofre-btc/src/ui.rs`)
- Signer state → Account derivation: derives accounts (evidence: `cofre-btc/src/app.rs`)
- Signer state → PSBT review and signing: requests analysis (evidence: `cofre-btc/src/app.rs`)
- Signer interface → QR exchange: renders QR exchange (evidence: `cofre-btc/src/ui.rs`)
- Account derivation → HD key derivation: derives keys (evidence: `cofre-btc/src/nucleo/contas.rs`)
- Account derivation → Address encoding: encodes addresses (evidence: `cofre-btc/src/nucleo/contas.rs`)
- Account derivation → Mnemonic handling: uses mnemonic (evidence: `cofre-btc/src/nucleo/contas.rs`)
- PSBT review and signing → secp256k1 arithmetic: signs inputs (evidence: `cofre-btc/src/psbt.rs`)
- PSBT review and signing → Address encoding: checks scripts (evidence: `cofre-btc/src/psbt.rs`)
- Mnemonic handling → Hash primitives: checksums and derives seed (evidence: `cofre-btc/src/nucleo/bip39.rs`)
- secp256k1 arithmetic → Finite fields: uses field arithmetic (evidence: `cofre-btc/src/nucleo/secp/curva.rs`)
- PSBT review and signing → Secret memory: opens signing keys (evidence: `cofre-btc/src/psbt.rs`)
<!-- gitdiagram:end -->
