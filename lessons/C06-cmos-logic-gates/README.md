# C06: CMOS Logic Gates

**Part C: Building blocks** · In ICLP · Process: `iclp-edu` · ~4 hours total

> Goal: from Boolean algebra to verified layouts of INV, NAND2, NOR2, AND2, OR2
> and XOR2. These gates go into **My Library** and are reused for the rest of the Academy.

---

> **In ICLP now:** all ten lessons. They differ from this plan in a few places:
>
> - Finished gates can be kept in **My Library** with one click. C06.7 and C06.9 still use
>   ready-placed copies of the gates, so that they work for everyone.
> - The planned mistake in C06.3 makes Y stuck at 1 rather than X, because a wire that touches VDD
>   *is* VDD. The learner meets X in C05.6, where two outputs fight.
> - C06.4 uses a simple model in place of SPICE, and says so.
> - C06.5 shows the open with the simulator, as LVS is only introduced in C07.
> - C06.8 has a target size in place of a leaderboard.

### C06.1: Boolean logic
- **Duration:** ~25 min
- **Learning objectives:** Write truth tables for NOT, AND, OR, NAND, NOR, XOR;
  use basic Boolean identities, including De Morgan's laws.
- **Hands-on:** Truth-table playground; "build XOR from NANDs only" puzzle.
- **Check:** puzzle solved
- **Where this goes in the CPU:** the decoder that reads RISC-V opcodes is pure Boolean logic.

### C06.2: The CMOS idea: pull-up and pull-down
- **Duration:** ~20 min
- **Learning objectives:** Explain the complementary structure: a PMOS
  pull-up network to VDD and an NMOS pull-down network to VSS, where exactly one conducts
  for any input, so there's no static current. Series in one network ↔ parallel in the other.
- **Hands-on:** Switch-level sim of a schematic inverter.
- **State-flow diagrams:** the first two: A = 0 (the pMOS is on, VDD flows to Y) and
  A = 1 (the nMOS is on, Y is pulled to GND). They set the visual language used for
  every gate after this one.
- **Check:** quiz

### C06.3: The inverter layout
- **Duration:** ~35 min
- **Hands-on:** Standard layout style: VDD rail on top, VSS rail on bottom, PMOS in
  an n-well above, NMOS below, shared poly gate as input A, drains joined as output Y.
  Add ports A, Y, VDD, VSS.
- **Planned mistake:** connect the output to VDD by mistake (short when the NMOS
  is on). Switch-level sim shows the "X" (contention) state.
- **Live probe:** switch to probe mode on *your* inverter and toggle A; compare
  with the two state-flow diagrams from C06.2.
- **Check:** DRC clean; switch-level truth table = NOT; saved as `my_inv`
- **Where this goes in the CPU:** inverters buffer signals across the whole CPU and appear in every flip-flop (E10).

### C06.4: Sizing the inverter
- **Duration:** ~20 min
- **Learning objectives:** Explain why PMOS is often about 2× wider than NMOS (hole
  mobility) for balanced rise/fall; introduce the switching threshold.
- **Hands-on:** SPICE sim (preview) of a balanced vs unbalanced inverter: compare rise/fall times.
- **Check:** predict + measure

### C06.5: NAND2
- **Duration:** ~30 min
- **Learning objectives:** Derive the NAND network: NMOS in series, PMOS in parallel.
- **Hands-on:** Lay out NAND2 with shared diffusion between series NMOS.
- **State-flow diagrams:** all four rows. A = 1, B = 1 is the only row where the
  series nMOS pair reaches GND; in the other three, a single pMOS at 0 is
  enough to pull Y up.
- **Trace step:** for A = 1, B = 0, click along the path that pulls Y up.
- **Planned mistake:** series transistors on separate diffusion islands with a
  missing connection. LVS-preview shows an open.
- **Check:** DRC clean; truth table = NAND; saved `my_nand2`
- **Where this goes in the CPU:** NAND is *universal*. You could build the whole CPU from NANDs alone.

### C06.6: NOR2
- **Duration:** ~25 min
- **Hands-on:** NMOS in parallel, PMOS in series; discuss why NOR is slower than NAND in CMOS (series PMOS).
- **State-flow diagrams:** all four rows, shown next to the NAND2 ones so the
  series ↔ parallel swap is obvious.
- **Check:** DRC clean; truth table = NOR; saved `my_nor2`

### C06.7: AND2 and OR2: your first hierarchy
- **Duration:** ~25 min
- **Learning objectives:** Build AND = NAND + INV and OR = NOR + INV by
  **instancing your own cells**, not redrawing transistors.
- **Hands-on:** Place `my_nand2` and `my_inv` instances, connect with metal, add ports.
- **Concepts:** the first taste of abstraction (expanded in D08). Why CMOS
  naturally makes *inverting* gates.
- **State-flow diagram:** AND2 with A = 1, B = 1, following the signal through
  both cells: the NAND pulls its internal node to 0, which turns the inverter's pMOS on.
- **Check:** truth tables; saved `my_and2`, `my_or2`; transistor counter shows 6

### C06.8: XOR2
- **Duration:** ~30 min
- **Hands-on:** Choose an implementation (4×NAND hierarchical, or a compact
  transistor-level XOR); compare transistor counts and area.
- **State-flow diagrams:** all four rows of the compact 10-transistor XOR2
  (a NOR feeding an AOI21). They show the internal node N deciding the output:
  - [A = 0, B = 0](assets/xor2-flow-A0-B0.svg): the NOR makes N = 1, and N's nMOS pulls Y to GND.
  - [A = 0, B = 1](assets/xor2-flow-A0-B1.svg): VDD reaches Y through the A pMOS and N's pMOS.
  - [A = 1, B = 0](assets/xor2-flow-A1-B0.svg): VDD goes through the B pMOS and back over the metal2 strap.
  - [A = 1, B = 1](assets/xor2-flow-A1-B1.svg): both pMOS are off; the A–B nMOS chain pulls Y to GND.
- **Predict step:** before each diagram, "which transistors are on?"
- **Explore step:** "Make your XOR as small as possible while staying DRC clean."
  Area leaderboard against reference solutions.
- **Check:** truth table = XOR; saved `my_xor2`
- **Where this goes in the CPU:** XOR is the heart of the adder's sum bit (D09)
  and of RISC-V's `xor`/`xori` instructions (E11).

### C06.9: Multiplexer preview
- **Duration:** ~15 min
- **Hands-on:** Build a 2:1 mux from your gates (refined with transmission gates in E11).
- **Check:** truth table
- **Where this goes in the CPU:** muxes choose between ALU inputs, next PC values and write-back sources.

### C06.10: Recap
- **You can now:** design, lay out and functionally check CMOS gates, and reuse cells hierarchically.
  **My Library:** `my_inv`, `my_nand2`, `my_nor2`, `my_and2`, `my_or2`, `my_xor2`, `my_mux2`.
