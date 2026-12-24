* SPDX-License-Identifier: GPL-2.0-or-later
* Inverter: Y is the opposite of A. Its transistors must have these sizes.
.subckt inverter_sized A Y GND VDD
MN Y A GND GND nmos W=0.6u L=0.2u
MP Y A VDD VDD pmos W=0.8u L=0.2u
.ends
