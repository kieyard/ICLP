# E10: Memory in Logic: Sequential Circuits

**Part E: Computing blocks** · In ICLP · Process: `sky130` · ~4 hours total

> Goal: circuits that *remember*. Build latches, flip-flops and registers, and
> understand clocks and timing. This is the basis of the RISC-V program counter and pipeline.

---

### E10.1: Circuits with a memory ✅
- **Duration:** ~15 min
- **Learning objectives:** Tell circuits whose output depends only on their inputs
  (combinational) from those with a state (sequential).
- **Concepts:** Why a counter can't be an adder whose output goes back to its input: it needs a
  memory, and a clock to say when.
- **Check:** quizzes and a number

### E10.2: Feedback: the SR latch ✅
- **Duration:** ~25 min
- **Hands-on:** Start from a ring of two inverters. Turn it into two NANDs that feed each other,
  in the schematic and then in metal, and simulate it holding a bit.
- **State-flow diagram:** the latch holding Q = 1 with both inputs inactive. Clicking Q and then
  QN shows that each keeps the other where it is: that loop is the memory.
- **Planned mistake:** set and reset together. Q and QN are both 1, and letting go of both at the
  same moment is a race, which ends in X.
- **Check:** traced wires, a layout that agrees with the schematic, and a simulation in order; saves `my_sr_latch`

### E10.3: The D latch ✅
- **Duration:** ~30 min
- **Hands-on:** Build a D latch of NANDs around the SR latch, then a smaller one with
  transmission gates. Both in the schematic and in metal.
- **Concepts:** transparent while enabled, holds while not; 16 transistors or 10; why a counter
  of latches would run on.
- **Check:** as in E10.2, and ICLP tries many changes of D and EN; saves `my_d_latch`

### E10.4: The D flip-flop ✅
- **Duration:** ~35 min
- **Learning objectives:** Build a flip-flop from two latches that take turns; explain edge triggering.
- **Hands-on:** Draw it, then lay out `my_dff` as a standard cell. Watch it over a few clock
  ticks, also as waveforms.
- **Concepts:** What the inverter is for; what a register of 32 bits costs, and why large
  memories need a smaller cell.
- **Check:** DRC clean, agrees with the schematic, takes D on every rising edge that ICLP tries; saves `my_dff`
- **Where this goes in the CPU:** every register bit, the program counter and pipeline registers.

### E10.5: Clocks and timing
- **Duration:** ~35 min
- **Learning objectives:** Define setup time, hold time and clock-to-Q; the timing
  equation: clock period ≥ clk-to-Q + logic delay + setup.
- **Hands-on:** Put your 32-bit adder between two registers; find the maximum clock frequency using SPICE/logic-sim delays.
- **Planned mistake:** clock it too fast and watch wrong values get captured (setup violation).
- **Check:** max frequency within tolerance of reference
- **Where this goes in the CPU:** this calculation sets your RISC-V core's clock speed.

### E10.6: Registers with enable and reset
- **Duration:** ~25 min
- **Hands-on:** Build a 32-bit register `my_reg32` from `my_dff` arrays + enable muxes + synchronous reset.
- **Check:** sim
- **Where this goes in the CPU:** the PC register (reset to the boot address, written every cycle).

### E10.7: Counters and the program counter
- **Duration:** ~25 min
- **Hands-on:** PC register + your 32-bit adder adding 4 → a "PC + 4" incrementer
  that counts through instruction addresses.
- **Check:** sim shows 0x0, 0x4, 0x8, …
- **Where this goes in the CPU:** this *is* the first piece of your RISC-V CPU's fetch stage.

### E10.8: Finite state machines
- **Duration:** ~30 min
- **Learning objectives:** Describe state, next-state logic and output logic; design a simple FSM (traffic light / sequence detector).
- **Check:** sim
- **Where this goes in the CPU:** multi-cycle CPUs and controllers are FSMs (contrast with F14 single-cycle).

### E10.9: Recap
- **You can now:** build state-holding circuits, reason about clock timing and
  build registers and counters. Your CPU now has a working program counter.
