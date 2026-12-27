# 05: File Formats & Interoperability

The Python version had its own text format and nothing else, so its designs could
never leave the program. In the rewrite, interoperability is a requirement from
the first milestone.

## Native project format: `.iclp`

- **Purpose:** keep everything GDSII can't hold: cell metadata and descriptions,
  ports with directions, lesson links, view settings, DRC waivers, notes.
- **Encoding:** **RON** (Rust Object Notation), a human-readable, diff-friendly
  text format that maps directly onto the Rust data model via `serde`
  (see [ADR-011](08-decisions.md#adr-011-native-file-format-ron)). An optional compact
  binary encoding may be added later for very large designs. Text matters because
  learners and educators will share designs in Git, and learners can open a file
  to see what a layout really is.
- **Versioned schema** with forward migration (`format_version = 1`). A reader
  refuses versions newer than it knows, with a message asking the user to update,
  rather than guessing.
- **Status (M1):** version 1 is implemented in `iclp-io`. It holds the library
  name, technology, units, layer names, and every cell's rectangles, polygons,
  paths and named instances. Version 2 (M3) adds labels, each marked as a pin or
  not; a design without labels is still saved as version 1. Version 3 (M3) adds how
  generated cells were made, and is only used for designs that have one. Version 4 (M4)
  adds arrays: a placed cell can say how many columns and rows of it there are. Version 5 (M4)
  adds a cell's schematic: its symbols, which can be other cells, and its wires. Version 6 (M5)
  adds names for several wires (`A[7:0]`) and symbols for several cells. Metadata, waivers and
  the rest arrive with the features that need them. [`examples/inverter.iclp`](../examples/inverter.iclp)
  shows what a file looks like.
- ✅ **Generated cells** (M3, ADR-019) are saved as the generator's name, version and
  parameters, along with the geometry it produced. A reader without that generator
  (or a newer version of it) still has the geometry, and a warning says that the
  cell can't be regenerated.
- A project can be one file or a directory (`my_cpu.iclp/` with one file per cell)
  for nicer Git diffs on big projects.

## Industry formats

| Format | Read | Write | Notes |
|--------|------|-------|-------|
| **GDSII** (`.gds`) | M1 ✅ | M1 ✅ | The universal tape-out format. Our own reader/writer in `iclp-io`: the format is simple, and owning the code lets every error explain itself in plain English. CI checks every export against KLayout on all three OSes (see below). |
| **OASIS** (`.oas`) | M5 ✅ | M5 ✅ | Compact modern successor to GDSII; used by KLayout and others. See below. |
| **CIF** (`.cif`) | M2 ✅ | M2 ✅ | Simple text format, good for teaching ("look, this is what a layout file is"). |
| **LEF/DEF** | M6 | M6 | Abstract cell views and placed/routed designs, needed for OpenROAD integration. |
| **SPICE netlist** | M3 | M3 | Extraction output, LVS reference, ngspice simulation. |
| **Verilog (structural)** | M5 ✅ | M5 ✅ | LVS reference for standard-cell designs; capstone flow. See below. |
| **SVG/PNG** | — | M2 ✅ | Export pictures for reports and lessons. |
| **Legacy ICLP Python `.txt`** | M1 ✅ | — | Import designs from the original version (rectangles + material; the example files from the `archive/python-original` branch are test fixtures). One 20-pixel grid square becomes one lambda, y is flipped, and materials map to `iclp-edu` layers. `P-substrate` is skipped with an explanation, because the substrate is never drawn. |

(M-numbers refer to milestones in [07-roadmap.md](07-roadmap.md).)

## Verilog in detail

`iclp-verilog` reads modules made of gates, transistors, other modules and `assign` with
`& | ^ ~ ?:` and the like, also with buses and rows of copies. That is what Yosys writes after
synthesis. Anything that describes what a circuit *does* (`always`, `+`) is refused with an
explanation, and so are parameters.

- A module that isn't in the file can be a cell of the design. Gates with one or two inputs are
  taken from ICLP's ready-made circuits. So a layout can be compared with a few lines of gates.
- A schematic is written with one module per cell, and buses and copies stay as they are. A cell
  that only has a layout is written with its transistors.
- `nmos` and `pmos` work in one direction, so the end nearer to the supply is written as the source.
  Only transistors that pass signals both ways become `tranif1` and `tranif0`. Icarus Verilog 12
  gets a chain of those wrong, even two inverters.
- Checked with `scripts/check_verilog_with_icarus.py`: Icarus Verilog calculates with the gates, the
  8-bit adder and the 32-bit ALU that ICLP wrote. This isn't part of CI.
- Verilog isn't turned into a schematic, as nothing in it says where the symbols should go.

## GDSII support in detail

Read and written: boundaries, boxes, paths with flush or square ends, cell
references in all eight Manhattan orientations, arrays (one whose columns or rows
are slanted is read as single instances, with a warning), and text, which becomes labels. A
GDSII file can't say which labels are pins, so they are all read as pins. A label
whose text type isn't in the technology goes on the drawn layer with the same layer
number, if there is only one. Nodes are skipped with a warning. Anything ICLP cannot represent exactly (magnified
or off-angle references, round path ends, odd path widths, units that are
not a whole fraction of a micrometre) is refused with a message naming the
cell, never approximated silently.

**Cross-checking with KLayout.** `scripts/check_with_klayout.py` converts
designs with `iclp-cli`, reads the GDS with KLayout's Python module, and
requires KLayout to see exactly what ICLP meant: the same cells, top cells,
bounding boxes, flattened shape counts and merged per-layer areas, plus an
XOR of the flattened geometry that must come out empty. KLayout then
re-writes the file and ICLP must read KLayout's version back identically.
CI runs this on Linux. Our UNITS record is byte-for-byte
what KLayout writes.

## OASIS support in detail

An OASIS file holds the same as a GDSII file, with the same layer numbers and the same limits: all
labels are read as pins, and what ICLP can't represent exactly is refused.

- Every kind of record is read. Trapezoids, which OASIS has many short forms for, become polygons.
  Circles are refused. Properties are ignored, with a warning if they belong to shapes.
- ICLP writes equal rectangles as one with a list of places, leaves out what stays the same,
  compresses each cell, and ends the file with a checksum. The checksum of any file is checked when
  it is read, so damage doesn't go unnoticed.
- Real cell libraries take 8 to 14 times less space than as GDSII: SKY130's
  `sky130_fd_sc_hd` goes from 4.2 MB to 0.39 MB (KLayout: 0.35 MB).
- A few bytes can ask for a million copies, so there is a limit on how large a design can get.
- `scripts/check_with_klayout.py` checks OASIS both ways, in CI too.
  `scripts/check_oasis_with_klayout.py` makes random files with every kind of record that KLayout
  understands, as no program writes them all: 1,200 files were read the same by both. This isn't
  part of CI.

## CIF support in detail

Read and written: boxes, polygons and calls to other symbols in all eight
orientations. Our files use the largest unit that fits the design exactly, so
the numbers stay short enough to read. Each layer's short name comes from the
technology file (`cif = "M1"`); a layer without one uses its GDSII numbers, as
in `L66D20`. Labels use the `94` command, which many programs share; like GDSII, it
can't say which are pins.

CIF wires officially have round ends, but most programs give them square ones.
ICLP writes wires as boxes to leave no doubt, and reads them with square ends
and a warning. Circles, turns other than quarter turns, and deleted symbols are
refused with the line number. The KLayout check above covers CIF as well, in
both directions.

## Pictures

An SVG or PNG shows one cell and everything in it, in the app's colours and
patterns. The app leaves out layers that are hidden. Labels aren't drawn yet.

## GDS layer mapping

GDSII stores only layer/datatype numbers. The tech file maps names ↔ numbers.
For SKY130 and GF180 we use the official PDK numbers, so files open correctly in
KLayout and Magic with their standard layer properties.

**Implemented (M4).** A layer can have a second pair of numbers, `label`, for its text:
SKY130 keeps labels apart from shapes. A GDSII file doesn't say which technology it is for,
so ICLP takes the bundled one that knows the most of its layers.

## Working alongside other tools

- **KLayout:** ICLP-written GDS should be clean in the KLayout SKY130 DRC
  deck for the rules ICLP implements. We could also export a `.lyp` layer
  properties file matching ICLP's colours.
- **Magic:** GDS round-trip; reference comparisons for DRC/extraction.
- **OpenLane/OpenROAD:** import their final GDS/DEF to view and explain; export
  hand-built cells as LEF + GDS so they can be used as macros in an automated flow.
- **Tiny Tapeout:** project template export matching the shuttle's expected tile
  size, pin layout and file structure (details to be checked against their current
  specification at implementation time, since it changes per shuttle).
