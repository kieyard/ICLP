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
- ✅ Release builds for Windows, macOS and Linux produced by CI (Windows and macOS
  on request, ADR-020)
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
- ✅ DRC engine (`iclp-drc`): width, spacing, enclosure, extension, exact size, area
  and landing rules; `iclp-cli drc`; cross-checked with KLayout in CI.
- ✅ Live checking in the app: marks on the canvas with a dimension line, and a panel
  that explains each problem (what, why, how to fix).
- ✅ Academy engine (`iclp-academy`): `read`, `draw`, `mistake` and `quiz` steps, check
  language v0, progress and a journal of the rules met. Every lesson is played through
  by the tests.
- ✅ Lessons A00.1–A00.5, A01.1–A01.7, A02.1–A02.8, B03.1–B03.7 and B04.1–B04.10.
- ✅ Mini-simulations for A01 (circuit, wire, RC, power, switches, binary), A02
  (silicon, doping, junction, transistor, NMOS and PMOS, I–V curves, shrinking) and B03
  (wafer, printing, building an inverter, layers), with `experiment` and `number` steps.
- ✅ "Show me what happens" for every kind of design rule, from the learner's own shapes.
- ✅ CIF import/export; SVG/PNG export.
- ✅ Derived layers (`gate = "poly and (ndiff or pdiff)"`), usable in rules and lesson
  checks and shown in the app; technologies that build on others (`extends`).
- **Lessons shippable:** Modules A00–A02, B03–B04 (foundations, fabrication, design rules).
- **Exit criteria:** a newcomer can finish lesson B04 ("break every basic rule once").

## M3: Extraction, LVS, switch-level sim
- ✅ Labels and pins: name a wire with the Label tool. Saved in `.iclp` files, and kept in
  GDSII and CIF. Every example has them.
- ✅ Nets: click a wire with the Net tool to light up everything joined to it. Names that
  are joined, in several parts or not on a wire are listed, and a line shows the way
  between two names that are joined. `iclp-cli nets` lists them, checked against KLayout.
- ✅ Transistors: every NMOS and PMOS is found and measured, shown on the canvas with its
  width and length, and can be exported as a SPICE netlist. Checked against KLayout.
- ✅ LVS v1: compare a cell with a SPICE netlist, or with a ready-made one for each common
  gate. Differences are explained in plain words and lit up on the layout. Also
  `iclp-cli lvs`.
- ✅ Truth tables: every combination of the inputs, compared with a formula such as
  `not (A and B)`. Clicking a row shows it on the layout. Also `iclp-cli truth`.
- ✅ Waveforms: every change of an input is a step, and clicking a step goes back to it.
- ✅ Switch-level simulator (`iclp-sim`).
- ✅ **Live probe mode** (ADR-019): set input pins to 0 or 1 on the canvas and
  see every net coloured by its logic level, each transistor marked ON or OFF,
  and the conducting path from VDD or GND to the output traced. X (contention)
  and Z (floating) nets get their own colours. Built on the switch-level simulator.
- ✅ **State-flow diagrams** for the Academy, generated by the probe engine: one
  picture per truth-table row (see [03: Academy](03-academy.md#state-flow-diagrams)).
- ✅ **Device generators** (built-in parameterised cells, ADR-019): place an NMOS
  or PMOS by typing W, L and the number of fingers, plus contact and via arrays
  and well/substrate taps. The result is real, DRC-clean geometry that can
  be regenerated with new parameters.
- ✅ **Simple cross-section viewer** (ADR-019): draw a cut line across your own
  layout and see a 2D slice of the layer stack along it (substrate, wells,
  diffusion, gate oxide, poly, contacts, metals), linked to the layout so that
  clicking either one highlights the other. Layer heights come from a simple
  layer-stack description added to the tech file (order and nominal thickness of
  each layer), starting with `iclp-edu`. Probe mode colours work in it too.
  C05.1 uses it to map the A02 transistor cross-section onto a real layout.
- ✅ Polygon and path (wire) tools; edit-in-place hierarchy.
- ✅ **Rotate and mirror:** turn the selection by 90° (R), or mirror it left–right or
  top–bottom, as one undoable step. Works on shapes, labels and placed cells, and on a
  generated part before it is placed. Lesson D08 needs it.
- **Lessons shippable:** C05–C07 (transistor layout, CMOS gates, verification).
  - ✅ C05 (your first transistors), C06 (CMOS logic gates) and C07 (verification). C07.5, which
    is about SPICE, came with it in M4.

## M4: Hierarchy at scale + SKY130 ✅ done
Split in two, as ADR-019 allows. Each chunk is one pull request, or two for the bigger ones.

**M4a: from single gates to a 32-bit adder in a real process**
1. ✅ **My Library:** keep your own cells and place them in any design. Finished gates in C06 can
   be kept with one click.
2. ✅ **Black-box view and arrays:** hide a cell's insides and show only its pins (K); place rows
   and grids of cells.
3. ✅ **Faster checks:** multi-threaded DRC that only looks again at what changed, and
   comparison with a netlist that keeps up with thousands of transistors. Checking each cell
   only once (hierarchical DRC) wasn't needed for that.
4. ✅ **SPICE:** real voltages, delays and currents, and lesson C07.5. ngspice is installed
   separately: ICLP finds it, and explains how to get it if it's missing.
5. ✅ **SKY130**, in two parts:
   - ✅ Tech file and rule deck with explanations, cross-checked against KLayout and Magic,
     and with the foundry's own cells and their netlists.
   - ✅ SPICE models for its transistors, and drawing them with **Place**.
6. ✅ **Lessons D08** (abstraction and standard cells), with two that teach SKY130's layers and
   rules one at a time before the learner redraws their gates in it. In two parts:
   - ✅ D08.1 to D08.5: black boxes, instances, the standard-cell plan, SKY130's layers and its
     rules. Lessons can now use SKY130, and the Box tool sticks to the outlines there.
   - ✅ D08.6 to D08.9: the learner's own library, a row of cells, how fast they are and what they
     leak, and a recap. Voltages can also show the circuit at rest.
7. ✅ **Schematic editor v1** (ADR-019). It comes before D09, where learners draw the adder's circuit
   before its layout. In two parts:
   - ✅ Draw a circuit with symbols for transistors, supplies and pins, and wires that stay joined
     when something is moved (**D** or **Schematic**). **Compare** checks the layout against it,
     and it can be exported as a SPICE netlist.
   - ✅ Symbols for the cells of the design and of My Library. The layout and the schematic side
     by side (**Shift+D** or **Both**), where what is picked in one lights up in the other, and
     so does what **Compare** finds. **Start the layout** places every part of the schematic.
8. ✅ **Lessons D09** (adders), with random tests for blocks too big for a full truth table. In two
   parts:
   - ✅ D09.1 to D09.4: adding in binary, the half adder, the full adder and a 2-bit adder. Lessons
     can now have a schematic, and in a simulation it shows the level of every wire.
   - ✅ D09.5 to D09.11: an 8-bit adder, how a multiplexer chooses, a carry-select adder of 8 bits, then both kinds with 32 bits, and subtraction. ICLP tries hundreds of
     sums on an adder that has too many inputs for a truth table, and takes its inputs as numbers.
     The copies in an array touch at the outline of the cell.

**M4b: making ICLP your own**

9. ✅ **Rule editor** and the lessons that use it:
   - ✅ The rule editor: a technology of your own, with rules and layers that you write, and small
     layouts to try them on.
   - ✅ `write_rule` lesson steps, the "derive this rule" fab-yield lab, and lessons B04.11 and
     B04.14–B04.19. B04.13 compares with GF180MCU, so it came in M5.
10. ✅ **Python API** (ADR-019):
    - ✅ An `iclp` Python package (PyO3) over the headless crates: open, edit, check and save
      designs, run DRC/extraction/LVS and the simulators, and write custom checks.
    - ✅ The app has a scripting console and a "Run Script" command, and records what you draw as
      Python.
11. ✅ **User-defined parameterised cells** written in Python, on the same mechanism as
    the M3 device generators (e.g. a ring oscillator with N stages or a guard ring
    around any shape).

## M5: Computing blocks + logic sim + RISC-V tooling
Split in two, like M4. Each chunk is one pull request, or two for the bigger ones.

**M5a: a CPU's parts, built by hand**
1. ✅ **Clocks and state:** a clock for the simulator, wires grouped into buses and shown as
   numbers, and lesson checks that run over many clock cycles.
2. ✅ **Lessons E10.1–E10.4:** latches and the flip-flop.
3. ✅ **Timing:** setup time, hold time and the fastest clock; then lessons E10.5–E10.9, up to a
   working program counter.
4. ✅ **Buses in the schematic:** draw 32 wires as one, and place 32 copies of a cell as one symbol.
5. **Lessons E11:** multiplexers, comparators, the shifter and the 32-bit ALU. ✅ Done.
6. **Lessons E12:** the SRAM cell, memory arrays and the register file. The simulator
   understands memory cells: bit lines can be let go, and ngspice can write to a cell and
   read it. ICLP tests all 32 registers through both ports. ✅ Done.

**M5b: speaking RISC-V**

7. **RISC-V tools:** an assembler, a reference RV32I simulator, and a screen for stepping through
   a program, forwards and backwards. Random programs give the same bits as GNU's assembler and the
   same results as QEMU. ✅ Done.
8. **Lessons E13:** instructions, their encoding, and real programs. ✅ Learners run and
   write programs in the lessons, and make and read instructions bit by bit.
9. **Structural Verilog**, in two halves:
   - ✅ Read and written, and layouts can be compared with it.
   - ✅ An event-driven gate-level simulator that has delays (`iclp-cli simulate`). The capstone's
     program runner in M6 will use it.
10. **GF180MCU** technology, and lesson B04.13, which compares it with SKY130. ✅ Done.
11. **OASIS** files, read and written, with files 8 to 14 times smaller than GDSII. ✅ Done.

Two choices behind this order:
- The lessons come before the gate-level simulator, as the switch-level one looks fast enough. A
  clock cycle takes 1.2 ms with 4,000 transistors and 25 ms with 65,000, if they are all counters
  that switch every time. Measured again with random inputs, per clock cycle:

  | Circuit | Transistors | Switch level | Gate level, with delays |
  |---|---|---|---|
  | 32-bit program counter | 2,176 | 1.4 ms | 0.07 ms |
  | 32-bit ALU (one calculation) | 7,308 | 1.7 ms | 0.4 ms |
  | 32 registers of 32 bits | 15,430 | 19 ms | 0.6 ms |
- In the big blocks, the learner lays out one bit by hand, and joins the copies in the schematic.

## M6: The CPU capstone
Split in two, like M4 and M5. Each chunk is one pull request, or two for the bigger ones.

**M6a: a CPU from your own parts**
1. **Program runner:** ready-made instruction and data memories to place in a schematic. ICLP runs a
   RISC-V program on the circuit, and compares every step with its reference simulator. ✅ Done, with
   a whole processor as an example (`examples/riscv32.iclp`).
2. **CPU debugger:** step through a program one clock cycle at a time, forwards and backwards. It
   shows the registers and the instruction, and lights up the active wires in the schematic and the
   layout. ✅ Done. Symbols in a schematic can now be opened to look inside them.
3. **Lessons F14.1–F14.5:** fetch, decode, the control unit, execute and write-back, with a helper
   that turns a truth table into gates. ✅ Done. Learners end with a processor that runs every
   instruction of RV32I, as a schematic. Its layout follows in F14.8.
4. **Lessons F14.6–F14.10**, in two halves:
   - ✅ F14.6 and F14.7: the first program, and finding mistakes with tests. A lesson can take the
     processor in its schematic through a program, one clock cycle at a time.
   - F14.8 to F14.10: the physical layout, the fastest clock, and a recap.
5. **Lessons F15:** pipelining, in two halves.

**M6b: letting tools do the work**

6. **LEF/DEF** files (moved from M5), which place-and-route tools use.
7. **Yosys and OpenLane:** found if they are installed, run, and their results explained.
8. **Lessons F16:** the CPU in Verilog, its automatic layout, and that layout combined with the
   learner's own register file, in two halves.

Three choices behind this plan:
- The layout of the CPU is guided. Learners plan where the blocks go and connect some of them by
  hand, and ICLP has the finished version, as routing a 32-bit CPU by hand takes far too long.
- Yosys and OpenLane stay optional (ADR-005). The lessons come with finished results.
- Verilog that describes what a circuit does goes through Yosys first, which turns it into gates
  that ICLP can simulate. So there is no second simulator to build.

## M7: Tape-out
- Tiny Tapeout project template export; full sign-off checklist UI.
- Antenna, density, latch-up rule kinds complete for SKY130, and the other rules that
  [02](02-technology-and-drc.md#sky130) lists as left out.
- **Lessons shippable:** G17–G18 (physical verification at scale, tape-out).

## Later / stretch
- **2.5D and 3D views (teaching priority among the stretch goals):** build on the M3
  cross-section viewer with a tilted 2.5D view of a whole cell, then a 3D layer-stack
  viewer, plus process-accurate profiles (sloped etches, planarisation) for real PDKs.
  (A02 and B03 ship in M2, before the M3 viewer, so they use canned cross-section
  mini-simulations of a reference transistor.)
- Browser (WebAssembly) build of the Academy, if there's demand (see ADR-015).
- Educator mode, lesson packs, translations.
- IHP SG13G2 tech.
- *(Moved up into milestones by ADR-019: scripting is now M4, the schematic editor
  M4, live probe mode, device generators and the simple cross-section viewer M3.)*

## Rough priority if time is short

1. Correct data model + GDSII (without this, nothing else matters)
2. DRC with explanations (the core teaching tool)
3. Academy engine (the differentiator)
4. Extraction/LVS
5. Simulation
6. Everything else
