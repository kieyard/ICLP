# A02: Semiconductors & the Transistor

**Part A: Foundations** · In ICLP: mini-simulations + cross-section viewer · Process: `iclp-edu` · ~2.5 hours total

> Goal: understand how a MOSFET works well enough that its layout (C05) makes
> physical sense.

---

### A02.1: What makes silicon special
- **Duration:** ~20 min
- **Learning objectives:** Explain why silicon is a *semi*conductor; describe
  electrons and holes as charge carriers.
- **Concepts:** crystal lattice, covalent bonds, free electrons, holes,
  intrinsic silicon (very few carriers).
- **Hands-on:** Mini-sim: 2D silicon lattice; heat it up and watch electron–hole pairs form.
- **Check:** quiz

### A02.2: Doping: n-type and p-type
- **Duration:** ~20 min
- **Learning objectives:** Explain how adding phosphorus/arsenic (donors) makes
  n-type, and boron (acceptors) makes p-type.
- **Concepts:** dopants, majority/minority carriers; "n+" and "p+" mean heavily doped.
- **Hands-on:** Doping slider mini-sim: add donors/acceptors and watch carrier counts change.
- **Check:** quiz
- **Where this goes in the CPU:** the layout layers `ndiff`, `pdiff`, `nwell`
  you'll draw are instructions to the factory saying *where to dope*.

### A02.3: The PN junction and the diode
- **Duration:** ~25 min
- **Learning objectives:** Describe the depletion region; explain forward vs
  reverse bias; know that reverse-biased junctions isolate devices on a chip.
- **Hands-on:** PN junction mini-sim: adjust applied voltage, watch the depletion width and current.
- **Check:** predict step (what happens when reverse bias increases?) + quiz
- **Where this goes in the CPU:** junction isolation keeps the CPU's millions of
  transistors from interfering with each other. Wells and their spacing rules (B04) rely on it.

### A02.4: The MOSFET: a voltage-controlled switch
- **Duration:** ~30 min
- **Learning objectives:** Describe the NMOS structure (source, drain, gate,
  gate oxide, body); explain how gate voltage forms an inversion channel; define
  threshold voltage V_th.
- **Concepts:** metal-oxide-semiconductor stack, field effect, channel,
  V_th, ON/OFF states. Name origin: the gate was historically metal; today it's
  polysilicon (and metal again in advanced nodes).
- **Hands-on:** Cross-section viewer: animate the gate voltage rising and the
  channel forming between source and drain.
- **Check:** label the parts of a MOSFET cross-section (drag-and-drop)
- **Where this goes in the CPU:** this is *the* building block. Every logic gate,
  register and adder in your RV32I is made of these.

### A02.5: NMOS and PMOS: complementary switches
- **Duration:** ~20 min
- **Learning objectives:** Explain that NMOS turns ON with a high gate and PMOS with
  a low gate; NMOS passes a strong 0 and PMOS a strong 1.
- **Concepts:** PMOS built in an n-well; holes are slower than electrons, so PMOS
  is often made wider.
- **Hands-on:** Switch-level mini-sim with NMOS/PMOS symbols.
- **Check:** truth-table quiz for each device
- **Where this goes in the CPU:** CMOS = complementary MOS = pairing these two.
  Introduced in C06 and used everywhere.

### A02.6: Transistor behaviour: I–V curves, W and L
- **Duration:** ~25 min
- **Learning objectives:** Read a simple I–V curve; explain that current scales
  roughly with W/L; define channel length L and width W *as layout dimensions*.
- **Hands-on:** Mini-sim: drag W and L sliders and watch drive current change
  (square-law model, labelled as a simplification).
- **Check:** predict + quiz
- **Where this goes in the CPU:** sizing transistors trades speed against area and
  power. It decides how quickly a gate can drive the next one (C06.4).

### A02.7: The limits: leakage, short channels and tunnelling
- **Duration:** ~20 min
- **Learning objectives:** Explain why transistors can't be shrunk forever:
  - Thin gate oxide → quantum **tunnelling** current through the oxide
    (significant below about 1.5–2 nm SiO₂; why advanced nodes use high-κ materials).
  - Short channels → threshold voltage roll-off, DIBL and punch-through: the transistor
    won't fully switch off.
  - At extreme scales (a few nm), source-to-drain tunnelling.
- **Concepts:** subthreshold leakage; Moore's law and Dennard scaling (and why the latter ended).
- **Hands-on:** Cross-section slider: shrink L and oxide thickness; watch leakage indicators rise.
- **Check:** quiz
- **Where this goes in the CPU:** why there's a *minimum gate length rule*
  (B04) and why a CPU leaks power even when idle.

### A02.8: Recap
**You can now:** explain doping, PN junctions, how NMOS and PMOS switch, what W and
L do, and why physics limits shrinking. That's the foundation for every rule and layout to come.
