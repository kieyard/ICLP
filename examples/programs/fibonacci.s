# SPDX-License-Identifier: GPL-2.0-or-later
# Prints the first 20 Fibonacci numbers. Each one is the sum of the two before.

        li   s0, 0          # this number
        li   s1, 1          # the next one
        li   s2, 20         # how many are left

loop:   mv   a0, s0
        li   a7, 1          # 1 prints the number in a0
        ecall
        li   a0, ' '
        li   a7, 11         # 11 prints a character
        ecall

        add  t0, s0, s1
        mv   s0, s1
        mv   s1, t0
        addi s2, s2, -1
        bnez s2, loop
