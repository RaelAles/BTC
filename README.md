<!-- gitdiagram:start -->
<p align="right"><a href="https://raelales.com/apoiar" title="Support Rael Ales and his projects"><img src=".github/assets/support-en.svg" alt="Support me"></a></p>

## Overview

Monitor BTC is a browser-based, watch-only Bitcoin wallet backed by a Cloudflare Worker that proxies Electrum; the separate Cofre BTC application is its offline signer. The main workflow derives wallet scripts in the browser, queries Electrum through the Worker, computes wallet state and transaction proposals locally, then validates signed PSBTs before broadcast. The README documents several browser capabilities beyond the sampled excerpts; relationships for those are cited to it. Some signer internals are only indexed, so uncertain links are omitted.

Main entry points: [`src/wallet-sync.js`](https://github.com/RaelAles/BTC/blob/main/src/wallet-sync.js) (Wallet scanner), [`cofre-btc/src/app.rs`](https://github.com/RaelAles/BTC/blob/main/cofre-btc/src/app.rs) (Signer workflow), [`cofre-btc/src/psbt.rs`](https://github.com/RaelAles/BTC/blob/main/cofre-btc/src/psbt.rs) (PSBT review and signing), [`src/electrum.js`](https://github.com/RaelAles/BTC/blob/main/src/electrum.js) (Electrum client)

## Diagram (Mermaid)

```mermaid
flowchart TD

subgraph group_browser["Browser wallet"]
  node_browser_ui["Wallet interface<br/>[app.js]"]
  node_wallet_sync["Wallet scanner<br/>[wallet-sync.js]"]
  node_derivation["Address derivation<br/>[derivation.js]"]
  node_btc_core["Wallet calculations<br/>[btc-core.js]"]
  node_address_totals["History totals<br/>[address-totals.js]"]
  node_browser_psbt["PSBT builder<br/>[psbt.js]"]
  node_broadcast_gate["Broadcast validation<br/>[broadcast.js]"]
end

subgraph group_worker["Worker proxy"]
  node_worker_api["Worker routes<br/>[worker-proxy.js]"]
  node_rpc_validation["RPC validation<br/>[proxy-rpc.js]"]
  node_electrum_client["Electrum client<br/>[electrum.js]"]
  node_proxy_watcher["Live watcher<br/>[proxy-watcher.js]"]
end

subgraph group_signer["Offline signer"]
  node_signer_ui["Signer interface<br/>[ui.rs]"]
  node_signer_state["Signer workflow<br/>[app.rs]"]
  node_signer_psbt["PSBT review and signing<br/>[psbt.rs]"]
  node_qr["QR exchange<br/>[qr.rs]"]
end

subgraph group_crypto["Bitcoin primitives"]
  node_accounts["Account derivation<br/>[contas.rs]"]
  node_bip39["Mnemonic handling<br/>[bip39.rs]"]
  node_bip32["HD key derivation<br/>[bip32.rs]"]
  node_addresses["Address encoding<br/>[endereco.rs]"]
  node_hashing["Hashes and KDFs<br/>[hash.rs]"]
  node_field_math["Curve field math<br/>[campos.rs]"]
  node_curve["secp256k1 curve<br/>[curva.rs]"]
  node_secrets["Secret memory<br/>[segredo.rs]"]
end

node_user(("Wallet user"))
node_electrum_servers(("Electrum servers"))

node_user -->|"uses"| node_browser_ui
node_browser_ui -->|"scans wallet"| node_wallet_sync
node_wallet_sync -->|"derives scripts"| node_derivation
node_wallet_sync -->|"queries proxy"| node_electrum_client
node_wallet_sync -->|"computes totals"| node_address_totals
node_wallet_sync -->|"builds proposals"| node_browser_psbt
node_wallet_sync -->|"uses primitives"| node_btc_core
node_browser_ui -->|"validates signed PSBT"| node_broadcast_gate
node_broadcast_gate -->|"checks PSBT"| node_browser_psbt
node_broadcast_gate -->|"broadcasts after confirmation"| node_electrum_client
node_browser_ui -->|"sends proxy requests"| node_worker_api
node_worker_api -->|"validates calls"| node_rpc_validation
node_worker_api -->|"routes subscriptions"| node_proxy_watcher
node_worker_api -->|"relays requests"| node_electrum_client
node_electrum_client -->|"queries"| node_electrum_servers
node_proxy_watcher -->|"reuses connection"| node_electrum_client
node_user -->|"uses offline signer"| node_signer_ui
node_signer_ui -->|"drives workflow"| node_signer_state
node_signer_state -->|"handles mnemonic"| node_bip39
node_signer_state -->|"derives accounts"| node_accounts
node_signer_state -->|"requests review and signing"| node_signer_psbt
node_signer_ui -->|"renders QR exchange"| node_qr
node_accounts -->|"derives keys"| node_bip32
node_accounts -->|"encodes addresses"| node_addresses
node_bip39 -->|"uses hashes"| node_hashing
node_signer_psbt -->|"matches wallet accounts"| node_accounts
node_signer_psbt -->|"signs inputs"| node_curve
node_curve -->|"uses field operations"| node_field_math
node_signer_psbt -->|"computes signature hashes"| node_hashing
node_signer_state -->|"holds secret state"| node_secrets
node_signer_psbt -->|"opens keys for signing"| node_secrets

click node_browser_ui "https://github.com/RaelAles/BTC/blob/main/public/app.js"
click node_wallet_sync "https://github.com/RaelAles/BTC/blob/main/src/wallet-sync.js"
click node_derivation "https://github.com/RaelAles/BTC/blob/main/src/derivation.js"
click node_btc_core "https://github.com/RaelAles/BTC/blob/main/src/btc-core.js"
click node_address_totals "https://github.com/RaelAles/BTC/blob/main/src/address-totals.js"
click node_browser_psbt "https://github.com/RaelAles/BTC/blob/main/src/psbt.js"
click node_broadcast_gate "https://github.com/RaelAles/BTC/blob/main/src/broadcast.js"
click node_worker_api "https://github.com/RaelAles/BTC/blob/main/src/worker-proxy.js"
click node_rpc_validation "https://github.com/RaelAles/BTC/blob/main/src/proxy-rpc.js"
click node_electrum_client "https://github.com/RaelAles/BTC/blob/main/src/electrum.js"
click node_proxy_watcher "https://github.com/RaelAles/BTC/blob/main/src/proxy-watcher.js"
click node_signer_ui "https://github.com/RaelAles/BTC/blob/main/cofre-btc/src/ui.rs"
click node_signer_state "https://github.com/RaelAles/BTC/blob/main/cofre-btc/src/app.rs"
click node_signer_psbt "https://github.com/RaelAles/BTC/blob/main/cofre-btc/src/psbt.rs"
click node_qr "https://github.com/RaelAles/BTC/blob/main/cofre-btc/src/qr.rs"
click node_accounts "https://github.com/RaelAles/BTC/blob/main/cofre-btc/src/nucleo/contas.rs"
click node_bip39 "https://github.com/RaelAles/BTC/blob/main/cofre-btc/src/nucleo/bip39.rs"
click node_bip32 "https://github.com/RaelAles/BTC/blob/main/cofre-btc/src/nucleo/bip32.rs"
click node_addresses "https://github.com/RaelAles/BTC/blob/main/cofre-btc/src/nucleo/endereco.rs"
click node_hashing "https://github.com/RaelAles/BTC/blob/main/cofre-btc/src/nucleo/hash.rs"
click node_field_math "https://github.com/RaelAles/BTC/blob/main/cofre-btc/src/nucleo/secp/campos.rs"
click node_curve "https://github.com/RaelAles/BTC/blob/main/cofre-btc/src/nucleo/secp/curva.rs"
click node_secrets "https://github.com/RaelAles/BTC/blob/main/cofre-btc/src/nucleo/segredo.rs"

classDef toneNeutral fill:#f8fafc,stroke:#334155,stroke-width:1.5px,color:#0f172a
classDef toneBlue fill:#dbeafe,stroke:#2563eb,stroke-width:1.5px,color:#172554
classDef toneAmber fill:#fef3c7,stroke:#d97706,stroke-width:1.5px,color:#78350f
classDef toneMint fill:#dcfce7,stroke:#16a34a,stroke-width:1.5px,color:#14532d
classDef toneRose fill:#ffe4e6,stroke:#e11d48,stroke-width:1.5px,color:#881337
classDef toneIndigo fill:#e0e7ff,stroke:#4f46e5,stroke-width:1.5px,color:#312e81
classDef toneTeal fill:#ccfbf1,stroke:#0f766e,stroke-width:1.5px,color:#134e4a
class node_browser_ui,node_wallet_sync,node_derivation,node_btc_core,node_address_totals,node_browser_psbt,node_broadcast_gate,node_user toneBlue
class node_worker_api,node_rpc_validation,node_electrum_client,node_proxy_watcher toneAmber
class node_signer_ui,node_signer_state,node_signer_psbt,node_qr,node_electrum_servers toneMint
class node_accounts,node_bip39,node_bip32,node_addresses,node_hashing,node_field_math,node_curve,node_secrets toneRose
```

## Components

### Browser wallet

- [Wallet interface](https://github.com/RaelAles/BTC/blob/main/public/app.js): `public/app.js`
- [Wallet scanner](https://github.com/RaelAles/BTC/blob/main/src/wallet-sync.js): `src/wallet-sync.js`
- [Address derivation](https://github.com/RaelAles/BTC/blob/main/src/derivation.js): `src/derivation.js`
- [Wallet calculations](https://github.com/RaelAles/BTC/blob/main/src/btc-core.js): `src/btc-core.js`
- [History totals](https://github.com/RaelAles/BTC/blob/main/src/address-totals.js): `src/address-totals.js`
- [PSBT builder](https://github.com/RaelAles/BTC/blob/main/src/psbt.js): `src/psbt.js`
- [Broadcast validation](https://github.com/RaelAles/BTC/blob/main/src/broadcast.js): `src/broadcast.js`

### Worker proxy

- [Worker routes](https://github.com/RaelAles/BTC/blob/main/src/worker-proxy.js): `src/worker-proxy.js`
- [RPC validation](https://github.com/RaelAles/BTC/blob/main/src/proxy-rpc.js): `src/proxy-rpc.js`
- [Electrum client](https://github.com/RaelAles/BTC/blob/main/src/electrum.js): `src/electrum.js`
- [Live watcher](https://github.com/RaelAles/BTC/blob/main/src/proxy-watcher.js): `src/proxy-watcher.js`

### Offline signer

- [Signer interface](https://github.com/RaelAles/BTC/blob/main/cofre-btc/src/ui.rs): `cofre-btc/src/ui.rs`
- [Signer workflow](https://github.com/RaelAles/BTC/blob/main/cofre-btc/src/app.rs): `cofre-btc/src/app.rs`
- [PSBT review and signing](https://github.com/RaelAles/BTC/blob/main/cofre-btc/src/psbt.rs): `cofre-btc/src/psbt.rs`
- [QR exchange](https://github.com/RaelAles/BTC/blob/main/cofre-btc/src/qr.rs): `cofre-btc/src/qr.rs`

### Bitcoin primitives

- [Account derivation](https://github.com/RaelAles/BTC/blob/main/cofre-btc/src/nucleo/contas.rs): `cofre-btc/src/nucleo/contas.rs`
- [Mnemonic handling](https://github.com/RaelAles/BTC/blob/main/cofre-btc/src/nucleo/bip39.rs): `cofre-btc/src/nucleo/bip39.rs`
- [HD key derivation](https://github.com/RaelAles/BTC/blob/main/cofre-btc/src/nucleo/bip32.rs): `cofre-btc/src/nucleo/bip32.rs`
- [Address encoding](https://github.com/RaelAles/BTC/blob/main/cofre-btc/src/nucleo/endereco.rs): `cofre-btc/src/nucleo/endereco.rs`
- [Hashes and KDFs](https://github.com/RaelAles/BTC/blob/main/cofre-btc/src/nucleo/hash.rs): `cofre-btc/src/nucleo/hash.rs`
- [Curve field math](https://github.com/RaelAles/BTC/blob/main/cofre-btc/src/nucleo/secp/campos.rs): `cofre-btc/src/nucleo/secp/campos.rs`
- [secp256k1 curve](https://github.com/RaelAles/BTC/blob/main/cofre-btc/src/nucleo/secp/curva.rs): `cofre-btc/src/nucleo/secp/curva.rs`
- [Secret memory](https://github.com/RaelAles/BTC/blob/main/cofre-btc/src/nucleo/segredo.rs): `cofre-btc/src/nucleo/segredo.rs`

### Other components

- **Wallet user**
- **Electrum servers**

## Connections

- Wallet user → Wallet interface: uses (evidence: `README.md`)
- Wallet interface → Wallet scanner: scans wallet (evidence: `README.md`)
- Wallet scanner → Address derivation: derives scripts (evidence: `src/wallet-sync.js`)
- Wallet scanner → Electrum client: queries proxy (evidence: `src/wallet-sync.js`)
- Wallet scanner → History totals: computes totals (evidence: `src/wallet-sync.js`)
- Wallet scanner → PSBT builder: builds proposals (evidence: `src/wallet-sync.js`)
- Wallet scanner → Wallet calculations: uses primitives (evidence: `src/wallet-sync.js`)
- Wallet interface → Broadcast validation: validates signed PSBT (evidence: `README.md`)
- Broadcast validation → PSBT builder: checks PSBT (evidence: `src/broadcast.js`)
- Broadcast validation → Electrum client: broadcasts after confirmation (evidence: `README.md`)
- Wallet interface → Worker routes: sends proxy requests (evidence: `README.md`)
- Worker routes → RPC validation: validates calls (evidence: `src/worker-proxy.js`)
- Worker routes → Live watcher: routes subscriptions (evidence: `src/worker-proxy.js`)
- Worker routes → Electrum client: relays requests (evidence: `src/worker-proxy.js`)
- Electrum client → Electrum servers: queries (evidence: `README.md`)
- Live watcher → Electrum client: reuses connection (evidence: `src/proxy-watcher.js`)
- Wallet user → Signer interface: uses offline signer (evidence: `README.md`)
- Signer interface → Signer workflow: drives workflow (evidence: `cofre-btc/src/ui.rs`)
- Signer workflow → Mnemonic handling: handles mnemonic (evidence: `cofre-btc/src/app.rs`)
- Signer workflow → Account derivation: derives accounts (evidence: `cofre-btc/src/app.rs`)
- Signer workflow → PSBT review and signing: requests review and signing (evidence: `cofre-btc/src/app.rs`)
- Signer interface → QR exchange: renders QR exchange (evidence: `cofre-btc/src/ui.rs`)
- Account derivation → HD key derivation: derives keys (evidence: `cofre-btc/src/nucleo/contas.rs`)
- Account derivation → Address encoding: encodes addresses (evidence: `cofre-btc/src/nucleo/contas.rs`)
- Mnemonic handling → Hashes and KDFs: uses hashes (evidence: `cofre-btc/src/nucleo/bip39.rs`)
- PSBT review and signing → Account derivation: matches wallet accounts (evidence: `cofre-btc/src/psbt.rs`)
- PSBT review and signing → secp256k1 curve: signs inputs (evidence: `cofre-btc/src/psbt.rs`)
- secp256k1 curve → Curve field math: uses field operations (evidence: `cofre-btc/src/nucleo/secp/curva.rs`)
- PSBT review and signing → Hashes and KDFs: computes signature hashes
- Signer workflow → Secret memory: holds secret state (evidence: `cofre-btc/src/app.rs`)
- PSBT review and signing → Secret memory: opens keys for signing (evidence: `cofre-btc/src/psbt.rs`)
<!-- gitdiagram:end -->
