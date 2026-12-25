<p align="right"><a href="https://raelales.com/apoiar" title="Support Rael Ales and his projects"><img src=".github/assets/support-en.svg" alt="Support me"></a></p>

# cofre-btc

A standalone offline Bitcoin signing tool that runs entirely in the terminal. It generates or restores a wallet from a seed phrase, shows addresses and QR codes, and lets you review and sign Bitcoin transactions without any internet connection or third-party code.

## Commands

The crate has no normal dependencies (`[dependencies]` is empty on purpose) and pins exact versions for its test-only dev-dependencies; `Cargo.lock` is committed and the release build is done offline with the lockfile (`rustc 1.100.1` is the reference toolchain).

```bash
cargo test --locked                          # full suite
cargo test --locked --release                # same suite in release profile
cargo fmt --check                            # formatting check
cargo clippy --locked --all-targets -- -D warnings   # lint, warnings as errors
cargo test --locked --test psbt              # one integration test binary
cargo test --locked --test psbt analise_e_assinatura_batem_com_os_vetores   # single test
cargo test --locked --test bip39_bip32_endereco -- --nocapture
cargo run --locked                           # starts the TUI
cargo build --release --locked --offline     # reproducible release build
cargo tree -e normal --prefix none | wc -l   # must print 1 (no third-party crates)
```

The binary is TUI-only: it accepts no subcommands and any argument is refused with exit code 2.

Bitcoin Core cross-signing checks live in an ignored test (requires `bitcoind`/`bitcoin-cli` in `PATH`):

```bash
cargo test --locked --test psbt_core_regtest -- --ignored --nocapture
tools/build-repro.sh build                   # writes build/cofre-btc and build/cofre-btc.sha256
tools/verificar-build-repro.sh               # builds two copies and compares hashes
```

Formatting and clippy run with the default Rust toolchain settings, as in CI (`.github/workflows/ci.yml`).

## Architecture

`src/lib.rs` re-exports every module so integration tests can drive the state machine and the crypto core directly; `src/main.rs` is only the terminal loop, argument refusal, signal handling, and the menu entry point.

**Core (`src/nucleo/`)** — everything that ends up in the binary, written on `std` only. This boundary is enforced by `tests/nucleo_sem_dependencias.rs`, which rejects any non-`std` import under `src/nucleo/`:
- hashing/KDF (`hash.rs`), constant-time secret buffers that are wiped on drop (`segredo.rs`), and process hardening such as disabling core dumps/ptrace (`endurecimento.rs`);
- a self-contained `secp256k1` stack (`secp/campos.rs` field arithmetic, `secp/curva.rs` curve ops, `secp/assinatura.rs` ECDSA RFC 6979 and Schnorr BIP 340);
- encodings (`base58`, `bech32`, `base64`), `nfkd` normalization with generated Unicode tables, BIP39 (`bip39.rs` plus generated `bip39_tabela.rs`), BIP32, account derivation (`contas.rs`) and address encoding (`endereco.rs`);
- transaction serialization (`tx.rs`), sighash computation (`sighash.rs`) and strict PSBT v0 parsing/serialization/finalization (`nucleo/psbt.rs`), which preserves field order and unknown keys so unsigned PSBTs round-trip byte for byte.

**Signing policy (`src/psbt.rs`)** — sits between the UI and the core PSBT parser. It performs the review analysis (amounts, destinations, change, fee, vsize, locktime), recognizes which inputs belong to the derived accounts, and rejects unsafe or non-standard PSBTs before any private key is unlocked.

**UI (`src/app.rs`, `src/ui.rs`, `src/tela.rs`, `src/tema.rs`, `src/term.rs`)** — `app.rs` holds the state machine (screens, tabs, fields, focus) and calls into the core, holding no cryptography of its own; `ui.rs` maps terminal events to actions and state transitions; `tela.rs`/`tema.rs` are the cell buffer, drawing and theme layer; `term.rs` does raw terminal I/O, mouse/key decoding and signal-safe raw-mode teardown. Supporting modules: `i18n.rs` (UI translations and environment language detection), `qr.rs` (QR rendering) and `entropia.rs`.

**Tests (`tests/`)** — vector and differential tests against the `bitcoin`, `secp256k1` and `bip39` reference crates, which are dev-dependencies only. Official data lives in `tests/data/` (BIP32/BIP39/BIP340/BIP341 vectors, NFKD conformance, and versioned PSBT vectors); `tests/telas.rs` drives the terminal UI, and `tests/nucleo_sem_dependencias.rs` guards the zero-dependency invariant.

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

node_operator(("Wallet operator"))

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

classDef toneNeutral fill:#f8fafc,stroke:#334155,stroke-width:1.5px,color:#0f172a
classDef toneBlue fill:#dbeafe,stroke:#2563eb,stroke-width:1.5px,color:#172554
classDef toneAmber fill:#fef3c7,stroke:#d97706,stroke-width:1.5px,color:#78350f
classDef toneMint fill:#dcfce7,stroke:#16a34a,stroke-width:1.5px,color:#14532d
classDef toneRose fill:#ffe4e6,stroke:#e11d48,stroke-width:1.5px,color:#881337
classDef toneIndigo fill:#e0e7ff,stroke:#4f46e5,stroke-width:1.5px,color:#312e81
classDef toneTeal fill:#ccfbf1,stroke:#0f766e,stroke-width:1.5px,color:#134e4a
class node_rust_app,node_rust_ui_layer,node_rust_screen,node_rust_theme,node_rust_term toneBlue
class node_rust_entropy,node_rust_bip39,node_rust_accounts,node_rust_bip32,node_rust_address,node_rust_psbt_ui,node_rust_psbt_core,node_rust_qr toneAmber
class node_rust_secret,node_rust_hash,node_rust_fields,node_rust_curve,node_rust_signature,node_rust_tx toneMint
class node_operator toneIndigo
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

### Other components

- **Wallet operator**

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
