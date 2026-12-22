# 00: Vision

## The problem

Chip design has never been more accessible *in principle*:

- Open process design kits (PDKs) exist: SkyWater **SKY130**, GlobalFoundries **GF180MCU**, IHP **SG13G2**.
- Open toolchains exist: Magic, KLayout, Yosys, OpenROAD/OpenLane, ngspice, Netgen.
- Shuttle programmes such as **Tiny Tapeout** let individuals get real silicon made for a modest fee.
- An open instruction set architecture exists: **RISC-V**.

But *in practice* the learning curve is a cliff. The existing tools assume
you already have an electronics degree. Their interfaces are dense, their error
messages are cryptic, and the knowledge of *why* a rule exists is scattered across
textbooks, PDK manuals and forum posts.

## The vision

**ICLP is a free, open-source integrated circuit layout program that a complete
beginner can open on day one and, by following its built-in Academy, end up
designing and verifying their own RISC-V processor.**

It must be:

1. **A real tool.** Not a toy or a game. Designs made in ICLP are valid
   GDSII that the wider open-source toolchain (KLayout, Magic, OpenLane) accepts
   and that could be submitted for fabrication.
2. **Beginner-first.** Every concept is explained where you meet it. Errors
   say what went wrong, why it matters physically, and how to fix it.
3. **Mistake-friendly.** Learners are *encouraged* to break rules so they
   see the design rule checker (DRC) catch them and understand the physics behind each rule.
4. **Built around abstraction.** The curriculum climbs the abstraction ladder:
   atoms → transistors → gates → adders → ALU → CPU. The tool's hierarchy features
   make that ladder visible.
5. **RISC-V all the way through.** The running project is an RV32I core.
   From the first inverter, learners are told which part of the CPU it will become.
6. **Fast and light.** Starts instantly and handles large hierarchical
   layouts smoothly. Written in Rust.
7. **Free forever.** GPL-2.0-or-later (GPL v2, the Linux kernel's licence, or any later version), no paid tiers for learning content.

## Who it is for

| Persona | Background | What they need from ICLP |
|---------|-----------|----------------------------|
| **The Curious Beginner** | No electronics knowledge, maybe some programming | The Academy from lesson 0. Gentle explanations, visuals, quick wins |
| **The Student** | Taking a VLSI / digital design course | A tool that matches their coursework, with explanations of the theory they're being taught |
| **The Hobbyist Taper-Outer** | Wants to get something onto a Tiny Tapeout shuttle | SKY130/GF180 support, DRC/LVS that matches foundry sign-off, GDSII export |
| **The Educator** | Teaches a course | Custom lessons, custom technologies, progress tracking for a class |
| **The Professional** | Already knows L-Edit/Virtuoso/Magic | Speed, keyboard shortcuts, scripting, and the option to hide the teaching layer |

## What success looks like

- A beginner can complete "build an inverter, see it pass DRC and LVS, simulate it"
  within their **first hour**.
- A learner who finishes the Academy has hand-laid-out standard cells,
  assembled them hierarchically into an RV32I datapath, understood how real cores
  are built with HDL and place-and-route, and has a GDSII file they could tape out.
- ICLP's DRC results for SKY130 agree with Magic/KLayout sign-off decks
  for the rules it implements.

## Non-goals (at least initially)

- **Competing with commercial tools on advanced nodes.** FinFET and
  multi-patterning-aware layout are out of scope. Mature open nodes (130nm,
  180nm) are the target.
- **Being a full digital synthesis flow.** ICLP teaches and integrates with
  Yosys/OpenLane rather than re-implementing them.
- **Analog/RF specialism.** Analog layout is supported at the
  transistor level, but advanced analog tooling is not a priority.
- **Browser version (for now).** ICLP targets Windows, macOS and Linux desktops.
  A browser build may be revisited later.
- **Cloud lock-in.** ICLP works fully offline: no accounts, no server-side processing of designs.

## Core principles

1. **Explain, don't just report.** Every error, rule and tool has an
   "Explain this" path.
2. **The real thing, simplified, never the fake thing.** Beginner
   simplifications must be honest. Lessons say when something is simplified.
3. **Show the consequence.** Where possible, show *what would happen in
   silicon* (a short circuit, a leaky transistor, a broken wire), not just a red box.
4. **One tool from first lesson to tape-out.** The beginner UI and the expert UI are
   the same program at different settings, not separate products.
5. **Open by default.** Open formats, open technologies, open lessons, open governance.
