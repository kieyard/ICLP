# C07: Is It What I Meant? Verification

**Part C: Building blocks** · In ICLP · Process: `iclp-edu` · ~3 hours total

> Goal: learn the three questions of verification. **Can it be made?** (DRC).
> **Is it the circuit I intended?** (extraction + LVS). **Does it work, and how
> well?** (simulation).

---

> **In ICLP now:** every lesson except C07.5, which is about SPICE itself and comes with it in milestone
> M4. The others differ from this plan in a few places:
>
> - C07.3 starts with an open to find, then a short to make, then a wrong size to find.
> - C07.6 and C07.7 use simple models in place of SPICE. C07.6 says so.
> - C07.6 looks for the best size of a driver in place of plotting 1, 4 and 16 loads.

### C07.1: DRC-clean is not enough
- **Duration:** ~10 min
- **Learning objectives:** Explain that a layout can pass every design rule and
  still be the wrong circuit (recall the accidental transistor of B04.7 and the
  crossed wires of C05.6).
- **Hands-on:** A DRC-clean "NAND" that's secretly a NOR. Can you spot it by eye?
- **Check:** identify the bug

### C07.2: Extraction: layout → netlist
- **Duration:** ~20 min
- **Learning objectives:** Describe how ICLP finds nets (connected shapes) and
  devices (poly-over-diffusion), and produces a SPICE netlist.
- **Hands-on:** Extract `my_nand2`; read the generated SPICE; use net highlighting.
- **Check:** quiz on the netlist contents

### C07.3: LVS: layout vs schematic
- **Duration:** ~25 min
- **Learning objectives:** Run LVS against a reference netlist; read a match report.
- **Hands-on:** LVS `my_inv` and `my_nand2` against references.
- **Planned mistakes (three rounds):** (1) missing contact → open; (2) metal
  overlap → short between A and B; (3) swapped PMOS/NMOS sizes → W/L mismatch.
  Each produces a friendly LVS report pointing at the problem.
- **Check:** all three found and fixed; LVS clean

### C07.4: Switch-level simulation
- **Duration:** ~20 min
- **Hands-on:** Truth-table runner on all My Library gates. Introduce the X
  (unknown/contention) and Z (floating) states.
- **Planned mistake:** a floating input (unconnected gate). See Z propagate.
- **Live probe:** the same gates in probe mode, with state-flow diagrams for the
  two broken states: contention (X, both networks conduct) and floating (Z,
  neither does).
- **Check:** all gates pass

### C07.5: Analog simulation with SPICE
- **Duration:** ~35 min
- **Learning objectives:** Run a transient simulation of the extracted inverter;
  measure propagation delay, rise/fall time and switching threshold.
- **Concepts:** what SPICE is; device models come from the foundry (from the
  same test structures as B04.2).
- **Hands-on:** Waveform viewer; measurement cursors.
- **Check:** delay measured within tolerance of the reference

### C07.6: Delay, load and fanout
- **Duration:** ~25 min
- **Learning objectives:** Explain that delay grows with load capacitance; one
  gate driving many (fanout) gets slow; bigger transistors are stronger but load their own input more.
- **Hands-on:** Inverter driving 1, 4 and 16 copies of itself; plot delay.
- **Predict step:** first.
- **Check:** plot produced, quiz
- **Where this goes in the CPU:** the clock signal drives thousands of flip-flops. Clock trees (G17) solve this.

### C07.7: Power: static and dynamic
- **Duration:** ~20 min
- **Hands-on:** Measure supply current while the inverter switches vs idle (leakage, from A02.7).
- **Check:** quiz

### C07.8: Recap
- **You can now:** extract, LVS, and simulate your cells, at switch level and with
  SPICE. Every cell in My Library is now verified.
