# What is in each crate

ICLP is a Cargo workspace. Everything below `iclp-app` works without a window. For how the
parts fit together, see the [architecture](../planning/01-architecture.md).

| Crate | What it does |
|-------|--------------|
| [`iclp-geom`](../crates/iclp-geom) | Integer geometry: points, rectangles, polygons, wires, rotations/mirrors, and region boolean operations (AND/OR/NOT/XOR, grow/shrink) |
| [`iclp-db`](../crates/iclp-db) | The design database: cells, shapes, hierarchical instances, spatial queries, undo/redo transactions |
| [`iclp-tech`](../crates/iclp-tech) | Technology files: layers, design rules and their explanations, with friendly error reports |
| [`iclp-drc`](../crates/iclp-drc) | Design rule checking: finds mistakes, measures them and says what each rule needs |
| [`iclp-gen`](../crates/iclp-gen) | Draws transistors, contact and via arrays and taps from a few numbers, following the technology's rules |
| [`iclp-extract`](../crates/iclp-extract) | Works out the circuit in a layout: which shapes are joined into which wires, and where the transistors are. Writes SPICE netlists |
| [`iclp-schematic`](../crates/iclp-schematic) | Schematics: what the symbols look like, what the wires join, and editing them. Also makes gates from a truth table |
| [`iclp-verilog`](../crates/iclp-verilog) | Reads and writes circuits as structural Verilog, so that a layout can be compared with it |
| [`iclp-sim`](../crates/iclp-sim) | Simulates the circuit, treating each transistor as a switch, and explains every level. Also truth tables, state-flow diagrams, how fast a clock can be, and real voltages through ngspice |
| [`iclp-riscv`](../crates/iclp-riscv) | RISC-V (RV32I): an assembler that explains mistakes, and a reference processor that runs programs one instruction at a time, forwards and backwards |
| [`iclp-cpu`](../crates/iclp-cpu) | Runs RISC-V programs on the circuit of a processor, and compares every step with the reference processor. It can also go through a program one clock cycle at a time, and back |
| [`iclp-academy`](../crates/iclp-academy) | The Academy: loads lessons, marks the learner's work and remembers progress |
| [`iclp-io`](../crates/iclp-io) | File formats: native `.iclp`, GDSII and OASIS read/write, and import of files from the original Python ICLP |
| [`iclp-edit`](../crates/iclp-edit) | Editing without a window: zoom/pan maths, grid snap, picking, selection, and the drawing and editing tools |
| [`iclp-render`](../crates/iclp-render) | Draws layouts on the GPU (wgpu) with each layer's colour and fill pattern |
| [`iclp-app`](../crates/iclp-app) | The desktop app (egui): canvas, layer palette, tools, menus and files |
| [`iclp-cli`](../crates/iclp-cli) | Command-line tool to convert, inspect and check designs |
| [`iclp-python`](../crates/iclp-python) | The `iclp` Python package, for scripts that draw, check and simulate designs |

Technology files are in [`technologies/`](../technologies/), lessons in [`lessons/`](../lessons/README.md),
and example designs in [`examples/`](../examples/README.md).
