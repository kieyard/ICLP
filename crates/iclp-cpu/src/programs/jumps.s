# SPDX-License-Identifier: GPL-2.0-or-later
# Jumps, with the way back.
        addi a0, zero, 5
        jal  ra, double
        addi a1, a0, 0
        jal  ra, double
        jal  zero, on
        addi a0, zero, -1
double: add  a0, a0, a0
        jalr zero, 0(ra)
on:     addi t0, zero, 41
        jalr t1, 8(t0)
        addi a0, zero, -2
        addi a0, zero, -3
        addi a2, t1, 0
        beq  zero, zero, end
        addi a0, zero, -4
end:    addi a3, a0, 1
