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
DRC/extraction); good cross-platform GUI and GPU options; WebAssembly target for a
possible browser Academy; Cargo makes building and contributing straightforward.

**Consequences:** A slower start than Python. Contributors need Rust knowledge.
Speed comes mainly from architecture (data model, spatial indexing, GPU
rendering, parallelism), not the language alone. These docs must keep that in focus.

---

## ADR-002: GUI framework
**Status:** Proposed

**Options considered:**

| Option | Pros | Cons |
|--------|------|------|
| **egui / eframe + custom wgpu canvas** | Pure Rust, fast to iterate, works on desktop + wasm, easy custom painting | Immediate-mode; less native look; complex layouts need care |
| **iced** | Elm-style architecture, pure Rust, wgpu-based | Smaller widget ecosystem; API still changing |
| **Slint** | Declarative UI, polished widgets, good tooling | Open-source option is GPLv3, which is **incompatible with GPL-2.0-only** (ADR-006); custom canvas integration less direct |
| **Tauri (web UI) + Rust core** | Rich HTML/CSS for lesson pages; huge ecosystem | Two languages; heavy canvas rendering through a webview bridge |
| **Qt via bindings** | Mature and proven (KLayout uses Qt) | Rust bindings are less mature; C++ toolchain dependency |

**Leaning:** egui/eframe for panels and lesson pages, with the layout canvas
rendered by our own `iclp-render` on wgpu. Revisit after an M1 prototype that
tests: 1M-shape pan/zoom, rich lesson text rendering (Markdown, images, math) and
docking panels.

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
