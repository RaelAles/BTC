#!/bin/sh
# Constrói o binário de release de forma reprodutível e imprime o sha256.
# Uso: tools/build-repro.sh [diretório-de-saída]
# Requer o toolchain exato usado no Cargo.lock (hoje rustc 1.100.1) e o cache
# offline do Cargo; não acessa a rede.
# Com ALVO definido (ex.: ALVO=x86_64-unknown-linux-musl), compila para esse
# alvo (o binário estático publicado no release); sem ALVO, compila para o
# host (hoje x86_64-unknown-linux-gnu).
set -eu
RAIZ=$(CDPATH= cd -- "$(dirname "$0")/.." && pwd)
DESTINO=${1:-"$RAIZ/build"}
mkdir -p "$DESTINO"
DESTINO=$(CDPATH= cd -- "$DESTINO" && pwd)
cd "$RAIZ"
export CARGO_INCREMENTAL=0
export SOURCE_DATE_EPOCH=0
CARGO_HOME_DIR=${CARGO_HOME:-"$HOME/.cargo"}
export RUSTFLAGS="--remap-path-prefix=$RAIZ=/src/cofre-btc --remap-path-prefix=$CARGO_HOME_DIR=/cargo"
TARGET_DIR="$DESTINO/target"
ALVO=${ALVO:-}
if [ -n "$ALVO" ]; then
    cargo build --locked --offline --release --target "$ALVO" --target-dir "$TARGET_DIR" >/dev/null
    BINARIO="$TARGET_DIR/$ALVO/release/cofre-btc"
else
    cargo build --locked --offline --release --target-dir "$TARGET_DIR" >/dev/null
    BINARIO="$TARGET_DIR/release/cofre-btc"
fi
cp "$BINARIO" "$DESTINO/cofre-btc"
(
    cd "$DESTINO"
    sha256sum cofre-btc > cofre-btc.sha256
    cat cofre-btc.sha256
)
