# Contributing to ICLP

Thanks for helping make chip design learnable by everyone! Contributions of
code, lessons, technology files, translations, bug reports and ideas are all welcome.

## Before you start

- Read the [planning documents](planning/README.md), especially the
  [architecture](planning/01-architecture.md) and [decision records](planning/08-decisions.md).
- For anything large, open an issue first so we can agree on the approach.
- Development currently happens on the `rust-rewrite` branch.
- Please follow the [Code of Conduct](CODE_OF_CONDUCT.md).

## Licensing

| What | Licence |
|------|---------|
| Code (everything except lesson content) | [GPL-2.0-only](LICENSE) |
| Lesson content (`lessons/`: text, images, exercises) | [CC BY-SA 4.0](lessons/LICENSE.md) |

By contributing, you agree that your contribution is licensed under the licence
that applies to the files you change. You keep your copyright.

New source files must start with an SPDX header:

```rust
// SPDX-License-Identifier: GPL-2.0-only
```

New dependencies must be GPL-2.0-compatible (see
[ADR-006](planning/08-decisions.md#adr-006-licence)). CI checks this with `cargo-deny`.

## Sign your commits (DCO)

Like the Linux kernel, ICLP uses the [Developer Certificate of Origin](DCO).
Every commit must include a sign-off line certifying that you wrote the change
or otherwise have the right to submit it:

```
Signed-off-by: Your Name <you@example.com>
```

Git adds this for you with `git commit -s`. Use your real name (or the name you
are publicly known by). Pull requests with unsigned commits can't be merged. To
fix a commit you've already made, run `git commit --amend -s` (or
`git rebase --signoff` for several commits).

## Code guidelines

- Rust 2024 edition, latest stable toolchain.
- `cargo fmt` and `cargo clippy -- -D warnings` must pass.
- Crates below `iclp-app` must also build for `wasm32-unknown-unknown`: no direct
  `std::fs`, `std::thread` or `std::process` there.
- Add tests for new behaviour. Geometry and DRC changes need golden-file tests.

## Lesson guidelines

See the [writing style](lessons/README.md#writing-style) in the curriculum. Every
lesson needs a reference solution that passes its checks, and physics
explanations should cite a source or be reviewed by someone who knows the topic.
