# E11: The ALU

**Part E: Computing blocks** · In ICLP · Process: `sky130` · ~5 hours total

> Goal: build a 32-bit Arithmetic Logic Unit that implements every operation the
> RV32I base integer instructions need.

The RV32I ALU operations: **ADD, SUB, AND, OR, XOR, SLL, SRL, SRA, SLT, SLTU**,
plus the comparisons used by branches (equal, less-than signed/unsigned).

---

### E11.1: What an ALU is ✅
- **Duration:** ~15 min
- **Learning objectives:** Name the ten operations, and which instructions use them: a load needs ADD
  for its address, and a branch needs a comparison.
- **Concepts:** Work out every result, all the time, and choose one at the end. A bus in the
  schematic. The three bits of `funct3` choose directly.
- **Check:** quizzes and a number

### E11.2: Choosing one of eight ✅
- **Duration:** ~35 min
- **Learning objectives:** Say why a switch needs an NMOS and a PMOS. Build a 4:1 multiplexer out of
  transmission gates, and an 8:1 out of those.
- **Planned mistake:** a switch with only an NMOS. ngspice shows a 1 that gets no further than about 1 V.
- **Hands-on:** Draw the PMOS next to it, the last round of `mux4` in the schematic and in metal, and `mux8` in the schematic.
- **Check:** voltages, a layout that agrees with the schematic, and a simulation with the codes of
  `funct3`; saves `my_mux4`

### E11.3: 32 at a time ✅
- **Duration:** ~30 min
- **Learning objectives:** Know what AND, OR and XOR are for in a program. Draw 32 wires as one, and 32
  cells as one symbol.
- **Hands-on:** One bit with all three gates, then a tower of 32 rows made of two arrays, every other row upside down.
- **Check:** LVS of the tower against one symbol with 32 copies; saves `my_logic_bit` and `my_logic32`
- **Where this goes in the CPU:** the floor plan of the ALU, with one row for each bit.

### E11.4: Which one is less? ✅
- **Duration:** ~40 min
- **Learning objectives:** Find out if 32 bits are all 0, with a tree. Compare numbers with and without a
  sign, from the top bits of both numbers and of their difference.
- **Planned mistake:** using only the sign of A − B, which is wrong when the difference overflows.
- **Check:** `truth()` for both cells, and a simulation of 32-bit numbers next to the adder; saves
  `my_zero4` and `my_less`
- **Where this goes in the CPU:** `slt`, `sltu`, `slti`, `sltiu`, and the branches `beq`/`bne`/`blt`/`bge`/`bltu`/`bgeu`.

### E11.5: Moving the bits ✅
- **Duration:** ~40 min
- **Learning objectives:** Build a shifter for any distance from five rows of multiplexers
  (1, 2, 4, 8, 16). Say why SRA copies the top bit. Use one shifter for both directions, by turning
  the number round.
- **Hands-on:** the schematic of a shifter for 8 bits, the wires of its first row in metal, and the
  schematic for 32 bits; keeps `my_shifter32`, supporting SLL, SRL and SRA
- **Explore step:** 160 multiplexers instead of 992, and wires that take more room than transistors
- **Check:** `drawn()`, and `shifts(bits=32)`: every distance in both directions, and random numbers

### E11.6: Putting the ALU together ✅
- **Duration:** ~45 min
- **Hands-on:** Join all the parts in a schematic with buses, with funct3 going straight to the
  multiplexers and one OR gate as the only control. Then fill the floor plan with 16 tiles of two bits:
  bit 0 at the bottom, bit 31 at the top.
- **Planned mistake:** parts wherever there is room. Four bits of an adder half a millimetre apart
  take 2.22 ns, and side by side 1.07 ns.
- **Explore step:** the critical path of the whole ALU, which belongs to SLT
- **Check:** `calculates(bits=32)`: all ten operations of RV32I, with numbers where they often go
  wrong and random ones; saves `my_alu32`, with 7,308 transistors
- **Where this goes in the CPU:** the core of the execute stage.

### E11.7: Recap ✅
- **You can now:** build a complete RV32I ALU from your own cells and floorplan a datapath.
