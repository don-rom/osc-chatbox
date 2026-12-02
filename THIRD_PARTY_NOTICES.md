# Third-party notices

This repository contains **source code only**. No binaries are committed.

## Code included in this repository

| Component | License | Notes |
|---|---|---|
| osc-chatbox (original) | MIT (declared in upstream `PKGBUILD`) | © lemonxah, <https://github.com/lemonxah/osc-chatbox>. Upstream has no separate LICENSE file; the MIT declaration in its `PKGBUILD` is the basis for this fork. The icon `osc-chatbox.png` comes from upstream. |

## Rust crates

All crates in `Cargo.lock` are under permissive licenses
(MIT, Apache-2.0, MIT OR Apache-2.0, Zlib, Unlicense, Unicode-3.0, BSD).
Run `cargo about` or `cargo license` for a full list.

## System libraries (linked dynamically, not distributed)

Qt 6 (qtbase, qtdeclarative) — LGPL-3.0 / GPL; OpenSSL — Apache-2.0.

## Voice translator

The optional "Translator" tab launches
[osc-translator-vrc-linux](https://github.com/don-rom/osc-translator-vrc-linux), a
separate project with its own third-party notices (speech models, Google
Translate, etc.). Nothing from it is included here.
