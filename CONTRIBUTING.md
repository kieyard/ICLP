# Contributing to ICLP

Thanks for helping make chip design learnable by everyone! Contributions of
code, lessons, technology files, translations, bug reports and ideas are all welcome.

## Ways to help

- **Try a lesson** and open an issue about anything that was unclear or wrong. No code needed.
- **Try ICLP on Windows or macOS**, where it is tested least.
- **Take an issue** marked [good first issue](https://github.com/kieyard/ICLP/labels/good%20first%20issue)
  or [help wanted](https://github.com/kieyard/ICLP/labels/help%20wanted). Leave a comment first, so that
  two people don't do the same work.
- **Check the facts.** If you know physics, chip design or RISC-V, tell us where a lesson is wrong.

For a bug, please say which system and version you have (`iclp --version`), what you did, what
happened and what you expected. A small design that shows it helps a lot. Report security problems
[in private](SECURITY.md).

## Setting up

You need [Rust](https://rustup.rs) (latest stable) and Git. On Linux you also need a Vulkan or
OpenGL driver.

```
git clone https://github.com/kieyard/ICLP.git
cd ICLP
cargo build --workspace                  # the first time takes some minutes
cargo run -p iclp-app                    # open the app
cargo test --workspace
```

[`docs/crates.md`](docs/crates.md) lists what each part does. Optional: Python 3.10 or newer for the
app's Python console, [ngspice](https://ngspice.sourceforge.io) for real voltages, and
`pip install klayout` for the comparisons with KLayout in `scripts/`.

## Before you start

- Read the [planning documents](planning/README.md), especially the
  [architecture](planning/01-architecture.md) and [decision records](planning/08-decisions.md).
- For anything large (more than about a day's work), open an issue first so we can agree on the approach.
- Branch from `master` and open your pull request against it.

## Licensing

| What | Licence |
|------|---------|
| Code (everything except lesson content) | [GPL-2.0-or-later](LICENSE) |
| Lesson content (`lessons/`: text, images, exercises) | [CC BY-SA 4.0](lessons/LICENSE.md) |

By contributing, you agree that your contribution is licensed under the licence
that applies to the files you change. You keep your copyright.

New source files must start with an SPDX header:

```rust
// SPDX-License-Identifier: GPL-2.0-or-later
```

Lesson files (`lessons/**/*.toml`) start with `# SPDX-License-Identifier: CC-BY-SA-4.0` instead.

Only add what you made yourself or may pass on under these licences. Don't copy text, pictures or
design rules from textbooks, foundries' documents or other programs. If a tool such as an AI
assistant wrote part of it, you are still the one who has to understand it and vouch for it.

New dependencies must be compatible with GPL version 3 (see
[ADR-017](planning/08-decisions.md#adr-017-licence-gpl-20-or-later)): permissive
licences such as MIT, BSD, ISC, Zlib and Apache-2.0 are fine; GPL-2.0-only,
proprietary and "non-commercial" licences are not. CI checks this with `cargo-deny`.

## Pull requests

All changes go through pull requests. No sign-off line or contributor agreement
is needed: by opening a pull request you agree your contribution is licensed as
described above.

CI tests each pull request **on Linux only**. It
skips drafts and changes that only touch documents, and doesn't run again after merging.
Open a draft while you're still working, and mark it ready to start the checks. If you
use Windows or macOS, please run the same checks there before opening a pull request:

```
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo test -p iclp-sim -p iclp-academy -- --ignored    # if you have ngspice
cargo run -p iclp-app          # open an example, draw something, save it
```

## Code guidelines

- Rust 2024 edition, latest stable toolchain.
- `cargo fmt` and `cargo clippy -- -D warnings` must pass.
- Crates below `iclp-app` stay GUI-free (no egui/wgpu dependencies), so they can be
  used headlessly by `iclp-cli` and in tests.
- Add tests for new behaviour. Geometry and DRC changes need golden-file tests.

## Lesson guidelines

See the [writing style](lessons/README.md#writing-style) in the curriculum. Every
lesson needs a reference solution that passes its checks, and physics
explanations should cite a source or be reviewed by someone who knows the topic.
