# SPDX-License-Identifier: GPL-2.0-or-later
# Numbers that are too large for the other instructions.
        lui  a0, 0x12345
        addi a0, a0, 0x678
        lui  a1, 0xFFFFF
        auipc a2, 0
        auipc a3, 0x80000
        lui  a4, 1
        addi a4, a4, -1
        auipc a5, 1
        sub  a6, a5, a2
        lui  zero, 5
