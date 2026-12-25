# D08: Abstraction & Standard Cells

**Part D: Abstraction** · In ICLP · Process: `iclp-edu` → `sky130` · ~4 hours total

> Goal: understand abstraction as *the* tool that makes billion-transistor chips
> possible, and redesign your gates as a consistent **standard-cell library** in
> SKY130, ready to be tiled into adders and CPUs.

---

### D08.1: Why abstraction?
- **Duration:** ~15 min
- **Learning objectives:** Explain abstraction as hiding detail behind an
  interface. Relate it to programming (functions), to everyday objects, and to the ladder.
- **Hands-on:** Toggle `my_and2` between full layout and abstract (black box with pins).
  Look at a large reference design entirely in abstract view.
- **Check:** quiz

### D08.2: Cells, instances and ports
- **Duration:** ~20 min
- **Learning objectives:** Use hierarchy properly: master cells vs instances,
  transforms (rotate/mirror), ports as the cell's interface, and edit-in-place.
- **Hands-on:** Edit `my_inv`'s master and watch all instances update.
- **Planned mistake:** mirror an instance so VDD and GND swap rails relative to
  neighbours. No rule is broken, but the gate no longer inverts. Then a second row, where
  mirroring is right.
- **Check:** hierarchy exercise complete

### D08.3: The standard-cell idea
- **Duration:** ~20 min
- **Learning objectives:** Explain standard cells: fixed height, VDD/VSS rails at
  the same position, pins on a routing grid, so cells abut in rows and rails connect automatically.
  Cells flip on alternate rows to share rails.
- **Hands-on:** Look at two cells drawn for ICLP to the plan of SKY130's open standard-cell library
  (`sky130_fd_sc_hd`), and snap them together on its 0.46 µm grid.
- **Marker layers:** `areaid_sc` ("this is a standard cell", which allows slightly smaller
  sizes) and `prbndry` (the edge of the cell, where the next one starts). Nothing on the chip is
  made from them: they are notes to the tools.
- **Check:** quiz

### D08.4: From the teaching process to SKY130
- **Duration:** ~35 min
- **Learning objectives:** Say what each new layer is for and which `iclp-edu` layer it
  replaces:
  - `diff` with `nsdm` or `psdm` around it, instead of `ndiff` and `pdiff`: one layer says where
    the silicon is, and the implant says which type it becomes.
  - `licon1`, `li1` and `mcon`, instead of one contact: the steps up from silicon to `met1`.
  - `npc`, which a contact on poly also needs.
  - `tap` with the opposite implant to the diffusion beside it (builds on B04.8).
- **Hands-on:** Compare the two processes side by side. Then build the NMOS half of an inverter a
  layer at a time, and look at it with the slice view.
- **Planned mistakes:** (a) leave out the implant: the drawing looks finished, but Transistors
  finds none; (b) leave out `mcon`: `li1` and `met1` cross without touching.
- **Check:** DRC clean, and the truth table of an inverter
- **Where this goes in the CPU:** every transistor from here on is drawn with these layers.

### D08.5: Real rules
- **Duration:** ~25 min
- **Learning objectives:** Find a SKY130 rule in ICLP and read its explanation (this was B04.12).
  Recognise the kinds of rule that `iclp-edu` doesn't have, and why they exist:
  - every corner on the 0.005 µm grid
  - more space beside wide metal
  - a smallest size for holes in metal
  - contact margins that only have to be large on two opposite sides
  - a smallest width for a transistor, apart from the width of the diffusion
- **Hands-on:** Break and fix one of each, on small drawings.
- **Honesty note:** these aren't all of SkyWater's rules. The rest come in G17.
- **Check:** each rule triggered and fixed

### D08.6: Migrating your library to SKY130
- **Duration:** ~45 min
- **Hands-on:** Wire up an inverter, a NAND and a NOR in SKY130 on `li1`, in templates that have
  the rails, wells and transistors. The NOR has no outlines. They are kept as `my_sky_inv`,
  `my_sky_nand2` and `my_sky_nor2`.
- **Planned mistake:** a cell 0.01 µm too tall: its contacts don't line up with the next row's.
- **Check:** DRC + LVS clean in SKY130
- **Where this goes in the CPU:** these cells are what your datapath will be tiled from.

### D08.7: Building a row
- **Duration:** ~20 min
- **Hands-on:** Close up a row with a tap cell, a NAND and an inverter; connect them on `met1`;
  compare it with an AND. Then add a NOR without outlines.
- **Check:** DRC + LVS clean, and the right truth table

### D08.8: Characterisation: what a library tells a tool
- **Duration:** ~20 min
- **Learning objectives:** Understand that each cell needs timing (delay vs load),
  power and area data for automated tools. Introduce Liberty files conceptually.
- **Hands-on:** Measure an inverter's delay at two loads, predict a third, and see what it leaks at rest.
- **Kinds of transistor:** draw `hvtp` over the PMOS and measure again. A higher threshold makes
  it slower, but it leaks less when it is off. SkyWater's library uses it for its PMOS.
- **Check:** the measured numbers

### D08.9: Recap
- **You can now:** design to a standard-cell template, build rows, and explain why
  abstraction and consistency make large designs possible.
