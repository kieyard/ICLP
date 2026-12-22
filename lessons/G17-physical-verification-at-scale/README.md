# G17: Physical Verification at Scale

**Part G: Real silicon** · In ICLP · Process: `sky130` · ~5 hours total

> Goal: the rules and checks that only matter for whole chips. Make your design
> sign-off clean and ready to manufacture.

---

### G17.1: Antenna rules
- **Duration:** ~35 min
- **Learning objectives:** Explain plasma-induced gate damage: during etching, long
  metal connected only to a gate collects charge that can break down the thin oxide.
- **Planned mistake:** a long metal1 route to a gate. Antenna violation; "Show me what happens" visualisation.
- **Fixes:** jump to a higher metal layer near the gate; add an antenna diode.
- **Check:** violations fixed

### G17.2: Density and fill
- **Duration:** ~25 min
- **Learning objectives:** CMP needs uniform pattern density; fill shapes are added in empty areas.
- **Hands-on:** Run density checks on your core; run automatic fill; see why fill must be kept away from sensitive structures.
- **Check:** density clean

### G17.3: Latch-up and tap rules at chip scale
- **Duration:** ~20 min
- **Hands-on:** Tap-distance checks across the full core (callback to B04.8); tap cells in standard-cell rows.
- **Check:** clean

### G17.4: Power distribution
- **Duration:** ~40 min
- **Learning objectives:** IR drop (V = IR over long rails), electromigration
  limits, power grids/rings/straps across multiple metal layers.
- **Hands-on:** ICLP's simple IR-drop estimate across your core; widen and strap rails until within budget.
- **Check:** IR drop under target

### G17.5: Clock distribution
- **Duration:** ~30 min
- **Learning objectives:** Clock skew, clock trees, why the clock is the biggest fanout net (recall C07.6).
- **Hands-on:** Inspect the clock tree from F16's flow.
- **Check:** quiz

### G17.6: Sign-off: cross-checking tools
- **Duration:** ~30 min
- **Hands-on:** Run ICLP DRC/LVS, then the official SKY130 decks in KLayout/Magic/Netgen
  (if installed) or view provided results. Discuss why professionals always cross-check.
- **Check:** clean in ICLP; reports compared

### G17.7: Recap
- **You can now:** take a design from "works in simulation" to "manufacturable", including antenna, density, latch-up, power and clock concerns.
