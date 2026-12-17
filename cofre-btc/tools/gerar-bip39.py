#!/usr/bin/env python3
"""Gera src/nucleo/bip39_tabela.rs a partir das listas oficiais do BIP39.

Ferramenta de desenvolvimento. As listas ficam em tests/data/bip39/*.txt,
copiadas verbatim de https://github.com/bitcoin/bips/tree/master/bip-0039, e
o teste `tests/bip39_bip32_endereco.rs` confere o sha256 de cada uma antes de
usar. A tabela gerada é dado commitado no repositório.

Cada idioma gera dois arrays:

  PALAVRAS_<L>     — as 2048 palavras na ordem do arquivo oficial;
  INDICE_<L>       — a posição, na ordem oficial, de cada palavra quando as
                     2048 são ordenadas por bytes UTF-8.

O índice existe porque nem todas as listas oficiais estão em ordem de bytes
(francês, espanhol, tcheco, japonês e chinês seguem a ordem da língua). A
busca binária do código usa o índice; a ordem oficial é preservada para a
entropia → frase, que é o que o BIP39 define.

Uso:
  python3 tools/gerar-bip39.py tests/data/bip39 \
      > src/nucleo/bip39_tabela.rs
"""
import hashlib
import os
import sys

IDIOMAS = [
    ("en", "english"),
    ("es", "spanish"),
    ("fr", "french"),
    ("it", "italian"),
    ("cs", "czech"),
    ("pt", "portuguese"),
    ("ja", "japanese"),
    ("ko", "korean"),
    ("zh_hans", "chinese_simplified"),
    ("zh_hant", "chinese_traditional"),
]


def literal(palavra):
    return '"' + palavra.replace("\\", "\\\\").replace('"', '\\"') + '"'


def main():
    raiz = sys.argv[1] if len(sys.argv) > 1 else "tests/data/bip39"
    print("//! Listas oficiais do BIP39 — ARQUIVO GERADO, não edite à mão.")
    print("//!")
    print("//! Fonte: https://github.com/bitcoin/bips/tree/master/bip-0039")
    print("//! Gerador: cofre-btc/tools/gerar-bip39.py")
    print("//! sha256 de cada arquivo (conferido em tests/bip39_bip32_endereco.rs):")
    hashes = []
    for _, nome in IDIOMAS:
        dados = open(os.path.join(raiz, nome + ".txt"), "rb").read()
        hashes.append((nome, hashlib.sha256(dados).hexdigest()))
    for nome, h in hashes:
        print(f"//!   {nome}.txt  {h}")
    print()

    for sigla, nome in IDIOMAS:
        caminho = os.path.join(raiz, nome + ".txt")
        palavras = [l.strip() for l in open(caminho, encoding="utf-8") if l.strip()]
        assert len(palavras) == 2048, (nome, len(palavras))
        assert len(set(palavras)) == 2048, nome
        ordem = sorted(range(2048), key=lambda i: palavras[i].encode("utf-8"))

        print(f"/// {nome}: as 2048 palavras na ordem oficial.")
        print(f"pub static PALAVRAS_{sigla.upper()}: [&str; 2048] = [")
        for p in palavras:
            print(f"    {literal(p)},")
        print("];")
        print()
        print(f"/// {nome}: posição na ordem oficial de cada palavra, em ordem de bytes.")
        print(f"pub static INDICE_{sigla.upper()}: [u16; 2048] = [")
        for i in range(0, 2048, 16):
            print("    " + ", ".join(str(v) for v in ordem[i:i + 16]) + ",")
        print("];")
        print()


if __name__ == "__main__":
    main()
