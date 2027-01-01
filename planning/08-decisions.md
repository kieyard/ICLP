# 08: Architecture Decision Records

Short records of significant decisions. Each has a status: **Proposed**,
**Accepted**, **Superseded**. Add new entries at the bottom; don't delete old ones.

---

## ADR-001: Rewrite in Rust rather than continue the Python version
**Status:** Accepted

**Context:** The Python/Tkinter version stored design data in canvas items,
had no undo, used a proprietary text format, and would not scale beyond small
designs. See the analysis in this branch's history and the preserved code on
`archive/python-original`.

**Decision:** Start a fresh implementation in Rust.

**Rationale:** Native performance comparable to C++ (KLayout) and C (Magic);
memory safety without a garbage collector; safe multi-threading (important for
DRC/extraction); good cross-platform GUI and GPU options; Cargo makes building
and contributing straightforward.

**Consequences:** A slower start than Python. Contributors need Rust knowledge.
Speed comes mainly from architecture (data model, spatial indexing, GPU
rendering, parallelism), not the language alone. These docs must keep that in focus.

---

## ADR-002: GUI framework
**Status:** Accepted: egui/eframe + custom wgpu canvas

**Options considered:**

| Option | Pros | Cons |
|--------|------|------|
| **egui / eframe + custom wgpu canvas** | Pure Rust, fast to iterate, runs on Windows/macOS/Linux, easy custom painting | Immediate-mode; less native look; complex layouts need care |
| **iced** | Elm-style architecture, pure Rust, wgpu-based | Smaller widget ecosystem; API still changing |
| **Slint** | Declarative UI, polished widgets, good tooling | Open-source option is GPLv3, which was **incompatible with GPL-2.0-only** (ADR-006, since superseded by ADR-017); custom canvas integration less direct |
| **Tauri (web UI) + Rust core** | Rich HTML/CSS for lesson pages; huge ecosystem | Two languages; heavy canvas rendering through a webview bridge |
| **Qt via bindings** | Mature and proven (KLayout uses Qt) | Rust bindings are less mature; C++ toolchain dependency |

**Decision:** egui/eframe for panels and lesson pages, with the layout canvas
rendered by our own `iclp-render` on wgpu. Both are `MIT OR Apache-2.0`. (Their
window layer, `winit`, turned out to be Apache-2.0 only, which is not compatible
with GPL-2.0-only; that led to ADR-017.) The M1 prototype must prove: 1M-shape pan/zoom, rich lesson
text rendering (Markdown, images, maths) and docking panels. If any of these fails
badly, record a superseding ADR rather than working around it silently.

---

## ADR-003: Integer database units
**Status:** Accepted

All geometry uses `i64` database units (default 1 nm). No floating-point
coordinates in the database. This matches GDSII/OASIS and avoids rounding drift.

---

## ADR-004: Technology files in TOML with explanations as first-class fields
**Status:** Accepted

Rules carry `summary`, `why`, `fix`, `demo` and `references` fields alongside
their parameters. A rule without an explanation is allowed in user techs but flagged
as a warning in bundled techs.

---

## ADR-005: Integrate with, rather than replace, the open digital flow
**Status:** Accepted

ICLP will not reimplement synthesis or automated place-and-route. It teaches and
integrates with Yosys, OpenROAD/OpenLane, ngspice and Netgen. ICLP owns layout
editing, explanatory DRC/LVS, the Academy, and visualisation.

---

## ADR-006: Licence
**Status:** Superseded by ADR-017 (code). Content licence: see ADR-008.

**Decision:** The Rust rewrite is licensed under the **GNU General Public
License, version 2 only (`GPL-2.0-only`)**, the same licence as the Linux kernel.
The full text is in `/LICENSE`. (The original Python version was MIT licensed and
remains so on the `archive/python-original` branch.)

**Rationale:** Free and open source, with copyleft: anyone may use, study, modify
and share ICLP, but distributed modified versions must also be released under
the GPL. That keeps the tool and its improvements free for learners.

**Consequences:**
- Every source file carries an SPDX header: `// SPDX-License-Identifier: GPL-2.0-only`.
- `Cargo.toml` files set `license = "GPL-2.0-only"`.
- **Dependencies must be GPL-2.0-compatible.** Compatible: MIT, BSD-2/3-Clause,
  ISC, Zlib, Unlicense/CC0, and dual-licensed `MIT OR Apache-2.0` crates (used
  under MIT, which covers most of the Rust ecosystem, including `wgpu` and `egui`).
  **Not compatible:** Apache-2.0-only, GPL-3.0(-only), AGPL-3.0, LGPL-3.0, MPL-2.0
  without its secondary-licence allowance. Check this in CI with `cargo-deny`.
- "Only" (not "or later") matches the kernel. It means the project can't move to
  GPLv3 later without every contributor's agreement, and GPLv3-only libraries
  can't be used.
- External tools (ngspice, Yosys, OpenLane, KLayout, Magic) run as separate
  programs, not linked in, so their licences don't constrain ours.

---

## ADR-007: Lessons stored as Markdown + TOML in the main repository
**Status:** Accepted

Lessons live in `lessons/` and are versioned with the engine. Every lesson has a
CI-checked reference solution, so engine changes can't silently break content.

---

## ADR-008: Lesson content licence
**Status:** Accepted

**Decision:** Academy content (lesson text, images, exercises, everything under
`lessons/` except code) is licensed under **Creative Commons
Attribution-ShareAlike 4.0 International (CC BY-SA 4.0)**. Code in the
repository, including any code inside `lessons/` such as reference solutions'
scripts, is GPL-2.0-or-later (ADR-017).

**Rationale:** CC BY-SA is the standard for open educational material (it is
Wikipedia's licence). Educators can reuse and adapt lessons, adaptations stay
open, and ICLP is credited. See `lessons/LICENSE.md`.

---

## ADR-009: Platforms: desktop and browser from milestone 1
**Status:** Superseded by ADR-015

**Decision:** Ship native desktop builds (Windows, macOS, Linux) **and** a
WebAssembly browser build from milestone 1.

**Consequences (no longer apply):** all non-GUI crates would have had to compile
to `wasm32-unknown-unknown`, heavy algorithms would have needed to run as
time-sliced jobs, and files/storage would have gone through browser APIs.

---

## ADR-010: Contributions use the Developer Certificate of Origin (DCO)
**Status:** Superseded by ADR-016

**Decision:** As in the Linux kernel, every commit in a contribution must carry a
`Signed-off-by: Name <email>` line (`git commit -s`), certifying the
Developer Certificate of Origin 1.1. No CLA. Contributors keep their
copyright; the project's licence (GPL-2.0-only for code, CC BY-SA 4.0 for lessons)
applies to their contributions. A CI check enforces sign-off on pull requests.

**Consequence:** Relicensing in future would need every contributor's agreement.
That is accepted, as it keeps the project firmly free.

---

## ADR-011: Native file format: RON
**Status:** Accepted

**Decision:** `.iclp` project files are RON (Rust Object Notation), serialised with
`serde`, with a `format_version` field and forward migrations. A binary encoding
may be added later for very large designs, but text RON stays the default.

**Rationale:** Readable, diff-friendly in Git, supports comments, and maps
directly onto Rust types with little code.

---

## ADR-012: Project name stays ICLP
**Status:** Accepted

The project keeps the name **ICLP (Integrated Circuit Layout Program)**. Crates
are named `iclp-*`; the binary is `iclp`.

---

## ADR-013: Branching until milestone 1
**Status:** Accepted

`master` keeps the Python prototype until the Rust app reaches milestone 1 (draw,
save, GDS export on Windows, macOS and Linux). Development happens on `rust-rewrite`, which
then merges into `master`. The Python prototype is permanently preserved on
`archive/python-original`.

---

## ADR-014: Rust toolchain policy
**Status:** Accepted

Rust **2024 edition**, tracking the **latest stable** compiler. No fixed minimum
supported Rust version (MSRV) for now; revisit if Linux distributions start
packaging ICLP. A `rust-toolchain.toml` pins `channel = "stable"` with the
`rustfmt` and `clippy` components.

---

## ADR-015: Desktop only: Windows, macOS, Linux
**Status:** Accepted (supersedes ADR-009)

**Decision:** For now, ICLP targets native desktop builds for **Windows, macOS
and Linux** only. There is no browser build.

**Rationale:** Focus. A browser build adds constraints (no threads by default,
no direct file access, no external tools) that would slow down the core work.

**Consequences:** Background work uses ordinary threads; files use native
dialogs; external tools (ngspice, Yosys, OpenLane, KLayout) can be run as
subprocesses. The existing layering (GUI-free lower crates, `wgpu` rendering,
egui) keeps a browser build possible later, but nothing is done or enforced to
support it until a future ADR revisits this.

---

## ADR-016: Contributions by pull request, no sign-off required
**Status:** Accepted (supersedes ADR-010)

**Decision:** Changes are made through pull requests and merged without a
`Signed-off-by` line, Developer Certificate of Origin or contributor licence
agreement.

**Rationale:** The DCO is a project policy, not a requirement of the GPL. The GPL
only places conditions on people who distribute the software. Contributions are
covered by "inbound = outbound": a contribution to a file is licensed under that
file's licence (stated by its SPDX header and in `CONTRIBUTING.md`, and also by
GitHub's terms of service for contributions to licensed repositories). For a
project of ICLP's size, per-commit sign-off adds friction without real benefit.

**Consequences:** No sign-off check in CI. The `DCO` file is removed. If the
project grows to many outside contributors, this can be revisited.

---

## ADR-017: Licence: GPL-2.0-or-later
**Status:** Accepted (supersedes ADR-006)

**Context:** Starting the M1 app window showed that `winit`, the window library
under egui (and under every mainstream Rust GUI), is licensed **Apache-2.0 only**.
So are a few crates inside wgpu's shader compiler (`spirv`, `codespan-reporting`).
The FSF considers Apache-2.0 incompatible with GPL version 2, so a GPL-2.0-only
ICLP could not legally ship with them. Apache-2.0 *is* compatible with GPL
version 3.

**Decision:** ICLP's code is licensed **GPL-2.0-or-later**: GPL version 2, or at
the recipient's option any later version. The licence text in `/LICENSE` stays
GPL v2, `LICENSES/GPL-3.0.txt` holds GPL v3, and every SPDX header reads
`GPL-2.0-or-later`. Only the project owner and Claude had written code of the
Rust version when this changed, so no other contributor's agreement was needed. The test designs from
the Python version (`crates/iclp-io/tests/fixtures/legacy`) keep its MIT licence (`legacy-LICENSE.txt` beside them), which is compatible.

**Consequences:**
- The source code can still be used under GPL v2, like the Linux kernel.
- **Built app binaries combine our code with Apache-2.0 libraries, so they are
  distributed under GPL version 3.** Release packages include the GPL v3 text
  and the notices of every bundled dependency.
- Dependencies must be compatible with GPL v3: MIT, BSD, ISC, Zlib, BSL-1.0,
  Unlicense/CC0, Unicode-3.0, Apache-2.0, MPL-2.0 (file-level copyleft) and
  GPL-3.0-or-later/LGPL-3.0 are acceptable; **GPL-2.0-only**, AGPL, proprietary and
  "non-commercial" licences are not. `deny.toml` enforces the list.
- Contributions are accepted under GPL-2.0-or-later (inbound = outbound, ADR-016).
- External tools (ngspice, Yosys, OpenLane, KLayout, Magic) still run as separate
  programs and do not affect our licence.

## ADR-018: Bundled UI fonts under font licences
**Status:** Accepted

**Context:** egui draws its text with fonts it ships in the
`epaint_default_fonts` crate: Ubuntu Light (Ubuntu Font Licence 1.0), Hack (MIT)
and Noto Emoji (SIL Open Font Licence 1.1). Neither font licence is on the
ADR-017 list, so the licence check rejected the crate.

**Decision:** Allow **OFL-1.1 and Ubuntu-font-1.0 for `epaint_default_fonts`
only**, as a per-crate exception in `deny.toml` and `about.toml`. A font is a
separate work that the program displays, not code linked with ours, and both
licences explicitly allow fonts to be bundled with any software, GPL included.

**Consequences:**
- The release notices (`THIRD-PARTY-NOTICES.txt`) include both font licences.
- No other crate may use these licences without a new decision.
- If a font licence ever becomes a problem, egui's `default_fonts` feature can be
  turned off and Noto (OFL only) or system fonts loaded instead.

## ADR-019: Live probe, device generators, scripting and schematics move into milestones
**Status:** Accepted

**Context:** Before merging M1, the app was used to draw a NAND2 and an XOR2 and
to build a 2-bit adder from them, and the XOR's behaviour was explained with
pictures: one per input state, showing each net's logic level, which transistors
are on and the path from VDD or GND to the output. Those pictures explained the
gate better than any text. Comparing the roadmap with professional tools such as
L-Edit also showed that three features every professional expects were listed only as
"stretch": parameterised cells, scripting and a schematic editor.

**Decision:**
1. **Live probe mode (M3):** set inputs on the canvas and see logic levels,
   transistor states and conducting paths on the layout. It is built on the
   switch-level simulator, and the Academy's **state-flow diagrams** (one per
   truth-table row in every gate lesson) are generated from it rather than drawn
   by hand.
2. **Parameterised cells (M3 and M4):** built-in device generators (transistor by
   W/L/fingers, contact and via arrays, taps) in M3; user-defined p-cells in Python in M4.
   Learners draw transistors by hand first (C05) and unlock the generator afterwards.
3. **Python API (M4):** one scripting language, Python, via PyO3, as an `iclp`
   package and an in-app console. Embedded Rhai is no longer planned: one language
   to document and teach, and the one that professionals and the open-source
   chip community already use (KLayout, gdsfactory, cocotb).
4. **Schematic editor v1 (M4):** with LVS against the schematic and cross-probing.
5. **Simple cross-section viewer (M3):** a 2D slice of the layer stack along a cut
   line across the learner's own layout, linked to the layout, so C05 can map the
   transistor cross-section from A02 onto the learner's own drawing. 2.5D and 3D views stay
   stretch goals, listed first as a teaching priority.

**Consequences:**
- M3 and M4 are larger. OASIS moves from M4 to M5. If M4 grows too big, it splits
  into M4a (hierarchy, SKY130, ngspice) and M4b (Python, p-cells, schematics).
- Tech files gain a simple layer-stack description (layer order and nominal
  thickness) for the cross-section viewer.
- The native format gains generated cells (generator name, version, parameters
  and their geometry); GDSII export is unaffected.
- PyO3 is Apache-2.0 OR MIT and Python's licence is GPL-compatible, so the
  bindings fit ADR-017. The desktop app uses the Python that is on the
  computer, and says where to get one if there is none. Bundling one would add a lot to the
  download, and scripts couldn't use the packages that people have installed.
- The app runs Python as a program of its own and gives it the design in a file. A script that
  hangs or crashes can't take the app or unsaved work with it, and the app can be built and
  started without Python. The cost is a copy of the design for each command that changes it.
- A user's own generator is a Python function. The cell records its file, name and values, and
  holds the shapes, so a design opens without the generator. ICLP only runs generators from the
  user's own folder, never ones that come with a design, as opening a file must not run code.
- The bindings are a crate of their own, `iclp-python`. One build works with Python 3.10
  and everything later (the "stable ABI"), and building ICLP doesn't need Python. The app and
  the other crates don't link to it: the app finds the library in its own folder.
- The four XOR2 state-flow pictures in `lessons/C06-cmos-logic-gates/assets`
  came from a throwaway prototype and an M1 screenshot. The real probe engine
  has replaced them (M3).

---

## ADR-020: CI on Linux only, once per pull request
**Status:** Accepted

**Context:** The repository is private, so GitHub Actions minutes are limited, and
Windows and macOS minutes count for more than Linux ones. Testing every pull
request on three systems, and again after merging, used up the allowance.

**Decision:**
- CI tests pull requests on Linux only. Windows and macOS are tested locally.
- Nothing is tested again after merging. `master` only saves compiled dependencies for
  later pull requests to reuse, and only when the dependencies change.
- Drafts and changes that only touch documents skip CI, and a newer commit cancels
  the older run.
- All checks run in one job that compiles everything once, because every job is
  billed as at least a minute and nearly all the time goes on compiling.
- Release packages are built for Linux, on version tags and when the release set-up
  itself changes. Windows and macOS packages are built by
  starting the release workflow by hand with "all platforms" ticked.
- Dependabot opens grouped pull requests once a month.

**Consequences:**
- A problem that only affects Windows or macOS is found by local testing, not by CI.
- If `master` moves on after a pull request was tested, the combination isn't
  tested. Update the pull request's branch before merging when that matters.
- Standard runners are free for public repositories, so revisit this if ICLP goes public.

---

## ADR-021: `iclp-edu` draws taps on a layer of their own
**Status:** Accepted

**Context:** The device generators (ADR-019) include taps, which join the wafer to GND
and an n-well to VDD. `iclp-edu` draws n-type and p-type diffusion directly, so a wafer
tap would be p-diffusion outside a well. That is exactly the beginner's mistake that
`nwell.enclosure.pdiff` exists to catch, and the rule can't tell the two apart.

**Decision:** Add a ninth layer, `tap`, for silicon doped the same way as what it sits
in. It is p-type in the bare wafer and n-type in an n-well. SKY130 also draws taps on
their own layer, so this carries over. Its distances follow the same lambda style as the
other rules. In the tech file, each `[[device]]` can name its `tap` and `well`.

**Consequences:**
- Existing designs and lessons are unaffected, since none of them uses the new layer.
- Nothing requires a tap yet. The `tap_distance` rule is still to come.
- Extraction treats a tap as a wire, but doesn't follow the well or the wafer, so a tap
  wired to the wrong supply isn't reported yet.

---

## ADR-022: Going public: website and releases
**Status:** Accepted

**Context:** ICLP becomes a public repository, so that others can use it and help. People who
want to learn chip design shouldn't have to build a program first.

**Decision:**
- A version tag such as `v0.1.0` builds packages for Linux, Windows and macOS (Apple silicon and Intel),
  and publishes them with that version's text from `CHANGELOG.md`. This changes the part of ADR-020
  about releases: standard
  runners are free for public repositories. Tests of pull requests stay as ADR-020 describes.
- The website is one page in `site/`, without a build step or anything loaded from elsewhere.
  `.github/workflows/pages.yml` publishes it when it changes on `master`.
- Linux is built on Ubuntu 24.04, as a program doesn't start on systems older than the one it was built
  on. Pull requests that change the release set-up build all packages, as a rehearsal.
- Packages aren't signed yet. The README says how to open them all the same.
- Security problems are reported in private through GitHub (`SECURITY.md`).

**Consequences:**
- To release: set the version in `Cargo.toml`, write its section in `CHANGELOG.md`, merge, and push
  the tag.
- GitHub will stop offering Intel Macs in autumn 2027. Packages for them then have to be built on
  Apple silicon, or end.
- The number of lessons is in `README.md` and `site/index.html`, and should be updated for a release.
