* SPDX-License-Identifier: GPL-2.0-or-later
* Adds two numbers of two bits. The carry goes from one full adder to the next.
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
.subckt and2 A B Y GND VDD
MN1 N   A mid GND nmos
MN2 mid B GND GND nmos
MP1 N   A VDD VDD pmos
MP2 N   B VDD VDD pmos
MN3 Y   N GND GND nmos
MP3 Y   N VDD VDD pmos
.ends
.subckt half_adder A B S C GND VDD
X1 A B S GND VDD xor2
X2 A B C GND VDD and2
.ends
.subckt or2 A B Y GND VDD
MN1 N   A GND GND nmos
MN2 N   B GND GND nmos
MP1 N   A mid VDD pmos
MP2 mid B VDD VDD pmos
MN3 Y   N GND GND nmos
MP3 Y   N VDD VDD pmos
.ends
.subckt full_adder_ha A B CIN S COUT GND VDD
X1 A  B   P C1 GND VDD half_adder
X2 P  CIN S C2 GND VDD half_adder
X3 C1 C2  COUT GND VDD or2
.ends
.subckt adder2_ha A1 A0 B1 B0 CIN COUT S1 S0 GND VDD
X0 A0 B0 CIN S0 C1   GND VDD full_adder_ha
X1 A1 B1 C1  S1 COUT GND VDD full_adder_ha
.ends
