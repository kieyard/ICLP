# B04: Design Rules & DRC

**Part B: Making chips** · In ICLP · Process: `iclp-edu`, later `sky130` and `gf180mcu` · ~4 hours total

> Goal: understand that design rules are the factory's limits written down. They come
> from real measurements of what can be manufactured reliably. Learners break every
> basic rule on purpose, see the physical consequence, and finish by writing and
> testing their own rules for a technology.

This is the module ICLP is built around. Most tools treat DRC as a gate you must
pass. Here it's a teacher.

---

## Section 1: Why rules exist

### B04.1: The factory has limits
- **Duration:** ~15 min
- **Learning objectives:** Explain design rules as a contract between designer
  and foundry: "if you follow these, we promise acceptable yield".
- **Concepts:** yield (the percentage of working chips), variation (no two
  transistors are identical), rules as statistics, not hard physics walls.
- **Hands-on:** Yield widget: a wafer with randomly placed defects. Make the dies bigger
  or smaller and watch yield change.
- **Check:** quiz
- **Where this goes in the CPU:** a CPU die with one fatal defect is scrap. Rules
  keep the defect rate low enough to make the chip economical.

### B04.2: Where rules come from: test structures
- **Duration:** ~25 min
- **Learning objectives:** Describe how foundries derive rules: they fabricate
  **test structures** (comb/serpentine lines at varying spacings, via chains, contact
  arrays, transistors at varying L), measure them electrically, plot yield and
  behaviour against dimension, and pick a rule value with a safety margin.
- **Concepts:** comb structures detect shorts; serpentines detect opens; via
  chains measure via resistance/failure rates; transistor arrays characterise V_th and leakage
  versus L.
- **Hands-on:** Look at an annotated test-structure layout; a guided "read the
  yield curve" exercise.
- **Check:** given a yield-vs-spacing chart, pick a sensible minimum spacing and justify it
- **Where this goes in the CPU:** every rule your CPU must satisfy was set by
  experiments like these.

---

## Section 2: Break every rule (planned mistakes)

Each lesson follows the same rhythm: **draw it correctly → break it on purpose →
watch the DRC fire → "Show me what happens" → read why → fix it.**

### B04.3: Width
- **Duration:** ~15 min
- **Planned mistake:** draw a metal1 wire narrower than minimum; then a poly line narrower than minimum.
- **Physical consequence shown:** the lithography sim fails to print the thin
  line (open circuit) or prints it ragged. For poly crossing diffusion, the channel
  is too short: the cross-section shows short-channel leakage and the transistor won't switch off.
- **Why (summary):** lithography/etch resolution; for gates, short-channel effects.
  Tunnelling is discussed honestly: it limits *gate oxide thickness* (a process
  choice) and only becomes a direct channel effect at a few nm.
- **Check:** `poly.width` and `metal1.width` triggered then cleared

### B04.4: Spacing
- **Duration:** ~15 min
- **Planned mistake:** two metal1 wires too close; two poly lines too close.
- **Physical consequence shown:** the gap closes during printing → **short circuit**,
  with net highlight showing the two signals merged.
- **Why:** lithography resolution; etch residue bridging; defect particles
  more likely to bridge narrow gaps (yield).
- **Check:** spacing violations triggered then cleared

### B04.5: Enclosure (overlay/misalignment)
- **Duration:** ~20 min
- **Planned mistake:** a contact exactly the size of the metal above it (zero enclosure).
- **Physical consequence shown:** "misalignment wobble" animation: each mask is
  shifted by a random small overlay error; the contact slides partially off the metal →
  high-resistance or open connection.
- **Why:** masks are aligned to each other with finite precision (overlay
  tolerance). Enclosure rules add a margin so a worst-case shift still connects.
- **Check:** enclosure violations triggered then cleared

### B04.6: Extension (poly endcap)
- **Duration:** ~15 min
- **Planned mistake:** poly gate that ends exactly at the edge of the diffusion.
- **Physical consequence shown:** corner rounding plus misalignment leave a
  sliver of diffusion uncovered by the gate → source and drain are connected
  by a path the gate can't control → the transistor can't turn off.
- **Check:** `poly.endcap` triggered then cleared

### B04.7: Accidental transistors
- **Duration:** ~10 min
- **Planned mistake:** route a poly wire across a diffusion region to get to the other side.
- **Lesson:** every crossing of poly over diffusion *is* a transistor. Extraction
  shows an extra device. Not always a DRC error, but caught by LVS (C07). Introduces
  the idea that DRC-clean ≠ correct.
- **Check:** extraction shows the unwanted device; learner reroutes

### B04.8: Wells, taps and latch-up
- **Duration:** ~25 min
- **Planned mistakes:** (a) PMOS diffusion drawn outside an n-well; (b) n-well
  with no tap (well contact) nearby; (c) n-well too close to n-diffusion.
- **Physical consequences shown:** (a) the PMOS doesn't exist without its well;
  (b) the parasitic PNPN (thyristor) structure: a current spike can trigger it to latch
  on, shorting VDD to ground until power is removed. Animated cross-section;
  (c) junction breakdown/leakage between the well and nearby diffusion.
- **Why:** taps hold wells/substrate at fixed potential so the parasitic
  bipolar transistors can't turn on.
- **Check:** all three triggered and fixed

### B04.9: Exact sizes, areas and holes
- **Duration:** ~10 min
- **Planned mistakes:** a non-standard contact size; a tiny isolated metal fleck; a tiny hole in metal.
- **Why:** contact/via etch is tuned for one size; tiny shapes can lift off or fail
  to print; tiny holes fill in.
- **Check:** triggered and fixed

### B04.10: Find-the-bug challenge
- **Duration:** ~20 min
- **Hands-on:** a pre-broken inverter with 8 hidden violations of mixed kinds.
  Fix all of them. Hints point back to the relevant lesson.
- **Check:** DRC clean + extraction matches expected inverter

---

## Section 3: Rules in the real world

Sections 3 and 4 are for anyone who has finished B04.10. In ICLP they come after the adders of
D09, as a module called **Write your own rules**, so that beginners get to their first transistor
sooner and have met SKY130 by then.

### B04.11: Lambda rules vs absolute rules ✅
- **Duration:** ~15 min
- **Learning objectives:** Explain Mead–Conway λ (scalable) rules and why real
  processes switched to absolute (µm/nm) rules as scaling stopped being uniform.
- **Hands-on:** Change λ in a simulation that sets seven rules of `iclp-edu` beside those of
  SKY130. One λ that keeps them all wastes a lot of room.
- **Check:** quiz

### B04.12: Reading a real rule deck: SKY130
Moved to D08.4 and D08.5, where the learner starts to use SKY130 and has just built the inverter
that it needs.

### B04.13: Different technology, different rules ✅
- **Duration:** ~15 min
- **Hands-on:** Compare the same rule types in `sky130` vs `gf180mcu` side by side.
  Discuss why a 180 nm process has larger minimums and how voltage ratings
  (thicker oxides for higher voltages) change the rules. Draw a gate that is 180 nm long and find
  that it's too short, then turn the transistor into one for 6 V.
- **Check:** two `mistake` steps, and the missing number in a table

### B04.14: Advanced rules (preview) ✅
- **Duration:** ~15 min
- **Concepts introduced (practised in G17):** antenna rules (plasma etching
  charges long metal connected to a gate and can rupture the thin oxide), density rules
  (chemical-mechanical polishing dishes over sparse or dense areas, so fill is needed),
  electromigration and power-rail width.
- **Check:** two quizzes, and a density to work out

---

## Section 4: Write your own rules

### B04.15: Anatomy of a rule ✅
- **Duration:** ~15 min
- **Learning objectives:** Identify a rule's parts in an ICLP tech file: id,
  kind, layers, value, severity, summary, why, fix, test cases.
- **Hands-on:** Read a rule, then mend two that don't work.
- **Check:** quizzes and two `write_rule` steps

### B04.16: Your first rule ✅
- **Duration:** ~20 min
- **Hands-on:** Write a rule: "metal2 must be at least 4λ wide". Write the `why` in your own words.
  Draw one passing and one failing test layout. At the end, learn how to keep rules of your own
  with **Check > My Rules**.
- **Check:** `write_rule` step: rule passes hidden test cases
- **Where this goes in the CPU:** custom rules let you enforce your own design
  conventions, e.g. "power rails at least X wide" for your CPU.

### B04.17: Derived-layer rules ✅
- **Duration:** ~20 min
- **Hands-on:** Write a rule on the derived layer `gate`: "gate length ≥ 3λ", for a chip that has
  to leak less. Then work out a layer yourself, for "no contact on gate".
- **Check:** hidden test cases

### B04.18: Lab: derive a rule like a foundry ✅
- **Duration:** ~40 min
- **Learning objectives:** Experience setting a rule from (simulated) measurements.
- **Hands-on:** The "virtual fab" lab:
  1. Draw a comb test structure.
  2. "Fabricate" it with gaps from 1λ to 6λ (ICLP applies a statistical lithography/defect model),
     on 10 virtual wafers and then on 1,000: rare faults don't show in a small sample.
  3. Plot shorts per million and good chips per wafer vs spacing.
  4. Choose your process's minimum spacing for a target yield, then encode it as a rule.
  5. Reflect: what does a tighter rule buy (density, smaller CPU) and cost (yield)?
- **Check:** rule written, with its reason (free text, self-assessed against a model answer)
- **Where this goes in the CPU:** this density-vs-yield trade-off is why chips cost what they do.

### B04.19: Recap & mistake journal review ✅
- **Duration:** ~10 min
- **You can now:** explain where design rules come from, recognise and fix every
  basic rule violation, explain each one's physical cause, read a real PDK rule deck,
  and write and test your own rules.
