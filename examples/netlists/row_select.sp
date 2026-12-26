* SPDX-License-Identifier: GPL-2.0-or-later
* Opens a row of a memory: an AND of its address and the clock.
.subckt nand2 A B Y GND VDD
MN1 M A GND GND nmos
MN2 Y B M   GND nmos
MP1 Y A VDD VDD pmos
MP2 Y B VDD VDD pmos
.ends
.subckt nor2 A B Y GND VDD
MN1 Y A GND GND nmos
MN2 Y B GND GND nmos
MP1 M A VDD VDD pmos
MP2 Y B M   VDD pmos
.ends
.subckt row_select A2 A1 A0 CLK WL GND VDD
X1 A2 A1 M GND VDD nand2
X2 A0 CLK N GND VDD nand2
X3 M N WL GND VDD nor2
.ends
