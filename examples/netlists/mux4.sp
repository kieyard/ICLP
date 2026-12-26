* SPDX-License-Identifier: GPL-2.0-or-later
* Y is the one of D0 to D3 that S1 and S0 say. With transmission gates.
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
.subckt mux4 S1 S0 D3 D2 D1 D0 Y GND VDD
X1 S0 S0B GND VDD inverter
X2 S1 S1B GND VDD inverter
X3 D1 D0 S0 S0B LO GND VDD switches
X4 D3 D2 S0 S0B HI GND VDD switches
X5 HI LO S1 S1B X GND VDD switches
X6 X N GND VDD inverter
X7 N Y GND VDD inverter
.ends
