* SPDX-License-Identifier: GPL-2.0-or-later
* Adds two numbers of two bits: two full adders in a row.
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
.subckt nand2 A B Y GND VDD
MN1 Y   A mid GND nmos
MN2 mid B GND GND nmos
MP1 Y   A VDD VDD pmos
MP2 Y   B VDD VDD pmos
.ends
.subckt full_adder A B CIN S COUT GND VDD
X1 A  B   P  GND VDD xor2
X2 P  CIN S  GND VDD xor2
X3 A  B   N1 GND VDD nand2
X4 P  CIN N2 GND VDD nand2
X5 N1 N2 COUT GND VDD nand2
.ends
.subckt adder2 A0 A1 B0 B1 CIN S0 S1 COUT GND VDD
X1 A0 B0 CIN S0 C1   GND VDD full_adder
X2 A1 B1 C1  S1 COUT GND VDD full_adder
.ends
