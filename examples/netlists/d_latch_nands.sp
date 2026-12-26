* SPDX-License-Identifier: GPL-2.0-or-later
* Q follows D while EN is 1, and keeps what it had while EN is 0. Of NANDs.
.subckt nand2 A B Y GND VDD
MN1 Y   A mid GND nmos
MN2 mid B GND GND nmos
MP1 Y   A VDD VDD pmos
MP2 Y   B VDD VDD pmos
.ends
.subckt sr_latch SN RN Q QN GND VDD
X1 SN QN Q  GND VDD nand2
X2 RN Q  QN GND VDD nand2
.ends
.subckt d_latch_nands D EN Q QN GND VDD
X1 D  EN SN GND VDD nand2
X2 EN SN RN GND VDD nand2
X3 SN RN Q QN GND VDD sr_latch
.ends
