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
| `verify` | Runs DRC, extraction or LVS | Clean results / device match |
| `explore` | Free play in a sandbox with a goal ("make it smaller") | Optional metrics (area, delay) |
| `write_rule` | Writes a DRC rule in the rule editor | Rule passes/fails hidden test layouts |
| `checkpoint` | Saves the cell into the learner's personal **component library** | Cell is DRC/LVS clean |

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

## Abstraction made visible

- **Personal component library:** each `checkpoint` saves a verified cell
  (e.g. `my_inv`, `my_nand2`, `my_full_adder`). Later lessons *instance the learner's
  own cells*, so their 8-bit adder is literally built from the inverter they drew in
  week one. A reference library is offered if they want to skip ahead or their cell has
  issues.
- **Abstract view toggle:** any instance can be shown as full layout or as a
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
- Logic gate truth table playground
- Binary/hex converter and adder visualiser
- RISC-V instruction encoder/decoder

These are built in the same GUI framework as the app so they work offline.
