# SPDX-License-Identifier: GPL-2.0-or-later
# Adds up the numbers from 1 to 10. The sum ends up in a0.

        li   a0, 0          # the sum so far
        li   t0, 1          # the number to add
        li   t1, 10         # the last one

loop:   add  a0, a0, t0
        addi t0, t0, 1
        ble  t0, t1, loop   # go on until t0 is more than 10
