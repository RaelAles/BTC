#!/bin/sh
# Verifica a reprodutibilidade construindo o mesmo commit em duas cópias do
# diretório, em caminhos diferentes, e comparando os dois binários byte a byte.
set -eu
RAIZ=$(CDPATH= cd -- "$(dirname "$0")/.." && pwd)
TMP=$(mktemp -d)
trap 'rm -rf "$TMP"' EXIT
mkdir -p "$TMP/a" "$TMP/b" "$TMP/out-a" "$TMP/out-b"
tar -cf - -C "$RAIZ" --exclude=target --exclude=build . | tar -xf - -C "$TMP/a"
tar -cf - -C "$RAIZ" --exclude=target --exclude=build . | tar -xf - -C "$TMP/b"
A=$("$TMP/a/tools/build-repro.sh" "$TMP/out-a" | tail -n 1 | awk '{print $1}')
B=$("$TMP/b/tools/build-repro.sh" "$TMP/out-b" | tail -n 1 | awk '{print $1}')
if [ "$A" != "$B" ]; then
    echo "FALHA: hashes diferentes" >&2
    echo "  a: $A" >&2
    echo "  b: $B" >&2
    exit 1
fi
cmp "$TMP/out-a/cofre-btc" "$TMP/out-b/cofre-btc"
echo "ok   build reprodutível: $B"
