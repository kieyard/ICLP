* SPDX-License-Identifier: GPL-2.0-or-later
* Is A less than B? A and B are the top bits of the two numbers, and S that of A - B.
* U is 1 for unsigned numbers, and 0 for signed ones.
.subckt nor2 A B Y GND VDD
MN1 Y   A GND GND nmos
MN2 Y   B GND GND nmos
MP1 Y   A mid VDD pmos
MP2 mid B VDD VDD pmos
.ends
.subckt xor2 A B Y GND VDD
Xnor A B N GND VDD nor2
MN1 Y   N GND GND nmos
MN2 Y   A mid GND nmos
MN3 mid B GND GND nmos
MP1 Y   N top VDD pmos
MP2 top A VDD VDD pmos
MP3 top B VDD VDD pmos
.ends
.subckt inverter A Y GND VDD
MN Y A GND GND nmos
MP Y A VDD VDD pmos
.ends
.subckt nand2 A B Y GND VDD
MN1 Y   A mid GND nmos
MN2 mid B GND GND nmos
MP1 Y   A VDD VDD pmos
MP2 Y   B VDD VDD pmos
.ends
.subckt mux2 SEL A B Y GND VDD
X1 SEL SELB GND VDD inverter
X2 SELB A P GND VDD nand2
X3 B SEL R GND VDD nand2
X4 P R Y GND VDD nand2
.ends
.subckt less A B S U LT GND VDD
X1 A B DIFFER GND VDD xor2
X2 U A B TOP GND VDD mux2
X3 DIFFER S TOP LT GND VDD mux2
.ends
