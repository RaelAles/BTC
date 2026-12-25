## Cofre BTC {{VERSAO}}

Offline PSBT v0 signer in the terminal (TUI), with no runtime dependencies and
no third-party code in the binary.

### Assets

| File | Contents |
| --- | --- |
| `cofre-btc-{{VERSAO}}-{{ALVO}}` | single static executable for Linux x86_64 (`{{ALVO}}`); does not depend on glibc |
| `cofre-btc-{{VERSAO}}-src.tar.gz` | versioned sources of `cofre-btc/`, with `Cargo.lock` and `LICENSE`, to build on your own machine |
| `SHA256SUMS` | sha256 of the two files above |

The release version comes from the tag (without the leading `v`) and is
written into `[package] version` in `Cargo.toml` and the crate's entry in
`Cargo.lock` as `<tag>.0.0` (Cargo requires semver `X.Y.Z`, so the ten-digit
tag alone is not accepted) before the build, so the published binary and the
source tarball carry the version of the tag; the tagged commit itself keeps
the previous version.

### Verify the files

```sh
sha256sum -c SHA256SUMS
```

### Run the binary

```sh
chmod +x cofre-btc-{{VERSAO}}-{{ALVO}}
./cofre-btc-{{VERSAO}}-{{ALVO}}
```

### Build from source

Requires Rust 1.100.1 (the same toolchain used for the published build). The
crate has no normal dependencies; `Cargo.lock` includes the test
dev-dependencies, so Cargo queries the registry index the first time (with
network access). That third-party test code is not included in the binary.

```sh
tar -xzf cofre-btc-{{VERSAO}}-src.tar.gz
cd cofre-btc-{{VERSAO}}
cargo build --release --locked
./target/release/cofre-btc
```

To run the tests, use `cargo test --locked --release` (downloads the
dev-dependencies; `--offline` also works afterwards).

### Reproduce the published binary

The sha256 must match the binary in `SHA256SUMS`.

```sh
tar -xzf cofre-btc-{{VERSAO}}-src.tar.gz
grep 'cofre-btc-{{VERSAO}}-{{ALVO}}' SHA256SUMS
cd cofre-btc-{{VERSAO}}
rustup toolchain install 1.100.1 --profile minimal
rustup target add {{ALVO}} --toolchain 1.100.1
cargo +1.100.1 fetch --locked
RUSTUP_TOOLCHAIN=1.100.1 ALVO={{ALVO}} tools/build-repro.sh build
sha256sum build/cofre-btc
```

### Warning

Cofre BTC has not yet undergone an independent audit. Read the threat model in
`cofre-btc/README.md` before using it; without an audit, the signer must not be
used with real funds.
