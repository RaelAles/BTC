# Security Policy

## Supported Versions

Security fixes are applied to the most recent released version.

## Reporting a Vulnerability

Please do not open a public issue. Report privately:

- Use this repository's **Security → Report a vulnerability** area, when
  available.
- Otherwise, contact the maintainers directly.

Include, if possible: a description of the problem, steps to reproduce, the
affected version, and the estimated impact.

## What to Expect

We confirm receipt within 3 business days and keep you informed of the progress.
Please do not disclose the issue publicly before a fix is available.

## Threat Model

The project has two parts:

- **Monitor BTC** is a watch-only web wallet: it never receives a private key,
  and the xpub lives only in the tab's memory. The screen code also comes from
  the Worker: a compromised Worker can serve altered page code and capture the
  xpub before any local derivation; SRI and CSP do not help when the page
  itself is replaced. The Worker receives only scripthashes, txids, raw
  transactions and the signed transaction at broadcast, never the extended
  key. The session id is a proxy/notification capability, not the xpub.
- **Cofre BTC (`cofre-btc/`)** is the offline PSBT signer. Its threat model,
  memory handling, reproducible build and residual risks are documented in
  `cofre-btc/README.md` (`## Modelo de ameaças (resumo)`). The crypto, PSBT
  rules and UI are written in the project itself and have not yet undergone an
  independent security audit.

For amounts you cannot afford to lose, use a hardware wallet.
