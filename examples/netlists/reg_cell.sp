* SPDX-License-Identifier: GPL-2.0-or-later
.subckt inverter A Y GND VDD
MN1 Y A GND GND nmos
MP1 Y A VDD VDD pmos
.ends
* A bit of a register: a ring with two doors, and an inverter and a switch for each way out.
.subckt reg_cell DL DLB WL R1 R1N R2 R2N A B GND VDD
X1 QB Q GND VDD inverter
X2 Q QB GND VDD inverter
MN1 Q  WL DL  GND nmos
MN2 QB WL DLB GND nmos
X3 QB M GND VDD inverter
MN3 A R1  M GND nmos
MP3 A R1N M VDD pmos
X4 QB N GND VDD inverter
MN4 B R2  N GND nmos
MP4 B R2N N VDD pmos
.ends
