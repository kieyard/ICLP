# D09: Building Adders

**Part D: Abstraction** · In ICLP · Process: `sky130` · ~5 hours total

> Goal: climb the abstraction ladder in one module: half adder → full adder →
> 2-bit → 8-bit → 32-bit. Each step instances the previous one. Then make it faster.
> The 32-bit adder goes straight into your RISC-V ALU.

---

### D09.1: Adding in binary ✅
- **Duration:** ~15 min
- **Learning objectives:** Add binary numbers by hand, column by column, with carry;
  derive sum = A ⊕ B and carry = A·B for one column.
- **Check:** number puzzles and quizzes

### D09.2: The half adder ✅
- **Duration:** ~25 min
- **Hands-on:** Draw the schematic first, with `xor2` and `and2` symbols. Then place the cells
  and wire them up in the layout, with both on show.
- **Live probe:** all four sums, with the levels on the schematic as well.
- **Check:** the schematic is a half adder; the layout agrees with it; kept as `my_half_adder`
- **Where this goes in the CPU:** used in incrementers; a stepping stone to the full adder.

### D09.3: The full adder ✅
- **Duration:** ~35 min
- **Learning objectives:** Handle a carry-in: sum = A⊕B⊕Cin; Cout = A·B + Cin·(A⊕B).
- **Hands-on:** Two half adders and an OR. The second carry crosses the first half adder on
  `met2`, the learner's first wire there.
- **State-flow diagrams:** the carry-out for A = 1, B = 1, Cin = 0 (generate: the
  carry comes from A·B) and for A = 1, B = 0, Cin = 1 (propagate: the carry-in passes
  through), at the gate level, on the schematic.
- **Check:** truth table (8 rows); the layout agrees with the schematic; kept as `my_full_adder`
- **Later:** an optional challenge with the 28-transistor "mirror adder", to compare area and delay.

### D09.4: A 2-bit adder ✅
- **Duration:** ~20 min
- **Hands-on:** Two full adders, with the carry from one to the next.
- **Live probe:** 01 + 10, and then 01 + 11, where the carry goes from bit 0 through bit 1.
- **Check:** all 32 combinations, in a step where the learner finds two mixed-up labels; kept as `my_add2`
- **Reflection:** "How many transistors did you think about?" None. That's abstraction.

### D09.5: An 8-bit adder ✅
- **Duration:** ~25 min
- **Hands-on:** Make a tile from the full adder, whose carry goes from edge to edge. Then an
  array of 8.
- **Live probe:** 100 + 55 and 255 + 1, typed as numbers.
- **Check:** hundreds of sums, corner cases and random ones; two swapped labels to find from the
  sums that go wrong; the number of transistors; kept as `my_add8`
- **Where this goes in the CPU:** close to what early 8-bit processors used.

### D09.6: 32 bits and the carry ✅
- **Duration:** ~40 min
- **Hands-on:** Pass the carry on in a schematic of four 8-bit adders. Then fold them into four rows: turn the last one round, and trace its carry.
- **Live probe:** the worst case, `0xFFFFFFFF + 1`.
- **Predict step:** how long will it take compared with 8 bits?
- **Simulation:** `adders`: when each bit is right. The times were measured with ngspice on
  the layouts of the lessons: 1.5 ns for 8 bits, and 6.0 ns for 32.
- **Concepts:** the critical path; delay grows linearly with width in a ripple adder.
- **Check:** random tests; kept as `my_add32`

### D09.7: Choosing with one wire ✅
- **Duration:** ~25 min
- **Learning objectives:** Explain how a multiplexer works: an AND gate as a door, one of them open
  and the other closed. It doesn't know which input is right; SEL says so.
- **Simulation:** `chooser`: change only SEL, and see the other input get through.
- **Hands-on:** Build one as a schematic from an inverter, two ANDs and an OR. Then see why three NANDs
  do the same.
- **Live probe:** the layout of `mux2`, with A = 0 and B = 1.
- **Check:** all eight combinations, on the schematic

### D09.8: A faster adder ✅
- **Duration:** ~50 min
- **Learning objectives:** Explain why a carry-select adder is never wrong: one answer is made for
  carry 0 and one for carry 1, and the real carry is the SEL. Know that carry-lookahead and prefix
  adders exist, and what generate and propagate mean.
- **Simulation:** `carry_select`: 47 + 38 in decimal, with both answers for the tens.
- **Hands-on:** An 8-bit block as a schematic, by naming its carries and SEL. Then the same in silicon:
  its two carries, and the link that completes the 32-bit adder. It takes 2.8 ns.
- **Explore step:** the lowest delay × transistors, for every size of block.
- **Check:** random tests, on the schematic and on the layout; kept as `my_fast_add32`

### D09.9: Subtraction ✅
- **Duration:** ~25 min
- **Learning objectives:** Represent negative numbers in two's complement;
  A − B = A + ~B + 1; build an add/sub unit with XORs on B and carry-in = 1.
- **Hands-on:** A tile with an XOR on B, and then the wire that makes SUB the carry in as well.
- **Live probe:** 100 − 58 and 5 − 7, and what the carry out says about them.
- **Check:** random tests including negatives; kept as `my_addsub32`
- **Where this goes in the CPU:** RISC-V `add`, `sub`, `addi`, and also branch
  comparisons (`beq`, `blt`) and address calculation for loads/stores.

### D09.10: Recap ✅
- **You can now:** build arithmetic hierarchically from single gates up to 32 bits,
  find critical paths, and trade area for speed. **My Library** gains
  `my_half_adder`, `my_full_adder`, `my_add8`, `my_add32`, `my_addsub32`.
