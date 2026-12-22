# Example designs

Open any of these in the app with **File → Open**. They all use the `iclp-edu`
teaching process and go from a single transistor to a small adder, in this order:

| File | What it is | Transistors | Inputs → outputs (position in µm) |
|------|------------|------------:|-----------------------------------|
| [`nmos.iclp`](nmos.iclp) | One NMOS transistor with its source, gate and drain contacts | 1 | source (0.7, 1.0), gate (1.1, 1.8), drain (1.5, 1.0) |
| [`pmos.iclp`](pmos.iclp) | One PMOS transistor, the same shape but in an n-well | 1 | source (0.7, 1.0), gate (1.1, 1.8), drain (1.5, 1.0) |
| [`inverter.iclp`](inverter.iclp) | NOT gate: one PMOS above one NMOS, sharing a gate | 2 | A (0.4, 1.8) → Y (1.5, 3.0) |
| [`nand2.iclp`](nand2.iclp) | NAND gate: NMOS in series, PMOS in parallel | 4 | A (0.4, 1.8), B (2.6, 1.8) → Y (1.5, 1.8) |
| [`nor2.iclp`](nor2.iclp) | NOR gate: NMOS in parallel, PMOS in series | 4 | A (0.4, 1.8), B (2.6, 1.8) → Y (1.5, 1.8) |
| [`and2.iclp`](and2.iclp) | AND gate: a `nand2` cell followed by an `inverter` cell | 6 | A (0.4, 1.8), B (2.6, 1.8) → Y (4.5, 3.0) |
| [`or2.iclp`](or2.iclp) | OR gate: a `nor2` cell followed by an `inverter` cell | 6 | A (0.4, 1.8), B (2.6, 1.8) → Y (4.5, 3.0) |
| [`xor2.iclp`](xor2.iclp) | XOR gate: a NOR feeding a second gate that decides the output, with metal2 wires joining the two halves' inputs | 10 | A (0.4, 1.8), B (2.6, 1.8) → Y (3.7, 3.2) |
| [`full_adder.iclp`](full_adder.iclp) | Adds two bits and a carry: 2 XORs and 3 NANDs | 32 | pads at the bottom, left to right: A, B, S (sum), C (carry in), carry out |
| [`adder2.iclp`](adder2.iclp) | Adds two 2-bit numbers and a carry: two full adders with the carry chained | 64 | pads at the bottom, left to right: A0, B0, S0, C0 (carry in), A1, B1, S1, C2 (carry out) |

In every gate, the metal1 rail along the top is VDD (logic 1) and the one along
the bottom is GND (logic 0). All the gates are the same height, so they can be placed side
by side and their rails join up.

The adders use a cell called `xor2_core`. It is the XOR without the metal2 wires that
join its inputs, because the adder's own wiring does that job.

The simple teaching process has no well or substrate taps yet, so these cells have none
either; a real chip needs them. ICLP can't show pin names yet, which is why the
positions are listed here.
