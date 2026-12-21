#!/bin/sh
# Verifica a reprodutibilidade construindo o mesmo commit em duas cópias do
# diretório, em caminhos diferentes, e comparando os dois binários byte a byte.
set -eu
RAIZ=$(CDPATH= cd -- "$(dirname "$0")/.." && pwd)
REPO=$(CDPATH= cd -- "$RAIZ/.." && pwd)
TMP=$(mktemp -d)
trap 'rm -rf "$TMP"' EXIT
mkdir -p "$TMP/a" "$TMP/b" "$TMP/out-a" "$TMP/out-b"
for copia in a b; do
    git -C "$REPO" ls-files -z -- cofre-btc |
        sed -z 's|^cofre-btc/||' |
        tar -C "$RAIZ" --null -T - -cf - |
        tar -C "$TMP/$copia" -xf -
done
"$TMP/a/tools/build-repro.sh" "$TMP/out-a" >/dev/null
"$TMP/b/tools/build-repro.sh" "$TMP/out-b" >/dev/null
A=$(awk '{print $1}' "$TMP/out-a/cofre-btc.sha256")
B=$(awk '{print $1}' "$TMP/out-b/cofre-btc.sha256")
for hash in "$A" "$B"; do
    case "$hash" in
        ''|*[!0-9a-f]*)
            echo "erro: hash inválido: '$hash'" >&2
            exit 1 ;;
    esac
    if [ "${#hash}" -ne 64 ]; then
        echo "erro: hash inesperado: '$hash'" >&2
        exit 1
    fi
done
if [ "$A" != "$B" ]; then
    echo "FALHA: hashes diferentes" >&2
    echo "  a: $A" >&2
    echo "  b: $B" >&2
    exit 1
fi
cmp "$TMP/out-a/cofre-btc" "$TMP/out-b/cofre-btc"
echo "ok   build reprodutível: $B"
