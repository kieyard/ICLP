* SPDX-License-Identifier: GPL-2.0-or-later
* A bit of a register: at a tick, D goes in if EN is 1. RST makes it 0.
.subckt inverter A Y GND VDD
MN1 Y A GND GND nmos
MP1 Y A VDD VDD pmos
.ends
.subckt nand2 A B Y GND VDD
MN1 Y   A mid GND nmos
MN2 mid B GND GND nmos
MP1 Y   A VDD VDD pmos
MP2 Y   B VDD VDD pmos
.ends
.subckt and2 A B Y GND VDD
X1 A B N GND VDD nand2
X2 N Y GND VDD inverter
.ends
.subckt mux2 SEL A B Y GND VDD
X1 SEL SELB GND VDD inverter
X2 SELB A P GND VDD nand2
X3 B SEL R GND VDD nand2
X4 P R Y GND VDD nand2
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
.subckt reg_bit D EN RST CLK Q GND VDD
X1 EN Q D N GND VDD mux2
X2 RST RUN GND VDD inverter
X3 RUN N NEXT GND VDD and2
X4 NEXT CLK Q GND VDD dff
.ends
