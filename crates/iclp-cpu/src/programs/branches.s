# SPDX-License-Identifier: GPL-2.0-or-later
# Every branch, taken and not, forwards and backwards.
        addi t0, zero, 3
        addi t1, zero, -3
        addi a0, zero, 0
        beq  t0, t1, wrong
        bne  t0, t0, wrong
        blt  t0, t1, wrong
        bge  t1, t0, wrong
        bltu t1, t0, wrong
        bgeu t0, t1, wrong
        beq  t0, t0, a
        addi a0, a0, 1
a:      bne  t0, t1, b
        addi a0, a0, 2
b:      blt  t1, t0, c
        addi a0, a0, 4
c:      bge  t0, t1, d
        addi a0, a0, 8
d:      bltu t0, t1, e
        addi a0, a0, 16
e:      bgeu t1, t0, f
        addi a0, a0, 32
f:      bge  t0, t0, loop
        addi a0, a0, 64
loop:   addi a1, a1, 7
        addi t0, t0, -1
        bne  t0, zero, loop
        beq  t0, zero, end
wrong:  addi a0, zero, -1
end:    addi a2, a1, 0
