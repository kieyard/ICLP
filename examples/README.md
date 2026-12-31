# Example designs

Open any of these in the app with **File → Open**. All but three use the `iclp-edu`
teaching process. They go from a single transistor to an 8-bit adder, a counter and a program counter, in this order:

| File | What it is | Transistors | Inputs → outputs |
|------|------------|------------:|------------------|
| [`nmos.iclp`](nmos.iclp) | One NMOS transistor with its source, gate and drain contacts | 1 | S (source), G (gate), D (drain) |
| [`pmos.iclp`](pmos.iclp) | One PMOS transistor, the same shape but in an n-well | 1 | S (source), G (gate), D (drain) |
| [`inverter.iclp`](inverter.iclp) | NOT gate: one PMOS above one NMOS, sharing a gate | 2 | A → Y |
| [`nand2.iclp`](nand2.iclp) | NAND gate: NMOS in series, PMOS in parallel | 4 | A, B → Y |
| [`nor2.iclp`](nor2.iclp) | NOR gate: NMOS in parallel, PMOS in series | 4 | A, B → Y |
| [`and2.iclp`](and2.iclp) | AND gate: a `nand2` cell followed by an `inverter` cell | 6 | A, B → Y |
| [`or2.iclp`](or2.iclp) | OR gate: a `nor2` cell followed by an `inverter` cell | 6 | A, B → Y |
| [`xor2.iclp`](xor2.iclp) | XOR gate: a NOR feeding a second gate that decides the output, with metal2 wires joining the two halves' inputs | 10 | A, B → Y |
| [`full_adder.iclp`](full_adder.iclp) | Adds two bits and a carry: 2 XORs and 3 NANDs | 32 | A, B, CIN (carry in) → S (sum), COUT (carry out) |
| [`adder2.iclp`](adder2.iclp) | Adds two 2-bit numbers and a carry: two full adders with the carry chained | 64 | A0, B0, A1, B1, CIN → S0, S1, COUT |
| [`adder8.iclp`](adder8.iclp) | Adds two 8-bit numbers and a carry: eight `full_adder` cells. Press **K** to see them as black boxes | 256 | A0–A7, B0–B7, CIN → S0–S7, COUT |
| [`counter4.iclp`](counter4.iclp) | A 4-bit counter, all of `nand2` cells: it goes up by one every time the clock rises. Press **Simulate**, set RST to 1, press **Tick**, set RST back to 0, and tick on | 256 | CLK, RST (back to 0) → Q0–Q3 |
| [`sky130_pc32.iclp`](sky130_pc32.iclp) | The program counter of a 32-bit CPU, for `sky130`: it adds 4 every time the clock rises. Its schematic is one symbol that stands for 32 cells | 2176 | CLK, RST → PC0–PC31 |
| [`riscv32.iclp`](riscv32.iclp) | A whole RISC-V processor (RV32I) as a schematic, without a layout. Press **Shift+P** and then **Test My CPU** to run a program on it, or **Debug My CPU** to see its wires light up in every clock cycle | 32,320 | CLK, RST |
| [`sky130_inverter.iclp`](sky130_inverter.iclp) | The NOT gate again, drawn for SkyWater's real `sky130` process | 2 | A → Y |
| [`gf180mcu_inverter.iclp`](gf180mcu_inverter.iclp) | And once more, for GlobalFoundries' real `gf180mcu` process, with 3.3 V transistors | 2 | A → Y |

Each name is a label on the layout, on the wire it belongs to. In every gate, the metal1 rail along the top is VDD (logic 1) and the one along
the bottom is GND (logic 0). All the gates are the same height, so they can be placed side
by side and their rails join up.

The adders use a cell called `xor2_core`. It is the XOR without the metal2 wires that
join its inputs, because the adder's own wiring does that job.

The simple teaching process has no well or substrate taps yet, so these cells have none
either; a real chip needs them. The `sky130` inverter does have them: they are the strips of
`tap` under its rails. In the `gf180mcu` one they are strips of `comp`, the layer that its
transistors are on as well.

The inverter, the NAND gate, the AND gate, the full adder and the program counter have a
schematic as well. The last three are made of symbols for other cells. Press **D** to switch between the schematic and the
layout, or **Shift+D** to see both: click a wire in one and it lights up in the other.
**Compare** checks that they are the same circuit.

In the program counter, thick lines stand for 32 wires. `C[31:1],GND` is a name for the wires
C31 to C1 and then GND, so that each bit gets its carry from the one before.

The processor has two memories, `instruction_memory` and `data_memory`. ICLP plays them, so there
is nothing inside. They are under **Memories for a CPU** beside every schematic, for a processor of
your own. It also needs a register file with the pins RA, RB, RD, D, WE and CLK, as in lesson E12.5, and
the inputs CLK and RST.
[`verilog/riscv32.v`](verilog/riscv32.v) is much the same processor as text.

[`netlists/`](netlists) has the circuit of each gate and adder as a SPICE netlist, written by
hand. ICLP's **Compare** button checks a layout against them.

[`python/`](python) has scripts that use [`iclp` from Python](../crates/iclp-python/README.md):

| File | What it does |
|------|--------------|
| [`inverter.py`](python/inverter.py) | Draws a NOT gate, checks it in every way and saves it |
| [`counter.py`](python/counter.py) | Builds [`counter4.iclp`](counter4.iclp) out of NAND gates, and draws all of its wires |
| [`own_check.py`](python/own_check.py) | Two checks that a design rule can't do |
| [`mark_lonely_contacts.py`](python/mark_lonely_contacts.py) | For **Script > Run Script** in the app: marks contacts that have no other close by |
| [`generators/`](python/generators) | Cells from a few numbers: a ring oscillator with any number of stages, and a guard ring of any size |
| [`report.py`](python/report.py) | The size of each design, and whether it keeps the rules |

[`programs/`](programs) has RISC-V programs. They are also under **Examples** on the app's program
screen (**Shift+P**), and `iclp-cli run` runs them:

| File | What it does |
|------|--------------|
| [`sum.s`](programs/sum.s) | Adds up 1 to 10 |
| [`hello.s`](programs/hello.s) | Prints a text that is in memory |
| [`multiply.s`](programs/multiply.s) | Multiplies with shifts and adds, as RV32I has no instruction for it |
| [`fibonacci.s`](programs/fibonacci.s) | Prints the first 20 Fibonacci numbers |
| [`sort.s`](programs/sort.s) | Sorts a list in memory |
