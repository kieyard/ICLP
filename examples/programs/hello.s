# SPDX-License-Identifier: GPL-2.0-or-later
# Prints a text. The system does the printing: a7 says what it should do,
# and a0 what to do it with.

        .data
text:   .string "Hello from RISC-V!\n"

        .text
        la   a0, text
        li   a7, 4          # 4 prints a text
        ecall
