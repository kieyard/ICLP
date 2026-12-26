* SPDX-License-Identifier: GPL-2.0-or-later
* Traffic lights that wait at red for a car. S1 and S0 are the state.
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
.subckt or2 A B Y GND VDD
X1 A B N GND VDD nor2
X2 N Y GND VDD inverter
.ends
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
.subckt traffic_lights CAR RST CLK S0 S1 RED AMBER GREEN GND VDD
X1 S1 RST RUN GND VDD nor2
X2 S0 CAR GO GND VDD or2
X3 GO RUN NEXT GND VDD and2
X4 NEXT CLK S0 GND VDD dff
X5 S0 CLK S1 GND VDD dff
X6 S1 RED GND VDD inverter
X7 S1 S0 AMBER GND VDD xor2
X8 S1 S0 GREEN GND VDD and2
.ends
