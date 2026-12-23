* SPDX-License-Identifier: GPL-2.0-or-later
* NAND: 0 only if both inputs are 1.
.subckt nand2 A B Y GND VDD
MN1 Y   A mid GND nmos
MN2 mid B GND GND nmos
MP1 Y   A VDD VDD pmos
MP2 Y   B VDD VDD pmos
.ends
