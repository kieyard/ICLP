# B03: How Chips Are Made

**Part B: Making chips** · In ICLP · Process: `iclp-edu` · ~2 hours total

> Goal: connect each layer in ICLP's palette to a physical step in the factory.
> After this module, a layout should look like a stack of instructions, not coloured rectangles.

---

### B03.1: From sand to wafer
- **Duration:** ~10 min
- **Learning objectives:** Outline wafer production: purified silicon, crystal
  growth, slicing, polishing.
- **Hands-on:** Short animated sequence; wafer/die size comparison widget.
- **Check:** ordering quiz

### B03.2: Photolithography: printing with light
- **Duration:** ~25 min
- **Learning objectives:** Explain photoresist, masks, exposure, development and
  etching; understand that **each layout layer becomes one (or more) masks**.
- **Concepts:** resolution limits relative to wavelength (why features can't be
  arbitrarily small), alignment between masks (overlay).
- **Hands-on:** Lithography blur demo: draw shapes, choose a light wavelength, and see
  the "printed" result with rounded corners and merged gaps.
- **Check:** predict step (what happens to two shapes closer than the resolution?)
- **Where this goes in the CPU:** the factory will print *your* CPU's layout this way, mask by mask.

### B03.3: Building a CMOS process step by step
- **Duration:** ~30 min
- **Learning objectives:** Walk through a simplified CMOS flow: n-well → active
  areas and isolation → gate oxide → poly gate → source/drain implants
  (self-aligned to the gate) → contacts → metal.
- **Concepts:** self-alignment: the poly gate itself masks the implant, so source/drain
  line up with the gate automatically. Shallow trench isolation (STI).
- **Hands-on:** Process simulator: the learner applies each mask in order to an inverter
  layout and watches the cross-section build up.
- **Planned mistake:** apply masks in the wrong order (e.g. implant before
  poly) and see that the transistor doesn't form. Explains why the factory order matters.
- **Check:** completed process with a working cross-section

### B03.4: Meet the layers
- **Duration:** ~25 min
- **Learning objectives:** For each `iclp-edu` layer (nwell, active/diff,
  nimplant/pimplant (or ndiff/pdiff), poly, contact, metal1, via1, metal2), state what it
  physically is and what it's used for.
- **Hands-on:** Click each layer's ⓘ in the palette; cross-section viewer
  highlights it. Then a matching game: "drag the layer name onto the cross-section".
- **Check:** matching game complete
- **Where this goes in the CPU:** the CPU's power rails, signal wires, gates
  and transistors are all drawn on these layers.

### B03.5: Derived layers: what the factory "sees"
- **Duration:** ~15 min
- **Learning objectives:** Understand that some important regions aren't drawn
  directly but come from overlaps: `gate = poly AND diff`.
- **Hands-on:** Draw poly across diffusion; toggle the derived "gate" layer view.
- **Check:** derived gate region exists
- **Where this goes in the CPU:** every place poly crosses diffusion is a
  transistor, intended or not (see C05 planned mistake).

### B03.6: A real process: SKY130 at a glance
- **Duration:** ~15 min
- **Learning objectives:** Recognise that real processes have more layers
  (SKY130 has a local-interconnect layer `li1`, five metal layers, and more), and that
  ICLP will switch to SKY130 in Part D.
- **Hands-on:** Open the same inverter in `iclp-edu` and `sky130` views side by side.
- **Check:** quiz

### B03.7: Recap
**You can now:** explain photolithography, follow a CMOS process flow, and say what
every basic layer physically represents.
