# SPDX-License-Identifier: GPL-2.0-or-later
# The greatest common divisor of 1071 and 462, the way Euclid found it: take
# the smaller number away from the larger one, again and again, and the two
# numbers meet at the answer. RV32I has no division, so this is how it is done.

        li   a0, 1071       # the first number
        li   a1, 462        # the second number
again:  beq  a0, a1, done   # two equal numbers are the answer
        blt  a0, a1, less   # a0 is the smaller one, so take it from a1
        sub  a0, a0, a1     # a0 is the larger one, so take a1 from it
        j    again
less:   sub  a1, a1, a0
        j    again
done:   li   a7, 1          # 1 prints the number in a0
        ecall
        li   a7, 10         # 10 ends the program
        ecall