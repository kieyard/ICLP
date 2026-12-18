# 08: Architecture Decision Records

Short records of significant decisions. Each has a status: **Proposed**,
**Accepted**, **Superseded**. Add new entries at the bottom; don't delete old ones.

---

## ADR-001: Rewrite in Rust rather than continue the Python version
**Status:** Accepted

**Context:** The Python/Tkinter version stored design data in canvas items,
had no undo, used a proprietary text format, and would not scale beyond small
designs. See the analysis in this branch's history and the preserved code on
`archive/python-original`.

**Decision:** Start a fresh implementation in Rust.

**Rationale:** Native performance comparable to C++ (KLayout) and C (Magic);
memory safety without a garbage collector; safe multi-threading (important for
DRC/extraction); good cross-platform GUI and GPU options; Cargo makes building
and contributing straightforward.

**Consequences:** A slower start than Python. Contributors need Rust knowledge.
Speed comes mainly from architecture (data model, spatial indexing, GPU
rendering, parallelism), not the language alone. These docs must keep that in focus.

---

## ADR-002: GUI framework
**Status:** Accepted: egui/eframe + custom wgpu canvas

**Options considered:**

| Option | Pros | Cons |
|--------|------|------|
| **egui / eframe + custom wgpu canvas** | Pure Rust, fast to iterate, runs on Windows/macOS/Linux, easy custom painting | Immediate-mode; less native look; complex layouts need care |
| **iced** | Elm-style architecture, pure Rust, wgpu-based | Smaller widget ecosystem; API still changing |
| **Slint** | Declarative UI, polished widgets, good tooling | Open-source option is GPLv3, which is **incompatible with GPL-2.0-only** (ADR-006); custom canvas integration less direct |
| **Tauri (web UI) + Rust core** | Rich HTML/CSS for lesson pages; huge ecosystem | Two languages; heavy canvas rendering through a webview bridge |
| **Qt via bindings** | Mature and proven (KLayout uses Qt) | Rust bindings are less mature; C++ toolchain dependency |

**Decision:** egui/eframe for panels and lesson pages, with the layout canvas
rendered by our own `iclp-render` on wgpu. Both are `MIT OR Apache-2.0`, which is
compatible with GPL-2.0-only. The M1 prototype must prove: 1M-shape pan/zoom, rich lesson
text rendering (Markdown, images, maths) and docking panels. If any of these fails
badly, record a superseding ADR rather than working around it silently.

---

## ADR-003: Integer database units
**Status:** Accepted

All geometry uses `i64` database units (default 1 nm). No floating-point
coordinates in the database. This matches GDSII/OASIS and avoids rounding drift.

---

## ADR-004: Technology files in TOML with explanations as first-class fields
**Status:** Accepted

Rules carry `summary`, `why`, `fix`, `demo` and `references` fields alongside
their parameters. A rule without an explanation is allowed in user techs but flagged
as a warning in bundled techs.

---

## ADR-005: Integrate with, rather than replace, the open digital flow
**Status:** Accepted

ICLP will not reimplement synthesis or automated place-and-route. It teaches and
integrates with Yosys, OpenROAD/OpenLane, ngspice and Netgen. ICLP owns layout
editing, explanatory DRC/LVS, the Academy, and visualisation.

---

## ADR-006: Licence
**Status:** Accepted (code). Content licence: see ADR-008.

**Decision:** The Rust rewrite is licensed under the **GNU General Public
License, version 2 only (`GPL-2.0-only`)**, the same licence as the Linux kernel.
The full text is in `/LICENSE`. (The original Python version was MIT licensed and
remains so on the `archive/python-original` branch.)

**Rationale:** Free and open source, with copyleft: anyone may use, study, modify
and share ICLP, but distributed modified versions must also be released under
the GPL. That keeps the tool and its improvements free for learners.

**Consequences:**
- Every source file carries an SPDX header: `// SPDX-License-Identifier: GPL-2.0-only`.
- `Cargo.toml` files set `license = "GPL-2.0-only"`.
- **Dependencies must be GPL-2.0-compatible.** Compatible: MIT, BSD-2/3-Clause,
  ISC, Zlib, Unlicense/CC0, and dual-licensed `MIT OR Apache-2.0` crates (used
  under MIT, which covers most of the Rust ecosystem, including `wgpu` and `egui`).
  **Not compatible:** Apache-2.0-only, GPL-3.0(-only), AGPL-3.0, LGPL-3.0, MPL-2.0
  without its secondary-licence allowance. Check this in CI with `cargo-deny`.
- "Only" (not "or later") matches the kernel. It means the project can't move to
  GPLv3 later without every contributor's agreement, and GPLv3-only libraries
  can't be used.
- External tools (ngspice, Yosys, OpenLane, KLayout, Magic) run as separate
  programs, not linked in, so their licences don't constrain ours.

---

## ADR-007: Lessons stored as Markdown + TOML in the main repository
**Status:** Accepted

Lessons live in `lessons/` and are versioned with the engine. Every lesson has a
CI-checked reference solution, so engine changes can't silently break content.

---

## ADR-008: Lesson content licence
**Status:** Accepted

**Decision:** Academy content (lesson text, images, exercises, everything under
`lessons/` except code) is licensed under **Creative Commons
Attribution-ShareAlike 4.0 International (CC BY-SA 4.0)**. Code in the
repository, including any code inside `lessons/` such as reference solutions'
scripts, is GPL-2.0-only.

**Rationale:** CC BY-SA is the standard for open educational material (it is
Wikipedia's licence). Educators can reuse and adapt lessons, adaptations stay
open, and ICLP is credited. See `lessons/LICENSE.md`.

---

## ADR-009: Platforms: desktop and browser from milestone 1
**Status:** Superseded by ADR-015

**Decision:** Ship native desktop builds (Windows, macOS, Linux) **and** a
WebAssembly browser build from milestone 1.

**Consequences (no longer apply):** all non-GUI crates would have had to compile
to `wasm32-unknown-unknown`, heavy algorithms would have needed to run as
time-sliced jobs, and files/storage would have gone through browser APIs.

---

## ADR-010: Contributions use the Developer Certificate of Origin (DCO)
**Status:** Superseded by ADR-016

**Decision:** As in the Linux kernel, every commit in a contribution must carry a
`Signed-off-by: Name <email>` line (`git commit -s`), certifying the
Developer Certificate of Origin 1.1. No CLA. Contributors keep their
copyright; the project's licence (GPL-2.0-only for code, CC BY-SA 4.0 for lessons)
applies to their contributions. A CI check enforces sign-off on pull requests.

**Consequence:** Relicensing in future would need every contributor's agreement.
That is accepted, as it keeps the project firmly free.

---

## ADR-011: Native file format: RON
**Status:** Accepted

**Decision:** `.iclp` project files are RON (Rust Object Notation), serialised with
`serde`, with a `format_version` field and forward migrations. A binary encoding
may be added later for very large designs, but text RON stays the default.

**Rationale:** Readable, diff-friendly in Git, supports comments, and maps
directly onto Rust types with little code.

---

## ADR-012: Project name stays ICLP
**Status:** Accepted

The project keeps the name **ICLP (Integrated Circuit Layout Program)**. Crates
are named `iclp-*`; the binary is `iclp`.

---

## ADR-013: Branching until milestone 1
**Status:** Accepted

`master` keeps the Python prototype until the Rust app reaches milestone 1 (draw,
save, GDS export on Windows, macOS and Linux). Development happens on `rust-rewrite`, which
then merges into `master`. The Python prototype is permanently preserved on
`archive/python-original`.

---

## ADR-014: Rust toolchain policy
**Status:** Accepted

Rust **2024 edition**, tracking the **latest stable** compiler. No fixed minimum
supported Rust version (MSRV) for now; revisit if Linux distributions start
packaging ICLP. A `rust-toolchain.toml` pins `channel = "stable"` with the
`rustfmt` and `clippy` components.

---

## ADR-015: Desktop only: Windows, macOS, Linux
**Status:** Accepted (supersedes ADR-009)

**Decision:** For now, ICLP targets native desktop builds for **Windows, macOS
and Linux** only. There is no browser build.

**Rationale:** Focus. A browser build adds constraints (no threads by default,
no direct file access, no external tools) that would slow down the core work.

**Consequences:** Background work uses ordinary threads; files use native
dialogs; external tools (ngspice, Yosys, OpenLane, KLayout) can be run as
subprocesses. The existing layering (GUI-free lower crates, `wgpu` rendering,
egui) keeps a browser build possible later, but nothing is done or enforced to
support it until a future ADR revisits this.

---

## ADR-016: Contributions by pull request, no sign-off required
**Status:** Accepted (supersedes ADR-010)

**Decision:** Changes are made through pull requests and merged without a
`Signed-off-by` line, Developer Certificate of Origin or contributor licence
agreement.

**Rationale:** The DCO is a project policy, not a requirement of the GPL. The GPL
only places conditions on people who distribute the software. Contributions are
covered by "inbound = outbound": a contribution to a file is licensed under that
file's licence (stated by its SPDX header and in `CONTRIBUTING.md`, and also by
GitHub's terms of service for contributions to licensed repositories). For a
project of ICLP's size, per-commit sign-off adds friction without real benefit.

**Consequences:** No sign-off check in CI. The `DCO` file is removed. If the
project grows to many outside contributors, this can be revisited.

