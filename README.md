# ICLP: Integrated Circuit Layout Program

A free and open-source integrated circuit layout program, built from the ground
up for people with **no experience**. It has a built-in **Academy** that takes you
from "what is a chip?" to designing and verifying your own **RISC-V** processor.

> **Status:** early development. This is a ground-up rewrite in Rust for
> Windows, macOS and Linux. Milestone 0 (foundations) is done: the geometry
> engine, design database with undo/redo, and technology-file loader all work
> and are tested. Milestone 1 is under way: designs can already be saved,
> loaded, imported from the original Python ICLP and exported to GDSII from the
> command line, but there is no app window yet.

## What it will be

- A real layout tool: draws valid GDSII that works with KLayout, Magic and
  OpenLane, targeting the open SkyWater SKY130 and GF180MCU processes.
- A design rule checker that *teaches*: every error explains what went wrong,
  why it matters physically, and how to fix it.
- A built-in Academy that leads you into mistakes on purpose, so you learn why each
  rule exists, then shows you how to write your own rules.
- A curriculum that climbs the abstraction ladder: transistors → gates → adders
  → ALU → a working RV32I CPU → tape-out.

## Building

You need [Rust](https://rustup.rs) (latest stable). Then, from the repository root:

```
cargo test --workspace
```

| Crate | What it does |
|-------|--------------|
| [`iclp-geom`](crates/iclp-geom) | Integer geometry: points, rectangles, polygons, wires, rotations/mirrors, and region boolean operations (AND/OR/NOT/XOR, grow/shrink) |
| [`iclp-db`](crates/iclp-db) | The design database: cells, shapes, hierarchical instances, spatial queries, undo/redo transactions |
| [`iclp-tech`](crates/iclp-tech) | Technology files: layers, design rules and their explanations, with friendly error reports |
| [`iclp-io`](crates/iclp-io) | File formats: native `.iclp`, GDSII read/write, and import of files from the original Python ICLP |
| [`iclp-edit`](crates/iclp-edit) | Editing without a window: zoom/pan maths, grid snap, picking, selection, and the select, box and move tools |
| [`iclp-cli`](crates/iclp-cli) | Command-line tool to convert and inspect designs |

Technology files live in [`technologies/`](technologies/); example designs in
[`examples/`](examples/).

For example, to bring a design from the original Python version into
KLayout:

```
git show archive/python-original:test_files/NOT_GATE.txt > NOT_GATE.txt
cargo run -p iclp-cli -- convert NOT_GATE.txt not_gate.gds
cargo run -p iclp-cli -- info not_gate.gds
```

## Documentation

- [`planning/`](planning/README.md): vision, architecture, DRC, Academy design, roadmap, decisions
- [`lessons/`](lessons/README.md): the Academy curriculum and lesson plans

## History

The original Python/Tkinter prototype (2019–2020) is preserved on the
[`archive/python-original`](https://github.com/kieyard/ICLP/tree/archive/python-original) branch.

## Contributing

Contributions are welcome via pull request. See [`CONTRIBUTING.md`](CONTRIBUTING.md).

## Licence

ICLP is free software, licensed under the **GNU General Public License,
version 2 or (at your option) any later version** (`GPL-2.0-or-later`). See
[`LICENSE`](LICENSE). Built copies of the app include libraries licensed
under Apache-2.0, so they are distributed under the terms of GPL version 3
([`LICENSES/GPL-3.0.txt`](LICENSES/GPL-3.0.txt)); see
[ADR-017](planning/08-decisions.md#adr-017-licence-gpl-20-or-later).

Academy lesson content in [`lessons/`](lessons/) is licensed under
[CC BY-SA 4.0](lessons/LICENSE.md).
