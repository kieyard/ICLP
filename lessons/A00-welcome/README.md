# A00: Welcome to Chip Design

**Part A: Foundations** · In ICLP · Process: `iclp-edu` · ~1 hour total

> Goal: in your first hour, understand what a chip is, find your way around ICLP,
> draw shapes, and meet your first design rule error, then fix it.

---

### A00.1: What is a chip?
- **Duration:** ~10 min
- **Prerequisites:** none
- **Learning objectives:** The learner can describe an integrated circuit as
  billions of tiny switches (transistors) and wires built in layers on silicon,
  and name everyday devices that contain them.
- **Concepts:** integrated circuit; transistor as a switch; "layout" as the
  blueprint of a chip; scale (a human hair ≈ 70 µm; a SKY130 transistor gate ≈ 0.15 µm).
- **Hands-on:** Zoom into a real open-source chip layout (bundled GDS of a small
  SKY130 design) from whole-die view down to individual transistors. A "powers of ten" moment.
- **Planned mistake:** none
- **Check:** zoomed to transistor level and back out (camera reaches a threshold)
- **Where this goes in the CPU:** "By the end of this Academy, you'll design
  something like this yourself: a RISC-V processor."

### A00.2: Your journey: the abstraction ladder
- **Duration:** ~5 min
- **Learning objectives:** Explain that complex chips are built by stacking
  simple building blocks: transistors → gates → adders → ALU → CPU.
- **Concepts:** abstraction (you don't think about atoms when you use a light switch).
- **Hands-on:** Interactive ladder widget: click each rung to see a picture of
  that level and the module where you'll build it.
- **Check:** visited all rungs
- **Where this goes in the CPU:** introduces RISC-V: "an open instruction set,
  free for anyone to implement, which is why we use it throughout."

### A00.3: Driving ICLP
- **Duration:** ~15 min
- **Learning objectives:** Pan, zoom, select a layer, draw a rectangle, move it,
  undo, save.
- **Concepts:** canvas, layers palette, tools, grid and snapping, undo.
- **Hands-on:** Guided tour with ghost shapes: draw three rectangles on
  three different layers matching the ghost outlines.
- **Check:** `exists()` checks for the three shapes; file saved
- **Where this goes in the CPU:** "Every part of the CPU is drawn with these same tools."

### A00.4: Your first design rule error
- **Duration:** ~15 min
- **Learning objectives:** Recognise a DRC marker, open its explanation, and fix it.
- **Concepts:** design rules exist because factories have limits.
  (Detailed in B04; this is a taste.)
- **Hands-on:** Draw two metal rectangles, then drag one towards the other until
  the DRC fires.
- **Planned mistake:** metal spacing violation. "Show me what happens"
  animation: the gap blurs shut during lithography → short circuit.
- **Check:** violation `metal1.spacing` triggered, then resolved
- **Where this goes in the CPU:** "In a CPU there are millions of wires. One
  short like this could make the whole chip useless, which is why the DRC checks every one."

### A00.5: Recap
- **Duration:** ~5 min
- **You can now:** explain what a chip is, navigate ICLP, draw and edit shapes, and
  understand and fix a DRC error.
- **Next:** A01: what electricity actually is, so the transistor makes sense.
