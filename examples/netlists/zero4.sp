* SPDX-License-Identifier: GPL-2.0-or-later
* Y is 1 if all four bits are 0.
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
