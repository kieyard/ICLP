# 02: Technology Files & Design Rule Checking

DRC is central to ICLP's teaching mission. A design rule checker that only says
`poly.2 violated at (1.20, 3.45)` teaches nothing. ICLP's DRC must say:

1. **What** is wrong ("these two poly shapes are 0.15 µm apart").
2. **What the rule is** ("poly must be at least 0.21 µm from other poly in SKY130").
3. **Why the rule exists physically** ("at this spacing, the lithography process can't reliably
   print the gap, so the shapes may merge into a short circuit").
4. **How to fix it** ("move one shape at least 0.06 µm away, or merge them if they
   should be connected").

## Technology files

A technology ("tech") describes a manufacturing process: its layers, how they
stack, how they're drawn, and the rules for drawing them. ICLP tech files are
human-readable **TOML** so learners can open them, read them and write their own.

### Bundled technologies

| Tech | Purpose |
|------|---------|
| **`iclp-edu`** | A simplified teaching technology. Lambda-based rules (Mead–Conway style), few layers, generous sizes, every rule richly explained. Used in early Academy modules. |
| **`sky130`** | SkyWater 130 nm open PDK. Real rules, used from the mid-Academy onward and for tape-out. |
| **`gf180mcu`** | GlobalFoundries 180 nm open PDK. A second real technology, so learners see that rules differ between processes. |

Later: IHP SG13G2, and user/educator-contributed techs.

### Example (abridged; the full file is `technologies/iclp-edu.toml`)

```toml
[technology]
name        = "iclp-edu"
description = "Simplified CMOS teaching process (lambda rules)"
dbu_per_micron = 1000
lambda      = "0.1 um"    # scalable rules: 1 lambda = 0.1 µm here

[[layer]]
name     = "nwell"
gds      = { layer = 1, datatype = 0 }
cif      = "NW"          # optional short name for CIF files
description = "A large region of n-type silicon. PMOS transistors are built inside it."
style    = { color = "#9ACD32", pattern = "dots", alpha = 0.35 }
explain  = "lessons/03-fabrication/nwell.md"   # "What is this layer?" link

[[layer]]
name    = "poly"
gds     = { layer = 4, datatype = 0 }
description = "Polysilicon. Where it crosses diffusion it forms a transistor gate."
style   = { color = "#E03030", pattern = "solid", alpha = 0.6 }

[[rule]]
id       = "poly.width"
kind     = "width"
layer    = "poly"
min      = "2 lambda"
severity = "error"
summary  = "Poly must be at least 2λ wide."
why      = """
Poly forms transistor gates and short wires. If it's too narrow, the
lithography process may not print it at all (an open circuit) or print it
with ragged edges, making transistors that behave unpredictably.
For a gate, the poly width *is* the channel length: below the minimum,
short-channel effects (leakage, threshold voltage roll-off and, at extreme
scales, punch-through) mean the transistor may never turn fully off.
"""
fix      = "Widen the shape to at least 2λ."
demo     = "lessons/04-design-rules/demos/poly-width.toml"  # interactive demo
references = ["Mead & Conway, Introduction to VLSI Systems (1980)"]

[[rule]]
id      = "contact.poly.enclosure"
kind    = "enclosure"
inner   = "contact"
outer   = "poly"
min     = "1 lambda"
summary = "Poly must surround a contact by at least 1λ on all sides."
why     = """
Each mask layer is aligned to the previous one, and alignment is never perfect
(this is called *overlay error*). If poly only just covers the contact, a slight
misalignment means the contact lands partly off the poly. The connection then has
high resistance, or the contact etch punches through to whatever is beneath.
"""
```

### Tech file features

- **Units:** absolute (`0.21 um`, `210 nm`) or scalable (`2 lambda`).
- **Derived layers:** layers computed by boolean ops, e.g.
  `gate = poly AND diff`, `ndiff = diff AND nimplant`, `pdiff = diff AND pimplant AND nwell`.
  These are essential for real rules and for device extraction.
  **Implemented (M2):** `[[derived]]` entries with a `formula` made of `and`, `or`,
  `not` (`a not b` is the part of a outside b) and brackets. Mixing operators without
  brackets is refused rather than guessed at. A formula can use any layer above it.
- **Connectivity:** which layers connect through which via/contact layers
  (`metal1 <-> li1 via mcon`). Used by extraction, LVS and net highlighting.
  **Implemented (M3):** each `[[connect]]` entry names the layer of the holes (`via`) and
  the layers they join (`between`). A hole must overlap a wire to join it: touching its
  edge isn't enough. `cut_by` names a layer that interrupts a wire, as poly does diffusion.
- **Device definitions:** how to recognise transistors, resistors, diodes
  (e.g. `nmos = gate inside ndiff; terminals: g=poly, s/d=ndiff, b=substrate`).
  **Implemented (M3), for transistors:** each `[[device]]` entry names the `gate` layer, the
  `diffusion` layer it cuts, whether the channel is `n` or `p`, and the supply its `body`
  belongs on.
  **Also (M4):** `inside` names a layer that the whole gate must be in, which tells apart
  transistors that share a gate and diffusion layer. `body_names` lists what else the supply of
  the body may be called, such as VPWR.
- **Electrical numbers (M4), for SPICE. Implemented:** `supply` in `[technology]` is the voltage of
  VDD. `[device.model]` holds the settings of a simple ngspice MOSFET model: level 1 in `iclp-edu`, level 3 in `sky130`. `capacitance` on a layer
  is what it holds against the wafer: `area` in fF/µm² and `edge` in fF/µm. All are optional, and
  a technology without them can't be simulated with SPICE.
- **Layer stack (M3):** for the cross-section viewer, each layer says how it is
  made and where it sits vertically: `stack = { kind = "implant", depth = "0.15 um" }`
  for wells and diffusion, and `{ kind = "deposit", z = "0.6 um", thickness = "0.3 um" }`
  for poly and metals. Nominal numbers are fine: the view teaches what is on top of
  what, not exact process profiles.
  **Implemented (M3).** Contacts and vias need no entry: they go down from the higher of
  the layers in their `[[connect]]` until they meet something. `trench` in
  `[technology]` is the depth of the glass between transistors.
- **Pin grid (M4). Implemented:** `pin_grid` in `[technology]` is the step that the pins and the
  widths of standard cells keep to. ICLP offers it in the Grid menu.
- **Outline (M4). Implemented:** `outline` in `[technology]` is the layer that marks where a cell
  ends. The copies in an array touch there, although wells and implants stick out further.
- **Rule decks:** groups of rules (e.g. `basic`, `full`, `antenna`, `density`)
  that can be switched on progressively, which the Academy uses.
- **Inheritance:** a tech can `extends = "iclp-edu"` and override/add rules.
  This is how learners make their own variants.
  **Implemented (M2):** an entry with an existing name changes only the settings it
  mentions, a new name adds one, and `remove_rules` drops rules. The files are
  combined before lengths are worked out, so changing `lambda` rescales everything.
  Changing a distance without its `summary` gives a warning. See
  [`examples/my-tech.toml`](../examples/my-tech.toml).
  **In the app (M4):** a technology of your own is a `NAME.toml` file in the `my-technologies`
  folder, next to the Academy progress file. A design keeps only its name. ICLP looks beside the
  design first, so a design and its technology can be shared by sending both files.

## Rule kinds

| Kind | Checks | Typical physical reason |
|------|--------|-------------------------|
| `width` | minimum feature width | lithography resolution; open circuits; channel length; electromigration (metals) |
| `spacing` | minimum gap between shapes (same or different layers) | lithography can't resolve the gap → shorts; for wells: junction isolation/punch-through |
| `enclosure` | inner shape surrounded by outer shape by ≥ X | mask overlay (misalignment) tolerance |
| `extension` | shape extends past another by ≥ X (e.g. poly endcap past diffusion) | corner rounding and misalignment: if the gate doesn't fully cross the channel, source and drain short |
| `overlap` | layers must overlap by ≥ X | reliable connection |
| `area` | minimum shape area | tiny shapes can lift off or fail to print |
| `enclosed_area` | minimum hole area | small holes fill in |
| `exact_size` | e.g. contacts must be exactly 0.17×0.17 µm | contact/via etch is tuned for one size |
| `landing` | every shape sits wholly on exactly one of a list of layers (contacts on diffusion or poly, never on a gate) | the contact etch needs something to stop on; etching over a gate damages its thin oxide |
| `density` | layer coverage within a window between min% and max% | chemical-mechanical polishing (CMP) dishes uneven areas; etch loading |
| `antenna` | ratio of metal area connected to a gate vs gate area | plasma etching charges long wires, and the charge can blow the thin gate oxide |
| `latchup` / `tap_distance` | every diffusion within X of a well/substrate tap | parasitic thyristor (PNPN) structure can latch on and short VDD to ground |
| `connectivity` | e.g. no floating wells, every gate connected | design sanity |
| `custom` | user expression (see below) | anything |

**Implemented (M2, `iclp-drc`):** width, spacing, enclosure, extension, exact_size,
area and landing. How they measure:

- Shapes on one layer that overlap or share an edge are one shape. Touching at a single
  point doesn't join them, and is reported as zero spacing.
- Distances are straight-line (Euclidean), including from corner to corner.
- Spacing also applies to notches in one shape.
- Spacing to another layer skips pieces lying wholly inside the first layer: a
  contact on poly isn't "too close" to that poly.
- An enclosure with `where_overlapping = true` only applies where the two layers
  overlap. Contacts use it because they sit on diffusion *or* poly.
- Diagonal shapes aren't checked yet. Their layers are reported as unchecked.

**Added for SKY130 (M4):**

| Setting | On | Meaning |
|---------|----|---------|
| `along` | width | measures only along another layer's edges: the width of a transistor, not its length |
| `wider_than` | spacing | only beside shapes wider than this |
| `may_cross` | spacing | the other layer may cross this one, as poly does diffusion, but not run close beside it |
| `even_inside` | spacing | pieces wholly inside the other layer are too close as well |
| `two_sides` | enclosure | enough on two opposite sides |

**Added for GF180MCU (M5):**

| Setting | On | Meaning |
|---------|----|---------|
| `touching` | spacing | only gaps beside a shape that has this layer on it, such as n-wells with 6 V transistors |
| `not_in_one` | spacing | a notch in one shape doesn't count, only a gap between two |
| `or_all_round` | enclosure | with `two_sides`: this much on all four sides will do as well |
| `checked = false` | any | the factory's rule has a condition that ICLP can't express, so the checker leaves it out. Parts from **Place** always keep it |

SKY130 also brought three new kinds: `enclosed_area`, `rectangle` (no bends) and `grid`, which checks that
corners are on the `grid` of `[technology]` and takes a list of layers in `on`.

`scripts/check_drc_with_klayout.py` compares width, spacing, enclosure and area with
KLayout on thousands of random layouts, and runs in CI.

## SKY130

[`technologies/sky130.toml`](../technologies/sky130.toml) has the layers from the wells up to
metal 5, the ordinary 1.8 V transistors and the high-threshold PMOS, and about 100 rules with
explanations of our own. They cover the size, spacing, enclosure and area rules of those layers,
and the exceptions for standard cells.

**Left out so far.** Being clean in ICLP isn't enough to send a chip to the factory:

- how far diffusion may be from a tap (LU.2, LU.3), and that every well needs one (nwell.4)
- antenna and density rules
- poly.6, a distance between a gate and a tap
- high-voltage and low-threshold transistors, deep n-wells, resistors, capacitors, and the pad
  and seal ring layers
- 45° edges, which ICLP can't check in any technology yet

`scripts/check_sky130.py` compares it with the official files. It needs a large download, so it
is run by hand after a change to the rules, not in CI. Results (December 2026):

- All 437 standard cells of `sky130_fd_sc_hd` with something in them keep the rules, except
  `tapvgnd_1` and `tapvgnd2_1`, whose metal only gets large enough on a rail.
- The circuits of 414 of its 441 cells are the same as their netlists. The other 27 have a
  reason in the library itself, such as no transistors or two rails joined only through the
  wafer. The script lists them.
- In 3,000 cells damaged at random, ICLP marked the place of every mistake that KLayout's
  official rules found. Magic marked five places where ICLP has nothing within 0.2 µm. Two come
  from a mistake that ICLP marks a little further away, two are about the distance between wells
  where there is only one well, and one is a contact near a bend in poly, where Magic measures
  more strictly than KLayout's rules do.

**Speed and voltages.** SkyWater's transistor models are several megabytes, so ICLP has small
ones that were fitted to them. `scripts/check_sky130_spice.py` runs both on SkyWater's cells
with the same wires. On 13 cells, from an inverter to a full adder, with 3 and 20 fF on the
output, half of the 88 delays are within 3% and all
are within 12%. They are for a typical chip at 27 °C:
there are no slow or fast corners, and only typical leakage at 27 °C, which is too
simple where two transistors in a row are off.

**Place** draws SKY130's transistors, contacts, vias and taps with the implants and `npc` that
they need. 45 parts of different sizes have no marks from KLayout's official rules. Magic only
asks for the taps that a part lying on its own doesn't have.

## GF180MCU

[`technologies/gf180mcu.toml`](../technologies/gf180mcu.toml) has the layers from the wells up to
metal 5, the 3.3 V and 6 V transistors, and 117 rules with explanations of our own. One layer,
`comp`, holds transistors and taps alike: the implants around it say which is which. `dualgate`
gives a transistor thick glass, and stricter rules with it. The variant is the one with five
metals and a top one of 0.9 µm (`gf180mcuC` in open_pdks).

**Left out so far.** Being clean in ICLP isn't enough to send a chip to the factory:

- how far diffusion may be from a tap (DF.13, DF.14)
- antenna and density rules
- more room in blocks of 4 × 4 or more holes (CO.2b, V1.2b and so on), and around taps close to
  the edge of a well (NP.5di, PP.5dii). Place keeps these, but they aren't checked
- the ends of narrow wires (CO.6a, V1.3c, V1.4b and so on)
- where n-type and p-type diffusion touch, and implants close to the other kind of diffusion or
  gate (DF.3b, NP.3, NP.4, NP.6, NP.11, NP.12 and the same for PP, CO.5)
- the largest width of a transistor (DF.2b), DF.11, that a 5 V marker covers all of the
  diffusion (PL.12), and 3.3 V and 5 V PMOS in one well (DV.9)
- `lvpwell` (it can be drawn, but has no rules), deep n-wells, low-threshold, native and
  high-voltage transistors, resistors, capacitors, and the pad and seal ring layers
- 45° edges, as in every technology

`scripts/check_gf180mcu.py` compares it with the official files, by hand like the one for SKY130.
Results (December 2026):

- The 438 standard cells of GlobalFoundries with transistors (7 and 9 tracks) have the same
  circuits as their netlists. So do 94 of the 95 from Oklahoma State University for 3.3 V. The
  netlist of the last one, `aoi22_1` with 12 tracks, leaves out its supply pins.
- On 274 cells that aren't too large to lie side by side, ICLP and KLayout's official rules mark
  the same cells. Most of the marks are for the implant margins of the 3.3 V cells, which are
  smaller than the factory's rule asks for.
- In 2,400 cells damaged at random, ICLP marked the place of every mistake that KLayout found
  with the rules that both have.

**Speed and voltages.** The transistor models are small ones that were fitted to
GlobalFoundries', as for SKY130. `scripts/check_gf180mcu_spice.py` compares them on 23 cells
with 3 and 20 fF on the output. At 3.3 V, half of the 60 delays are within 2% and all are within
10%. For the 6 V transistors, at 5 V, half of the 88 are within 4% and all are within 13%.

6 V transistors are simulated at the technology's 3.3 V. For 5 V, make a technology of your own
that extends `gf180mcu` and sets `supply = 5`.

**Place** draws its transistors, contacts, vias and taps. 281 parts of different sizes have no
marks from KLayout's official rules but those about the distance to a tap, which a part lying on
its own doesn't have.

## Physics behind rules: honesty notes for lesson writers

The Academy promises to explain *why* rules exist. These explanations must be
accurate. Common pitfalls:

- **Tunnelling.** Quantum tunnelling is a real limit, but mainly on
  *gate oxide thickness*. Below about 1.5–2 nm of SiO₂, electrons tunnel straight
  through the gate oxide and leakage current rises steeply. This is why modern processes
  moved to high-κ dielectrics. Oxide thickness is a *process* parameter, fixed by the
  foundry, not a layout rule you draw. At extremely short channel lengths (a few nm),
  direct source-to-drain tunnelling also appears. At the mature nodes ICLP
  targets (130/180 nm), the layout-level consequences of drawing too short a gate are
  **short-channel effects**: threshold-voltage roll-off, drain-induced barrier lowering
  (DIBL) and punch-through. These cause leakage and a transistor that won't switch off.
  Lessons should teach tunnelling in this accurate context.
- **Spacing rules** at 130 nm are mostly about lithography/etch resolution
  (shorts from bridging) and, for wells and diffusions, electrical isolation of junctions.
  They are not mainly about tunnelling.
- **Metal width** has two reasons: manufacturability (minimum), and
  current-carrying capacity (*electromigration*: metal atoms are physically pushed along
  by electron flow at high current density, eventually opening the wire). That second
  reason sets *wider* widths for power rails, not the minimum.
- **Where rules come from.** Foundries design test structures (combs,
  serpentines, via chains, transistor arrays at varying dimensions), fabricate them,
  measure yield and electrical behaviour, and set rules where yield and reliability
  are acceptable, with a safety margin. Rules are statistical: a design that violates
  a rule *might* work, but too many dies won't. This is a key Academy concept
  (see lesson module 04).

## The DRC engine

### Approach

**Now (M4):** the design is flattened and cut into square tiles of about 150 rectangles.
Width and spacing rules are checked tile by tile. The other rules are about whole shapes, so
those are first joined up across tiles, and then each is checked with what is around it. All
processor cores share the work. After a change, only what is near it is checked again.
Measured on 4 cores, with 8-bit adders side by side:

| Transistors | Before | First check | After a small change |
|------------:|-------:|------------:|---------------------:|
| 4,096 | 1.4 s | 0.11 s | 0.025 s |
| 16,384 | over 20 s | 0.44 s | 0.10 s |
| 65,536 | | 1.7 s | 0.4 s |

A random test checks that this finds exactly what one check of the whole design finds, also
after several changes. `cargo test --release -p iclp-drc --test speed -- --ignored --nocapture`
measures the times again.

The points below were the plan. Checking each cell once (hierarchical DRC) hasn't been needed
so far; it could make the first check of very large designs quicker.

- Rules compile into a pipeline of **region operations** on flattened (or
  hierarchically processed) polygon sets: `size`, `and`, `or`, `not`, `edges`,
  `width_check`, `space_check`, `enclosing_check`, etc. This is the same model
  KLayout's DRC uses, which makes it powerful and lets us translate rule decks.
- **Hierarchical DRC:** check each unique cell once in isolation, then only
  check interactions at instance boundaries. Essential for large designs
  (a register file is thousands of identical bit cells).
- **Incremental DRC:** after an edit, re-check only the region around the
  changed shapes (bounding box grown by the largest rule distance). This makes
  **live DRC while drawing** possible, which beginners need.
- **Multi-threaded** with tiling for full-chip runs.

### Live DRC modes

| Mode | Behaviour | Default for |
|------|-----------|-------------|
| **Live** | violations appear as you draw (debounced) | Academy / beginners |
| **On save** | check when saving | intermediate |
| **Manual** | only when asked | experts / huge designs |

**Implemented (M2):** live and manual. Checks run on a background thread after every
change. Designs with more than 200,000 shapes (about 20,000 transistors) are only checked on
request (F5). Wires and the circuit are followed up to 40,000 shapes. "On save" isn't built yet.

### Violation presentation

**Implemented (M2):** marks, the dimension line, an explanation panel and **Show me
what happens**. **Fix it for me** and **Waive** come later.

Each violation is an object:

```rust
pub struct Violation {
    pub rule: RuleId,
    pub cell: CellId,
    pub markers: Vec<Marker>,      // edge pairs / polygons to highlight
    pub measured: Option<Dbu>,     // e.g. actual spacing 150 nm
    pub required: Option<Dbu>,     // e.g. required 210 nm
    pub suggestion: Option<Fix>,   // machine-applicable fix where possible
}
```

The UI shows:

- A marker on the canvas, with the measured distance drawn as a dimension line.
- A panel entry with summary, measured vs required, and buttons:
  **[Explain]**, **[Show me what happens]**, **[Fix it for me]** (where possible), **[Waive]** (experts only).
- **Explain** opens the rule's `why` text plus linked lesson.
- **Show me what happens** plays a short visualisation: e.g. the lithography
  "blur" making two close shapes merge into a short; the misaligned contact
  sliding off its metal; a contact hole etched right through a gate.
  Each kind of rule has its own animation, worked out from the actual shapes
  around the problem (`iclp-drc`'s `what_happens`). It shows a bad day in the
  factory, not a typical one, and says so.

## Writing your own rules

A core Academy goal: learners write DRC rules for a technology themselves.
There are three levels of rule authoring:

1. **Declarative (TOML):** the rule kinds above. Covers about 90% of real rules.
2. **Expression rules:** a small DRC expression language for derived
   checks, e.g.

   ```
   rule "gate.min_length" {
       gate   = poly & diff
       check  width(gate, along = poly_direction) >= 0.15um
       why    = "Channel shorter than 0.15 µm: short-channel effects cause leakage."
   }
   ```
3. **Scripted:** ✅ checks written in Python, for what a rule can't say, such as one that goes by the
   names of wires. See [`iclp-python`](../crates/iclp-python/README.md). In the app's
   console, `show(...)` marks what they find.

### Rule-authoring workflow in the UI

- ✅ A **rule editor** (M4, **Check > My Rules**): pick a kind, set layers and values, write the
  explanation, then **test it immediately** against small layouts that you draw on the canvas,
  some that should be fine and some that should be caught.
  - The technologies that come with ICLP can't be changed. The first step is to make one of your
    own that builds on the one in use.
  - Inherited rules can be given another distance or explanation, or left out. Only what is
    different goes in the file.
  - Layers worked out from others can be added, and used in rules.
  - Nothing is saved that would make the file unusable. Notes in the file, and settings that the
    editor has no field for, stay as they are.
- ✅ **Rule test cases** (M4): `examples` of a rule are small layouts in lambda (or µm, without a
  lambda), with `keeps = true` or `false`. `iclp-cli rules` tries them all. A rule that is shared
  should have at least one of each; the editor asks for them but doesn't insist.
- ✅ **"Derive this rule" lab** (Academy, B04.18): a simulated fab experiment. The learner
  draws a test structure (e.g. a comb of metal lines at decreasing spacing),
  ICLP "fabricates" it with a statistical model of lithography variation, and
  shows yield vs spacing. The learner then picks the minimum spacing for their
  process, trading density against yield. This connects directly to *how rules come
  from real-world testing*.

## Importing existing rule decks

- **SKY130/GF180:** ship ICLP rule decks written from the foundry's documentation, with full
  explanations, cross-checked against the official KLayout/Magic decks. The KLayout deck is
  GPLv3, so nothing is copied from it.
- **KLayout DRC scripts (Ruby):** a partial translator for the common subset
  (`width`, `space`, `enclosing`, booleans) is a stretch goal.
