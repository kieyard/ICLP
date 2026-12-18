# 01: Architecture

This document describes the overall structure of the Rust codebase. The key
lesson from the Python version: **the design data must not live in the GUI.**
In the old version, Tkinter canvas items *were* the database, which made undo,
hierarchy, polygons and large designs nearly impossible to add.

## High-level structure

```
┌──────────────────────────────────────────────────────────────────┐
│                          iclp-app (GUI)                          │
│  panels · toolbars · layout canvas · academy sidebar · dialogs   │
└───────┬──────────────┬───────────────┬──────────────┬────────────┘
        │              │               │              │
┌───────▼─────┐ ┌──────▼──────┐ ┌──────▼──────┐ ┌─────▼──────────┐
│ iclp-render │ │  iclp-edit  │ │iclp-academy │ │   iclp-script  │
│  GPU drawing│ │tools, undo, │ │lessons, step│ │ (later) Python/│
│  of the db  │ │selection    │ │checks, prog.│ │ Rhai bindings  │
└───────┬─────┘ └──────┬──────┘ └──────┬──────┘ └─────┬──────────┘
        │              │               │              │
┌───────▼──────────────▼───────────────▼──────────────▼───────────┐
│                         iclp-db (design model)                   │
│     Library → Cells → Shapes / Instances / Labels / Ports        │
└───────┬──────────────┬───────────────┬──────────────┬───────────┘
        │              │               │              │
┌───────▼─────┐ ┌──────▼──────┐ ┌──────▼──────┐ ┌─────▼──────────┐
│  iclp-tech  │ │  iclp-drc   │ │iclp-extract │ │    iclp-io     │
│ tech files, │ │ rule engine │ │ connectivity│ │ native, GDSII, │
│ layers,rules│ │ + explainer │ │ devices,LVS │ │ OASIS, CIF,SPICE│
└───────┬─────┘ └──────┬──────┘ └──────┬──────┘ └────────────────┘
        └──────────────┴───────┬───────┘
                        ┌──────▼──────┐        ┌────────────────┐
                        │  iclp-geom  │        │    iclp-sim    │
                        │ integer geo,│        │ switch/logic   │
                        │ booleans,   │        │ sim + ngspice  │
                        │ spatial idx │        │ bridge         │
                        └─────────────┘        └────────────────┘
```

Lower crates never depend on upper crates. Everything below `iclp-app` is GUI-free
and can be used headlessly. That gives us command-line DRC, CI-based checking of
lessons, and scripting.

## Cargo workspace

```
iclp/
├── Cargo.toml              # workspace
├── crates/
│   ├── iclp-geom/          # geometry primitives & algorithms
│   ├── iclp-db/            # design database
│   ├── iclp-tech/          # technology file parsing & model
│   ├── iclp-drc/           # design rule checking
│   ├── iclp-extract/       # connectivity, device extraction, LVS
│   ├── iclp-sim/           # simulation (switch-level, logic, SPICE bridge)
│   ├── iclp-io/            # file formats
│   ├── iclp-edit/          # editing commands, tools, undo/redo, selection
│   ├── iclp-render/        # GPU renderer for layouts
│   ├── iclp-academy/       # lesson engine
│   ├── iclp-app/           # the desktop and browser (wasm) application
│   └── iclp-cli/           # headless command-line tool: `iclp drc`, `iclp lvs`, ...
├── technologies/           # bundled tech files (iclp-edu, sky130, gf180mcu)
├── lessons/                # Academy content (Markdown + TOML)
└── planning/               # these documents
```

## iclp-geom: geometry

- **Integer coordinates only.** All coordinates are `i64` in *database units*
  (default 1 DBU = 1 nm, matching GDSII conventions). Floating-point
  coordinates cause rounding drift. The Python version had to round values when saving.
- **Primitives:** `Point`, `Rect`, `Polygon` (Manhattan-optimised with general
  support), `Path` (centre-line wire with width), `Transform` (translation,
  90° rotations, mirror, optional magnification).
- **Algorithms:**
  - Polygon boolean operations (AND, OR, XOR, NOT): the foundation of DRC and extraction.
  - Sizing (grow/shrink), which DRC uses for width and spacing checks.
  - Edge-pair distance measurement for spacing/width rules.
  - Manhattan fast paths: most layouts are rectilinear, and those algorithms are much faster.
- **Spatial index:** R-tree (candidate crate: `rstar`) per layer per cell
  for fast region queries (click selection, viewport culling, DRC neighbourhoods).
- Candidate crates to evaluate before writing our own: `i_overlay`, `geo`,
  `rstar`. Our own Manhattan-specialised booleans may still be worthwhile.

## iclp-db: the design model

```rust
// Illustrative, not final.
pub struct Library {
    pub name: String,
    pub dbu_per_micron: u32,
    pub technology: TechId,
    pub cells: Arena<Cell>,          // generational arena, stable CellIds
}

pub struct Cell {
    pub name: String,
    pub shapes: LayerMap<ShapeStore>, // shapes grouped by layer, each with an R-tree
    pub instances: Vec<Instance>,
    pub labels: Vec<Label>,
    pub ports: Vec<Port>,             // named connection points (for hierarchy & LVS)
    pub meta: CellMeta,               // description, author, "lesson reference", etc.
}

pub struct Instance {
    pub cell: CellId,
    pub transform: Transform,
    pub array: Option<ArraySpec>,    // rows × cols with pitch, for memories/register files
    pub name: Option<String>,
}

pub enum Shape { Rect(Rect), Polygon(Polygon), Path(Path) }
```

Design points:

- **Hierarchy is first-class.** An instance is a reference to a cell plus a
  transform, nested to any depth. Editing the master cell updates every instance
  automatically. No "refresh instances" step.
- **Ports** are named, layer-specific connection points. They make "abstraction"
  concrete: a cell becomes a black box with named pins (A, B, Y, VDD, VSS).
  The Academy relies heavily on this.
- **Cell views** (later): a cell can have a *layout* view, a *symbol/abstract*
  view (just its outline and pins) and a *netlist* view. Switching an instance to
  its abstract view is how the UI shows "zoom out the abstraction".
- **Change notification:** the db emits change events (cell X, region R changed)
  so the renderer redraws only what changed and DRC re-checks only what changed.

## iclp-edit: editing model

- **Command pattern.** Every change to the db is a `Command` with
  `apply(&mut Library)` and `revert(&mut Library)`. This gives unlimited
  undo/redo, macro recording and scripting from the same mechanism.
- **Tools** are state machines that turn input events into commands:
  `SelectTool`, `BoxTool`, `PolygonTool`, `PathTool` (wires), `RulerTool`,
  `MoveTool`, `InstanceTool`, `LabelTool`, `PortTool`.
- **Selection** is a set of references (cell, shape id or instance id), never
  canvas IDs.
- **Snapping:** grid snap, edge/vertex snap, and *technology-aware snap* (e.g.
  snap a wire to the minimum width for its layer). That last one is helpful for beginners.
- **Edit-in-place:** descend into an instance to edit its master cell in context.

## iclp-render: rendering

- GPU-accelerated through **`wgpu`**, which runs on Vulkan/Metal/DX12/WebGPU, so the
  same code works on desktop and in a browser build.
- **Level-of-detail:** when zoomed out, instances below a pixel threshold draw
  as outlines or filled bounding boxes. Very deep hierarchies stay responsive.
- **Viewport culling** via the R-tree.
- **Layer styles** (colour, fill pattern/stipple, opacity, outline) come from the
  technology file. Stipple patterns matter: when layers overlap, beginners need to
  see both.
- **Overlays:** DRC markers, selection, rulers, net highlighting, and *lesson
  annotations* (arrows, "draw here" ghost shapes, callouts) drawn by the Academy.
- **2.5D cross-section view (stretch goal):** draw a line across the layout
  and see a cross-section of the layer stack: substrate, wells, diffusion, gate
  oxide, poly, metals. This is very valuable for teaching what layers physically are.

## iclp-app: the application

- GUI framework: **`egui` (via `eframe`)** for panels, plus a custom `wgpu`
  canvas for the layout view. See [ADR-002](08-decisions.md#adr-002-gui-framework).
- Main areas: layout canvas, layer palette, cell browser/hierarchy tree,
  properties panel, DRC results panel, **Academy panel**, console/log.
- Ships from milestone 1 as a native desktop app (Windows, macOS, Linux) **and**
  a WebAssembly browser build (see [ADR-009](08-decisions.md#adr-009-platforms-desktop-and-browser-from-milestone-1)).

### Platform abstraction (desktop vs browser)

The browser imposes constraints, so platform-specific behaviour sits behind a
small `Platform` trait in `iclp-app`, and the lower crates stay platform-neutral:

| Concern | Desktop | Browser (wasm32) |
|---------|---------|------------------|
| Files | Native file dialogs, direct filesystem access | Upload/download via browser APIs; autosave to IndexedDB; File System Access API where supported |
| Background work | OS threads + `rayon` | Single-threaded by default. DRC must also work incrementally on the main thread within a frame budget; multi-threaded wasm (requires cross-origin isolation headers) is an optimisation, not a requirement |
| Settings & Academy progress | Config directory file | Browser local storage / IndexedDB, with export/import to a file |
| External tools (ngspice, Yosys, OpenLane, KLayout) | Run as subprocesses if installed | Not available. Lessons needing them show a "desktop only" badge or use pre-computed results; built-in simulators work everywhere |
| Rendering | wgpu (Vulkan/Metal/DX12) | wgpu (WebGPU, falling back to WebGL2) |

Rules that follow from this:
- Every crate below `iclp-app` must compile for `wasm32-unknown-unknown`
  (CI enforces it). No direct `std::fs`, `std::thread` or `std::process` in those crates.
- Long-running algorithms (DRC, extraction, simulation) are written as
  resumable jobs that can run in time slices, not only as blocking functions.

## iclp-cli: headless use

```
iclp drc   my_design.iclp --tech sky130         # run DRC, print/explain violations
iclp lvs   my_design.iclp --cell inv --netlist inv.spice
iclp convert my_design.iclp out.gds
iclp lesson check lessons/05-first-transistor  # validate a lesson's reference solution in CI
```

## Performance targets (initial)

| Scenario | Target |
|----------|--------|
| Cold start to usable window | < 1 s |
| Pan/zoom on a 1M-shape flat layout | 60 fps |
| Incremental DRC after editing one shape (SKY130 rule subset) | < 100 ms |
| Full DRC on an RV32I-sized hand/standard-cell layout | seconds, multi-threaded |

## Concurrency

- On desktop, DRC, extraction and file I/O run on background threads (`rayon`
  for data parallelism). In the browser they run as time-sliced jobs (see the
  platform table above). Either way, the UI never blocks.
- The db is shared with background jobs through immutable snapshots
  (copy-on-write or persistent data structures), so jobs never see a half-edited design.

## Testing strategy

- Unit tests for geometry (property-based tests with `proptest` for booleans).
- Golden-file tests for DRC: known-good and known-bad layouts per rule.
- Cross-checking: run the same SKY130 layouts through ICLP DRC and
  KLayout/Magic DRC in CI and compare results.
- **Every lesson ships with a reference solution** that CI checks, so lessons
  can never silently break when the engine changes.
