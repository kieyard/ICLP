# 05: File Formats & Interoperability

The Python version had its own text format and nothing else, so its designs could
never leave the program. In the rewrite, interoperability is a requirement from
the first milestone.

## Native project format: `.iclp`

- **Purpose:** keep everything GDSII can't hold: cell metadata and descriptions,
  ports with directions, lesson links, view settings, DRC waivers, notes.
- **Encoding:** **RON** (Rust Object Notation), a human-readable, diff-friendly
  text format that maps directly onto the Rust data model via `serde`
  (see [ADR-011](08-decisions.md#adr-011-native-file-format-ron)). An optional compact
  binary encoding may be added later for very large designs. Text matters because
  learners and educators will share designs in Git, and learners can open a file
  to see what a layout really is.
- **Versioned schema** with forward migration (`format_version = 1`).
- A project can be one file or a directory (`my_cpu.iclp/` with one file per cell)
  for nicer Git diffs on big projects.

## Industry formats

| Format | Read | Write | Notes |
|--------|------|-------|-------|
| **GDSII** (`.gds`) | M1 | M1 | The universal tape-out format. Candidate crate: `gds21`; else our own reader/writer (the format is simple). |
| **OASIS** (`.oas`) | M4 | M4 | Compact modern successor to GDSII; used by KLayout and others. |
| **CIF** | M2 | M2 | Simple text format, good for teaching ("look, this is what a layout file is"). |
| **LEF/DEF** | M5 | M5 | Abstract cell views and placed/routed designs, needed for OpenROAD integration. |
| **SPICE netlist** | M3 | M3 | Extraction output, LVS reference, ngspice simulation. |
| **Verilog (structural)** | M5 | M5 | LVS reference for standard-cell designs; capstone flow. |
| **SVG/PNG** | — | M2 | Export pictures for reports and lessons. |
| **Legacy ICLP Python `.txt`** | M1 | — | Import designs from the original version (simple: rectangles + material; example files are on the `archive/python-original` branch). Material names map to `iclp-edu` layers. |

(M-numbers refer to milestones in [07-roadmap.md](07-roadmap.md).)

## GDS layer mapping

GDSII stores only layer/datatype numbers. The tech file maps names ↔ numbers.
For SKY130 and GF180 we use the official PDK numbers, so files open correctly in
KLayout and Magic with their standard layer properties.

## Working alongside other tools

- **KLayout:** ICLP-written GDS should be clean in the KLayout SKY130 DRC
  deck for the rules ICLP implements. We could also export a `.lyp` layer
  properties file matching ICLP's colours.
- **Magic:** GDS round-trip; reference comparisons for DRC/extraction.
- **OpenLane/OpenROAD:** import their final GDS/DEF to view and explain; export
  hand-built cells as LEF + GDS so they can be used as macros in an automated flow.
- **Tiny Tapeout:** project template export matching the shuttle's expected tile
  size, pin layout and file structure (details to be checked against their current
  specification at implementation time, since it changes per shuttle).
