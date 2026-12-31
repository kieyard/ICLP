# SPDX-License-Identifier: GPL-2.0-or-later
# Calculations with a number in the instruction.
        addi t0, zero, 5
        addi t1, zero, -1
        addi t2, t0, 37
        addi t3, t2, -100
        xori a0, t2, 0x55
        ori  a1, t0, -2048
        andi a2, t3, 0x7F
        slti a3, t3, 0
        slti a4, t0, -3
        sltiu a5, t0, -3
        sltiu a6, t1, 5
        slli s0, t1, 31
        srli s1, s0, 30
        srai s2, s0, 30
        slli s3, t2, 11
        srai s4, t3, 2
        srli s5, t3, 28
        addi zero, t0, 9
        addi s6, zero, 1024
        addi s7, s6, 1024
        xori s8, s0, -1
        andi s9, t1, -1
