* SPDX-License-Identifier: GPL-2.0-or-later
* OR: a NOR and an inverter.
.subckt nor2 A B Y GND VDD
MN1 Y   A GND GND nmos
MN2 Y   B GND GND nmos
MP1 Y   A mid VDD pmos
MP2 mid B VDD VDD pmos
.ends
.subckt inverter A Y GND VDD
MN Y A GND GND nmos
MP Y A VDD VDD pmos
.ends
.subckt or2 A B Y GND VDD
X1 A B N GND VDD nor2
X2 N Y GND VDD inverter
.ends
