# ICLP: Integrated Circuit Layout Program

A free and open-source integrated circuit layout program, built from the ground
up for people with **no experience**. It has a built-in **Academy** that takes you
from "what is a chip?" to designing and verifying your own **RISC-V** processor.

> **Status:** planning. This `rust-rewrite` branch is a ground-up rewrite in
> Rust, for Windows, macOS, Linux and the web browser. No code yet: start with
> the design documents.

## What it will be

- A real layout tool: draws valid GDSII that works with KLayout, Magic and
  OpenLane, targeting the open SkyWater SKY130 and GF180MCU processes.
- A design rule checker that *teaches*: every error explains what went wrong,
  why it matters physically, and how to fix it.
- A built-in Academy that leads you into mistakes on purpose, so you learn why each
  rule exists, then shows you how to write your own rules.
- A curriculum that climbs the abstraction ladder: transistors → gates → adders
  → ALU → a working RV32I CPU → tape-out.

## Documentation

- [`planning/`](planning/README.md): vision, architecture, DRC, Academy design, roadmap, decisions
- [`lessons/`](lessons/README.md): the Academy curriculum and lesson plans

## History

The original Python/Tkinter prototype (2019–2020) is preserved on the
[`archive/python-original`](https://github.com/kieyard/ICLP/tree/archive/python-original) branch.

## Contributing

Contributions are welcome. See [`CONTRIBUTING.md`](CONTRIBUTING.md). Like the Linux
kernel, commits must be signed off under the [Developer Certificate of Origin](DCO)
(`git commit -s`).

## Licence

ICLP is free software, licensed under the **GNU General Public License,
version 2 only** (`GPL-2.0-only`), the same licence as the Linux kernel. See
[`LICENSE`](LICENSE).

Academy lesson content in [`lessons/`](lessons/) is licensed under
[CC BY-SA 4.0](lessons/LICENSE.md).
