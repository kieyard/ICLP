# Changes

## 0.1.1

- **Linux:** the package of 0.1.0 only started on the very newest systems. This one works on systems
  from 2024 or later.
- **macOS:** there is now a package for Macs with an Intel processor.

Nothing in the app itself has changed.

New here? [0.1.0](https://github.com/kieyard/ICLP/releases/tag/v0.1.0) says what ICLP can do.

### Which file do I need?

| System | File |
|---|---|
| Windows 10 or 11 | `…x86_64-pc-windows-msvc.zip` |
| Mac with Apple silicon (M1 or later) | `…aarch64-apple-darwin.tar.gz` |
| Mac with an Intel processor | `…x86_64-apple-darwin.tar.gz` |
| Linux from 2024 or later (glibc 2.39), such as Ubuntu 24.04 or Debian 13 | `…x86_64-unknown-linux-gnu.tar.gz` |

Unpack it and start `iclp`. The packages aren't signed: on Windows choose **More info** and **Run
anyway**; on macOS choose **Open Anyway** in **System Settings > Privacy & Security**. Then press
**Academy**.

## 0.1.0

The first public release of the new ICLP, written from scratch in Rust.

**It is early.** It is good for learning and for small designs. Don't rely on it alone to check a chip
that will be made.

- **Academy:** 127 lessons in the real editor, from "what is a chip?" to a processor that runs every
  instruction of RV32I, as a schematic.
- **Drawing:** boxes, polygons, wires, labels, cells inside cells, arrays, generators for
  transistors and contacts, and a library of your own cells.
- **Design rules:** checked while you draw, with an explanation of every problem. You can write your
  own rules.
- **Circuits:** nets, transistors, schematics, and comparing the two (LVS).
- **Simulation:** levels on the layout, truth tables, waveforms, speed, and real voltages if ngspice is
  installed.
- **RISC-V:** an assembler, a simulator, and a debugger that takes your own processor through a
  program.
- **Processes:** a simple one for teaching, SkyWater SKY130 and GlobalFoundries GF180MCU.
- **Files:** GDSII, OASIS, CIF, SPICE, structural Verilog, SVG and PNG.
- **Scripts:** a Python package and console, and a command-line tool.
