* SPDX-License-Identifier: GPL-2.0-or-later
* XOR: 1 if one input is 1, but not both. The NOR takes care of 0 0.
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
