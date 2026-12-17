#!/usr/bin/env python3
"""Gera src/nucleo/unicode_nfkd_tabela.rs a partir do UnicodeData.txt oficial.

Ferramenta de desenvolvimento: não roda no build e não é dependência do
binário. A saída é dado commitado no repositório, e o cabeçalho do arquivo
gerado registra a procedência (versão do Unicode e sha256 do UnicodeData.txt)
para que a tabela possa ser reconferida.

Uso:
  python3 tools/gerar-nfkd.py /usr/share/unicode/UnicodeData.txt \
      > src/nucleo/unicode_nfkd_tabela.rs
  (o ReadMe.txt do mesmo diretório é lido para a versão, quando existir)
"""
import hashlib
import re
import os
import sys

SBASE, LBASE, VBASE, TBASE = 0xAC00, 0x1100, 0x1161, 0x11A7
LCOUNT, VCOUNT, TCOUNT = 19, 21, 28
NCOUNT, SCOUNT = VCOUNT * TCOUNT, LCOUNT * VCOUNT * TCOUNT
HANGUL = range(SBASE, SBASE + SCOUNT)


def ler(caminho):
    """(cp, ccc, decomposição bruta) de cada linha do UnicodeData.txt."""
    dados = {}
    ccc = {}
    for linha in open(caminho, encoding="utf-8"):
        campos = linha.rstrip("\n").split(";")
        if len(campos) < 6:
            continue
        cp = int(campos[0], 16)
        ccc[cp] = int(campos[3])
        campo = campos[5]
        if campo:
            dados[cp] = campo
    return dados, ccc


def expandir(cp, dados, saida):
    """Decomposição recursiva completa (canônica ou de compatibilidade)."""
    if cp not in dados:
        saida.append(cp)
        return
    for parte in dados[cp].split():
        if parte.startswith("<"):
            continue  # tag de compatibilidade: não é um code point
        expandir(int(parte, 16), dados, saida)


SEGUROS = set(range(0x20, 0x7F)) - {0x27, 0x5C}


def literal(cp):
    r"""Literal de char do Rust: ASCII seguro vai literal, o resto escapado."""
    if cp in SEGUROS:
        return f"'{chr(cp)}'"
    return f"'\\u{{{cp:X}}}'"


def faixas_ccc(ccc):
    """Runs (ini, fim, ccc) dos code points com ccc != 0."""
    faixas = []
    atual = None
    for cp in range(0x110000):
        c = ccc.get(cp, 0)
        if c == 0:
            if atual:
                faixas.append(atual)
                atual = None
            continue
        if atual and atual[2] == c and atual[1] + 1 == cp:
            atual = (atual[0], cp, c)
        else:
            if atual:
                faixas.append(atual)
            atual = (cp, cp, c)
    if atual:
        faixas.append(atual)
    return faixas


def main():
    caminho = sys.argv[1] if len(sys.argv) > 1 else "/usr/share/unicode/UnicodeData.txt"
    dados, ccc = ler(caminho)
    bruto = open(caminho, "rb").read()
    sha = hashlib.sha256(bruto).hexdigest()

    versao = "desconhecida"
    readme = os.path.join(os.path.dirname(caminho), "ReadMe.txt")
    if os.path.exists(readme):
        texto = open(readme, encoding="utf-8", errors="replace").read()
        achado = re.search(r"for Version ([0-9.]+) of", texto)
        if achado:
            versao = achado.group(1)

    chars, tabela = [], []
    for cp in sorted(dados):
        if cp in HANGUL:
            continue
        expandir(cp, dados, saida := [])
        tabela.append((cp, len(chars), len(saida)))
        chars.extend(saida)

    faixas = faixas_ccc(ccc)
    maior = max(t[2] for t in tabela)
    assert maior <= 0xFF, maior

    print("//! Tabela NFKD — ARQUIVO GERADO, não edite à mão.")
    print("//!")
    print(f"//! Fonte: UnicodeData.txt oficial, Unicode {versao}.")
    print(f"//! sha256 do UnicodeData.txt: {sha}")
    print("//! Gerador: cofre-btc/tools/gerar-nfkd.py")
    print("//!")
    print("//! As decomposições já vêm expandidas (recursivas), então a tabela é")
    print("//! consultada uma vez por code point. Hangul é algorítmico e não está")
    print("//! aqui: são 11 172 sílabas que sairiam repetidas à toa.")
    print()
    print("/// (code point, início em `CHARS`, comprimento) — ordenado por code point.")
    print("pub(crate) static TABELA: &[(u32, u32, u8)] = &[")
    for cp, ini, n in tabela:
        print(f"    (0x{cp:04X}, {ini}, {n}),")
    print("];")
    print()
    print("/// Code points da decomposição, concatenados.")
    print("pub(crate) static CHARS: &[char] = &[")
    linha = "    "
    for cp in chars:
        pedaco = f"{literal(cp)}, "
        if len(linha) + len(pedaco) > 96:
            print(linha.rstrip())
            linha = "    "
        linha += pedaco
    if linha.strip():
        print(linha.rstrip())
    print("];")
    print()
    print("/// Classes de combinação canônica não nulas, em faixas (ini, fim, ccc).")
    print("pub(crate) static CCC: &[(u32, u32, u8)] = &[")
    for ini, fim, c in faixas:
        print(f"    (0x{ini:04X}, 0x{fim:04X}, {c}),")
    print("];")


if __name__ == "__main__":
    main()
