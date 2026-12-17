## Cofre BTC {{VERSAO}}

Assinador offline de PSBT v0 em terminal (TUI), sem dependências de runtime e
sem código de terceiro no binário.

### Assets

| Arquivo | Conteúdo |
| --- | --- |
| `cofre-btc-{{VERSAO}}-{{ALVO}}` | executável único, estático, para Linux x86_64 (`{{ALVO}}`); não depende da glibc |
| `cofre-btc-{{VERSAO}}-src.tar.gz` | fontes versionadas de `cofre-btc/`, com `Cargo.lock` e `LICENSE`, para compilar na própria máquina |
| `SHA256SUMS` | sha256 dos dois arquivos acima |

### Conferir os arquivos

```sh
sha256sum -c SHA256SUMS
```

### Executar o binário

```sh
chmod +x cofre-btc-{{VERSAO}}-{{ALVO}}
./cofre-btc-{{VERSAO}}-{{ALVO}}
```

### Compilar a partir das fontes

Requer Rust 1.100.1 (o mesmo toolchain do build publicado). O crate não tem
dependências normais; o `Cargo.lock` inclui as dev-dependencies dos testes, e
por isso o Cargo consulta o índice do registry na primeira vez (com rede).
Esse código de terceiro dos testes não entra no binário.

```sh
tar -xzf cofre-btc-{{VERSAO}}-src.tar.gz
cd cofre-btc-{{VERSAO}}
cargo build --release --locked
./target/release/cofre-btc
```

Para conferir os testes, rode `cargo test --locked --release` (baixa as
dev-dependencies; depois `--offline` também funciona).

### Reproduzir o binário publicado

O sha256 tem de coincidir com o do binário em `SHA256SUMS`.

```sh
rustup toolchain install 1.100.1 --profile minimal
rustup target add {{ALVO}} --toolchain 1.100.1
cargo +1.100.1 fetch --locked
RUSTUP_TOOLCHAIN=1.100.1 ALVO={{ALVO}} tools/build-repro.sh build
sha256sum build/cofre-btc
```

### Aviso

O Cofre BTC ainda não passou por auditoria independente. Leia o modelo de
ameaças em `cofre-btc/README.md` antes de usar; sem auditoria, o assinador não
deve ser usado com fundos reais.
