# SPDX-License-Identifier: GPL-2.0-or-later
# Calculations with two registers.
        addi t0, zero, 1234
        addi t1, zero, -77
        addi t2, zero, 9
        add  a0, t0, t1
        sub  a1, t0, t1
        sub  a2, t1, t0
        sll  a3, t0, t2
        srl  a4, t1, t2
        sra  a5, t1, t2
        slt  a6, t1, t0
        slt  a7, t0, t1
        sltu s0, t1, t0
        sltu s1, t0, t1
        xor  s2, t0, t1
        or   s3, t0, t1
        and  s4, t0, t1
        sub  s5, t0, t0
        add  s6, s2, s3
        sll  s7, t2, t1
        add  zero, t0, t1
        add  s8, zero, a3
        addi s9, s8, 5
