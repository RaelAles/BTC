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

## Threat Model (Cofre BTC, the standalone signer)

`public/cofre-btc.html` is an offline, single-file signer. Its threat model is
an isolated or trusted machine, with the tab open only for the operation:

- **Side channels.** The secp256k1 arithmetic runs in JavaScript with `BigInt`,
  which does not guarantee constant-time execution: scalar multiplication and
  modular inversion branch on secret values. The file does not claim any
  resistance to timing or microarchitectural observation. Do not use it on a
  shared machine, next to untrusted code, or for repeated automated signing.
- **Memory.** JavaScript cannot reliably overwrite secrets: `BigInt` is
  immutable, strings are not overwritable, and the garbage collector may keep
  copies. The vault zeroes the `Uint8Array` buffers it owns (seed and chain
  codes) and drops the references when it discards the key, and it asks the
  user to close or reload the tab after signing. That is best effort, not a
  guarantee.

For amounts you cannot afford to lose, use a hardware wallet.
