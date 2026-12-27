#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-2.0-or-later
"""Compare ICLP's RISC-V assembler and simulator with GNU as and QEMU.

Random programs are assembled by both, and every bit has to be the same. Then
both run them, and every register and all of the data has to be the same at the
end. The random seed is fixed, so a failure can be repeated.

Usage:
    apt install binutils-riscv64-unknown-elf qemu-user
    python scripts/check_riscv_with_gnu.py path/to/iclp-cli [programs] [seed]
"""

import json
import os
import random
import struct
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor

GNU = "riscv64-unknown-elf-"
NAMES = (
    "zero ra sp gp tp t0 t1 t2 s0 s1 a0 a1 a2 a3 a4 a5 a6 a7 "
    "s2 s3 s4 s5 s6 s7 s8 s9 s10 s11 t3 t4 t5 t6"
).split()
# s11 holds the address of the data, so random instructions leave it alone. The
# stack and thread pointers belong to QEMU.
FREE = [n for n in NAMES if n not in ("s11", "sp", "gp", "tp")]
THREE = "add sub sll slt sltu xor srl sra or and sgt sgtu".split()
SMALL = "addi slti sltiu xori ori andi".split()
SHIFT = "slli srli srai".split()
TWO = "mv not neg seqz snez sltz sgtz zext.b".split()
BRANCH = "beq bne blt bge bltu bgeu bgt ble bgtu bleu".split()
ZERO = "beqz bnez blez bgez bltz bgtz".split()
SIZE = {"lb": 1, "lbu": 1, "sb": 1, "lh": 2, "lhu": 2, "sh": 2, "lw": 4, "sw": 4}
EDGES = [0, 1, -1, 2047, -2048, 2048, -2049, 0x7FFFFFFF, -0x80000000, 0xFFFFFFFF, 0x7FF, 0x800]
EDGES += [0xFFFFF800, 0x12345000, 0xFFFFF000, 0x7FFFF800]


def program(rng, length):
    """A random program. Branches only go forwards, so it always ends.

    No register keeps an address, as QEMU can't have the program at 0.
    """
    out = ["        la s11, block"]
    for r in FREE[1:]:
        n = rng.choice(EDGES) if rng.random() < 0.4 else rng.randint(-(1 << 31), (1 << 31) - 1)
        out.append(f"        li {r}, {hex(n) if n >= 0 and rng.random() < 0.5 else n}")
    reg = lambda: rng.choice(FREE)
    # GNU's `li zero` can have a second instruction that does nothing.
    other = lambda: rng.choice([r for r in FREE if r not in ("zero", "t1")])
    for i in range(length):
        ahead = f"l{rng.randint(i + 1, min(length, i + 12))}"
        kind = rng.randrange(11)
        if kind < 3:
            line = f"{rng.choice(THREE)} {reg()}, {reg()}, {reg()}"
        elif kind == 3:
            line = f"{rng.choice(SMALL)} {reg()}, {reg()}, {rng.randint(-2048, 2047)}"
        elif kind == 4:
            line = f"{rng.choice(SHIFT)} {reg()}, {reg()}, {rng.randint(0, 31)}"
        elif kind == 5:
            line = f"{rng.choice(TWO)} {reg()}, {reg()}"
        elif kind == 6:
            line = f"{rng.choice(BRANCH)} {reg()}, {reg()}, {ahead}"
        elif kind == 7:
            line = f"{rng.choice(ZERO)} {reg()}, {ahead}"
        elif kind == 8:
            op = rng.choice(list(SIZE))
            at = rng.randrange(-256, 256, SIZE[op])
            line = f"{op} {reg()}, {at}(s11)"
        elif kind == 9:
            line = f"lui {reg()}, {hex(rng.randrange(1 << 20))}"
        else:
            line = rng.choice(
                [f"j {ahead}", "nop", "fence", f"beq {reg()}, zero, {ahead}", f"lw t0, word{rng.randrange(4)}"]
                + [f"sw {other()}, word{rng.randrange(4)}, t1; li t1, 7", f"li {other()}, {rng.choice(EDGES)}"]
            )
        out.append(f"l{i}:     {line}")
    out.append(f"l{length}:")
    data = ["        .data", "        .word " + ", ".join(str(rng.getrandbits(32)) for _ in range(64))]
    data.append("block:  .word " + ", ".join(str(rng.getrandbits(32)) for _ in range(64)))
    for i in range(4):
        data.append(f"word{i}:  .half {rng.randint(-32768, 65535)}, {ord('A') + i}")
    data += [f'        .byte {rng.randint(-128, 255)}, \'x\'', '        .string "a\\n\\"b\\", # c"']
    return out, data


def everything():
    """One of each, with the ways to write them that random programs don't have."""
    return """
start:  jal start
        jal zero, start
        jalr a0
        jalr a0, 8(a1)
        jalr zero, -4(ra)
        jr a5
        ret
        ecall
        ebreak
        auipc a0, 0xfffff
        lui a1, 0
        lw a0, (a1)
        lw a0, %lo(there)(a1)
        lui a2, %hi(there)
        addi x31, x30, 'A'
        addi a0, a0, SIZE*4+1
        addi a0, a0, -SIZE
1:      beqz a0, 1b
        bnez a0, 1f
        j 1b
1:      j .+8
        j .-4
        li a0, 0b1010
        li a0, 0x12345000; li a1, 0x12345fff
        .word 0x00500093, 0
        /* a comment
           over two lines */
        la fp, there    # and another
        .data
        .equ SIZE, 12
        .word 1, start, there
there:  .word there+4
        .space 3
        .byte 7
""".replace("        .equ SIZE, 12\n", "").replace("start:  jal", "        .equ SIZE, 12\nstart:  jal")


def run(*args, **more):
    done = subprocess.run(args, capture_output=True, **more)
    if done.returncode:
        raise RuntimeError(f"{args}: {done.stderr.decode()}{done.stdout.decode()}")
    return done.stdout


def gnu(folder, name, text, places):
    """Assembles and links with GNU's tools."""
    source, made, linked = (os.path.join(folder, name + end) for end in (".s", ".o", ".elf"))
    with open(source, "w") as f:
        f.write(text)
    run(GNU + "as", "-march=rv32i", "-mabi=ilp32", "-mno-relax", "-o", made, source)
    run(GNU + "ld", "-melf32lriscv", "--no-relax", "-e", places[0].split("=")[1], *places, "-o", linked, made)
    return linked


def compare_bits(cli, folder, name, text):
    linked = gnu(folder, name, text, ["-Ttext=0", "-Tdata=0x2000"])
    ours = json.loads(run(cli, "asm", os.path.join(folder, name + ".s"), "--json"))
    for section, got in [
        (".text", struct.pack(f"<{len(ours['code'])}I", *ours["code"])),
        (".data", bytes(ours["data"])),
    ]:
        out = os.path.join(folder, name + section)
        run(GNU + "objcopy", "-O", "binary", "-j", section, linked, out)
        with open(out, "rb") as f:
            want = f.read()
        # GNU fills up the end of a section.
        if got != want[: len(got)] or any(want[len(got) :]) or len(want) - len(got) > 3:
            at = next((i for i, (a, b) in enumerate(zip(got, want)) if a != b), len(got))
            raise RuntimeError(f"{section} differs at {at:#x}")


def compare_run(cli, folder, name, lines, data):
    """Runs a program with both, and has it write everything it knows at its end."""
    body = "\n".join(lines) + "\n"
    end = "        sw t0, 128(s11)\n        la t0, dump\n"
    end += "".join(f"        sw {r}, {4 * i}(t0)\n" for i, r in enumerate(FREE) if r not in ("zero", "t0"))
    linux = "        li a0, 1\n        la a1, first\n        li a2, 1024\n        li a7, 64\n        ecall\n"
    linux += "        li a0, 0\n        li a7, 93\n        ecall\n"
    data = "\n".join(["        .data", "first:", *data[1:], "        .align 2", "dump:   .space 1024"]) + "\n"
    linked = gnu(folder, name + "q", body + end + linux + data, ["-Ttext=0x10000", "-Tdata=0x20000"])
    want = run("qemu-riscv32", linked)
    # The same bytes, printed as numbers.
    ours = "        la s0, first\n        li s1, 256\nout:    lw a0, 0(s0)\n        li a7, 34\n        ecall\n"
    ours += "        addi s0, s0, 4\n        addi s1, s1, -1\n        bnez s1, out\n        li a7, 10\n        ecall\n"
    source = os.path.join(folder, name + "i.s")
    with open(source, "w") as f:
        f.write(body + end + ours + data)
    result = json.loads(run(cli, "run", source, "--json"))
    got = b"".join(struct.pack("<I", int(n, 16)) for n in result["output"].split("0x")[1:])
    if got != want:
        at = next((i for i, (a, b) in enumerate(zip(got, want)) if a != b), len(got))
        raise RuntimeError(f"the results differ at byte {at}")


def main():
    cli = sys.argv[1]
    count = int(sys.argv[2]) if len(sys.argv) > 2 else 300
    seed = int(sys.argv[3]) if len(sys.argv) > 3 else 1
    with tempfile.TemporaryDirectory() as folder:
        compare_bits(cli, folder, "everything", everything())

        def one(i):
            lines, data = program(random.Random(f"{seed} {i}"), 200)
            try:
                compare_bits(cli, folder, f"p{i}", "\n".join(lines + data) + "\n")
                compare_run(cli, folder, f"p{i}", lines, data)
            except RuntimeError as e:
                return f"program {i}: {e}"

        with ThreadPoolExecutor(os.cpu_count()) as pool:
            wrong = [w for w in pool.map(one, range(count)) if w]
    for w in wrong[:10]:
        print(w)
    print(f"{count} random programs, {len(wrong)} differ from GNU as and QEMU")
    sys.exit(bool(wrong))


if __name__ == "__main__":
    main()
