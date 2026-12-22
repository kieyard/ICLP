# Contributing to ICLP

Thanks for helping make chip design learnable by everyone! Contributions of
code, lessons, technology files, translations, bug reports and ideas are all welcome.

## Before you start

- Read the [planning documents](planning/README.md), especially the
  [architecture](planning/01-architecture.md) and [decision records](planning/08-decisions.md).
- For anything large, open an issue first so we can agree on the approach.
- Development currently happens on the `rust-rewrite` branch.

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

New dependencies must be compatible with GPL version 3 (see
[ADR-017](planning/08-decisions.md#adr-017-licence-gpl-20-or-later)): permissive
licences such as MIT, BSD, ISC, Zlib and Apache-2.0 are fine; GPL-2.0-only,
proprietary and "non-commercial" licences are not. CI checks this with `cargo-deny`.

## Pull requests

All changes go through pull requests. No sign-off line or contributor agreement
is needed: by opening a pull request you agree your contribution is licensed as
described above.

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
