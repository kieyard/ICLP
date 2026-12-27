# SPDX-License-Identifier: GPL-2.0-or-later
# Sorts numbers in memory with bubble sort: it goes through the list again and
# again, and swaps neighbours that are the wrong way round.

        .data
list:   .word 42, 7, -3, 19, 0, 88, 5, 23
        .equ COUNT, 8

        .text
        li   s0, COUNT-1    # how many pairs to look at
pass:   la   t0, list
        mv   t1, s0
pair:   lw   t2, 0(t0)
        lw   t3, 4(t0)
        ble  t2, t3, fine
        sw   t3, 0(t0)      # swap them
        sw   t2, 4(t0)
fine:   addi t0, t0, 4
        addi t1, t1, -1
        bnez t1, pair
        addi s0, s0, -1     # the largest one is at the end now
        bnez s0, pass

        la   s1, list       # print them all
        li   s2, COUNT
print:  lw   a0, 0(s1)
        li   a7, 1
        ecall
        li   a0, ' '
        li   a7, 11
        ecall
        addi s1, s1, 4
        addi s2, s2, -1
        bnez s2, print
