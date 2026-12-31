# ICLP: Integrated Circuit Layout Program

A free and open-source integrated circuit layout program, built from the ground
up for people with **no experience**. It has a built-in **Academy** that takes you
from "what is a chip?" to designing and verifying your own **RISC-V** processor.

> **Status:** early development. This is a ground-up rewrite in Rust for
> Windows, macOS and Linux. You can draw transistors and gates, check them against the
> design rules, simulate them (with real voltages too, if you install
> [ngspice](https://ngspice.sourceforge.io)), compare them with the circuit you meant, see them from the
> side, and exchange designs with other programs. Besides a simple teaching process, you can
> draw for two real ones: SkyWater's SKY130 and GlobalFoundries' GF180MCU. The Academy goes
> from the very beginning to programs in RISC-V machine code. For what comes next, see the
> [roadmap](planning/07-roadmap.md).

![An Academy lesson: the learner has moved two wires too close together, and ICLP explains why that matters](docs/images/academy.png)

To start the Academy, press **Academy** in the toolbar.

![The ICLP window explaining a design rule problem in the NOT gate imported from the original Python ICLP](docs/images/iclp-window.png)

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
cargo run -p iclp-app                     # open the app
cargo run -p iclp-app -- design.iclp      # open a design (.iclp, .gds, .oas, .cif or old .txt)
cargo test --workspace                    # run the tests
```

On Linux the app needs a Vulkan or OpenGL driver; without a GPU, Mesa's
software driver (`mesa-vulkan-drivers` on Debian/Ubuntu) works.

In the app:

- **Draw:** **B** box, **Y** polygon, **W** wire, **L** label, **G** generate a transistor,
  contacts or a tap from its size.
- **Change:** **S** select, **M** move, **R** rotate, **H** mirror left to right, **V** mirror
  top to bottom, **Del** delete, **E** edit a placed cell and **Shift+E** go back out,
  **Ctrl+Z/Y** undo and redo. Select a placed cell to set how many columns and rows of it
  there are.
- **Look:** **N** light up a net, **T** show the transistors, **P** simulate, **C** compare with
  a netlist, **X** see the layout from the side, **K** show placed cells as black boxes, **F** zoom
  to fit.
- **Program:** **Shift+P** opens a screen where you write a program for a RISC-V processor and watch
  it run. **F5** run or pause, **F10** one step, **Shift+F10** one step back.

Scroll to zoom, and drag with the middle or right button to pan. Click a layer in the palette
to draw on it.

| Crate | What it does |
|-------|--------------|
| [`iclp-geom`](crates/iclp-geom) | Integer geometry: points, rectangles, polygons, wires, rotations/mirrors, and region boolean operations (AND/OR/NOT/XOR, grow/shrink) |
| [`iclp-db`](crates/iclp-db) | The design database: cells, shapes, hierarchical instances, spatial queries, undo/redo transactions |
| [`iclp-tech`](crates/iclp-tech) | Technology files: layers, design rules and their explanations, with friendly error reports |
| [`iclp-drc`](crates/iclp-drc) | Design rule checking: finds mistakes, measures them and says what each rule needs |
| [`iclp-gen`](crates/iclp-gen) | Draws transistors, contact and via arrays and taps from a few numbers, following the technology's rules |
| [`iclp-extract`](crates/iclp-extract) | Works out the circuit in a layout: which shapes are joined into which wires, and where the transistors are. Writes SPICE netlists |
| [`iclp-schematic`](crates/iclp-schematic) | Schematics: what the symbols look like, what the wires join, and editing them. Also makes gates from a truth table |
| [`iclp-verilog`](crates/iclp-verilog) | Reads and writes circuits as structural Verilog, so that a layout can be compared with it |
| [`iclp-sim`](crates/iclp-sim) | Simulates the circuit, treating each transistor as a switch, and explains every level. Also truth tables, state-flow diagrams, how fast a clock can be, and real voltages through ngspice |
| [`iclp-riscv`](crates/iclp-riscv) | RISC-V (RV32I): an assembler that explains mistakes, and a reference processor that runs programs one instruction at a time, forwards and backwards |
| [`iclp-cpu`](crates/iclp-cpu) | Runs RISC-V programs on the circuit of a processor, and compares every step with the reference processor. It can also go through a program one clock cycle at a time, and back |
| [`iclp-academy`](crates/iclp-academy) | The Academy: loads lessons, marks the learner's work and remembers progress |
| [`iclp-io`](crates/iclp-io) | File formats: native `.iclp`, GDSII and OASIS read/write, and import of files from the original Python ICLP |
| [`iclp-edit`](crates/iclp-edit) | Editing without a window: zoom/pan maths, grid snap, picking, selection, and the drawing and editing tools |
| [`iclp-render`](crates/iclp-render) | Draws layouts on the GPU (wgpu) with each layer's colour and fill pattern |
| [`iclp-app`](crates/iclp-app) | The desktop app (egui): canvas, layer palette, tools, menus and files |
| [`iclp-cli`](crates/iclp-cli) | Command-line tool to convert, inspect and check designs |
| [`iclp-python`](crates/iclp-python) | The `iclp` Python package, for scripts that draw, check and simulate designs |

Technology files live in [`technologies/`](technologies/); example designs,
from a single transistor to an 8-bit adder and a counter, in [`examples/`](examples/README.md).

For example, to bring a design from the original Python version into
KLayout:

```
git show archive/python-original:test_files/NOT_GATE.txt > NOT_GATE.txt
cargo run -p iclp-cli -- convert NOT_GATE.txt not_gate.gds
cargo run -p iclp-cli -- info not_gate.gds
```

It also reads and writes OASIS (`.oas`), the compact successor to GDSII, and CIF
(`.cif`), a layout format you can read as plain text, and draws pictures (`.svg` or `.png`):

```
cargo run -p iclp-cli -- convert examples/inverter.iclp inverter.svg
```

To check a design against the rules, with an explanation of every mistake:

```
cargo run -p iclp-cli -- drc examples/inverter.iclp
```

To list the wires, with their names and anything odd about them:

```
cargo run -p iclp-cli -- nets examples/xor2.iclp
```

To write the circuit as a SPICE netlist, for circuit simulators:

```
cargo run -p iclp-cli -- netlist examples/xor2.iclp xor2.sp
cargo run -p iclp-cli -- netlist examples/xor2.iclp xor2.v      # as structural Verilog
cargo run -p iclp-cli -- simulate examples/adder8.iclp --steps "A=200,B=55; CIN=1"
```

To check that a layout is the circuit you meant (LVS):

```
cargo run -p iclp-cli -- lvs examples/nand2.iclp --netlist examples/netlists/nand2.sp
```

Without `--netlist`, it is compared with the schematic of the same cell:

```
cargo run -p iclp-cli -- lvs examples/nand2.iclp
```

To see a cell's truth table, check it against a formula, or draw how the level reaches the output:

```sh
cargo run -p iclp-cli -- truth examples/nand2.iclp --expect "Y = not (A and B)"
cargo run -p iclp-cli -- flow examples/xor2.iclp xor2.svg --set A=1,B=0
```

To see how long the outputs take to change, install [ngspice](https://ngspice.sourceforge.io) and run:

```sh
cargo run -p iclp-cli -- spice examples/inverter.iclp
cargo run -p iclp-cli -- spice examples/inverter.iclp --sweep A
```

To run a RISC-V program, or see the instructions it turns into:

```sh
cargo run -p iclp-cli -- run examples/programs/fibonacci.s
cargo run -p iclp-cli -- asm examples/programs/fibonacci.s
```

To run it on the circuit of a processor, a schematic or structural Verilog, and compare every step
with what should happen:

```sh
cargo run --release -p iclp-cli -- run examples/programs/sort.s --on examples/riscv32.iclp
```

To estimate how long the slowest signal takes and how fast a clock can be, without ngspice:

```sh
cargo run -p iclp-cli -- speed examples/counter4.iclp
```

To write rules of your own, choose **Check > My Rules** in the app. It keeps them in a small
file that builds on `iclp-edu`, `sky130` or `gf180mcu`. You can also write one by hand, such as
[`examples/my-tech.toml`](examples/my-tech.toml), and check a design with it:

```
cargo run -p iclp-cli -- drc examples/inverter.iclp --tech examples/my-tech.toml
```

Each rule can come with small layouts that should keep it or break it. To try them all:

```
cargo run -p iclp-cli -- rules examples/my-tech.toml
```

To do any of this in a script, or to write checks that need more than a rule, use
[`iclp` from Python](crates/iclp-python/README.md). In the app, the **Script** menu has a console,
runs scripts on the open design, and records what you draw as a script. **Place > My Generators**
draws cells from a few numbers, with Python that you write. If you build ICLP
yourself, that also needs `cargo build -p iclp-python`. Without the app:

```python
import iclp

cell = iclp.open("examples/nand2.iclp").top
print(cell.check(), cell.truth_table())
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
[ADR-017](planning/08-decisions.md#adr-017-licence-gpl-20-or-later). Release
packages also contain `THIRD-PARTY-NOTICES.txt` with every bundled library's
licence, including the font licences of the bundled UI fonts (ADR-018).

Academy lesson content in [`lessons/`](lessons/) is licensed under
[CC BY-SA 4.0](lessons/LICENSE.md).
