# G18: Tape-out

**Part G: Real silicon** · In ICLP · Process: `sky130` (or the shuttle's current process) · ~4 hours + shuttle wait

> Goal: submit a real design for fabrication. Hold a chip you designed.

The full RV32I core is likely too large for a small shuttle tile. The usual plan is
to tape out a sized-down project (e.g. a small RISC-V-compatible core, a bit-serial
RV32I, your ALU with I/O, or a peripheral), or to apply to a larger
open shuttle programme. Exact tile sizes, pin counts and submission steps change
per shuttle and must be checked against current Tiny Tapeout (or other programme)
documentation when this lesson is built.

---

### G18.1: What "tape-out" means
- **Duration:** ~15 min
- **Learning objectives:** History of the term; what happens at the foundry; multi-project wafers (MPW) and shuttles; costs and timelines.
- **Check:** quiz

### G18.2: Choosing your project
- **Duration:** ~30 min
- **Hands-on:** Pick from guided options sized to the shuttle tile; estimate area from your My Library cells.
- **Check:** area estimate fits the tile

### G18.3: Pads, I/O and the outside world
- **Duration:** ~30 min
- **Learning objectives:** How signals reach the pins; the shuttle's harness/mux; testing strategy (how will you know it works?).
- **Check:** pin plan complete

### G18.4: Final integration
- **Duration:** ~60 min
- **Hands-on:** ICLP's Tiny Tapeout template export; integrate your design into the tile; full sign-off checklist UI (DRC, LVS, antenna, density, timing).
- **Check:** checklist fully green

### G18.5: Submission
- **Duration:** ~30 min
- **Hands-on:** Generate final GDS; follow the programme's submission process (Git-based for Tiny Tapeout).
- **Check:** self-reported

### G18.6: Bring-up (when chips arrive)
- **Duration:** ~60 min
- **Learning objectives:** Testing real silicon: power-up, test vectors, measuring
  frequency, debugging differences from simulation.
- **Check:** self-reported, with an optional community showcase

### G18.7: Recap
- **You can now:** take a design through to fabrication. You are a chip designer.
