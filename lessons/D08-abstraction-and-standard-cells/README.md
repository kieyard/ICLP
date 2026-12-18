# D08: Abstraction & Standard Cells

**Part D: Abstraction** · In ICLP · Process: `iclp-edu` → `sky130` · ~3 hours total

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
- **Planned mistake:** mirror an instance so VDD and VSS swap rails relative to
  neighbours. Shows why conventions matter.
- **Check:** hierarchy exercise complete

### D08.3: The standard-cell idea
- **Duration:** ~20 min
- **Learning objectives:** Explain standard cells: fixed height, VDD/VSS rails at
  the same position, pins on a routing grid, so cells abut in rows and rails connect automatically.
  Cells flip on alternate rows to share rails.
- **Hands-on:** Look at cells from the SKY130 open standard-cell library (`sky130_fd_sc_hd`) in ICLP.
- **Check:** quiz

### D08.4: Migrating your library to SKY130
- **Duration:** ~45 min
- **Hands-on:** Redraw `my_inv`, `my_nand2` and `my_nor2` in SKY130 to a chosen cell
  height and pin grid (a template cell is provided). Use `li1` local interconnect.
- **Planned mistake:** a cell 0.01 µm too tall: rows don't abut, rails break.
- **Check:** DRC + LVS clean in SKY130; cells abut in a row test
- **Where this goes in the CPU:** these cells are what your datapath will be tiled from.

### D08.5: Building a row
- **Duration:** ~20 min
- **Hands-on:** Place a row of mixed cells; connect them with metal routing; run
  hierarchical DRC/LVS.
- **Check:** row LVS clean against a provided netlist

### D08.6: Characterisation: what a library tells a tool
- **Duration:** ~20 min
- **Learning objectives:** Understand that each cell needs timing (delay vs load),
  power and area data for automated tools. Introduce Liberty files conceptually.
- **Hands-on:** Run ICLP's sweep to measure your inverter's delay at several loads; compare with the SKY130 library's.
- **Check:** table complete

### D08.7: Recap
- **You can now:** design to a standard-cell template, build rows, and explain why
  abstraction and consistency make large designs possible.
