* SPDX-License-Identifier: GPL-2.0-or-later
* Y is the one of D0 to D7 that S2, S1 and S0 say.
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
.subckt nand2 A B Y GND VDD
MN1 Y   A mid GND nmos
MN2 mid B GND GND nmos
MP1 Y   A VDD VDD pmos
MP2 Y   B VDD VDD pmos
.ends
.subckt mux2 SEL A B Y GND VDD
X1 SEL SELB GND VDD inverter
X2 SELB A P GND VDD nand2
X3 B SEL R GND VDD nand2
X4 P R Y GND VDD nand2
.ends
.subckt mux4 S1 S0 D3 D2 D1 D0 Y GND VDD
X1 S0 S0B GND VDD inverter
X2 S1 S1B GND VDD inverter
X3 D1 D0 S0 S0B LO GND VDD switches
X4 D3 D2 S0 S0B HI GND VDD switches
X5 HI LO S1 S1B X GND VDD switches
X6 X N GND VDD inverter
X7 N Y GND VDD inverter
.ends
.subckt mux8 S2 S1 S0 D7 D6 D5 D4 D3 D2 D1 D0 Y GND VDD
X1 S1 S0 D3 D2 D1 D0 LO GND VDD mux4
X2 S1 S0 D7 D6 D5 D4 HI GND VDD mux4
X3 S2 LO HI Y GND VDD mux2
.ends
