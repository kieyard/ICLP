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
| **Slint** | Declarative UI, polished widgets, good tooling | Licensing terms need review for our chosen licence; custom canvas integration less direct |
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
**Status:** Proposed

The original repo is **MIT** licensed (see `/LICENSE`). Options for the rewrite:
- **Keep MIT:** simplest, continuous with the original.
- **GPL-3.0:** keeps derivatives open (KLayout is GPL).
- **Apache-2.0 / MIT:** maximises reuse, including embedding in other tools.
- **Lessons/content:** CC BY-SA 4.0 is the usual choice for educational material.

Decide before the first code lands, since changing later requires contributor consent.

---

## ADR-007: Lessons stored as Markdown + TOML in the main repository
**Status:** Accepted

Lessons live in `lessons/` and are versioned with the engine. Every lesson has a
CI-checked reference solution, so engine changes can't silently break content.
