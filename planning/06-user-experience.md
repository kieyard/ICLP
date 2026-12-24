# 06: User Experience

## Principles

1. **Progressive disclosure.** Beginners see a small set of tools; more appear
   as lessons introduce them or as the user switches experience level.
2. **Everything is explainable.** Every button, layer, rule and error has a
   hover tooltip and an "Explain" action linking to the Academy.
3. **Consequences, not codes.** Error messages describe physical consequences in
   plain language first, with technical detail one click away.
4. **Undo is fearless.** Unlimited undo/redo. Learners should feel safe to experiment.
5. **Keyboard for experts, mouse for beginners.** Every action is reachable
   both ways. Shortcut hints appear in tooltips and menus, and the keymap can be
   customised (including an L-Edit-like preset).

## Experience levels

A single setting (changeable at any time) that tunes the UI:

| Level | Toolbars | DRC | Explanations | Academy panel |
|-------|----------|-----|--------------|---------------|
| **Learner** | Essential tools only, large labelled buttons | Live, with friendly messages | Always expanded | Open |
| **Intermediate** | Full toolset | Live or on save | Collapsed, one click away | Available |
| **Expert** | Full + scripting console | Manual/on save | Hidden (hover only) | Hidden |

## Main window layout (draft)

```
┌──────────────────────────────────────────────────────────────────────┐
│ Menu · Toolbar (select, box, polygon, wire, ruler, instance, label,  │
│                 device generator, probe)                             │
├──────────┬───────────────────────────────────────────┬───────────────┤
│ Layers   │                                           │  Academy      │
│ (vis/    │                                           │  ───────      │
│ lock/    │             Layout canvas                 │  Step 3 of 7  │
│ select)  │                                           │  "Draw poly   │
│──────────│     (ghost hints, DRC markers,            │   across the  │
│ Cells /  │      net highlight, rulers)               │   diffusion"  │
│ hierarchy│                                           │  [Hint] [Next]│
│ tree     │                                           │───────────────│
│──────────│                                           │ Properties    │
│ My       │                                           │ (selected     │
│ library  │                                           │  shape/inst)  │
├──────────┴───────────────────────────────────────────┴───────────────┤
│ DRC / LVS results · Log · Abstraction ladder · Transistor count       │
└──────────────────────────────────────────────────────────────────────┘
```

## First-run experience

1. Welcome screen: "Never designed a chip? Start the Academy." / "I know what I'm
   doing: open a project."
2. The Academy's first lesson starts within seconds: no setup, no PDK download
   (`iclp-edu` is bundled).
3. Within 5 minutes the learner has drawn a shape, seen a DRC error and fixed it.

## Canvas interaction details

- Mouse wheel zooms around the cursor. Middle-drag or space-drag pans (familiar from
  graphics tools).
- Live dimensions while drawing (width × height in µm and λ).
- Snapping indicators (grid, edge, vertex, min-width).
- Hover over any shape: layer name, size, net name (if extracted).
- **Labels:** click a wire with the Label tool and type its name. Labels stay the same
  size at every zoom, with a border in the colour of their layer. Pins have square corners
  and a thicker border.
- **Nets:** click a wire with the Net tool to light up its net while the rest fades. Where
  wires cross, each click takes the next one down. The light follows edits until Escape.
- **Transistors:** a toolbar button marks every transistor with its kind, width and length.
  Hold the pointer over one to see which wires it joins. A gate that doesn't make a working
  transistor is marked in red and explained.
- ✅ **Probe mode** (M3): click an input to set it to 0 or 1, and the nets take the colours
  of their logic levels. A toolbar button and a shortcut toggle it. Editing still works
  while probing and re-simulates immediately.
- ✅ **Device generator** (M3): the Place tool has a small form (W, L, fingers) and a
  live preview that follows the cursor. It also places contacts, vias and taps. Select a
  generated part to change its numbers, or to turn it into ordinary shapes. The tool is
  off while the Academy is open, until C05.5 unlocks it.
- ✅ **My Library** (M4): the Place tool also lists the cells you've kept and the cells in the open
  design. "Keep this cell…" puts a copy of the open cell in My Library. Each is an ordinary `.iclp`
  file in a `my-library` folder next to the Academy progress file, so it can be opened, changed,
  saved, copied and shared like any other. A design holds its own copies, so it never changes
  behind your back: if a kept cell is different, an **Update** button brings the design's copies up
  to date. A cell whose name is taken by a different one gets a number.
- ✅ **Black boxes** (M4): K shows every placed cell as a box with its name and pins. A button
  does it for one kind of cell. Pins are small squares and supplies are pale strips. Point at
  one to see all the metal that a wire could join. Names that would overlap wait until you zoom
  in. Wires over a box, logic levels at its pins and rule violations
  still show. Generated parts are never boxes.
- ✅ **Arrays** (M4): select a placed cell or part and set its columns and rows. The copies touch
  at first, and the distance can be changed. An array can be edited as one thing, or split into
  single cells.
- ✅ **Seen from the side** (M3): drag a line with the Slice tool, or click to cut right
  across what is on screen. The slice appears in a panel under the canvas. Clicking a wire,
  a well or a channel in either view lights it up in both, and the pointer's place along the
  cut is marked in both. It follows edits, and takes the colours of the levels while
  simulating. Heights are stretched to fit, and the gate oxide is drawn thicker than it is.
- ✅ **Polygon and wire** (M3): click each corner. Edges are level or upright, and a preview
  shows what would be drawn. Backspace or Ctrl+Z takes back a corner. A wire starts at the
  narrowest width its layer allows, and its edges stay on the grid. Slanted edges have to
  wait for the region engine.
- ✅ **Rotate and mirror** (M3): R, H and V turn the selection, or a generated part before it
  is placed. Everything stays on the grid, and four turns come back to where they started.
- ✅ **Placed cells** (M3): select one and press E to edit it where it is. A bar shows which
  cells are open and how many places will change.
- **Layer palette** shows each layer's colour/pattern, visibility, lock and selectability,
  plus an ⓘ for "what is this layer physically?".

## Accessibility

- Colour-blind-safe layer palettes (patterns as well as colours, never colour alone).
- Scalable UI (HiDPI and user zoom).
- Full keyboard navigation of panels.
- Lesson text works with screen readers. Images have alt text. Animations can be paused.
- Localisation-ready from the start (all strings in resource files). English first.

## Things to avoid (lessons from existing tools)

- Modal dialogs that block the canvas.
- Cryptic rule IDs as the primary message.
- Requiring environment variables, PDK installs or command-line setup to start.
- Hidden state (e.g. "current layer" invisible to the user).
