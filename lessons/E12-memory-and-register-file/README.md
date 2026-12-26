# E12: Memory & the Register File

**Part E: Computing blocks** · In ICLP · Process: `sky130` · ~4.5 hours total

> Goal: understand how memory is built, and build the RISC-V register file:
> 32 registers × 32 bits, two read ports, one write port, where `x0` is always zero.

---

### E12.1: Kinds of memory
- **Duration:** ~15 min
- **Learning objectives:** Compare flip-flop storage, SRAM, DRAM and flash: speed,
  density, volatility, and where each is used in a computer.
- **Check:** quiz

### E12.2: The 6T SRAM cell
- **Duration:** ~35 min
- **Learning objectives:** Explain the 6-transistor SRAM cell: two cross-coupled
  inverters plus two access transistors; bit lines and word lines.
- **Hands-on:** Lay out a 6T cell as compactly as possible while staying DRC clean.
- **Planned mistake:** forgetting to precharge. Opening the word line while both bit
  lines are at 0 destroys the bit. (Access transistors that are too strong don't flip
  the bit in SKY130, even at six times the width: SPICE says so. The lesson shows how
  far reading lifts the 0 instead, and why the margin matters.)
- **Check:** SPICE read/write test; DRC/LVS clean
- **Where this goes in the CPU:** caches and on-chip instruction/data memory.

### E12.3: Arrays
- **Duration:** ~30 min
- **Hands-on:** Tile the cell into an 8×8 array using **array instances** with
  mirroring so neighbours share contacts and wells.
- **Concepts:** why memory arrays are the densest, most regular layout on a chip;
  memory compilers (e.g. OpenRAM) automate this.
- **Check:** hierarchical DRC/LVS on the array

### E12.4: Decoders and periphery
- **Duration:** ~30 min
- **Hands-on:** Build the row selector from your gates and give a row its address with
  three vias, in a complete 8×8 memory with precharge and write drivers; discuss sense
  amplifiers conceptually.
- **Check:** every word of the memory is written and read back

### E12.5: The register file
- **Duration:** ~50 min
- **Learning objectives:** Design a multi-ported register file: 2 read ports
  (rs1, rs2), 1 write port (rd), with x0 hard-wired to zero.
- **Hands-on:** Finish the cell: a ring with two doors, and an inverter and a switch for
  each way out. Then put the whole register file together from ready-made columns, one
  per register, and use it for `add x5, x6, x7`. (Building it from the flip-flops and
  muxes of E10 and E11 would take about three times as many transistors.)
- **Concepts:** ports; predecoding; one row of latches for all registers, which makes the
  cells work like flip-flops.
- **Planned mistake:** x0 is an ordinary register. It gives back the 42 that was written
  to it, and DRC says nothing. The learner replaces it by a column with nothing to
  remember.
- **Check:** every register is written and read back through both ports, and x0 stays 0
- **Where this goes in the CPU:** the decode/register-read and write-back stages.

### E12.6: Instruction and data memory for the capstone
- **Duration:** ~20 min
- **Learning objectives:** Understand that for the capstone, instruction and data
  memory will be simulated models (or OpenRAM-generated macros), and why hand-building
  large memories isn't practical. Bytes and words; why there are two memories.
- **Check:** quiz

### E12.7: Recap
- **You can now:** explain SRAM, build memory arrays hierarchically, and build a RISC-V-compliant register file.
