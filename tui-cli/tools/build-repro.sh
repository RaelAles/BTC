#!/bin/sh
# Constrói o binário de release de forma reprodutível e imprime o sha256.
# Uso: tools/build-repro.sh [diretório-de-saída]
# Requer o toolchain exato usado no Cargo.lock (hoje rustc 1.100.1) e o cache
# offline do Cargo; não acessa a rede.
set -eu
RAIZ=$(CDPATH= cd -- "$(dirname "$0")/.." && pwd)
DESTINO=${1:-"$RAIZ/build"}
mkdir -p "$DESTINO"
cd "$RAIZ"
export CARGO_INCREMENTAL=0
export SOURCE_DATE_EPOCH=0
CARGO_HOME_DIR=${CARGO_HOME:-"$HOME/.cargo"}
export RUSTFLAGS="--remap-path-prefix=$RAIZ=/src/cofre-btc-tui --remap-path-prefix=$CARGO_HOME_DIR=/cargo"
TARGET_DIR="$DESTINO/target"
cargo build --locked --offline --release --target-dir "$TARGET_DIR" >/dev/null
cp "$TARGET_DIR/release/cofre-btc-tui" "$DESTINO/cofre-btc-tui"
(
    cd "$DESTINO"
    sha256sum cofre-btc-tui > cofre-btc-tui.sha256
    cat cofre-btc-tui.sha256
)
