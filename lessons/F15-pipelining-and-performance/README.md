# F15: Pipelining & Performance

**Part F: The CPU** · In ICLP · Process: `sky130` · ~6 hours total

> Goal: turn the single-cycle core into a classic 5-stage pipeline (IF, ID, EX,
> MEM, WB), handle hazards, and measure the real-world speed-up.

---

### F15.1: Performance: what "faster" means
- **Duration:** ~20 min
- **Learning objectives:** Execution time = instructions × CPI × clock period; latency vs throughput.
- **Check:** calculations

### F15.2: The pipelining idea
- **Duration:** ~20 min
- **Hands-on:** Laundry analogy animation, then your datapath split into 5 stages with pipeline registers (`my_reg32` arrays).
- **Check:** quiz

### F15.3: Building the 5-stage pipeline
- **Duration:** ~60 min
- **Hands-on:** Insert IF/ID, ID/EX, EX/MEM and MEM/WB registers; pass control signals down the pipe.
- **Check:** independent-instruction programs run correctly

### F15.4: Data hazards and forwarding
- **Duration:** ~50 min
- **Planned mistake:** run `add x1,x2,x3` then `sub x4,x1,x5` on the naive pipeline. Wrong result!
- **Hands-on:** Add a forwarding unit (EX→EX, MEM→EX) and the load-use stall.
- **Check:** hazard test suite

### F15.5: Control hazards
- **Duration:** ~40 min
- **Hands-on:** Branch resolution, flushing wrong-path instructions; simple static prediction (predict not-taken).
- **Explore step:** measure CPI on benchmarks with different strategies.
- **Check:** compliance suite passes on the pipelined core

### F15.6: Timing closure
- **Duration:** ~40 min
- **Hands-on:** Find the new critical path; rebalance stages; upsize drivers;
  swap in your fast adder (D09.8).
- **Check:** clock frequency improvement vs F14 reported

### F15.7: Power and area trade-offs
- **Duration:** ~20 min
- **Hands-on:** Compare area, power estimate and performance: single-cycle vs pipelined.
- **Check:** reflection

### F15.8: Recap
- **You can now:** design and debug a pipelined RISC-V core and reason quantitatively about performance.
