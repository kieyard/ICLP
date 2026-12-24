# F16: HDL & Automated Design Flows

**Part F: The CPU** · In ICLP · Process: `sky130` · ~6 hours total

> Goal: learn how real CPUs are designed: described in a hardware description
> language (HDL), synthesised to standard cells, and placed and routed automatically.
> Your hand-made experience now tells you what the tools are doing.

---

### F16.1: Why hand layout doesn't scale
- **Duration:** ~15 min
- **Learning objectives:** Compare your hand-built core with a modern CPU (billions of
  transistors). Understand the division of labour: automation for logic, hand/custom layout for
  memories, analog and critical cells.
- **Check:** reflection

### F16.2: Verilog basics
- **Duration:** ~50 min
- **Hands-on:** Describe your gates, full adder and 32-bit adder in Verilog; simulate them
  against your layout versions (same test vectors).
- **Check:** RTL sim passes

### F16.3: Describing the CPU in Verilog
- **Duration:** ~60 min
- **Hands-on:** A guided RV32I single-cycle core in Verilog, mirroring F14 block by block.
- **Check:** compliance suite passes in RTL simulation

### F16.4: Synthesis with Yosys
- **Duration:** ~40 min
- **Learning objectives:** Synthesis turns RTL into a gate-level netlist using a
  standard-cell library (Liberty files, recall D08.8).
- **Hands-on:** Synthesise the core to `sky130_fd_sc_hd`; inspect the cell counts in ICLP.
  Optional: synthesise to *your own* library from D08.
- **Check:** netlist produced; LVS of netlist vs RTL-sim equivalence (gate-level sim)

### F16.5: Place and route with OpenLane
- **Duration:** ~60 min
- **Learning objectives:** Floorplan, placement, clock tree synthesis, routing, and
  timing analysis, connecting each step to what you did by hand.
- **Hands-on:** Run the flow (if installed) or load a provided result; explore the
  routed layout in ICLP with explanations; find a standard cell you recognise.
- **Check:** quiz on flow stages

### F16.6: Mixing hand-made and automated blocks
- **Duration:** ~45 min
- **Hands-on:** Export your hand-made register file (E12) as a macro (LEF + GDS),
  integrate it with the synthesised logic, and run DRC/LVS on the combined design in ICLP.
- **Check:** combined design DRC/LVS clean

### F16.7: Recap
- **You can now:** describe hardware in Verilog, run an open-source RTL-to-GDS flow,
  and understand exactly what it's doing because you've done each step by hand.
