# SPDX-License-Identifier: GPL-2.0-or-later
# Loads and stores, from 0x4000 on.
        addi s0, zero, 1
        slli s0, s0, 14
        addi t0, zero, -1234
        addi t1, zero, 0x5A
        sw   t0, 0(s0)
        sw   t1, 4(s0)
        lw   a0, 0(s0)
        lw   a1, 4(s0)
        sb   t1, 1(s0)
        lw   a2, 0(s0)
        sh   t0, 6(s0)
        lh   a3, 6(s0)
        lhu  a4, 6(s0)
        lb   a5, 0(s0)
        lbu  a6, 0(s0)
        sw   a4, 40(s0)
        addi s1, s0, 100
        lw   a7, -60(s1)
        sw   s1, -4(s1)
        lw   s2, 96(s0)
        add  s3, s2, a7
        sub  s4, s3, a0
