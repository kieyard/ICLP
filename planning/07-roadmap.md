# 07: Roadmap

Milestones are ordered so that **something useful and teachable exists as early
as possible**, and the Academy grows alongside the engine. Lessons for a module
can only ship once the features they need exist.

## M0: Foundations (scaffolding) ✅ done
- Cargo workspace (Rust 2024 edition, latest stable), CI on Windows, macOS and Linux
  (build, test, clippy, fmt, `cargo-deny` licence check),
  SPDX headers (now GPL-2.0-or-later, see ADR-017).
- `iclp-geom`: points, rects, transforms, Manhattan booleans, R-tree.
- `iclp-db`: library/cell/shape/instance model, command-based edits with undo/redo.
- `iclp-tech`: TOML tech loader; `iclp-edu` tech v0.1.
- **Exit criteria:** headless tests create a hierarchical design, undo/redo it,
  and query it spatially.
- **Done:** all of the above, with 58 tests including property-based tests of
  the region engine and of undo/redo. The exit test
  (`crates/iclp-db/tests/m0_exit.rs`) draws a real CMOS inverter on `iclp-edu`
  layers, builds a rotated/mirrored hierarchy, measures transistor gate area
  with region operations, queries it spatially, and undoes and redoes it all.
- **Deferred:** diagonal (non-Manhattan) polygons in the region engine;
  spatial indexing of instances (queries scan a cell's instances linearly);
  derived layers and tech inheritance (`extends`) in tech files (M2).

## M1: First window: draw and save
- ✅ `iclp-app` window with canvas, layer palette, select/box/move tools, zoom/pan,
  grid snap, undo/redo, open/save/export and an unsaved-changes prompt.
- ✅ Release builds for Windows, macOS and Linux produced by CI
  (`.github/workflows/release.yml`).
- ✅ Release builds include the licence and copyright notices of every bundled
  dependency (`THIRD-PARTY-NOTICES.txt`, generated with `cargo-about`).
- ✅ `iclp-render` (wgpu) with layer styles and stipples. Measured with a million
  rectangles: flattening takes about 0.13 s (only after an edit; panning and
  zooming reuse it). Making that incremental is future work.
- ✅ Native `.iclp` save/load; **GDSII read/write**; legacy Python `.txt` import
  (`iclp-io`), plus an `iclp-cli` tool (`convert`, `info`) and a KLayout
  cross-check in CI.
- **Exit criteria:** import the old `test_files/NOT_GATE.txt` (from the
  `archive/python-original` branch) into ICLP and export
  GDS that KLayout opens correctly, on Windows, macOS and Linux.
- **Branching:** at the end of M1, `rust-rewrite` merges into `master` (ADR-013).

## M2: DRC v1 + Academy v0
- DRC engine: width, spacing, enclosure, extension, area; live incremental mode.
- Violation panel with Explain text.
- Academy engine: `read`, `draw`, `planned_mistake`, `quiz` steps; check language v0.
- CIF import/export; SVG/PNG export.
- **Lessons shippable:** Modules A00–A02, B03–B04 (foundations, fabrication, design rules).
- **Exit criteria:** a newcomer can finish lesson B04 ("break every basic rule once").

## M3: Extraction, LVS, switch-level sim
- Connectivity, net highlighting, device recognition, SPICE export.
- LVS v1 against SPICE/text netlists, with friendly mismatch reports.
- Switch-level simulator + truth-table runner + waveform viewer.
- Polygon and path (wire) tools; ports and labels; edit-in-place hierarchy.
- **Lessons shippable:** C05–C07 (transistor layout, CMOS gates, verification).

## M4: Hierarchy at scale + SKY130
- Hierarchical DRC; arrays; abstract views; personal component library.
- SKY130 tech file and rule deck (with explanations), cross-checked against KLayout/Magic.
- OASIS support. ngspice integration for analog simulation.
- "Show me what happens" visualisations for core rule kinds.
- Rule editor + `write_rule` lesson steps + "derive this rule" fab-yield lab.
- **Lessons shippable:** D08–D09 (abstraction, standard cells, adders), B04 advanced.

## M5: Computing blocks + logic sim + RISC-V tooling
- Event-driven logic simulator on extracted gate netlists and structural Verilog.
- RV32I reference ISA simulator; RISC-V assembler for lesson programs; program runner.
- LEF/DEF and structural Verilog I/O.
- GF180MCU tech.
- **Lessons shippable:** E10–E13 (sequential logic, ALU, memory, RISC-V ISA).

## M6: The CPU capstone
- Integration with Yosys/OpenLane (optional, detected); view/explain their results.
- Mixed hand-made + automated blocks.
- Cycle-by-cycle CPU debugger linked to layout (click a signal in the waveform → highlight the net).
- **Lessons shippable:** F14–F16 (single-cycle RV32I, pipelining, HDL & automated flow).

## M7: Tape-out
- Tiny Tapeout project template export; full sign-off checklist UI.
- Antenna, density, latch-up rule kinds complete for SKY130.
- **Lessons shippable:** G17–G18 (physical verification at scale, tape-out).

## Later / stretch
- Browser (WebAssembly) build of the Academy, if there's demand (see ADR-015).
- Scripting (Python via PyO3 and/or embedded Rhai).
- Schematic editor.
- 2.5D cross-section view, 3D layer-stack viewer.
- Educator mode, lesson packs, translations.
- IHP SG13G2 tech.

## Rough priority if time is short

1. Correct data model + GDSII (without this, nothing else matters)
2. DRC with explanations (the core teaching tool)
3. Academy engine (the differentiator)
4. Extraction/LVS
5. Simulation
6. Everything else
