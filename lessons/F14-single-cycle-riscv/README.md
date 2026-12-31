# F14: A Single-Cycle RISC-V CPU

**Part F: The CPU** · In ICLP · Process: `sky130` · ~8 hours total

> Goal: assemble everything into a working single-cycle RV32I processor built
> from your own cells, and run real RISC-V programs on it in simulation.

---

### F14.1: The big picture ✅
- **Duration:** ~20 min
- **Hands-on:** Interactive RV32I single-cycle datapath diagram. Every block is
  labelled with the module where you built it (PC: E10, adder: D09, regfile: E12, ALU: E11, muxes: E11).
- **Check:** find the instruction that writes to memory, and the one that jumps and writes a register

### F14.2: Fetch ✅
- **Duration:** ~30 min
- **Hands-on:** PC register + PC+4 adder + instruction memory model. Simulate
  fetching a program word by word.
- **Check:** fetched instruction stream matches the program

### F14.3: Decode and immediate generation ✅
- **Duration:** ~45 min
- **Hands-on:** Wire instruction fields to the register file read ports; build the
  immediate generator for I/S/B/U/J formats (bit shuffling + sign extension).
- **Planned mistake:** forgetting sign extension. `addi x1, x0, -1` gives `0x00000FFF` instead of `0xFFFFFFFF`.
- **Check:** immediate test vectors

### F14.4: The control unit ✅
- **Duration:** ~60 min
- **Learning objectives:** Derive control signals (RegWrite, ALUSrc, MemRead,
  MemWrite, MemToReg, Branch, Jump, ALUOp) from opcode/funct3/funct7 as a truth table;
  implement it in gates.
- **Hands-on:** Fill in the control truth table; generate the logic with ICLP's
  truth-table → gates helper. Its layout comes in F14.8 and F16.
- **Planned mistake:** `addi` subtracts if bit 30 of the instruction is set, which is a part of its number.
- **Check:** control truth table test

### F14.5: Execute, memory and write-back ✅
- **Duration:** ~45 min
- **Hands-on:** Connect the ALU with its input muxes, the data memory model, the write-back
  mux, and the branch/jump next-PC logic.
  Learners do this in six stages: numbers, registers, memory, branches, jumps, and the upper numbers.
- **Check:** a short program for each stage, compared with the reference simulator in every cycle

### F14.6: The first program on your CPU ✅
- **Duration:** ~30 min
- **Hands-on:** Take the finished schematic through a program that adds up 1 to 10, one clock cycle at
  a time: the registers, the PC, the instruction, and every wire that changes. Then a program that
  prints Fibonacci numbers.
- **Check:** the program gets to its end with every step right: a0 = 55, after 33 clock cycles
- **Reflection:** about 32,000 transistors, and the same circuit runs any program.

### F14.7: Does it do everything right? ✅
- **Duration:** ~45 min
- **Learning objectives:** Explain why a program that works doesn't show that a processor is right.
  Choose good test values, and find the first step that differs from a reference.
- **Hands-on:** Two processors with a planted mistake each. In the first, `addi` subtracts, but only
  for some numbers. The second doesn't clear the lowest bit of a `jalr` address. Find the clock cycle,
  explain it, and fix the schematic.
- **Check:** ICLP's test programs for all 37 instructions that calculate, load, store or jump
- **Concepts:** corner cases, random tests, riscv-tests

### F14.8: Physical assembly
- **Duration:** ~60 min
- **Hands-on:** Floorplan the core: datapath bit-slices, register file block,
  control logic (made from the gates of F14.4), power rails/grid. Route between blocks. Full hierarchical DRC/LVS.
- **Concepts:** floorplanning, power distribution, why hand-routing a whole CPU is painful (motivates F16).
- **Check:** DRC + LVS clean core (with memory models as black-box abstracts)

### F14.9: Performance of a single-cycle design
- **Duration:** ~20 min
- **Learning objectives:** The clock period must fit the slowest instruction (`lw`): find your critical path and max frequency.
- **Check:** timing report
- **Next:** F15 makes it faster with pipelining.

### F14.10: Recap
- **You can now:** say "I designed a RISC-V CPU from the transistor up." And it runs programs.
