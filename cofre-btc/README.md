# Cofre BTC — offline terminal signer

Status: **signer with a terminal-only interface (TUI), no CLI and no external dependency.**
Entropy, BIP39, BIP32, the four accounts, import of the 24 words (deduced
list, optional passphrase), PSBT review and ECDSA signing (RFC 6979)
/ Schnorr (BIP 340, with a fresh `aux` per input) are in the binary, on code
written in the crate itself: `[dependencies]` is empty and CI rejects anything
that appears there. The binary accepts neither subcommands nor arguments: an
argument is refused with a message and exit code 2, and with no arguments it
opens the menu directly, with the only data input through the terminal
keyboard/mouse.

PSBT parity with the Monitor's versioned vectors is checked byte by byte in
`tests/psbt.rs`; cross-signing on Bitcoin Core in regtest has a harness in
`tests/psbt_core_regtest.rs` (marked `#[ignore]` because it requires
`bitcoind`/`bitcoin-cli` in PATH; run with `-- --ignored --nocapture`). The
comparison against Core 32.1 was executed and passed; the reproducible release
criterion is in `tools/build-repro.sh`. The binary takes part in no
publication path.

## Menu

Opening is amnesiac: nothing is read from or written to the system. The first
screen has four options, in the flow's reference column — the same as the
following screens, so the menu does not jump from one to another:

| Item | Mouse | Keyboard |
| --- | --- | --- |
| Generate | click | `1`, `↑↓`, `Tab`, `Enter` |
| Restore | click | `2`, `↑↓`, `Tab`, `Enter` |
| About | click | `3`, `↑↓`, `Tab`, `Enter` |
| Exit | click | `↑↓`, `Tab`, `Enter`, `Esc`, `q` |

`About` opens the tool explanation; `Esc`, `Enter` or `back` return to the
opening. `Exit`, `Esc` or `q` end the session.

`Generate` opens the BIP39 list choice: the ten official ones, in their own
language, with Portuguese in the first position and the others in
alphabetical order. The options stay in a single column: the block is centered
in the card with the flow's reference width and the names align to the left
inside it, so names of different sizes do not jump columns (nor does the
column change from one screen to another). `↑↓`/`Tab` walk the order, `Enter`
chooses, `1`–`9` choose directly by position (`1` is the first language and
`9` the ninth) and `0` chooses the tenth, click chooses and `Esc` goes back
without generating. The choice is not remembered: each generation asks again.

The **interface language** is chosen separately, on the button in the left
corner of the footer (the active code, such as `PT`/`EN`), with the theme
button in the right corner, at the other end, or by the `+` shortcut. The
language screen follows the ASCII UI skill: `automatic` first, the nine
fully translated languages (`català`, `deutsch`, `english`, `español`,
`français`, `galego`, `italiano`, `nederlands`, `português`) in alphabetical
order by displayed name and `back` last. Automatic resolves via `LC_ALL`,
`LC_MESSAGES` or `LANG`, with Portuguese as fallback; the manual choice lasts
only for the session and nothing is saved. The active item is in `--support`
and is not clickable; on opening, `►` stays on that item (automatic, when
active) and the arrows skip the marked ones; with automatic active, the
effective language is also marked. The choice, `back` and `Esc` close the
screen and return to the origin at the same reading point. Changing the
language retranslates the static messages of the signing confirmation and of
the already signed PSBT; errors already produced (file reading, PSBT parsing,
signing and derivation) remain in the language in which they were generated.
The BIP39 list screen (`BIP39 list`), in the `Generate` flow, remains separate
from this one: that one chooses the ten official word lists and is not
remembered.

Once the list is chosen, the **entropy** screen offers the source, with
arrows/Tab, `1`/`2`/`3`, `Enter` or click; below the three comes `BACK`, which
closes the screen and returns to the language list (arrows/Tab, `Enter` or
click; `Esc` does the same):

| Source | What it does |
| --- | --- |
| Automatic | 256 bits from the system CSPRNG, with no manual flipping |
| Coin | 256 flips: `heads` = 0, `tails` = 1 |
| Die | 256 rolls: the continuous sequence of faces `1`–`6` goes through SHA-256, and the 32 bytes of the hash are the entropy |

Coin and die open the collection: each choice records a roll, the
`ROLLS  n / 256` counter and the 32-cell bar (eight rolls each) show the
progress, `backspace` undoes the last roll (`UNDO`, inactive while there is no
roll) and `Esc` cancels collection (`CANCEL`), returning to the source (the
pending rolls are dropped). On the coin, `heads` = 0 and `tails` = 1 fill the
256 bits. On the die, each face `1`–`6` enters a continuous ASCII string, with
no separators; at 256 rolls the SHA-256 of that string becomes the 256-bit
entropy for BIP39 — it is the article's verifiable method, with the same count
of 256 rolls as Cofre BTC. The coin stays in one column (`heads`/`tails`); the
die in two (1 2 3 in the first, 4 5 6 in the second). At 256 rolls the phrase
is born in the chosen BIP39 list, as in automatic. `↑↓`/`Tab` walk the items in
grid order (1…6 and then `UNDO` and `CANCEL`) and `◄►` move between columns (on
the die); `Enter` records the face in focus — on `UNDO`, undoes the last roll;
on `CANCEL`, cancels collection — like clicking, and on the die `1`–`6` record
directly, moving focus to the pressed face.

With the phrase ready (in automatic or at 256 rolls), the last screen of
`Generate` is the **passphrase** — the window between entropy and the Key
screen: the field receives the text that goes into PBKDF2 together with the
phrase, `[ empty generates without passphrase ]` reminds of the empty-field
case (the passphrase is optional) and `Enter`, `CREATE` or click generate the
key and open the Key screen. `Esc` and `CANCEL` close the window and return to
the entropy source, with focus on the source where the phrase was born: the
pending phrase is dropped (and zeroed), and generating again goes through the
source. `↑↓`/`Tab` walk the field, `CREATE` and `CANCEL`, cycling. The two
actions are in the flow's reference column, aligned with `GENERATE` on the
opening and the collection actions, so the left margin does not jump from one
screen to the other; text only enters with focus in the field, and `backspace`
erases. Nothing is written to disk: the passphrase appears on the Key screen
and in the terminal drawing, like the phrase.

`Restore` opens the import of the 24 words; `Esc` closes without importing.
After the choice (key in memory), the left column takes its place:

| Item | Mouse | Keyboard |
| --- | --- | --- |
| Key | click | `1`, `↑↓`, `Tab` |
| QRCode | click | `2`, `↑↓`, `Tab` |
| Sign | click | `3` |
| Exit | click | `Esc`, `Enter`, `↑↓`, `Tab` |

In the file list of the Sign tab, `↑`/`↓` walk folders and files and
`Enter` enters the folder or opens the file; `←`/`→` have no effect there (they
only switch accounts in the QRCode tab), and `►` stays on the Sign tab of the
menu.

Inside the screens: `-` switches the theme and `+` opens the interface
language screen (the two do not act in the passphrase text fields — of keygen
and import — where the signs are field text); when content exceeds the window
height,
`PgUp`/`PgDn` and the ▲/▼ arrows scroll the content. The footer legend shows
`[ + ] language` and `[ - ] theme` on the screens where they apply.

The **QRCode** tab shows the extended public keys (`xpub`) of the four
accounts, one at a time, each in a 41×41 module QR code (version 6, level L,
byte mode, 111 base58 characters), with the window title at the top and the
buttons of the four BIPs (`BIP86`, `BIP84`, `BIP49`, `BIP44`) on the last line
of the panel, below the code; right below the QR, separated from it by a single
line, is the `xpub` of the account in focus, wrapped to the panel width (two
lines from 74 columns and three lines between 67 and 73 columns) and above
the buttons. The ◄/► arrows switch between the four accounts (the button of
the active account receives `►`, and clicking the button also chooses) and the
legend announces the shortcut. The QR has a 4-module quiet zone on all four
sides (2 lines above and below), as ISO 18004 requires, and does not reduce
the margin in a short window. The QR is drawn with `█`, `▀` and `▄` blocks
(two module lines per terminal line, so the modules are square) in fixed black
and white, independent of the theme and of `NO_COLOR`, because the optical
reader needs contrast. These are public data: no phrase, passphrase or private
key enters the QR. The tab needs at least 67 columns by 37 terminal lines, or
74 columns by 36 lines (the `xpub` goes from two to three lines below 74
columns); below that it shows `[ error ] terminal too small for the QR` with
what is missing in columns and lines, instead of cutting the code, and with no
key in the session it shows the empty state like the Key screen. The ♠
watermark stays out of that tab so it does not invade the quiet zone.

The **Key** screen shows everything the session has, without a gesture, in the
section mold and in derivation order (`## entropy`, `## mnemonic`,
`## private`, `## public`): the entropy bits, the mnemonic phrase, the
passphrase — the `## passphrase` section only appears when there is a
passphrase, right after the mnemonic — and the private and public keys of the
four accounts.
The fingerprint (the root's fingerprint) is in the footer, to the left of the
theme button and to the right of the legend, with only the 8 hex characters,
and disappears when there is no key in the session; the language button is in
the left corner, before the legend, and
the theme button in the right corner.
When the content exceeds the window height, `PgUp`/`PgDn` and the ▲/▼ arrows
scroll instead of the screen cutting a key in half; the footer reminds of the
two shortcuts.

`Restore`, on the opening, imports an existing wallet: the 24 words in 24
fields, in three centered and close columns, numbered from top to bottom
(1–8, 9–16, 17–24). Right below the grid, separated by a blank line, comes
the optional passphrase (which enters PBKDF2), with the label and the value on
separate lines; after another blank line comes the counter
`[ n of 24 words ]`.
The rows are centered, the number of each word and the passphrase label use the
color of the buttons, and the typed value uses the same color as the words
in the list. Focus does not shift the label or the value: `►` and the cursor
appear at the sides, without changing the centered position. The whole block —
grid, passphrase, legends, suggestions (up to eight lines) and buttons — is
vertically centered between the title and the mark, with equal margins. The
buttons are centered, one below the other and without the shortcut beside them;
they enter the arrows selection, and `Enter` on them confirms or cancels.
`Enter` and `Esc` remain in the footer. `IMPORT` is inactive (`--dim`, out of
click and arrows) until the 24 words form a valid BIP39 mnemonic — known words
and correct checksum — and the words are confirmed: `Enter` or space confirm
the word in focus, leaving it with the arrows or by clicking confirms a whole
word, and pasting marks all pasted words as confirmed. With focus on the
passphrase or the `import` button and the mnemonic valid, the footer shows
`[ enter ] import`; `Enter` on the button or on the passphrase confirms the
import (on `cancel`, `Enter` cancels, and the legend does not announce
import). With focus on the word list the button is inactive and the legend
disappears.
This screen has no `[ error ]` legend: a refused key or word is simply
ignored.
While you type, the panel below offers the BIP39 words that start with the
text; the first word queries the ten lists and, from the second on, only the
lists in which the previous words fit (`abacate` only exists in Portuguese, so
the following fields query only Portuguese). In the 24th field, the panel shows
only the eight words that close a valid checksum with the first 23; if those 23
are not complete yet, the warning `[ complete the first 23 words ]` appears
instead of the list, and if the 23 are complete but do not belong to the same
list, `[ the 23 do not close in a list ]` appears. A character only enters if
the field continues to be the beginning of some word in the active list —
digits and letters outside it are refused on the spot, and uppercase letters
enter as lowercase. Pasting distributes the words starting from the field in
focus and is all or nothing: if a word does not fit the list, nothing is
changed. `↑`/`↓` (and `Tab`/`Shift+Tab`) walk the suggestions; at their end,
with the word filled, they go down to the menu options (passphrase → import →
cancel), and `↑` does the reverse. `←`/`→` move between the words — only the
filled ones and the last unfilled one; with an incomplete prefix, `←` does not
leave; on the empty/incomplete word, `→` leaves to `cancel` and, on the first
word, `←` also goes to `cancel`. The passphrase enters this sequence as the
25th word: `→` from the 24th goes down to it and, from it, to the first menu
option (`import` when active, otherwise `cancel`); `←` reverses the same path
(`cancel` → `import` → passphrase → 24th) and, with `import` inactive, `←` on
`cancel` goes back to word 01 — the same limit from which `←` enters `cancel`.
At the end of the path, `→` wraps around to the field where typing continues —
the first unfilled word and, with all 24 filled, the passphrase — as `←` on the
first word goes back to `cancel`. Without the complete list the passphrase is
out of the sequence and `←` on the options goes back to the word from which
you left. `Enter` accepts the suggestion in focus and advances — on the empty
field, it chooses the word marked in the list; space only accepts with a typed
prefix and, on the empty field, only advances. On the passphrase, `Enter`
confirms. The passphrase is only triggered with all 24 words filled in. The
final validation is the same: the phrase must close in one of the ten lists.
On the **Sign** screen, the file list of the current folder opens together
with the tab and immediately receives focus (`3` or clicking the tab), keeping
`►` on the Sign item of the menu; `Esc` and `Tab` return focus to the menu
without closing the list; with focus on the menu, `3`, `Enter` or clicking an
entry return focus to the list. With the list in focus, the `1`, `2` and `3`
shortcuts are disabled; on the Sign menu (list without focus), `Esc` ends the
session as on the Key, QRCode and Exit screens.
Inside the list, the `↑`/`↓` arrows walk folders and files, and
`BACK` at the end (Enter on it returns focus to the menu); `Enter` enters the
selected folder or opens the file. `Enter` on the
review signs and writes `assinado-<name>`
(base64) in the **same folder** as the imported PSBT; `9` also marks and triggers `SIGN`
(legend `[ 9 ] sign`) and, once confirmation is armed, `CONFIRM` (legend
`[ 9 ] confirm`), without removing `Enter` on the button in focus; the arrows and
`Tab` also walk the `SIGN` and `CANCEL` buttons of the review (`►` marks focus
and `Enter` triggers the button in focus); on a PSBT that already arrived
signed, `Enter` does not discard
the review — it warns and only `Esc` or clicking `CANCEL` return to the list. The
`1`, `2` and `3` shortcuts do not leave the modal review. As `9` itself arms and
confirms, two presses in a row on `9` (key repeat or double finger) already
sign and write the file: it is the known risk of the shortcut, which `Enter`/
two-step click does not cover. After
signing, the confirmation shows the `BACK` button (and `Esc` or `Enter` also
return to the list). `Esc`
on the review discards the loading and returns to the PSBT's folder list,
already with focus on it. The left column
has no
mark only while the import or the flow screens are open: the file list
lives inside the Sign tab.

Four consequences of the terminal worth knowing:

- with the mouse captured, selecting text in the terminal now requires `Shift`;
- the extended keys have 111 characters and wrap according to the width; the
  screens scroll with `PgUp`/`PgDn`, the ▲/▼ arrows and the mouse wheel, so the
  whole content is reachable — scrolling moves line by line, so
  the window can cut a key in half;
- what is drawn stays in the terminal's *scrollback*. The phrase and the
  private keys stay in view all the time; the imported phrase appears while you
  type — clear the terminal when you finish;
- the signed PSBT is a public file written to the original's folder; the phrase
  and the passphrase are never written to disk.

## Visual: the ASCII UI system in the terminal

The drawing follows the `ascii-ui` skill (`SKILL.md`, `estilo.css`): a single
card, character frame, one monospace font, uppercase only on what responds to
click, brackets only in state/metadata, a table without stripes or vertical
lines and the ♠ mark blended into the corner of the content.

Transported from CSS to the terminal:

| From the system | Here |
| --- | --- |
| `--bg`, `--panel`, `--fg`, `--dim`, `--fg-weak`, `--line`, `--sep`, `--accent`, `--support`, `--success`, `--error`, `--warning`, `--watermark` | `src/tema.rs`, with the values from `:root` and the alpha composition over `--panel` that the browser performs; no loose hex in the drawing |
| `.edge` (`+---+`) | rule at the top, between content and footer, and at the bottom |
| `.menu` / `.status` (`padding: 8px 16px`) | menu with one blank line before the first item; footer on one line between rules; two breathing columns at the sides |
| `.content` (`padding: var(--content-pad)`) | one blank line at the top and bottom, two columns on each side: the screen does not touch the frame or the vertical rule |
| `.rule` (`=`) | rule under the title of each screen |
| `h2` in uppercase, centered | screen title |
| `button` (uppercase, `--accent`, no fill) | action label, with the shortcut as `[ enter ]` metadata |
| `[aria-current="page"]` (`--support`) | active menu item, with `►` |
| `button:hover` (`--fg`, VG-EFE-08) | the label in `--accent` under the pointer switches to `--fg`, without the .15 s transition (the middle does not animate); the target is the same `Map` as the click, so the pointer lights exactly what the click hits; active item (`--support`) and out of reach (`--dim`) stay as they are |
| `.field-box` | `+---+` above and below the card; on import, the 24 words become compact one-line cells to fit in three columns |
| `.data-table` | accounts as items: title and full address, no stripes |
| `.list-empty` / `[ empty ]` | `[ empty ] no key in this session` |
| `.status-msg.error` / `[ error ]` | `[ error ] do not use this binary for real transactions` |
| `.watermark` (♠) | `♠` in `--watermark` in the corner of the content |
| `#screen-language` / `.lang-list` / `.lang-item` | two screens in `src/ui.rs`: the BIP39 list (ten items in `--accent`, focus in `--support`, menu without mark) and the interface language one (`automatic` + nine languages in alphabetical order + `back`; choice and result in `--support`, out of click, `►` opens on the active item and follows the available focus, menu without mark) |
| `#psbt-import` / `.field-upload` | `choose file` action and the file list inside the Sign tab: folders first, `..` to go back, focus in `--support` when the keyboard enters the list |
| `.review-readout` / `.data-table` | PSBT review: file, sequence, locktime, inputs with value and address on the same line, outputs/destination, change/address and fee; blank line between the header (file) and the rest and between the locktime and the inputs (the txid only appears after signing) |
| `.value-in` / `.value-out` (`--success`/`--error`) | value in BTC of the review with the sign beside it: `+` on what comes in (input and change), `-` on what goes out (payment and fee), in success green and error red |
| `.status-msg.ok` | `[ ok ] PSBT signed; file written.` |
| `.scroll-arrow` (`▲`/`▼`, `--accent`) | arrow in the last column of the content, only on the side where there is still content; clicking or `PgUp`/`PgDn` scrolls 80% of the area |
| theme button `○`/`●` | same glyph, in the footer, with `-` or click; it stays in the right corner and the key fingerprint to its left |
| language button (`PT`, `EN`…) | active language code in the left corner of the footer, before the legend, with `+` or click; with the language screen open it is the active item (`--support`) and does not act; `[ + ] language` and `[ - ] theme` stay in the legend |

Not transported, because the medium does not have it: grain (canvas),
typographic scale, the spacing scale in `rem` (each step becomes a whole line
or column), movement and `prefers-reduced-motion`, focus outline (the terminal
has a single focus) and skip link.

Seven adaptations, and why:

1. **column menu** — the system has a horizontal menu with `·` between items;
   the product asked for a left column. Same component (uppercase, `--accent`,
   active item in `--support`), different layout.
2. **vertical rule** — the menu/content separation uses `|` in `--line`, the
   same `.edge` rotated.
3. **dark is the default** (VG-FND-04). The system theme is read from
   `COLORFGBG` when it exists; `NO_COLOR` turns off color and keeps the frame.
   Light only enters by session choice, as in the system.
4. **two language screens without memory** — the BIP39 list choice remains
   without memory (it changes the 24-word phrase and the derivation; the menu's
   `►` becomes keyboard focus and the choice ends when the screen closes). The
   interface language screen follows the skill: `automatic` first (resolved by
   `LC_ALL`/`LC_MESSAGES`/`LANG`), the nine languages in alphabetical order and
   `back` at the end; the choice and the result stay in `--support` and out of
   focus and click, the manual choice lasts only for the session and nothing is
   saved.
5. **on-screen file selector** — the Monitor uses the system selector; in the
   terminal, the folder and the file become a list inside the Sign tab, with
   `..`, folders before files and the same focus `►`, keeping `►` on the Sign
   tab; `←`/`→` walk the entries and `Enter` enters the folder or opens the
   file. The list already appears when the tab opens; `Esc` returns focus to
   the menu.
6. **block QR** — the QRCode tab uses `█`, `▀` and `▄` (Unicode blocks) in
   fixed black and white, outside the ASCII repertoire of the rest of the
   screen: it is the necessary exception for the code to be read by a camera
   with square modules. The QR is written in the crate itself (`src/qr.rs`),
   with no new dependency.
7. **grid import** — the Monitor uses fields for the 24 words; the terminal
   shows one field per word in three centered columns, with the numbering going
   down by column, and the suggestion panel below. `►` marks the field in focus
   (and the highlighted suggestion), and the list appears already on the empty
   field, with only words from BIP39 lists compatible with the previous ones.

## How to test

The tests use the same official vectors as `npm test`
(versioned copy in `tests/data/official-bip.json`, the same one as
`test/vectors/official-bip.json`) and, for PSBT, `tests/psbt-vectors.json`,
a versioned file with the analysis and the PSBT signed with `aux` zeroed:
`tests/psbt.rs` requires the same bytes, the same txid and the same vsize. The
refusals (zero fee, two external destinations, P2WSH, non-standard script,
missing origin, missing `non_witness_utxo`, time lock, `witness_script`,
SIGHASH other than `SIGHASH_DEFAULT` on Taproot and `SIGHASH_ALL` outside it,
prevout that does not match the txid, diverging `witness_utxo` and
`non_witness_utxo`, already signed PSBT, repeated outpoint and existing
partial signature) are also checked.

Before any release build:

```bash
cd cofre-btc
cargo test --locked          # official vectors, PSBT, screens, languages, tokens, click, hover and entropy
cargo build --release --locked --offline
cargo run --locked           # Cofre BTC: opens on the generate / restore / about / exit screen
```

There is no longer a command-line subcommand: derivation, generation, review
and signing only happen through Cofre BTC. For cross-signing on
Bitcoin Core (regtest, no network), if `bitcoind` and `bitcoin-cli` are
installed:

```bash
cargo test --locked --test psbt_core_regtest -- --ignored --nocapture
```

The test starts Core, derives the addresses of the four accounts by descriptor,
funds each one, signs a PSBT with Cofre BTC's core and requires
`sendrawtransaction` to accept the transaction with the same txid. It stays marked
`#[ignore]` in the normal `cargo test` so CI does not suggest coverage that did not
happen; without `bitcoind`/`bitcoin-cli` in PATH, the manual run fails with the
command instruction.

To check the reproducible build (two copies of the checkout in different paths,
same `Cargo.lock` and same toolchain):

```bash
tools/verificar-build-repro.sh
tools/build-repro.sh build   # writes build/cofre-btc and build/cofre-btc.sha256
```

## Release

The Cofre BTC release is published on GitHub by the
`.github/workflows/release-cofre-btc.yml` workflow on each tag `vXXXXXXXXXX`
(v followed by 10 digits); the version in the assets and in the release title is the tag without the leading `v` (it is not the `version` of `[package]` in `Cargo.toml`, which remains
`0.2.0`) and the tag must contain this automation. The workflow pins the
`rustc 1.100.1` toolchain with which `Cargo.lock` was generated, runs the tests in
release, requires the reproducible build in `tools/verificar-build-repro.sh` and
attaches to the release:

- `cofre-btc-<version>-x86_64-unknown-linux-musl` — single, static executable
  (`static-pie`, does not depend on glibc), for Linux x86_64;
- `cofre-btc-<version>-src.tar.gz` — versioned sources of `cofre-btc/`, with
  `Cargo.lock` and `LICENSE`, to build on your own machine;
- `SHA256SUMS` — sha256 of the two files above.

The source package is reproducible: once extracted, it generates the same binary byte
by byte with the same toolchain and musl target. To generate it locally:

```bash
VERSAO=2635533547 tools/empacotar-fontes.sh build   # version = tag without the `v`
```

To build from the sources, with Rust 1.100.1:

```bash
tar -xzf cofre-btc-<version>-src.tar.gz
cd cofre-btc-<version>
cargo build --release --locked          # the binary uses no normal dependencies
./target/release/cofre-btc
```

`Cargo.lock` also resolves the dev-dependencies of the tests, so Cargo
queries the registry index the first time (with network); afterwards
`cargo build --release --locked --offline` works. Dev-dependencies do not
enter the binary; to run the tests, `cargo test --locked --release`
downloads them. To reproduce the static release binary (the scripts use
`--offline`, hence the prior `fetch`):

```bash
rustup toolchain install 1.100.1 --profile minimal
rustup target add x86_64-unknown-linux-musl --toolchain 1.100.1
cargo +1.100.1 fetch --locked
RUSTUP_TOOLCHAIN=1.100.1 ALVO=x86_64-unknown-linux-musl tools/build-repro.sh build
sha256sum build/cofre-btc
```

The sha256 has to match the one in the binary in `SHA256SUMS`. Without `ALVO`,
`tools/build-repro.sh` builds for the host (glibc); `ALVO` is also accepted
by `tools/verificar-build-repro.sh`.

## Why a terminal application

Cofre BTC exists to have a smaller surface than the browser and to carry no
third-party code: the binary only uses `std` and Linux `extern "C"` (`termios`,
`poll`, `getrandom`, `prctl`, `setrlimit`). The secp256k1 curve is written in
Rust with mask-based selection and checked against `libsecp256k1` in the tests;
the secret uses `Segredo` with volatile writes and zeroing of the main buffers;
the process applies `PR_SET_DUMPABLE=0` and `RLIMIT_CORE=0`, with no subcommands or
secret argv; and the build is reproducible in `tools/verificar-build-repro.sh`.

The price, and it is real: the curve, hash and BIP32 cryptography is written
in the crate itself, so it requires an independent audit; and a compiled binary
is not auditable in the editor. The differential tests against
`libsecp256k1`/`bitcoin` and the official vectors are the gate, not proof that
there are no bugs.

## Scope

Included:

- key generation from 256 bits of entropy (physical die data with 256
  rolls and SHA-256, coin with 256 flips or kernel `getrandom(2)`),
  with the ten official BIP39 lists;
- derivation of the same four Monitor accounts (`m/86'/0'/0'`, `m/84'/0'/0'`,
  `m/49'/0'/0'`, `m/44'/0'/0'`);
- import of the 24 BIP39 words, with the deduced list and the optional
  passphrase, as on the Monitor's “key” screen;
- review and signing of **PSBT v0** built by the Monitor (the Monitor remains
  the one that builds and broadcasts), with the file selector in Cofre BTC and the signed file
  written next to the original;
- **mainnet only**. Testnet/regtest PSBTs are not
  supported; the addresses shown in the review are always mainnet.

Not included (depends on an explicit decision and a new harness):

- testnet/regtest;
- PSBT v2, SIGHASH other than `SIGHASH_DEFAULT` on Taproot, script path;
- building a transaction, coin selection, fee estimation, talking to Electrum — no
  network in the signer, at any stage;
- long-lived wallet: Cofre BTC is a session.

## Dependency policy

Rule: **the binary carries no third-party code**. `[dependencies]` is empty:
everything the signer needs is in `src/nucleo` (primitives, curve, BIP39,
BIP32, addresses, transaction, sighash, PSBT, in-memory secret) and in
`src/term.rs` (raw mode, events and ANSI, talking to `termios` through
`extern "C"`).

| Piece | Where it comes from | How it is checked |
| --- | --- | --- |
| SHA-256/512, RIPEMD-160, HMAC, PBKDF2 | `src/nucleo/hash.rs`, written here | FIPS 180-4, RFC 4231, official BIP39, differential against `bitcoin_hashes` |
| NFKD | `src/nucleo/nfkd.rs` + table generated from UCD | the official `NormalizationTest.txt` (19 thousand lines) |
| base58, bech32/bech32m, base64, hex | `src/nucleo/`, written here | BIP173/BIP350 vectors and differential against the crates |
| secp256k1, ECDSA RFC 6979, Schnorr BIP340 | `src/nucleo/secp/`, written here | **official BIP340 vectors** and byte-by-byte differential against `libsecp256k1` |
| BIP39, BIP32, addresses | `src/nucleo/`, written here | official vectors from BIPs 32/39/49/84/86 and comparison with the Monitor |
| Transaction and sighash (legacy, BIP143, BIP341) | `src/nucleo/tx.rs`, `sighash.rs` | official BIP341 vectors and differential against `bitcoin` |
| PSBT v0 | `src/nucleo/psbt.rs` | byte-by-byte parity with the versioned vectors and the 13 refusals |
| Terminal | `src/term.rs` | tests of the decoder (keyboard, mouse, paste) and of the ANSI renderer |
| QR Code (byte mode, level L, versions 1–10) | `src/qr.rs`, written here | matrix checked against an external ISO/IEC 18004 implementation and rebuilt cell by cell from the screen |
| In-memory secret | `src/nucleo/segredo.rs` | volatile writes and compile barrier |

The reference libraries (`bitcoin`, `bip39`) stay in `[dev-dependencies]`:
they are the judges of the tests and **do not enter the binary**. CI enforces the invariant:

```sh
cargo tree -e normal --prefix none | wc -l   # must be 1
cargo build --release --offline              # no registry, no network (Cargo cache filled)
```

`tests/nucleo_sem_dependencias.rs` checks the same in code: no external crate `use` or qualified
path inside `src/nucleo` and `src/term.rs`.

*Dev* versions are **exact** (`=`) and `Cargo.lock` is committed; the release
build uses `cargo --locked --offline`.

## Audit against external implementations

The core is not checked only against tests written in the project itself:
each piece is confronted with an external reference, and the expected value is not
computed by our code.

| Piece | External reference | Where |
| --- | --- | --- |
| SHA-256/512, RIPEMD-160, HMAC, PBKDF2 | `bitcoin_hashes` (third-party crate) and FIPS/RFC vectors | `tests/hash_vectors.rs` |
| NFKD | official Unicode `NormalizationTest.txt` | `tests/nfkd_conformance.rs` |
| BIP39/BIP32/addresses | `bip39` and `bitcoin` crates (rust-bitcoin/libsecp256k1) and official BIP vectors | `tests/bip39_bip32_endereco.rs`, `tests/vetores.rs` |
| secp256k1, ECDSA RFC 6979, Schnorr BIP340 | `libsecp256k1` (Bitcoin Core C, via the `secp256k1` crate) and official BIP340 vectors | `tests/secp_diferencial.rs` |
| ECDSA/Schnorr/Taproot/BIP32/addresses/sighash/PSBT | `@noble/curves`, `@scure/bip32` and `bitcoinjs-lib` in the versioned oracle `tests/data/oracle-core.json` | `tests/oracle_externo.rs` |
| Transaction, sighash and PSBT | `bitcoin`/`bitcoin_hashes` crates and official BIP143/BIP341 vectors | `tests/sighash_diferencial.rs`, `tests/psbt_diferencial.rs` |
| Signed PSBT | versioned vectors and, when Core is installed, `bitcoind` in regtest | `tests/psbt.rs`, `tests/psbt_core_regtest.rs` |
| Final PSBT | `verificar_final_ecdsa`/`verificar_final_schnorr` called after finalization; final txid checked when the scriptSig does not change the txid | `src/nucleo/psbt.rs`, `src/psbt.rs` |

The `tests/oracle_externo.rs` test revealed a real edge-case bug in
RFC 6979: the nonce used the raw digest instead of `bits2octets(h1)` (reduced
modulo `n`), so a digest `>= n` generated a signature different from
libsecp256k1/noble. It was fixed and is covered by the oracle.

What this does **not** replace: the test harness and the integration are written in the
project; an integration error or an omission in the cases only appears in human
independent review. For a third-party audit, the verifiable material is
`Cargo.lock`, the versioned vectors, the external oracle and the reproducible
build hash. The root repository's `scripts/check-core-concordance.mjs` script belongs to
Monitor BTC (it compares the JavaScript core against Core) and does not
depend on Cofre BTC; Cofre BTC has its own harness in Rust.

### Functional comparison with `libsecp256k1`

The tests' reference is the C vendored in `secp256k1-sys 0.14.1`
(`libsecp256k1 0.8.0`, via `secp256k1 0.33.1`); `bitcoin` remains on the
`0.32.103` series, which brings `secp256k1 0.29.100` only for the BIP32 and
address types of the crate itself. For each piece that Cofre BTC uses and that
`libsecp256k1` also offers, the decision was:

| Our piece | Reference (`libsecp256k1`) | Decision |
| --- | --- | --- |
| `Fp` (field) and `Fn` (scalars) — Montgomery, add/sub/mul/negation/`de_bytes`/`de_bytes_reduzindo` | `fe_*`, `scalar_*` | Montgomery arithmetic kept (differential against the reference passes). Ported: volatile mask, branchless `de_bytes_reduzindo`, `cmov`/`negar_condicional` and cleanup of temporaries. `safegcd` is performance only; public-exponent exponentiation stayed. |
| Inversion (`Fp::inverter`/`Fn::inverter`) | `fe_inv`/`scalar_inverse` (`safegcd`) | Exponentiation kept (public exponent, simpler). In ECDSA, inversion of the confirmed non-zero nonce uses `inverter_nao_zero`, with no extra branch. |
| `Ponto` — `somar`, `dobrar`, `multiplicar`, `multiplicar_gerador`, `afim`, SEC1/x-only | `gej_*`, `ge_*`, `ecmult`, `ecmult_gen` | Fixed 4-bit window kept with mask-based selection (no branch dependent on the secret). Ported `Ponto::zerar` and cleanup of the table/accumulator. Large precomputed table and optional *blinding* were not ported (performance/physical DPA; they remain possible). |
| ECDSA RFC 6979 and DER | `ecdsa_sign_inner`, `ecdsa_sig_sign`, `nonce_function_rfc6979`, `ecdsa_verify` | Byte-by-byte parity in the tests. RFC 6979 and low-s kept; cleanup of point R ported; `Drbg` already zeroed `k`/`v` in `Drop`. |
| Schnorr BIP 340 | `nonce_function_bip340`, `schnorrsig_sign_internal`, `schnorrsig_verify` | Ported: `cmov` for zero nonce, `memczero` for invalid output, branchless conditional negation and zeroing of `d`/`t`/`k`/etc. Fixed verification to `r < p` (field) and `s < n` (scalar), like `fe_set_b32_limit`/`scalar_set_b32`. Post-signature self-verification kept (libsecp does not do it inside `sign`). |
| x-only/BIP341 key tweak | `keypair_xonly_tweak_add`, `xonly_pubkey_tweak_add` | Parity with the reference in the vectors and in the differential test; no logic change. |
| SHA-256/HMAC/RFC 6979 and BIP 340 tagged hash | `hash_impl.h` (`sha256`, `hmac_sha256`, `rfc6979_hmac_sha256`) | Ours kept (vectors/differential match; they already clean buffers). Precomputed *midstates* not ported (performance). |
| Secret cleanup | `scalar_clear`, `fe_clear`, `gej_clear`, `memclear_explicit`, `sha256_clear` | Ported the pattern wherever the secret passes: scalars, points, `ChaveDeEntrada` (`Drop`), `aux` and BIP32 temporaries; volatile cleanup. Remains best effort, as in libsecp itself. |
| Unused modules | `ecdh`, `musig`, `ellswift`, `recovery`, `silentpayments`, `scratch` | Outside Cofre BTC's scope; not ported. |

Evidence: `tests/secp_diferencial.rs` (point additions, doublings, negation and
multiplication; `Fn`/`Fp` edges; and BIP340 verification at `r`/`s` edges),
`tests/psbt_diferencial.rs`, `tests/oracle_externo.rs`,
`tests/psbt.rs` and `tests/hash_vectors.rs`.

## Verification contract (definition of done, not a suggestion)

Cofre BTC is only publishable when it passes, in the same commit:

1. ✅ `cargo test --locked` — the same BIPs 39/49/84/86 vectors against the
   binary: account, receiving address, change, `internal_key`,
   `output_key` and `scriptPubKey`, besides comparing the four accounts against
   the reference crate;
2. ✅ `tests/psbt_core_regtest.rs` derives the addresses of the four accounts through
   Bitcoin Core (`deriveaddresses`) and checks the scripts; executed against
   Core 32.1 in regtest;
3. ✅ parity with the versioned vectors: `tests/psbt.rs` compares analysis and
   signature byte by byte (with the Schnorr `aux` fixed, zeros),
   `tests/vetores.rs` checks the official vectors against the reference crate
   and `tests/oracle_externo.rs` confronts the core with the third-party oracle
   `tests/data/oracle-core.json` (noble/curves, scure/bip32, bitcoinjs-lib);
4. ✅ cross-signing in regtest: the `tests/psbt_core_regtest.rs` harness
   signs PSBTs of the four accounts and requires `sendrawtransaction` accepted by
   Core; executed against Core 32.1;
5. 🔶 reproducible build: `tools/verificar-build-repro.sh` builds the same
   commit in two different paths and compares the binary byte by byte;
   `tools/build-repro.sh` generates `cofre-btc.sha256` and, with
   `ALVO=x86_64-unknown-linux-musl`, the published static binary. The workflow
   `.github/workflows/release-cofre-btc.yml` publishes the binary, the source package
   and `SHA256SUMS` on each `vXXXXXXXXXX` tag; the independent audit is still
   missing.

The independent audit is still pending. Without it, the binary must not be
used with real funds.

## Threat model (summary)

Isolated machine, terminal open only for the operation, no network:

- Cofre BTC runs as a user process on a general-purpose OS: keylogger, rootkit
  and swap see the secret; core dump and ptrace are disabled by
  `endurecer_processo()` (`PR_SET_DUMPABLE=0`, `RLIMIT_CORE=0`). Each
  `Segredo` lives in a stable `Box` and tries `mlock(2)` on its buffer, with
  `RLIMIT_MEMLOCK` raised up to the allowed ceiling; `mlockall` is not used on
  purpose (locking all memory would make a large Cofre BTC allocation fail).
  `mlock` is best effort: `String`/`Vec` that grow can reallocate and leave
  the locked page, and if the system limit denies the lock the secret
  continues to exist without the swap guarantee; the main mitigation remains
  Tails without swap + a dedicated machine;
- the rendering copies of the phrase/passphrase/keys (`Span`, `Cell`,
  `Buffer` and the diff string) are zeroed on drop; the physical screen and the
  terminal history are not;
- a compiled binary is not auditable in the editor. Mitigation: reproducible build and
  published hash; without that, the binary is a black box;
- the terminal is a surface: escape sequences, paste, shell history. The
  PSBT enters through Cofre BTC's file selector, never as a command-line
  argument; the phrase is typed or pasted into the form, and does not stay in the
  shell history;
- Cofre BTC reads the PSBT and writes the signed file (public) to the original's folder; the phrase and
  the passphrase are never written. The imported phrase appears on the screen while it is
  typed.

## Phases

1. ~~**Skeleton**~~: directory, plan, `Cargo.toml`, `main.rs` that only said it
   was not ready.
2. ✅ **Core**: entropy → BIP39 → BIP32 → the four accounts; criteria 1 and
   3 green (`cargo test --locked`, with the official vectors and the differential
   against `bitcoin`/`bip39`). Today the core is written in the crate;
   `bitcoin`/`libsecp256k1` stayed only as judge of the tests.
   ✅ **Interface shell** (ahead of time): opening in Generate/Restore and a
   clickable menu with the Key, QRCode and Sign screens over the core. The drawing is checked
   in the buffer (`tests/telas.rs`), including the position of each clickable button.
3. ✅ **PSBT v0 reading and review**: inputs with value and address,
   outputs/destination, change/address, fee, locktime, sequence and the refusals of
   `analyzePsbt`, with `tests/psbt.rs` comparing with the versioned vectors.
4. ✅ **Signing**: ECDSA RFC 6979 and BIP 340 with a fresh `aux` per input,
   finalization, real txid/vsize and the `assinado-` file written next to the
   original; byte-by-byte parity with the versioned vectors. The cross-signing harness on Core
   (`tests/psbt_core_regtest.rs`) was executed and passed against Core 32.1,
   closing criterion 4.
5. 🔶 **Cofre BTC and release**: terminal-only interface (TUI), no CLI; reproducible build in
   `tools/verificar-build-repro.sh`; release automated by the workflow
   `.github/workflows/release-cofre-btc.yml`.

Each phase is a commit that leaves the repository consistent: `npm test` green and
no half-finished artifact.
