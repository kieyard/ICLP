# A01: Electricity from Scratch

**Part A: Foundations** · In ICLP: interactive mini-simulations (no layout process yet) · ~2 hours total

> Goal: just enough electricity to understand transistors and logic. No prior
> physics assumed.

---

### A01.1: Charge, voltage and current
- **Duration:** ~20 min
- **Learning objectives:** Explain voltage as "electrical pressure" and current
  as "flow of charge", with correct units (V, A).
- **Concepts:** electrons, charge, conductors vs insulators, voltage, current;
  the water-pipe analogy *and where it breaks down*.
- **Hands-on:** Mini-sim: battery, wire and bulb; adjust voltage, watch current.
- **Check:** quiz (3 questions)
- **Where this goes in the CPU:** the CPU runs from a supply voltage (VDD,
  1.8 V in SKY130) and ground (VSS, 0 V).

### A01.2: Resistance and Ohm's law
- **Duration:** ~20 min
- **Learning objectives:** Use V = I × R; explain why long, thin wires have more
  resistance.
- **Concepts:** resistance, resistivity, R = ρL/A, *sheet resistance* (Ω/□), which
  is how chip designers think about resistance of flat layers.
- **Hands-on:** Mini-sim: draw wire shapes of different length/width and see their
  resistance in "squares". This bridges directly to layout.
- **Check:** numeric questions
- **Where this goes in the CPU:** long wires across the CPU are slow and
  lossy. This is why layout and floorplanning matter.

### A01.3: Capacitance: why chips take time
- **Duration:** ~20 min
- **Learning objectives:** Explain capacitance as stored charge, and why
  charging a capacitor through a resistor takes time (RC delay).
- **Concepts:** capacitor, Q = CV, RC time constant, every wire and gate is a
  small capacitor.
- **Hands-on:** Mini-sim: RC circuit, adjust R and C, watch the voltage curve.
- **Predict step:** "If we double the wire length, does delay double, or more?"
  (Distributed RC: roughly quadruples. Explained in "The full story".)
- **Check:** prediction + quiz
- **Where this goes in the CPU:** RC delay limits the CPU's clock speed (F15).

### A01.4: Power
- **Duration:** ~15 min
- **Learning objectives:** P = V × I; dynamic power ≈ C·V²·f (introduced
  qualitatively); why chips get hot.
- **Check:** quiz
- **Where this goes in the CPU:** why phones throttle; why VDD keeps dropping in newer processes.

### A01.5: From voltage to ones and zeros
- **Duration:** ~20 min
- **Learning objectives:** Explain digital logic as using two voltage ranges
  for 1 and 0; why noise margins make digital robust.
- **Concepts:** binary, logic levels, noise margin, switch-based logic (light switches in
  series = AND, in parallel = OR).
- **Hands-on:** Mini-sim: build AND/OR from mechanical switches and a bulb.
- **Check:** build both circuits
- **Where this goes in the CPU:** every RISC-V instruction and register value is
  just a pattern of these voltages, 32 bits at a time.

### A01.6: Counting in binary and hex
- **Duration:** ~20 min
- **Learning objectives:** Convert between decimal, binary and hexadecimal; add binary numbers by hand.
- **Hands-on:** Binary/hex converter widget; binary addition puzzle (which sets up D09 adders).
- **Check:** 5 conversions + 2 additions
- **Where this goes in the CPU:** RISC-V instructions are written in hex,
  e.g. `0x00500093` is `addi x1, x0, 5`.

### A01.7: Recap
**You can now:** reason about voltage, current, resistance, capacitance and power;
explain RC delay; represent numbers in binary and hex; see logic as switches.
