# E11: The ALU

**Part E: Computing blocks** · In ICLP · Process: `sky130` · ~5 hours total

> Goal: build a 32-bit Arithmetic Logic Unit that implements every operation the
> RV32I base integer instructions need.

The RV32I ALU operations: **ADD, SUB, AND, OR, XOR, SLL, SRL, SRA, SLT, SLTU**,
plus the comparisons used by branches (equal, less-than signed/unsigned).

---

### E11.1: What an ALU is
- **Duration:** ~15 min
- **Hands-on:** Look at the RV32I block diagram with the ALU highlighted; list the
  operations it must support and which instructions use them.
- **Check:** match instructions to operations

### E11.2: Multiplexers properly
- **Duration:** ~30 min
- **Learning objectives:** Build 2:1 muxes with transmission gates; build 4:1 and 8:1 from 2:1s; build a 32-bit wide mux.
- **Planned mistake:** a transmission gate with only an NMOS. See the degraded
  "weak 1" in SPICE (recall A02.5).
- **Check:** sim; saved `my_mux2_32`, `my_mux4_32`

### E11.3: Bitwise logic unit
- **Duration:** ~20 min
- **Hands-on:** 32-bit AND/OR/XOR slices from My Library gates, arrayed.
- **Check:** random vectors

### E11.4: Comparators: SLT, SLTU, equality
- **Duration:** ~35 min
- **Learning objectives:** Derive signed and unsigned less-than from the subtractor's result, carry and overflow; equality via a zero detector (NOR tree).
- **Hands-on:** Extend `my_addsub32` with flags; build `my_zero32`.
- **Check:** edge-case tests (`0x80000000`, `-1`, `0`)
- **Where this goes in the CPU:** `slt`, `sltu`, `slti`, `sltiu`, and branch decisions `beq`/`bne`/`blt`/`bge`/`bltu`/`bgeu`.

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
