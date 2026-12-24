# C05: Your First Transistors

**Part C: Building blocks** · In ICLP · Process: `iclp-edu` · ~2.5 hours total

> Goal: draw working NMOS and PMOS transistors, connect them with contacts and
> metal, and understand how layout dimensions set W and L.

---

> **In ICLP now:** all seven lessons. They differ from this plan in a few places. The exact I–V curves in
> C05.3 wait for SPICE (milestone M4). The transistors aren't saved to **My Library**: the gates
> of C06 are the first cells worth keeping.
> W and L are read off the canvas, as there's no ruler tool.

### C05.1: Anatomy of a transistor layout
- **Duration:** ~15 min
- **Learning objectives:** Map the A02 cross-section onto a top-down layout:
  diffusion = source/drain/channel region, poly = gate, the overlap = channel.
- **Hands-on:** Linked views: click on the layout and see the cross-section, and vice versa.
- **Check:** identify regions quiz

### C05.2: Draw an NMOS
- **Duration:** ~25 min
- **Hands-on:** Step by step with ghost hints: n-diffusion rectangle → poly
  across it (with endcaps) → contacts on source and drain → metal1 over the contacts.
- **Planned mistake:** a contact placed on top of the gate. Explains why (the contact
  would connect metal to the gate directly over the thin oxide; most processes forbid it).
- **Check:** DRC clean; extraction finds exactly one NMOS
- **Where this goes in the CPU:** the pull-down half of every gate in your CPU.

### C05.3: W and L in layout
- **Duration:** ~20 min
- **Learning objectives:** Measure W (diffusion width under the gate) and L
  (poly width over diffusion) with the ruler; relate them to drive strength.
- **Hands-on:** Make three NMOS with W = 4λ, 8λ, 16λ; the properties panel shows the extracted W/L.
- **Predict step:** which conducts the most current? Confirmed with a quick SPICE I–V sweep (preview of C07).
- **Check:** three devices with correct W/L

### C05.4: Draw a PMOS
- **Duration:** ~20 min
- **Hands-on:** Same as NMOS but in an n-well with p-diffusion, plus a well tap.
- **Planned mistake:** forget the n-well (callback to B04.8).
- **Check:** DRC clean; extraction finds one PMOS

### C05.5: Fingers and folding
- **Duration:** ~20 min
- **Learning objectives:** Explain why wide transistors are split into
  parallel "fingers" sharing source/drain (smaller area and capacitance, better aspect ratio).
- **Hands-on:** Convert a W = 16λ NMOS into 2 fingers of 8λ with a shared drain.
- **Check:** extraction reports equivalent total W
- **Unlocks:** the **transistor generator**. Now that you have drawn transistors by
  hand, you can place one by typing W, L and the number of fingers. The rest of the
  Academy lets you choose either way.

### C05.6: Wiring: metal, contacts and vias
- **Duration:** ~20 min
- **Learning objectives:** Route between transistors on metal1/metal2 using
  contacts and vias; understand layer resistance (sheet resistance from A01.2);
  find a short circuit with the Net tool, and explain why DRC doesn't catch it.
- **Hands-on:** Connect the drains of your NMOS and PMOS with metal1; cross over another
  wire using metal2 + via.
- **Planned mistake: a short circuit the design check can't see.**
  1. Name two wires A and B with the Label tool, then cross them on metal1.
  2. Look at the design check: it still says "No rules broken". Why? The factory can
     make this perfectly well, and it can't know that you wanted two wires. (Recall
     "Clean isn't the same as correct" from B04.7.)
  3. Look at the list of wire names: "A and B are joined together". Click it and
     follow the red line to where they meet. Light up A with the Net tool: B lights
     up too.
  4. Fix it by taking one wire over the other on metal2, with a via at each end, and
     watch the light split back into two nets.
- **What the short does:** a state-flow diagram shows the circuit running: both
  supplies fight over one net, which shows as X.
- **Remember:** ICLP can only point out joined names if the wires have names, so
  label your wires early. C07.3 shows how LVS finds the same mistake by comparing the
  layout with the circuit you meant to draw.
- **Check:** A and B are separate nets; connectivity matches the target netlist

### C05.7: Recap
- **You can now:** draw NMOS/PMOS transistors, set W/L, use fingers, and wire with
  contacts and vias.
- **Next:** combine an NMOS and a PMOS into your first logic gate.
