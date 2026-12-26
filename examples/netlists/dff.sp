* SPDX-License-Identifier: GPL-2.0-or-later
* Q takes on D when CLK rises: two latches that take turns.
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
.subckt dff D CLK Q GND VDD
X1 CLK CLKB GND VDD inverter
X2 D CLKB M GND VDD d_latch
X3 M CLK  Q GND VDD d_latch
.ends
