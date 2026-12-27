# SPDX-License-Identifier: GPL-2.0-or-later
# Multiplies a0 and a1. RV32I has no instruction for that, so this does it the
# way you do it on paper, but in binary: shift and add.

        li   a0, 123
        li   a1, 45
        call multiply
        li   a7, 1          # 1 prints the number in a0
        ecall
        li   a7, 10         # 10 ends the program
        ecall

multiply:
        li   t0, 0          # the result so far
again:  andi t1, a1, 1      # is the lowest bit of a1 a 1?
        beqz t1, skip
        add  t0, t0, a0     # then add a0
skip:   slli a0, a0, 1      # twice as much for the next bit
        srli a1, a1, 1
        bnez a1, again
        mv   a0, t0
        ret
