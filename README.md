# ICLP: Integrated Circuit Layout Program

**Learn chip design from your first transistor to your own RISC-V CPU.**

[Website](https://kieyard.github.io/ICLP/) ·
[Download](https://github.com/kieyard/ICLP/releases/latest) ·
[Video tour](https://kieyard.github.io/ICLP/#tour) ·
[Lessons](lessons/README.md) ·
[Roadmap](planning/07-roadmap.md) ·
[Contributing](CONTRIBUTING.md)

ICLP is a free and open-source program for drawing integrated circuits, for Windows, macOS and
Linux. It is built for people with **no experience**: it explains every mistake, and has a built-in
**Academy** that starts at "what is a chip?" and ends at a processor you built yourself.

![A lesson about spacing, a full adder being simulated, and a RISC-V program running on a processor](docs/images/iclp-tour.gif)

## What you can do with it

- **Learn by doing.** 127 lessons take place in the real editor. They lead you into mistakes on
  purpose, so that you see why each rule exists.
- **Draw** transistors, gates and larger designs, with cells inside cells, generators, and undo for
  everything.
- **Check** the design rules (DRC) while you draw. Every problem says what went wrong, why it
  matters and how to fix it.
- **Compare** the layout with your schematic, a SPICE netlist or structural Verilog (LVS).
- **Simulate** the circuit you drew. Switch an input and watch the wires and transistors change, see
  how fast it is, or get real voltages through [ngspice](https://ngspice.sourceforge.io).
- **Build a processor** and run RISC-V programs on it, one clock cycle at a time.
- **Work with real processes and other tools:** SkyWater SKY130 and GlobalFoundries GF180MCU, with
  GDSII, OASIS, CIF, SPICE and Verilog files.
- **Script it** in [Python](crates/iclp-python/README.md), or use it from the
  [command line](docs/command-line.md).

## Where it is now

ICLP is in **early development**, and is already useful for learning. Expect rough edges, and keep
copies of designs you care about.

| | Stage | State |
|---|---|---|
| 1 | Drawing, files, design rules and the Academy | ✅ Done |
| 2 | Circuits: nets, LVS, simulation, SPICE | ✅ Done |
| 3 | SKY130, GF180MCU, schematics, Python | ✅ Done |
| 4 | Flip-flops, ALU, memory, RISC-V assembler | ✅ Done |
| 5 | A whole RISC-V processor | 🔨 **Now.** It works as a schematic. Its layout, pipelining and automatic layout with Yosys and OpenLane come next |
| 6 | Sending a design to be made | Planned |

Good to know before you start:

- It is tested automatically on Linux, and only by hand on Windows and macOS.
- The rules for SKY130 and GF180MCU cover the most important checks, not the foundries' full rule
  decks. **Don't send a chip to be made on the strength of ICLP alone.**
- Programs run on the schematic of a processor, not yet on its layout.

The [roadmap](planning/07-roadmap.md) has the details.

## Getting started

### Download

1. Get the package for your system from the [latest release](https://github.com/kieyard/ICLP/releases/latest)
   and unpack it.
2. Start `iclp` (`iclp.exe` on Windows).

The packages aren't signed, so your system may warn you the first time:

- **Windows:** choose **More info**, then **Run anyway**.
- **macOS:** try to open it once, then choose **Open Anyway** in **System Settings > Privacy &
  Security**. Macs with Apple silicon (M1 or later) need the `aarch64` package, and Intel Macs the
  `x86_64` one.
- **Linux:** you need a Vulkan or OpenGL driver. Without a graphics card, Mesa's software driver works
  (`mesa-vulkan-drivers` on Debian and Ubuntu). The package needs a system from 2024 or later (glibc 2.39),
  such as Ubuntu 24.04 or Debian 13. On an older one, build ICLP yourself.

### Or build it yourself

You need [Git](https://git-scm.com) and [Rust](https://rustup.rs) (latest stable), plus your system's
build tools:

- **Windows:** the Visual Studio C++ Build Tools. The Rust installer offers to install them for you.
- **macOS:** Apple's Command Line Tools. Run `xcode-select --install`.
- **Linux:** a C compiler, such as `build-essential` on Debian and Ubuntu.

The first build takes several minutes. A copy you build yourself normally opens without the warnings
about unsigned programs.

```
git clone https://github.com/kieyard/ICLP.git
cd ICLP
cargo run --release -p iclp-app
```

### Your first ten minutes

1. Press **Academy** at the top right, and choose **A00.1 What is a chip?** The lessons lead on from
   there. ICLP remembers how far you are.
2. To look around first, open `examples/full_adder.iclp` with **File > Open**, press **Simulate** and
   switch the inputs. There are [more examples](examples/README.md), up to a whole processor.
3. To draw, click a layer on the left, press **B** and drag a box. The panel on the right tells you if it breaks a rule.

| | Keys |
|---|---|
| Draw | **B** box, **Y** polygon, **W** wire, **L** label, **G** generate a transistor, contacts or a tap |
| Change | **S** select, **M** move, **R** rotate, **H** / **V** mirror, **Del** delete, **E** edit a placed cell, **Shift+E** go back out, **Ctrl+Z** / **Ctrl+Y** undo and redo |
| Look | **F** zoom to fit, **N** light up a net, **T** transistors, **X** see it from the side, **K** black boxes |
| Test | **P** simulate, **C** compare, **D** schematic, **Shift+D** both |
| Program | **Shift+P** RISC-V programs, **F5** run or pause, **F10** one step, **Shift+F10** one step back |

Scroll to zoom, and drag with the middle or right button to pan.

## Contributing

You don't need to know chip design or Rust to help. Trying a lesson and telling us where you got
stuck is one of the most useful things you can do.

- [Good first issues](https://github.com/kieyard/ICLP/labels/good%20first%20issue) are small and explained.
- [`CONTRIBUTING.md`](CONTRIBUTING.md) says how to set up, test and send a change.
- [`docs/crates.md`](docs/crates.md) shows what is where, and [`planning/`](planning/README.md) why.
- Found a security problem? See [`SECURITY.md`](SECURITY.md).

## Licence

| What | Licence |
|---|---|
| The program | [GPL version 2 or later](LICENSE) |
| The lessons, in [`lessons/`](lessons/) | [CC BY-SA 4.0](lessons/LICENSE.md) |
| Packages you download | [GPL version 3](LICENSES/GPL-3.0.txt), because they include libraries under Apache-2.0 ([why](planning/08-decisions.md#adr-017-licence-gpl-20-or-later)) |

What you draw with ICLP is yours. Each package has a `THIRD-PARTY-NOTICES.txt` with the licences of
the libraries and fonts inside it.

## History

ICLP began in 2019 as a Python program, which is kept on the
[`archive/python-original`](https://github.com/kieyard/ICLP/tree/archive/python-original) branch under
its MIT licence. This version is a new start in Rust.
