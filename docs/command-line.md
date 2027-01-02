# ICLP from the command line

`iclp-cli` does without a window what the app does with one: convert, check, compare and
simulate designs. It comes with every release, next to the app. The examples below are run
from the folder with the `examples`.

If you build ICLP yourself, write `cargo run --release -p iclp-cli --` where it says `iclp-cli`.
`iclp-cli --help` explains every command. Most take `--json`, for scripts.

It reads and writes GDSII (`.gds`), OASIS (`.oas`), the compact successor to GDSII, and CIF
(`.cif`), a layout format you can read as plain text, and draws pictures (`.svg` or `.png`):

```
iclp-cli convert examples/inverter.iclp inverter.svg
```

To check a design against the rules, with an explanation of every mistake:

```
iclp-cli drc examples/inverter.iclp
```

To list the wires, with their names and anything odd about them:

```
iclp-cli nets examples/xor2.iclp
```

To write the circuit as a SPICE netlist, for circuit simulators:

```
iclp-cli netlist examples/xor2.iclp xor2.sp
iclp-cli netlist examples/xor2.iclp xor2.v      # as structural Verilog
iclp-cli simulate examples/adder8.iclp --steps "A=200,B=55; CIN=1"
```

To check that a layout is the circuit you meant (LVS):

```
iclp-cli lvs examples/nand2.iclp --netlist examples/netlists/nand2.sp
```

Without `--netlist`, it is compared with the schematic of the same cell:

```
iclp-cli lvs examples/nand2.iclp
```

To see a cell's truth table, check it against a formula, or draw how the level reaches the output:

```sh
iclp-cli truth examples/nand2.iclp --expect "Y = not (A and B)"
iclp-cli flow examples/xor2.iclp xor2.svg --set A=1,B=0
```

With `--json`, `truth` writes the table for a script to read: the names of the inputs and
outputs, and the level of every one of them in every row. Inputs are 0 or 1, and an output
that is neither is the letter the table prints, `X` or `Z`. A cell that is tested without a
table, such as an adder, an ALU or a memory, is an error:

```
iclp-cli truth examples/nand2.iclp --json
```

To see how long the outputs take to change, install [ngspice](https://ngspice.sourceforge.io) and run:

```sh
iclp-cli spice examples/inverter.iclp
iclp-cli spice examples/inverter.iclp --sweep A
```

To run a RISC-V program, or see the instructions it turns into:

```sh
iclp-cli run examples/programs/fibonacci.s
iclp-cli asm examples/programs/fibonacci.s
```

To load the instructions into a Verilog simulator with `$readmemh`, give
`asm` a `.hex` output file. It writes one 32-bit word per line, in order,
as eight hexadecimal digits.

```sh
iclp-cli asm examples/programs/fibonacci.s fibonacci.hex
```

If the program has data, `asm` leaves the file untouched. Use
`iclp-cli asm examples/programs/hello.s --json` to get both code and data.

To run a program on the circuit of a processor, a schematic or structural Verilog, and compare every step
with what should happen:

```sh
iclp-cli run examples/programs/sort.s --on examples/riscv32.iclp
```

To estimate how long the slowest signal takes and how fast a clock can be, without ngspice:

```sh
iclp-cli speed examples/counter4.iclp
```

To write rules of your own, choose **Check > My Rules** in the app. It keeps them in a small
file that builds on `iclp-edu`, `sky130` or `gf180mcu`. You can also write one by hand, such as
[`examples/my-tech.toml`](../examples/my-tech.toml), and check a design with it:

```
iclp-cli drc examples/inverter.iclp --tech examples/my-tech.toml
```

Each rule can come with small layouts that should keep it or break it. To try them all:

```
iclp-cli rules examples/my-tech.toml
```

To do any of this in a script, or to write checks that need more than a rule, use
[`iclp` from Python](../crates/iclp-python/README.md). In the app, the **Script** menu has a console,
runs scripts on the open design, and records what you draw as a script. **Place > My Generators**
draws cells from a few numbers, with Python that you write. If you build ICLP
yourself, that also needs `cargo build -p iclp-python`. Without the app:

```python
import iclp

cell = iclp.open("examples/nand2.iclp").top
print(cell.check(), cell.truth_table())
```

## Designs from the original Python ICLP

The `.txt` files of the 2019 version can still be opened:

```
git show archive/python-original:test_files/NOT_GATE.txt > NOT_GATE.txt
iclp-cli convert NOT_GATE.txt not_gate.gds
```
