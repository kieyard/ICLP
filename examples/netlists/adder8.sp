* SPDX-License-Identifier: GPL-2.0-or-later
* Adds two numbers of eight bits: eight full adders in a row.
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
.subckt adder8 A0 A1 A2 A3 A4 A5 A6 A7
+ B0 B1 B2 B3 B4 B5 B6 B7 CIN
+ S0 S1 S2 S3 S4 S5 S6 S7 COUT GND VDD
X1 A0 B0 CIN S0 C1   GND VDD full_adder
X2 A1 B1 C1  S1 C2   GND VDD full_adder
X3 A2 B2 C2  S2 C3   GND VDD full_adder
X4 A3 B3 C3  S3 C4   GND VDD full_adder
X5 A4 B4 C4  S4 C5   GND VDD full_adder
X6 A5 B5 C5  S5 C6   GND VDD full_adder
X7 A6 B6 C6  S6 C7   GND VDD full_adder
X8 A7 B7 C7  S7 COUT GND VDD full_adder
.ends
