* SPDX-License-Identifier: GPL-2.0-or-later
* NOR: 1 only if both inputs are 0.
.subckt nor2 A B Y GND VDD
MN1 Y   A GND GND nmos
MN2 Y   B GND GND nmos
MP1 Y   A mid VDD pmos
MP2 mid B VDD VDD pmos
.ends
