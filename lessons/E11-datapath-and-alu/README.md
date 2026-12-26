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

### E11.5: Shifters
- **Duration:** ~40 min
- **Learning objectives:** Build a 32-bit barrel shifter from 5 stages of muxes
  (shift by 1, 2, 4, 8, 16); handle logical vs arithmetic right shift.
- **Hands-on:** Build `my_shifter32` supporting SLL, SRL, SRA.
- **Explore step:** area vs a naive design.
- **Check:** random vectors

### E11.6: Putting the ALU together
- **Duration:** ~45 min
- **Hands-on:** Combine add/sub, logic, compare and shift units behind a result
  mux driven by an ALU-control code. Floorplan it: arrange the bit-slices in a
  regular datapath layout (bit 0 at the bottom → bit 31 at the top) so wires stay short.
- **Planned mistake:** a sprawling floorplan with long wires; compare the measured critical-path delay with a tidy bit-sliced one.
- **Check:** passes an ALU test-vector file covering every RV32I operation; saved `my_alu32`
- **Where this goes in the CPU:** the core of the execute stage.

### E11.7: Recap
- **You can now:** build a complete RV32I ALU from your own cells and floorplan a datapath.
  Transistor counter check: you're well into the thousands.
