# E10: Memory in Logic: Sequential Circuits

**Part E: Computing blocks** · In ICLP · Process: `sky130` · ~4 hours total

> Goal: circuits that *remember*. Build latches, flip-flops and registers, and
> understand clocks and timing. This is the basis of the RISC-V program counter and pipeline.

---

### E10.1: Combinational vs sequential
- **Duration:** ~15 min
- **Learning objectives:** Distinguish circuits whose output depends only on
  current inputs from those with state.
- **Hands-on:** A counter: why can't you build it from adders alone?
- **Check:** quiz

### E10.2: Feedback: the SR latch
- **Duration:** ~25 min
- **Hands-on:** Cross-coupled NANDs from My Library; switch-level sim shows it holding a bit.
- **State-flow diagram:** the latch holding Q = 1 with both inputs inactive. The
  path loops through the two NANDs and keeps itself going: that loop is the memory.
- **Planned mistake:** assert S and R together. See the forbidden state and the race when they release.
- **Check:** behaviour verified

### E10.3: The D latch
- **Duration:** ~25 min
- **Hands-on:** Build a gated D latch (gate-based, then a transmission-gate version).
- **Concepts:** transparent when enabled, holds when not.
- **Check:** sim

### E10.4: The edge-triggered D flip-flop
- **Duration:** ~35 min
- **Learning objectives:** Build a master–slave flip-flop from two latches; explain edge triggering.
- **Hands-on:** Lay out `my_dff` as a standard cell (it's larger, so discuss why).
- **Check:** DRC/LVS clean; sim on clock edges; saved `my_dff`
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
