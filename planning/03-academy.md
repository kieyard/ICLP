# 03: The Academy

The Academy is ICLP's built-in learning system. It isn't a separate tutorial
website: it runs *inside* the real tool, on real designs, with the real DRC/LVS
engines checking the learner's work.

## Goals

1. Take someone with **zero background** to the point of designing and verifying a
   **RISC-V (RV32I) processor**.
2. Teach by **doing**: every lesson has hands-on layout work.
3. Teach through **mistakes**: lessons deliberately lead learners into DRC/LVS
   errors, then explain them.
4. Make **abstraction** tangible: what you build in one module becomes a black
   box you reuse in the next.
5. Keep **RISC-V** as the destination throughout, so learners always know where
   a component fits in the CPU.

## Curriculum shape

See [`../lessons/README.md`](../lessons/README.md) for the full map. Summary:

```
Part A: Foundations      What is a chip? Electricity, semiconductors, the transistor
Part B: Making chips     Fabrication, layers, design rules & DRC
Part C: Building blocks  Transistor layout, CMOS gates, verification (LVS/sim)
Part D: Abstraction      Hierarchy, standard cells, adders 1→2→8→32 bit
Part E: Computing        Sequential logic, datapath/ALU, memory, the RISC-V ISA
Part F: The CPU          Single-cycle RV32I, pipelining, HDL & automated flows
Part G: Real silicon     Physical verification at scale, tape-out (Tiny Tapeout)
```

## Lesson format

> **Built in M2:** the steps `read`, `draw`, `mistake` (called `planned_mistake` below)
> and `quiz`, with a first check language. Each lesson is **one TOML file** with its
> text inside, not a folder of pages: it's easier to write and to review. Model
> answers are written in the file too, in place of `solution.iclp`. The format as
> built is described in [`lessons/README.md`](../lessons/README.md#writing-a-lesson). The
> rest of this section is the wider plan.
>
> **Added in M3:** `probe` (called `trace` below), `slice` and `compare` (part of `verify`) steps, checks on transistors,
> wires, names and truth tables, and lessons that place ready-made cells.

Lessons are plain files in the repo, so anyone can contribute via pull request.

```
lessons/
  05-first-transistor/
    lesson.toml          # metadata, steps, checks
    01-intro.md          # explanation pages (Markdown + embedded widgets)
    02-draw-diffusion.md
    ...
    start.iclp           # starting design (may be empty)
    solution.iclp        # reference solution (CI-checked)
    assets/              # images, animations
```

### `lesson.toml` (illustrative)

```toml
[lesson]
id          = "c05-first-nmos"
title       = "Your first transistor"
module      = "C05"
technology  = "iclp-edu"
rule_deck   = "basic"          # which rules are active
estimated_minutes = 30
prerequisites = ["b04-what-is-drc"]
riscv_link  = "Every one of the ~10,000+ transistors in your RV32I core starts like this."

[[step]]
kind  = "read"
page  = "01-intro.md"

[[step]]
kind  = "draw"
page  = "02-draw-diffusion.md"
instruction = "Draw a rectangle of n-diffusion at least 4λ × 6λ."
ghost = { layer = "ndiff", rect = [0, 0, 400, 600] }   # optional hint overlay
check = "exists(layer='ndiff', min_w='4 lambda', min_h='6 lambda')"

[[step]]
kind  = "planned_mistake"
page  = "03-too-thin-poly.md"
instruction = "Draw a poly line only 1λ wide across the diffusion."
expect_violation = "poly.width"
then_explain = true            # opens the rule explanation automatically
check_after  = "no_violations(rule='poly.width')"   # learner must fix it to continue

[[step]]
kind  = "quiz"
question = "Why can't the poly be 1λ wide?"
choices  = ["The lithography can't reliably print it", "Poly is too expensive", "The DRC is just being picky"]
answer   = 0
explain  = "Rules come from what the factory can reliably manufacture..."

[[step]]
kind  = "verify"
check = "extract_devices() == [nmos]"
```

### Step kinds

| Kind | What the learner does | How it's checked |
|------|----------------------|------------------|
| `read` | Reads an explanation page (text, diagrams, animations, embedded mini-sims) | Scrolled to end / clicked continue |
| `draw` | Draws shapes in the real editor | Geometry predicate on the design |
| `planned_mistake` | Is told to do something "wrong" | Expected DRC/LVS violation appears; must then fix it |
| `find_the_bug` | Given a broken layout, finds and fixes errors | DRC/LVS clean, plus specific checks |
| `quiz` | Multiple choice / numeric / ordering | Answer key |
| `predict` | "What will the simulation show?" before running it | Compares prediction with result. Good for building intuition |
| `simulate` | Runs a logic/SPICE simulation on their own layout | Simulation output predicate |
| `trace` | Sets inputs in live probe mode and traces the conducting path from VDD or GND to the output | The traced path matches the one the probe engine finds |
| `verify` | Runs DRC, extraction or LVS | Clean results / device match |
| `explore` | Free play in a sandbox with a goal ("make it smaller") | Optional metrics (area, delay) |
| `write_rule` | Writes a DRC rule in a form like that of the rule editor | Rule passes/fails hidden test layouts |
| `program` | Writes a RISC-V program and runs it | Registers and output at the end; functions are called with test values |
| `encode` / `decode` | Clicks the bits of an instruction, or reads them | The same 32 bits |
| `checkpoint` | Offers to keep the cell in the learner's personal **component library**. ✅ A `keep` setting on `draw` and `probe` steps (M4) | The step is done |

### Check language

A small predicate language evaluated against the design and tool results:
`exists(...)`, `count(layer=...)`, `violations(rule=...)`, `no_violations()`,
`extract_devices()`, `lvs_matches(netlist=...)`, `sim(...).output(...)`,
`area(cell=...) < X`, `ports(cell=...) == [...]`. Implemented in `iclp-academy`
on top of the headless crates, so lessons are also checkable from the CLI and in CI.

## Teaching through mistakes

Planned mistakes are a core design idea, not a side feature.

- **Planned mistakes:** the lesson tells you to break a rule. You watch the DRC
  fire, see the "what would happen in silicon" visualisation, read the explanation,
  then fix it.
- **Organic mistakes:** when learners make *unplanned* errors, the
  Academy recognises common ones and shows a friendly, lesson-linked explanation
  ("Looks like your contact isn't fully covered by metal. That's an enclosure rule.
  Remember lesson B04?").
- **Find-the-bug challenges:** pre-broken layouts with a known number of bugs.
- **Mistake journal:** the Academy keeps a record of which rules the learner has
  violated and fixed. It works as a personal glossary and shows progress ("You've
  met 14 of the 22 basic rules").
- **No shame design:** errors are framed as discovery ("You found the poly
  spacing rule!"), never failure.

## State-flow diagrams

The clearest way to show *why* a gate computes its function is to show it one
input state at a time: which transistors are on, which are off, and the path by
which VDD or GND reaches the output. Every gate lesson includes these
**state-flow diagrams**, one for each row of the gate's truth table.

![XOR2 with A = 1, B = 0](../lessons/C06-cmos-logic-gates/assets/xor2-flow-A1-B0.svg)

*Example from C06.8: the XOR2 from the adder demo with A = 1, B = 0. The full
set of four is in [`lessons/C06-cmos-logic-gates/assets`](../lessons/C06-cmos-logic-gates/assets).*

ICLP draws them itself: **Save this picture** in probe mode, or
`iclp-cli flow xor2.iclp out.svg --set A=1,B=0`.

What every diagram shows:

- **Logic levels on every net:** orange for 1 (connected to VDD), blue for 0
  (connected to GND). X (contention) and Z (floating) get their own colours and
  hatching, never colour alone (see [06: Accessibility](06-user-experience.md#accessibility)).
- **An ON or OFF badge on every transistor**, with the reminder "pMOS conducts
  when its gate is 0, nMOS when its gate is 1".
- **The conducting path**, drawn as arrows from the supply rail to the output and
  numbered in the order of the explanation. The transistors that keep the other level
  away are marked with a cross.
- **Internal nodes** (such as N inside the XOR) with their values. *Still to come:* a second
  path in another colour when an internal node is what decides the output.
- **A numbered explanation** below the picture, one sentence per step.

Where they appear:

- **C06:** all rows of INV, NAND2, NOR2 and XOR2, plus one AND2 row that shows the
  signal passing through two cells. NAND2 and NOR2 put series and parallel side by side:
  the series pull-down of a NAND needs both inputs at 1, while one input at 0 is
  enough for its parallel pull-up.
- **C05.6 and C07.4:** a short circuit (contention: both networks conduct, the
  output is X) and a floating output (neither conducts, the output is Z), so that
  learners can recognise those states when the simulator reports them.
- **D09:** the full adder's carry for a few interesting rows, and the ripple of a
  carry through a 2-bit adder, step by step.
- **E10:** the latch's feedback loop holding a value with the clock low.

**How they are made.** The diagrams are produced by the live probe engine (M3,
ADR-019) from the lesson's reference layout, not drawn by hand, so they always
match the layout and the simulator. Lesson authors choose the input state, the
caption and the step text; the engine supplies the colours, badges and paths. In the
app the same view is **interactive**: the learner switches to live probe mode,
clicks the inputs and watches the levels change on *their own* layout. A `predict`
step ("which transistors are on?") or a `trace` step ("click along the path that pulls Y
down") usually comes before each diagram is revealed. The four XOR2 pictures
currently in the repo were made with a prototype of this engine and a
screenshot of the M1 app. They will be regenerated when the real engine exists.

## Abstraction made visible

- **Personal component library** (✅ M4, called My Library): each `checkpoint` keeps a verified cell
  (e.g. `my_inv`, `my_nand2`, `my_full_adder`). Later lessons *instance the learner's
  own cells*, so their 8-bit adder is literally built from the inverter they drew in
  week one. A reference library is offered if they want to skip ahead or their cell has
  issues.
- ✅ **Abstract view toggle** (M4, the K key): any instance can be shown as full layout or as a
  labelled black box with pins. Lessons use this to show "you don't need to see inside
  anymore".
- **Abstraction ladder widget:** a persistent sidebar graphic showing
  `transistor → gate → adder → ALU → datapath → CPU`, highlighting where the current
  lesson sits.
- **Transistor counter:** shows how many transistors the current design
  contains, flattened. Watching it climb from 2 to tens of thousands is motivating.

## RISC-V throughout

- Every module has a **"Where this goes in the CPU"** box, linking to an
  interactive RV32I block diagram with the relevant block highlighted.
- From Part E onward, learners write small RISC-V assembly programs and later run
  them on a simulation of *their own* datapath.
- Final project: an RV32I core assembled from the learner's own cells (hand-built
  where feasible, with HDL + automated place-and-route for the rest), passing
  `riscv-tests`-style instruction tests in simulation.

## Progress, pacing and modes

- Progress is stored locally (a simple file in the user's config dir). No account
  required.
- **Skip-ahead tests:** learners with prior knowledge can take a short test to
  unlock later modules.
- **Hints:** three levels per step: nudge → explanation → show solution (with
  the solution step recorded in progress, without penalty).
- **Educator mode (later):** export/import lesson packs; optional class progress
  reports (local file export, not a cloud service).

## Content authoring

- Lessons are Markdown + TOML so they can be reviewed in pull requests.
- An **authoring mode** in ICLP: record a step by drawing it, auto-generate the
  `check`, preview the lesson.
- **CI:** every lesson's `solution.iclp` is run through its checks; every
  planned mistake is verified to actually trigger its expected violation.
- Style guide for lesson writers: see [`../lessons/README.md`](../lessons/README.md#writing-style).

## Mini-simulations embedded in pages

Some concepts are best taught with small interactive widgets inside lesson pages,
rather than in the layout editor:

- Doping / band diagram slider (add donors → watch the Fermi level move)
- PN junction depletion region vs applied voltage
- MOSFET I–V curves with a draggable gate voltage
- Lithography blur demo (feature size vs wavelength)
- What each instruction uses in a single-cycle CPU ✅
- Logic gate truth table playground (each row links to its state-flow diagram)
- Binary/hex converter and adder visualiser
- RISC-V instruction encoder/decoder

These are built in the same GUI framework as the app so they work offline.
