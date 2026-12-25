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

### D09.5: An 8-bit ripple-carry adder
- **Duration:** ~25 min
- **Hands-on:** Four 2-bit adders, or an array of 8 full adders. Use the **array instance** feature.
- **Check:** logic sim with random test vectors; transistor counter
- **Where this goes in the CPU:** close to what early 8-bit processors used.

### D09.6: 32 bits and the carry problem
- **Duration:** ~30 min
- **Hands-on:** Build the 32-bit ripple adder. Simulate the worst-case input
  (`0xFFFFFFFF + 1`) and watch the carry ripple through all 32 stages.
- **Predict step:** how long will it take compared with 8 bits?
- **Concepts:** the critical path; delay grows linearly with width in a ripple adder.
- **Check:** delay measured
- **Where this goes in the CPU:** the adder is often on the critical path, so it limits your CPU's clock speed.

### D09.7: Faster adders
- **Duration:** ~45 min
- **Learning objectives:** Explain generate/propagate signals, carry-lookahead and
  carry-select (and mention prefix adders such as Kogge–Stone) as area-for-speed trade-offs.
- **Hands-on:** Build a 32-bit carry-select adder from your 8-bit blocks; compare delay and area with ripple.
- **Explore step:** best delay × area score.
- **Check:** functionally correct, faster than ripple

### D09.8: Subtraction with two's complement
- **Duration:** ~25 min
- **Learning objectives:** Represent negative numbers in two's complement;
  A − B = A + ~B + 1; build an add/sub unit with XORs on B and carry-in = 1.
- **Hands-on:** Extend your 32-bit adder into `my_addsub32`.
- **Check:** random tests including negatives
- **Where this goes in the CPU:** RISC-V `add`, `sub`, `addi`, and also branch
  comparisons (`beq`, `blt`) and address calculation for loads/stores.

### D09.9: Recap
- **You can now:** build arithmetic hierarchically from single gates up to 32 bits,
  find critical paths, and trade area for speed. **My Library** gains
  `my_half_adder`, `my_full_adder`, `my_add8`, `my_add32`, `my_addsub32`.
