* SPDX-License-Identifier: GPL-2.0-or-later
* Turns 1 into 0 and 0 into 1.
.subckt inverter A Y GND VDD
MN Y A GND GND nmos
MP Y A VDD VDD pmos
.ends
