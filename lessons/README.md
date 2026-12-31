# ICLP Academy: Curriculum

**From "what is a chip?" to designing your own RISC-V processor.**

This folder contains the lesson plans for the ICLP Academy. Each module folder
starts as a `README.md` lesson plan. As the engine matures (see
[`../planning/07-roadmap.md`](../planning/07-roadmap.md)), each lesson grows into a
`lesson.toml` plus pages, a start design and a reference solution (format in
[`../planning/03-academy.md`](../planning/03-academy.md)).

## The abstraction ladder

```
   ┌──────────────────────────────────────────────────────────┐
 G │  Real silicon        tape-out, sign-off                  │
 F │  The CPU             single-cycle RV32I → pipeline → HDL │
 E │  Computing blocks    flip-flops, ALU, register file, ISA │
 D │  Abstraction         cells, adders 1 → 2 → 8 → 32 bit    │
 C │  Building blocks     transistor layout, gates, LVS, sim  │
 B │  Making chips        fabrication, layers, design rules   │
 A │  Foundations         electricity, semiconductors, MOSFET │
   └──────────────────────────────────────────────────────────┘
```

## Where lessons happen

**Every lesson takes place inside ICLP.** The Academy panel guides you step by
step while you draw, check and simulate in the real editor. Modules that don't
involve drawing yet (A01, E13) use interactive mini-simulations and tools built
into ICLP.

## What the "Process" column means

A chip is always designed for a specific **manufacturing process**, also called a
*technology* or *PDK* (process design kit). It's the factory's recipe: which layers
exist, what they're made of, and the design rules every layout must follow. ICLP
loads a process from a technology file, and the same lesson in ICLP can follow
different rules depending on which process is selected.

The Academy uses three processes:

| Process | What it is | Used in |
|---------|-----------|---------|
| `iclp-edu` | ICLP's own simplified teaching process: few layers, generous sizes, scalable "lambda" rules, every rule explained in detail. Not a real factory. | A00–D08: learning the basics without real-world complexity |
| `sky130` | The **SkyWater 130 nm** process: a real, commercially used manufacturing process whose full PDK SkyWater and Google released as open source in 2020. "130 nm" names the process generation; in practice its shortest transistor gate is 0.15 µm (150 nm). | D08 onward: everything you design can be made in a real factory (e.g. through Tiny Tapeout) |
| `gf180mcu` | The **GlobalFoundries 180 nm** open-source process. | B04: comparing how rules differ between factories |

Moving from `iclp-edu` to `sky130` in D08 is deliberate: you learn the ideas on
easy rules, then redo your gates under real rules so that the adders, ALU and CPU
you build afterwards could actually be manufactured.

## Curriculum map

| Part | Module | Title | Process | Key outcome |
|------|--------|-------|------|-------------|
| A | [A00](A00-welcome/README.md) | Welcome to chip design | iclp-edu | Know what a chip is; drive the editor; see your first DRC error |
| A | [A01](A01-electricity/README.md) | Electricity from scratch | — | Voltage, current, resistance, capacitance, binary as voltage |
| A | [A02](A02-semiconductors-and-the-transistor/README.md) | Semiconductors & the transistor | — | Doping, PN junction, how a MOSFET switches |
| B | [B03](B03-fabrication-and-layers/README.md) | How chips are made | iclp-edu | Photolithography, masks, what each layer *is* |
| B | [B04](B04-design-rules-and-drc/README.md) | Design rules & DRC | iclp-edu → sky130 | Why rules exist, breaking them on purpose, writing your own |
| C | [C05](C05-transistor-layout/README.md) | Your first transistors | iclp-edu | Lay out NMOS and PMOS; W/L; contacts |
| C | [C06](C06-cmos-logic-gates/README.md) | CMOS logic gates | iclp-edu | Inverter, NAND, NOR, AND, OR, XOR, from Boolean algebra to layout |
| C | [C07](C07-verification/README.md) | Is it what I meant? | iclp-edu | Extraction, LVS, switch-level and SPICE simulation |
| D | [D08](D08-abstraction-and-standard-cells/README.md) | Abstraction & standard cells | iclp-edu → sky130 | Hierarchy, ports, cell libraries, the standard-cell idea |
| D | [D09](D09-adders/README.md) | Building adders | sky130 | Half → full → 2-bit → 8-bit → 32-bit; carry chains |
| E | [E10](E10-sequential-logic/README.md) | Memory in logic: sequential circuits | sky130 | Latches, flip-flops, clocks, registers, timing |
| E | [E11](E11-datapath-and-alu/README.md) | The ALU | sky130 | Muxes, shifters, comparators, RV32I ALU |
| E | [E12](E12-memory-and-register-file/README.md) | Memory & the register file | sky130 | SRAM cell, arrays, the 32×32 RISC-V register file |
| E | [E13](E13-riscv-isa/README.md) | Speaking RISC-V | — | RV32I instructions, encoding, assembly programming |
| F | [F14](F14-single-cycle-riscv/README.md) | A single-cycle RISC-V CPU | sky130 | Datapath + control; run programs on *your* CPU |
| F | [F15](F15-pipelining-and-performance/README.md) | Pipelining & performance | sky130 | 5-stage pipeline, hazards, forwarding, timing |
| F | [F16](F16-hdl-and-automated-flows/README.md) | HDL & automated design flows | sky130 | Verilog, Yosys, OpenLane; mixing hand + automated layout |
| G | [G17](G17-physical-verification-at-scale/README.md) | Physical verification at scale | sky130 | Antenna, density, latch-up, power grid, sign-off |
| G | [G18](G18-tape-out/README.md) | Tape-out | sky130 | Submit a real design (Tiny Tapeout) |
| G | [G19](G19-beyond/README.md) | Beyond RV32I | — | Extensions (M, C, Zicsr), caches, SoCs, the community |

## The RISC-V thread

RISC-V is the destination from lesson one. Every module includes a
**"Where this goes in the CPU"** section. Here's how the modules map onto the
final RV32I core:

```
                 ┌─────────────────────── RV32I CPU (F14) ──────────────────────┐
                 │                                                               │
  PC register ───┤ E10 flip-flops ──► PC ──► instruction memory (E12)            │
                 │                     │                                         │
  PC + 4 ────────┤ D09 adder ◄─────────┘          decoder/control (C06 gates,    │
                 │                                 E13 encoding)                 │
  Register file ─┤ E12 32×32 regfile ◄──► E11 ALU (D09 adder, shifter, compare)  │
                 │                                    │                          │
  Muxes ─────────┤ E11 muxes (C06 gates) ◄────────────┘──► data memory (E12)     │
                 └───────────────────────────────────────────────────────────────┘
  Every box above is built from the inverters, NANDs and NORs of C06,
  which are built from the transistors of C05.
```

## Lesson plan template

Every lesson in a module README follows this structure:

```markdown
### <ID>.<n>: <Title>
- **Duration:** ~N min
- **Prerequisites:** …
- **Learning objectives:** By the end, the learner can …
- **Concepts:** …
- **Hands-on:** what they build/do in ICLP
- **Planned mistake:** the error they're led into, and what they learn from it (if any)
- **Check:** how ICLP verifies completion
- **Where this goes in the CPU:** the RISC-V connection
```

## Writing a lesson

A lesson that runs in ICLP is one TOML file in its module's folder, such as
[`A00-welcome/4-first-design-rule.toml`](A00-welcome/4-first-design-rule.toml).
Copying an existing one is the easiest way to start. The module READMEs are the
plans; not every planned lesson exists yet.

```toml
# SPDX-License-Identifier: CC-BY-SA-4.0

[lesson]
id = "A00.4"
title = "Your first design rule"
module = "Welcome to chip design"
minutes = 10
technology = "iclp-edu"
cpu = "Where this goes in the CPU: shown at the end."

[[step]]
kind = "mistake"
title = "Too close for comfort"
text = "Drag the top wire down to the dashed outline."
ghost = [["metal1", 0, 6, 20, 10]]           # outlines to trace
breaks = "metal1.spacing"                    # the rule to break
broken = [["metal1", 0, 0, 20, 4], ["metal1", 0, 6, 20, 10]]
after = "**You found a design rule!** …"     # replaces the text once it's broken
fixed = [["metal1", 0, 0, 20, 4], ["metal1", 0, 7, 20, 11]]
hint = "Moving it up by one square is enough."
```

The learner's progress is kept under the lesson's `id`. If a finished lesson moves and gets another
`id`, give it a `key` with the one it had before: `key = "D09.6"`. Otherwise everybody who has done it loses
the tick, or another lesson gets it. A new lesson that takes over an `id` needs a `key` of its own, such as
`key = "D09.faster-8"`. Each `key` can be there only once.

If you change a lesson so much that it's worth doing again, count its `edition` up: `edition = 2`. It's 1
if the lesson doesn't say. Whoever finished it before keeps the tick, and sees **updated** next to it until
they've done it again. For a typo or a clearer sentence, leave it as it is.

A drawing is a list of these. Positions are in lambda, or in micrometres in a lesson with
`technology = "sky130"`:

| Item | Puts on the canvas |
|------|--------------------|
| `["metal1", 0, 0, 20, 4]` | a shape: layer, left, bottom, right, top |
| `{ label = "A", on = "metal1", at = [4, 18] }` | a label, to name a wire |
| `{ cell = "nand2", at = [22, 0] }` | a ready-made gate, from [`cells.toml`](cells.toml) or, for SKY130, [`cells-sky130.toml`](cells-sky130.toml) |
| `{ spare = "and2" }` | nothing, but the learner can place this cell |
| `{ symbol = "and2", at = [4, -2] }` | the symbol of a cell that is placed or spare, in the schematic; `copies = 32` if it stands for many |
| `{ transistor = "nfet_01v8", at = [4, 0], size = [0.42, 0.15] }` | a transistor in the schematic, with its width and length; `gate = "right"`, `"up"` or `"down"` if its gate isn't on the left |
| `{ pin = "A", at = [-6, 5] }` | a pin of the schematic, with its tip there; `flip = true` for one on the right. `A[7:0]` is eight pins |
| `{ name = "A[6:0],GND", at = [-6, 5] }` | a name for a wire of the schematic, or for several |
| `{ wire = [[-6, 5], [1, 5]] }` | a wire of the schematic, through these corners |

If the cell has a schematic and no layout, `truth`, `adds` and `subtracts` test the schematic.

The schematic has a grid of its own, in whole steps. A symbol with two pins on its left has them 3
to the left of its middle, 1 above it and 1 below.

A cell can also have `turn = "upside_down"`, `"left_to_right"` or `"around"` (both), which turns it
around its own origin, `columns = 8` with `pitch = 22.08` for a row of copies (or `rows = 16` for a column), `called = "inv"` for another name on the canvas, and `open = true` to put down what is in it
instead of the cell.

Outlines (`ghost`) can only have shapes. Every step has a `title` and `text`, and may have a
`start`: what to put on the canvas in place of the learner's drawing.

| Kind | The learner… | Also needs |
|------|--------------|------------|
| `read` | reads | nothing |
| `draw` | draws until every check passes | `check`, `solution`, `hint`, and usually `ghost` |
| `mistake` | does something wrong on purpose, then fixes it | `breaks` (a rule) or `makes` (a check from the table below), `broken`, `after`, `fixed`, `hint`, and usually `ghost`; can have `check` for the fix |
| `probe` | simulates the drawing and tries combinations of the inputs | `rows`, such as `["A=0, B=1", "A=1, B=1"]` (`A[8]=200` is short for A0 to A7, and `BL=Z` lets go of the bit line of a memory cell), and `hint`; `wire` is one to click in every row, and `gives` lists its levels (`0`, `1`, `X` or `Z`, or `?` if any will do); `in_order = true` wants the rows one after the other, for a circuit that remembers |
| `spice` | looks at real voltages | `hint`; `raise` is an input to raise slowly, instead of trying every combination; `rest = true` shows what leaks when nothing changes, and `memory = true` writes to a memory cell and reads it; `load` is what each output has to fill, in fF. The result comes with ICLP, for learners without ngspice: see below |
| `compare` | compares the drawing with a ready-made circuit | `circuit`, such as `nand2`, `same` (whether they are), `hint` |
| `slice` | cuts through the drawing to see it from the side | `through` (the layers to cut), `line` (a cut that works), `hint` |
| `quiz` | picks an answer | two or more `[[step.choice]]` with `text` and `reply`, one with `right = true` |
| `number` | types a number | `answer`, `reply`, `hint`; can have `tolerance`, `unit` and `base` (2, 10 or 16) |
| `program` | writes a RISC-V program, and runs it to its end | `solution` and `hint`; can have `gives`, `leaves`, `prints`, `uses` and `[[step.try]]`; see below |
| `debug` | takes the processor in the schematic through a RISC-V program, one clock cycle at a time | `program`, `hint`, and `until`: the number of a clock cycle, `"end"`, or `"wrong"` for a processor with a mistake in it. The debugger stays on show in the `read`, `quiz` and `number` steps after it |
| `encode` | clicks the bits of an instruction until it is the right one | `shows` (what the bits are at first), `target`, `reply`, `hint` |
| `decode` | types which instruction some bits are | `shows` (the answer), `reply`, `hint` |
| `write_rule` | writes a design rule, which is tried out on hidden layouts | `rule` (its name), `solution`, `hint`, one or more `[[step.fine]]` and `[[step.wrong]]`; see below |
| `experiment` | reaches a goal in a simulation | `sim`, `solution`, `hint`, one or more `[[step.aim]]`; can have `set` and `controls` |

`solution`, `broken` and `fixed` are the *whole* drawing at that point, not only what
was added. ICLP uses them for "Do it for me", to pick a lesson up in the middle, and to
test the lesson.

A `program` step looks like this:

```toml
[[step]]
kind = "program"
title = "Twice as much"
text = "Write a function that doubles a number."
program = "twice:"                           # what is there at first, if anything
solution = '''
twice:  add a0, a0, a0
        ret
'''
gives = { a0 = 0 }                           # what is in some registers at the end
leaves = { list = [1, 2] }                   # words in memory at the end, from a label on
prints = "42"                                # what the program prints
uses = ["add"]                               # instructions that have to be in it
hint = "Add the number to itself."

[[step.try]]                                 # functions to call, to see if they work
call = "twice"
with = [21]                                  # a0, a1 and so on
gives = 42                                   # a0 afterwards
```

A `try` can also have a `list` of numbers. They are put in memory, with their address in a0 and how
many there are in a1, and `leaves` is what they should be afterwards. A function also has to leave
`sp` and the saved registers as they were. A step with nothing to check only has to be run.

A `read`, `quiz` or `number` step can have a `program` as well, or `shows = "add a0, a1, a2"` for the
bits of an instruction (a number such as `"0x13"` works too). What is on show stays there for the
steps that follow, until one brings something else. A lesson with none of these shows the canvas.

A `write_rule` step looks like this:

```toml
[[step]]
kind = "write_rule"
title = "At least 4λ wide"
text = "Write a rule that `metal2` must be at least 4λ wide."
rule = "metal2.wide"                         # what the rule is called
given = { kind = "width" }                   # what the form says at first, if anything
solution = { kind = "width", layer = "metal2", amount = "4 lambda" }
hint = "The layer is `metal2` and the number is 4λ."

[[step.fine]]                                # layouts that the rule has to leave alone
about = "This wire is exactly 4λ wide."      # shown if the learner's rule is wrong about it
shapes = [["metal2", 0, 0, 24, 4]]

[[step.wrong]]                               # and layouts that it has to catch
about = "This wire is 3λ wide."
shapes = [["metal2", 0, 0, 24, 3]]
```

A rule has a `kind`, a `layer` and, depending on the kind, `other`, `on`, `amount` and
`where_overlapping`. For an enclosure, `layer` is the one inside. `why = true` asks for the reason too, and `examples = true` for a layout of
each sort that the learner draws. The solution then needs `why`, and `fine` and `wrong` with a layout each.
`[step.layer]`, with a `name`, `description`, `color` and `formula`, asks the learner to work out the formula of a new layer.

A `draw` step with `generator = true` lets the learner use the generator. After that lesson,
it's unlocked everywhere.

A `draw` or `probe` step with `keep = "my_inv"` offers, once it's done, to keep the cell in
**My Library** under that name.

A `draw` step can bring a truth table for the window **Gates from a Truth Table**, perhaps with
something missing. `-` means that a level doesn't matter:

```toml
table = """
A B | Y Z
both: 11 | 10
only B: 01 | -1
others: 0
"""
```

The results of `spice` steps are in [`spice`](spice). They belong to one exact circuit, so make them again
after changing the drawing of such a step, `iclp-edu`'s electrical numbers or what ICLP writes for
ngspice. For a new step, also add its name to the list in `crates/iclp-academy/src/saved.rs`. With ngspice installed:

```sh
ICLP_SAVE=1 cargo test -p iclp-academy --test lessons -- --ignored
```

A `read`, `draw`, `probe` or `quiz` step with `view = "schematic"` opens the schematic, and one with
`view = "both"` shows it with the layout. In a simulation, both have the levels of the wires.

A `read`, `draw`, `quiz` or `number` step with `netlist = true` shows the SPICE netlist of what is
on the canvas, and keeps it up to date.

| Check | Passes when |
|-------|-------------|
| `matches_ghost()` | the drawing follows the outlines, give or take 1λ (0.07 µm in SKY130) |
| `no_violations()` | no design rule is broken; add `rule='poly.width'` for only that one |
| `exists(layer='metal1', min_w='3 lambda', min_h='20 lambda')` | one piece of the layer is at least this big |
| `pieces(layer='contact', count=4)` | the layer has exactly this many separate pieces |
| `crosses(a='poly', b='ndiff')` | the two layers overlap |
| `fits(w='64 lambda', h='49 lambda')` | the whole drawing is at most this big |
| `placed(cell='nand2', count=1)` | this many of the cell are placed; `turned='around'` counts only those turned by half a circle |
| `transistors(device='nmos', count=2)` | there are exactly this many; add `w='8 lambda'` or `l='2 lambda'` to count only those of that size |
| `wired(device='nmos')` | there's metal on the source, gate and drain of every one |
| `side_by_side(device='nmos', count=4)` | this many work together as one wide transistor |
| `label(name='A')` | a wire has this name; add `count=2` for two labels |
| `joined(a='A', b='B')` | the two names are on the same wire |
| `apart(a='A', b='B')` | they're on different wires |
| `whole(name='VDD')` | everything with this name is one wire |
| `split(name='GND')` | the name is on wires that don't touch, for the `makes` of a mistake |
| `truth(wire='Y', is='not (A and B)')` | the wire follows the formula for every combination of inputs |
| `adds(bits=8)` | with pins A0 to A7, B0 to B7 and S0 to S7, and CIN and COUT if it has them, it gets every sum right that ICLP tries: hundreds of them, if there are too many to try all |
| `subtracts(bits=8)` | the same, for one with a pin SUB that also subtracts |
| `shifts(bits=32)` | with pins A0 to A31, N0 to N4, RIGHT, ARITH and Y0 to Y31, it moves A by N places, for about 300 calculations: every distance, both ways, and random numbers |
| `calculates(bits=32)` | with pins A0 to A31, B0 to B31, F0 to F2, ALT and Y0 to Y31, and ZERO and LT if it has them, it gets the ten operations of E11.6 right |
| `clocked(wire='Q', next='D')` | the wire takes on the formula each time CLK rises, and keeps it until then; add `clock='CK'` for another clock. The formula can use other pins, and the wire itself: `(EN and D) or ((not EN) and Q)` |
| `follows(wire='Q', is='D', when='EN')` | the wire follows the first formula while the second is 1, and keeps what it had otherwise |
| `counts(wire='PC', bits=32, by=4, reset='RST')` | the number on PC0 to PC31 goes up by this much each time CLK rises, and is 0 after a reset |
| `stores(words=8, bits=8)` | with pins A0 to A2, D0 to D7, WE, CLK and Q0 to Q7, it gives back what was written last to each address. A single memory cell, with BL, BLB and WL, is `stores(words=1, bits=1)` |
| `registers(words=32, bits=32)` | the registers of RISC-V, with pins RA0 to RA4, RB0 to RB4, RD0 to RD4, D0 to D31, WE, CLK, A0 to A31 and B0 to B31: A is register RA, B is register RB, and D goes into register RD when CLK rises. x0 is always 0 |
| `runs_at(ns=2.5)` | the clock can tick this often, by ICLP's own estimate of the delays |
| `fetches()` | the schematic has an instruction memory and reads one instruction after the other from it, from address 0 after a reset |
| `immediate(formats='I S')` | the schematic, with pins I31 to I7 and IMM31 to IMM0, finds the number in instructions of these formats; the pins STORE, BRANCH, JAL and UPPER say which it is |
| `controls(signals='WE STORE')` | the schematic makes these signals right for every instruction, from pins such as I6 to I2. All of them are in `SIGNALS` in `crates/iclp-cpu/src/parts.rs` |
| `runs(program='memory')` | the schematic is a processor that runs one of ICLP's test programs: `numbers`, `registers`, `memory`, `branches`, `jumps` or `upper`. Each needs only the instructions that it's about, and `addi` |
| `matches(circuit='nand2')` | it's the same circuit as one of [`examples/netlists`](../examples/netlists); the learner sees the differences |
| `drawn(circuit='half_adder')` | the *schematic* is that circuit |
| `agrees()` | the layout is the same circuit as its own schematic |
| `differs(circuit='nand2')` | it's a different circuit, for the `makes` of a mistake |

`clocked` and `follows` can have `bits=8` too. Then the wire is Q0 to Q7, and a D in the formula is
D0 to D7, unless there is a single wire called D. ICLP tries many changes, always the same
ones, and tells the learner about the first that goes wrong.

An experiment replaces the canvas with a simulation. `set` is how its controls begin,
`controls` lists the ones to show (all, if left out), and each aim has a `text`, a `reading` (or
a control) and a `min`, a `max` or both. The simulation stays on show through any `read`, `quiz` and
`number` steps that follow.

| Simulation | Controls | Readings |
|------------|----------|----------|
| `circuit` | `voltage`, `resistance` | `current`, `power` |
| `wire` | `length`, `width`, `material` (0 metal1, 1 poly) | `squares`, `ohms` |
| `rc` | `resistance`, `capacitance` | `tau`, `half` |
| `power` | `voltage`, `frequency` | `power` |
| `switches` | `arrangement` (0 in series, 1 in parallel), `a`, `b` | `lamp`, `closed` |
| `binary` | `b7` to `b0` | `value`, `hex` |
| `silicon` | `temperature` | `pairs` |
| `doping` | `dopant` (0 none, 1 phosphorus, 2 boron), `amount` | `electrons`, `holes` |
| `junction` | `voltage` | `current`, `depletion` |
| `mosfet` | `gate` | `on`, `current` |
| `device` | `device` (0 NMOS, 1 PMOS), `gate`, `source` (0 ground, 1 VDD) | `on`, `out` (−1 if not connected) |
| `curves` | `width`, `length`, `gate` | `ratio`, `current` |
| `limits` | `length`, `oxide`, `insulator` (0 glass, 1 high-κ) | `channel`, `through`, `total` |
| `wafer` | `wafer` (0 200 mm, 1 300 mm), `size` | `chips` |
| `print` | `width`, `gap`, `light` (0 to 3, from 365 nm to 13.5 nm) | `wires`, `printed_gap` |
| `process` | `stage` (0 to 7), `order` (0 gate first, 1 doping first) | `working` |
| `layers` | `layer` (0 to 7, from `nwell` to `metal2`) | none |
| `stacks` | `layer` (0 to 8, from `diff` to `tap`) | none |
| `logic` | `gate` (0 to 5: NOT, AND, OR, NAND, NOR, XOR), `a`, `b` | `out` |
| `nands` | `gate2a`, `gate2b`, `gate3a`, `gate3b`, `gate4a`, `gate4b` (0 A, 1 B, 2 to 4 gates 1 to 3) | `right` (rows that match XOR) |
| `cmos` | `gate` (0 inverter, 1 NAND, 2 NOR), `a`, `b` | `up`, `down`, `out` |
| `sizing` | `pmos`, `nmos` | `rise`, `fall`, `ratio`, `tip` |
| `delay` | `load`, `size` | `first`, `second`, `total` |
| `adders` | `kind` (0 ripple, 1 carry-select), `bits`, `block` (0 for 4 bits, 1 for 8, 2 for 16) | `delay`, `transistors`, `cost` |
| `supply` | `clock`, `leak` | `switching`, `leaking`, `share` |
| `lambda` | `lambda` | `kept` (of 7 rules), `wire`, `room` |
| `chooser` | `a`, `b`, `sel` | `from` (0 for A, 1 for B), `out` |
| `carry_select` | `a`, `b` (0 to 99) | `carry`, `sum` |
| `datapath` | `instruction` (0 to 5: add, addi, lw, sw, beq, jal) | `writes`, `memory` (0 not used, 1 read, 2 written), `jumps` |
| `combs` | `wafers` (0 for 10, 1 for 100, 2 for 1,000), `gap` | `tested`, `shorts`, `yield`, `good` |

The text can use `**bold**`, `*italic*`, `` `code` ``, `##` headings, `-` and `1.` lists, and
`>` for asides. Lines of code go between two lines with three backticks. They can be 38 characters
long.

To try a lesson, check the file and then open it:

```
cargo run -p iclp-cli -- lesson lessons/A00-welcome/4-first-design-rule.toml
cargo run -p iclp-app -- --lesson A00.4
```

`--lesson A00.4:2` opens it at its second step.

The first command plays the lesson through with its own answers and tells you about anything that
would stop a learner. Put the right answer of a quiz in a different place each time. The tests do the same for every lesson. A new file also has to
be added to the list in `crates/iclp-academy/src/bundled.rs`.

## Writing style

- **Second person, friendly, concise.** "You're about to draw your first transistor."
- **Concrete before abstract.** Show the thing, then name it.
- **Honest simplifications.** If something is simplified, say so in a
  "The full story" expandable box.
- **Mistakes are discoveries.** Never "wrong!"; prefer "You found a rule!"
- **Physical consequence first.** "These would short together in the factory"
  before "spacing rule metal1.2".
- **One new idea per step.** If a step needs two new ideas, split it.
- **Every module ends with a recap and a "you can now…" list.**
- **Accuracy matters.** Physics explanations (especially for DRC rules) must be
  reviewed. See the honesty notes in
  [`../planning/02-technology-and-drc.md`](../planning/02-technology-and-drc.md#physics-behind-rules-honesty-notes-for-lesson-writers).

## Suggested reading behind the curriculum

These are good references for lesson authors (not required for learners):
- Weste & Harris, *CMOS VLSI Design: A Circuits and Systems Perspective*
- Mead & Conway, *Introduction to VLSI Systems* (lambda rules, the origin of scalable design rules)
- Harris & Harris, *Digital Design and Computer Architecture: RISC-V Edition*
- Patterson & Hennessy, *Computer Organization and Design: RISC-V Edition*
- The RISC-V ISA specification (Unprivileged), riscv.org
- SkyWater SKY130 PDK documentation
- Nisan & Schocken, *The Elements of Computing Systems* (Nand2Tetris), for its abstraction-ladder approach

## Licence

Lesson content is licensed under [CC BY-SA 4.0](LICENSE.md). Code is GPL-2.0-or-later.
