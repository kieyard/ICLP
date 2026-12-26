* SPDX-License-Identifier: GPL-2.0-or-later
* Q follows D while EN is 1, and keeps what it had while EN is 0. With transmission gates.
.subckt inverter A Y GND VDD
MN1 Y A GND GND nmos
MP1 Y A VDD VDD pmos
.ends
.subckt switches A B S SN Y GND VDD
MN1 A S  Y GND nmos
MP1 A SN Y VDD pmos
MN2 B SN Y GND nmos
MP2 B S  Y VDD pmos
.ends
.subckt d_latch D EN Q GND VDD
X1 EN ENB GND VDD inverter
X2 D Q EN ENB X GND VDD switches
X3 X N GND VDD inverter
X4 N Q GND VDD inverter
.ends
