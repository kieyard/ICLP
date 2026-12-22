# G19: Beyond RV32I

**Part G: Real silicon** · Open-ended

> Goal: where to go next to become a well-rounded RISC-V hardware developer.

Each topic here is an optional "elective" lesson pack, to be written as the Academy grows.

---

### G19.1: The M extension: multiply and divide
- Array multipliers vs iterative multipliers; Booth encoding; build `mul`/`div` units;
  area/latency trade-offs. Builds on D09 adders.

### G19.2: The C extension: compressed instructions
- 16-bit encodings, decompression logic in fetch; code density vs decoder complexity.

### G19.3: Zicsr, privilege and interrupts
- Control and status registers, machine mode, traps/exceptions, interrupts: what's
  needed to run an operating system.

### G19.4: Caches and the memory hierarchy
- Direct-mapped and set-associative caches; built from E12 SRAM arrays; hit/miss timing.

### G19.5: Building a system-on-chip
- Buses (e.g. Wishbone/AXI-lite concepts), UART/GPIO/SPI peripherals, memory-mapped I/O; boot ROMs.

### G19.6: Verification in depth
- Formal verification concepts, riscv-formal-style checks, coverage, fuzzing instruction streams.

### G19.7: Analog and mixed-signal taster
- Current mirrors, a simple op-amp, ring oscillators, matching and common-centroid layout. Where hand layout still dominates.

### G19.8: Contributing back
- Writing your own Academy lessons and technology files for ICLP; contributing to the open
  silicon community (open PDKs, open cores, shuttle projects).

---

## Graduation

A learner who completes A00 → G18 has:
- Explained semiconductor physics from first principles.
- Hand-laid-out and verified transistors, gates, adders, registers, an ALU and a register file.
- Broken and fixed every basic design rule, and written their own.
- Built and debugged single-cycle and pipelined RV32I cores that run real programs.
- Used an industry-style RTL-to-GDS flow.
- Prepared a design for real fabrication.

That's a full-fledged beginner RISC-V hardware developer.
