* SPDX-License-Identifier: GPL-2.0-or-later
* Two NANDs that remember a bit. SN = 0 sets it, and RN = 0 resets it.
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
