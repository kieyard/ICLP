* SPDX-License-Identifier: GPL-2.0-or-later
* Two inverters hold a bit, and two NMOS join them to the bit lines while WL is 1.
.subckt inverter A Y GND VDD
MN1 Y A GND GND nmos
MP1 Y A VDD VDD pmos
.ends
.subckt sram_bit BL BLB WL Q QB GND VDD
X1 QB Q GND VDD inverter
X2 Q QB GND VDD inverter
MN1 Q WL BL GND nmos
MN2 QB WL BLB GND nmos
.ends
