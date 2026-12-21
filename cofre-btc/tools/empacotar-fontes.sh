#!/bin/sh
# Empacota os arquivos de cofre-btc/ para compilar na própria máquina.
# Uso: tools/empacotar-fontes.sh [diretório-de-saída]
# Gera cofre-btc-<versão>-src.tar.gz com prefixo cofre-btc-<versão>/,
# incluindo Cargo.lock e LICENSE. A versão vem de `VERSAO` no ambiente, se
# definida; caso contrário, de `[package] version` em Cargo.toml. O pacote é
# determinístico: ordem estável,
# mtime fixo, umask fixo na extração e gzip sem nome nem timestamp. Requer GNU
# tar (--sort=name e --mtime).
set -eu
umask 022
RAIZ=$(CDPATH= cd -- "$(dirname "$0")/.." && pwd)
REPO=$(CDPATH= cd -- "$RAIZ/.." && pwd)
DESTINO=${1:-"$RAIZ/build"}
mkdir -p "$DESTINO"
DESTINO=$(CDPATH= cd -- "$DESTINO" && pwd)
if [ -z "${VERSAO:-}" ]; then
    VERSAO=$(awk -F'"' '
        /^\[package\]/ { pacote = 1; next }
        /^\[/ { pacote = 0 }
        pacote && /^version = / { print $2; exit }
    ' "$RAIZ/Cargo.toml")
fi
if [ -z "$VERSAO" ]; then
    echo "erro: versão não encontrada em Cargo.toml" >&2
    exit 1
fi
case "$VERSAO" in
    .*|*[!0-9A-Za-z._-]*)
        echo "erro: VERSAO inválida: '$VERSAO'" >&2
        exit 1 ;;
esac
NOME="cofre-btc-$VERSAO"
TMP=$(mktemp -d)
trap 'rm -rf "$TMP"' EXIT
mkdir -p "$TMP/$NOME"
git -C "$REPO" ls-files -z -- cofre-btc |
    sed -z 's|^cofre-btc/||' |
    tar -C "$RAIZ" --null -T - -cf - |
    tar -C "$TMP/$NOME" -xf -
# A licença fica na raiz do repositório; o pacote precisa levá-la junto.
if [ -f "$RAIZ/LICENSE" ]; then
    cp "$RAIZ/LICENSE" "$TMP/$NOME/LICENSE"
elif [ -f "$REPO/LICENSE" ]; then
    cp "$REPO/LICENSE" "$TMP/$NOME/LICENSE"
else
    echo "erro: LICENSE não encontrado" >&2
    exit 1
fi
tar -C "$TMP" --sort=name --mtime='UTC 1970-01-01' \
    --mode='u+rwX,go+rX-w' --owner=0 --group=0 --numeric-owner -cf - "$NOME" |
    gzip -n > "$DESTINO/$NOME-src.tar.gz"
ls -l "$DESTINO/$NOME-src.tar.gz"
