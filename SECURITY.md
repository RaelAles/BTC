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

- **Side channels.** The secp256k1 arithmetic runs in JavaScript with `BigInt`.
  The secret path is written without value-dependent branching: scalar
  multiplication runs a fixed number of 4-bit windows (four doublings and one
  addition each) with the window used only as a selection factor over a
  precomputed table, the addition formula is evaluated for every case and the
  exception cases come out of an arithmetic select, and modular inversion uses
  a public exponent (Fermat) instead of the extended Euclidean algorithm.
  The runtime still does not promise constant time: `BigInt` multiplication,
  remainder and comparison take value-dependent time inside the engine, the JIT
  may rewrite loops and the garbage collector may pause. Do not use it on a
  shared machine, next to untrusted code, or for repeated automated signing.
- **Exposure.** PSBT analysis derives keys from the account public keys
  (`ckdPub`): no private scalar participates while a PSBT is being reviewed,
  which is the operation repeated on every edit. The private key is opened only
  when signing, for the specific path being signed, and it is checked against
  the public key the analysis already validated against the script.
- **Memory.** JavaScript cannot reliably overwrite secrets: `BigInt` is
  immutable, strings are not overwritable, and the garbage collector may keep
  copies. The vault zeroes the `Uint8Array` buffers it owns (seed and chain
  codes) and drops the references when it discards the key, and it asks the
  user to close or reload the tab after signing. That is best effort, not a
  guarantee.

For amounts you cannot afford to lose, use a hardware wallet.
