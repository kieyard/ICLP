* SPDX-License-Identifier: GPL-2.0-or-later
* Y is 1 if all 32 bits are 0. A tree, five gates deep.
.subckt nor2 A B Y GND VDD
MN1 Y   A GND GND nmos
MN2 Y   B GND GND nmos
MP1 Y   A mid VDD pmos
MP2 mid B VDD VDD pmos
.ends
.subckt nand2 A B Y GND VDD
MN1 Y   A mid GND nmos
MN2 mid B GND GND nmos
MP1 Y   A VDD VDD pmos
MP2 Y   B VDD VDD pmos
.ends
.subckt inverter A Y GND VDD
MN Y A GND GND nmos
MP Y A VDD VDD pmos
.ends
.subckt and2 A B Y GND VDD
X1 A B N GND VDD nand2
X2 N Y GND VDD inverter
.ends
.subckt zero4 D3 D2 D1 D0 Y GND VDD
X1 D0 D1 LO GND VDD nor2
X2 D2 D3 HI GND VDD nor2
X3 LO HI Y GND VDD and2
.ends
.subckt zero32 D31 D30 D29 D28 D27 D26 D25 D24
+ D23 D22 D21 D20 D19 D18 D17 D16
+ D15 D14 D13 D12 D11 D10 D9 D8
+ D7 D6 D5 D4 D3 D2 D1 D0 Y GND VDD
X1 D3 D2 D1 D0 Z0 GND VDD zero4
X2 D7 D6 D5 D4 Z1 GND VDD zero4
X3 D11 D10 D9 D8 Z2 GND VDD zero4
X4 D15 D14 D13 D12 Z3 GND VDD zero4
X5 D19 D18 D17 D16 Z4 GND VDD zero4
X6 D23 D22 D21 D20 Z5 GND VDD zero4
X7 D27 D26 D25 D24 Z6 GND VDD zero4
X8 D31 D30 D29 D28 Z7 GND VDD zero4
X9 Z0 Z4 P0 GND VDD and2
X10 Z1 Z5 P1 GND VDD and2
X11 Z2 Z6 P2 GND VDD and2
X12 Z3 Z7 P3 GND VDD and2
X13 P0 P2 Q0 GND VDD and2
X14 P1 P3 Q1 GND VDD and2
X15 Q0 Q1 Y GND VDD and2
.ends
