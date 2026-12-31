# 04: Verification & Simulation

DRC answers "can this be manufactured?". Two more questions matter:

- **Is it the circuit I meant?** Answered by extraction and **LVS** (Layout vs Schematic).
- **Does it work, and how fast?** Answered by **simulation**.

## Extraction (`iclp-extract`)

1. **Connectivity:** using the tech file's connectivity table, merge touching
   shapes on connected layers into **nets**. Labels/ports name the nets.
   **Implemented (M3).** Shapes that share an edge are joined; shapes that only meet at a
   corner are not. `scripts/check_nets_with_klayout.py` compares every net and transistor with KLayout's,
   in the examples and in random designs, and runs in CI. Layers with diagonal shapes
   can't be followed yet and are reported.
2. **Device recognition:** using derived layers and device definitions, find
   transistors (`gate = poly AND diff`), their terminals, and their W/L.
   **Implemented (M3).** A gate must have exactly two pieces of diffusion beside it. W is the
   average length of the two edges they share with it, and L is the gate's area divided by W,
   as in KLayout. Taps can be drawn, but the well and the
   wafer aren't followed as wires yet, so netlists always put the bodies on the supplies.
3. **Parasitics:** area/perimeter capacitance and wire resistance
   estimates from the tech file. Enough for teaching timing intuition. Not sign-off.
   **Capacitance to the wafer is implemented (M4)**, for SPICE. Wire resistance and
   wire-to-wire capacitance are left out so far.
4. **Output:** an in-memory netlist plus SPICE export.
   **Implemented (M3).** The cell is written as one flat `.subckt`, with its pins as ports.

### Beginner features

- **Net highlighting:** click a wire to light up everything electrically
  connected to it. This is one of the most useful features for spotting shorts and opens.
- **Device overlay:** extracted transistors drawn with symbols on top of the
  layout ("this overlap *is* an NMOS transistor, W=0.42 µm, L=0.15 µm").
- **Short/open finder:** if two differently-labelled nets merge (a short), show the
  shortest path of shapes between the two labels.

## LVS

Compares the extracted netlist with a reference (a schematic netlist, a SPICE file,
or a Verilog gate-level netlist for standard-cell designs).

- **Algorithm:** graph isomorphism with iterative partition refinement (as in
  Netgen and similar tools), seeded by port/label names.
- ✅ **LVS v1 (M3):** the whole cell is compared at once. Pins are paired up by name and
  the rest by what it is joined to. Swapping source and drain, reordering transistors in
  a chain, and splitting a wide transistor into several side by side make no difference.
  Sizes are compared if the netlist gives them, to within 1%. The body isn't compared,
  as it isn't drawn. Random circuits are checked against a brute-force comparison.
- **Hierarchical LVS** (later): compare cell by cell when both sides share hierarchy.
- **Friendly mismatch reports:**
  - "Your layout has 3 transistors; the schematic has 4. Missing: a PMOS connected
    between VDD and Y."
  - "Net A in your layout connects to 2 gates; in the schematic, 3."
  - Mismatched W/L tolerance reports.
- **Cross-check in CI** against Netgen on reference designs (later).

### Schematic entry

Until M4, references come from:
- Lesson-provided netlists
- SPICE files
- Verilog (structural) netlists ✅
- A simple text "netlist builder" in the Academy for early lessons
  (e.g. `nmos(g=A, d=Y, s=VSS)`)

**Schematic editor (M4, ADR-019).** ✅ Implemented, in `iclp-schematic`. Draw the circuit first, then lay it out and
let LVS check the layout against the drawing, which is how professional flows work.
- Symbols for nmos/pmos (with W and L), supplies, ports, and every cell in My
  Library (a cell's symbol is generated from its ports).
- Wires with net names, and a SPICE netlist written from the schematic for LVS
  and ngspice.
- ✅ **Buses (M5):** a pin or wire name such as `A[31:0]` makes one line stand for 32
  wires, drawn thicker with the number beside it. Names can be put together, highest bit
  first: `A[30:0],GND` is A moved up by one bit, and `GND*31` is GND 31 times. One symbol
  can stand for many copies of a cell. Each copy gets its own wires from a line that has
  enough of them, and they all share a line that has only as many as one copy takes. Any
  other number is reported as a mistake. The wires inside are called A0 to A31, like the
  labels of a layout, so LVS, cross-probing and simulation work bit by bit.
- **Cross-probing:** select a net or device in the schematic and it is highlighted in
  the layout, and the other way round. LVS mismatches are shown in both views.
- A cell can have a schematic, a layout, or both. **Start the layout**
  places a generated transistor (M3) or a cell for each symbol, unwired, as a
  starting point.
- The circuit of a cell's symbol comes from that cell's schematic, or from its layout if it
  has none. Supplies are joined by name, so symbols leave them out.
- **Gates from a Truth Table** (Edit menu) finds a small circuit for a table of up to 12 inputs
  and 32 outputs, and draws it with the design's own inverter, AND and OR cells
- The Academy uses it from D08 onward: learners draw the adder's schematic before
  laying it out.

## Simulation (`iclp-sim`)

Three levels, matching how the Academy introduces them:

| Level | Engine | Used for | Speed |
|-------|--------|----------|-------|
| **Switch-level** | Built-in: transistors as ideal switches (IRSIM-style) | First gates: "does my NAND compute NAND?" | Instant |
| **Logic / gate-level** | Built-in event-driven simulator on extracted gates or Verilog | Adders, ALU, CPU running RISC-V programs | Fast |
| **Analog (SPICE)** | External **ngspice**, installed separately and found by ICLP | Transistor curves, delay, power, "why is my gate slow?" | Slower |

**Switch level, implemented (M3).** An NMOS conducts when its gate is 1 and a PMOS when its
gate is 0. A wire is 1 or 0 if it is joined to a supply or a held wire through switches that
are on, X if it is joined to both (or it can't be told) and Z if to neither. Levels are found
by ternary simulation (Brzozowski and Yoeli), which keeps what a latch holds and gives X when
the answer depends on which transistor is quicker. Not modelled yet: weaker levels through
the "wrong" kind of transistor, transistor strength, and charge left on a floating wire.

**Clocks (M5).** In a row of flip-flops the answer always depends on what is quicker: the clock has
to shut each one before the one in front of it changes. So where ternary simulation gives X, the
circuit is simulated again with every group of wires equally quick. A wire that is let go or pulled
both ways for a moment keeps its level meanwhile. Wires that never settle, such as those of a latch
whose set and reset are let go together, stay X. This can't find hold violations, where one path
really is too quick: that needs delays, as below. A pin at the far end of a transmission gate is an
input if gates meet there that nothing else drives, as in a multiplexer.

An input called CLK, CK, CP or CLOCK is the clock, and has a **Tick** button. Four or more pins such
as Q0 to Q3 are shown as one number, in the panel and in the waveforms.

**Speed (M5).** SPICE is too slow for a CPU's parts, so ICLP makes an estimate of its own. A transistor
that is on is a resistor, sized by the same model that ngspice gets, and a wire is a capacitor. A
wire changes after Elmore's delay along the way with the least resistance, and later if what caused
it was slow itself. If the cause goes away before that, nothing happens. In the seven examples that a test
compares with ngspice, the middle delay is within about a quarter, and the worst is 45% off. A wire's own resistance isn't in it, nor in what
ngspice gets, so long thin wires are slower than both say.

**Speed** in the simulation panel tries up to 400 changes of the inputs, many of them with long
carries, and starts from any number in the registers. It finds the shortest clock period by running
two ticks closer and closer together until something else than after a slow tick is kept. That way
no flip-flop has to be recognised as one. Inputs change as if they came from another flip-flop. It
also finds setup and hold, says if a hold violation makes every clock too quick, and puts a purple
edge on the slowest signal's wires. `examples/counter4` can tick every 1.87 ns by this; in ngspice it
counts right from 1.8 ns. It is the slowest of what was tried, not a proof as from static timing
analysis. **Run 10 ticks** runs the clock at any period, so that one that is too quick can be seen
to go wrong. The same is in `iclp-cli speed`, `cell.speed()` in Python and the lesson check
`runs_at`.

**Gate level, implemented (M5).** `GateSim` works with whole gates. For transistors, it looks once for all
ways from each output to a supply and what opens them, and after that only counts how many are open.
A signal changes after the delay of the quickest open way, by the same estimate as above, or after
the delay in the Verilog file. A pulse shorter than the delay doesn't get through. In the program
counter, the ALU and the register file, every wire gets the same level as at switch level. Compared with
the estimate that looks at every transistor, the middle delay is within a tenth in five examples that a
test compares, and in the ALU. The program counter is about 15% slower, and the long read lines of
the register file are up to 40% quicker: here, both halves of a transmission gate count at once.
Registers start as X until something is written.

`iclp-cli simulate` takes a layout, a schematic or a Verilog file, and changes the inputs step by step.
`scripts/check_verilog_with_icarus.py` compares random circuits with Icarus Verilog: with a delay on
every gate, all levels and times are the same. One thing differs on purpose: if the switch of a tri-state
gate is X, Verilog tells "0 or nothing" from "1 or nothing", and ICLP only says X. The app doesn't
use this simulator yet.

**SPICE, implemented (M4).** ICLP writes a circuit for ngspice, runs it as a separate program in a
temporary folder and reads its result. Inputs either go through steps (all combinations, one
change at a time, or the learner's own) or one of them is raised slowly. Delays are from
halfway to halfway, and how long a change takes is from a tenth to nine tenths. The results
of lesson C07.5 come with ICLP, so it can be done without ngspice. CI has no ngspice: the tests that
need it are ignored there, and are run with
`cargo test -p iclp-sim -p iclp-academy -- --ignored`.

### Simulation UI

- **Waveform viewer** built in: digital (✅ M3) and analog (✅ M4) traces. In switch-level
  simulation time is counted in steps, one for every change of an input. After an edit
  the same steps are simulated again.
- ✅ **Live probe mode (M3, ADR-019):** the canvas becomes the simulator. Click an
  input pin to set it to 0 or 1 and every net takes the colour of its logic level
  (1, 0, X contention, Z floating, never colour alone). Each transistor shows ON or
  OFF, and hovering an output traces the conducting path back to VDD or GND. It works
  at every level of the hierarchy: on a full adder it shows each cell's output, and
  inside a cell it shows the transistors. Edits re-simulate immediately, so you can
  break a wire and watch the output become Z. The Academy's
  [state-flow diagrams](03-academy.md#state-flow-diagrams) are snapshots of this view.
  Clicking a signal in the waveform viewer selects the same moment in probe mode.
- ✅ **Truth-table runner (M3):** automatically sweeps all inputs of a small cell and
  compares the result with the expected function. Great for gates and adders. Up to 10 inputs. Every row starts
  afresh, so a latch shows X where it would remember. Formulas use `not`, `and`, `or`,
  `xor` and brackets.
- **RISC-V program runner (Part E/F):** load a tiny RV32I program, run it on the
  logic simulation of the learner's datapath, and step cycle by cycle, watching
  register values, the PC and memory. ✅ The runner is in `iclp-cpu`: **Test My CPU** on the program
  screen, and `iclp-cli run PROGRAM --on CIRCUIT`. It plays the two memories, and gives the registers
  their first values by feeding the CPU instructions. ✅ **Debug My CPU** goes through the program one
  clock cycle at a time, forwards and backwards, beside the CPU's schematic or layout. Wires that
  have just changed stand out. A double click on a symbol looks inside it, down to one gate and its
  transistors. When a test goes wrong, **Show Me on My CPU** opens the cycle in which it did.
- **Reference model:** a built-in RV32I instruction-set simulator runs the same program. A
  mismatch shows exactly which instruction and cycle diverged. ✅ The simulator and its
  assembler are in `iclp-riscv`; `scripts/check_riscv_with_gnu.py` compares both with GNU's
  assembler and QEMU on random programs. Every write to a register or to memory
  is compared, and the PC as well if the CPU does one instruction in each cycle. A pipeline is compared
  by the order of its writes.

## Bridging to the professional flow

For the RV32I capstone, full hand layout is impractical (that's one of the
lessons). ICLP integrates with the open digital flow rather than replacing it:

- **Yosys** for synthesis from Verilog → gate netlist
- **OpenROAD / OpenLane** for place-and-route
- **Netgen** and **Magic/KLayout** for sign-off DRC/LVS cross-checks

ICLP's role: open, view and explain the results, mix hand-made cells with
automated blocks, and run its own explanatory DRC/LVS on the result. Running
these external tools from ICLP is optional (detected if installed).
