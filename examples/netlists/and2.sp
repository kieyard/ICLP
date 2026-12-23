* SPDX-License-Identifier: GPL-2.0-or-later
* AND: a NAND and an inverter.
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
