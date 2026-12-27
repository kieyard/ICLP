#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-2.0-or-later
"""Lets Icarus Verilog calculate with circuits that ICLP wrote as Verilog.

    check_verilog_with_icarus.py ICLP_CLI [ALU.v]

First, random circuits of gates are simulated by both, and every wire has to be the
same. If every gate has a delay, the time of the last change has to be, too. Without, it
may depend on which of two gates is first at the same moment. Then the examples are written with ICLP_CLI and tried with many inputs. An ALU like the
one of lesson E11.6 can be added: the test `schematics_of_lessons_can_be_written_as_verilog`
writes it, if ICLP_WRITE_VERILOG names a folder. Needs `iverilog`.
"""

import pathlib
import random
import subprocess
import sys
import tempfile

ROOT = pathlib.Path(__file__).resolve().parent.parent
MASK = 0xFFFFFFFF


def signed(n):
    return n - (1 << 32) if n >> 31 else n


def alu(a, b, f, alt):
    """What the ALU should give, by its three bits F and by ALT."""
    n = b & 31
    return [
        a - b if alt else a + b,
        a << n,
        signed(a) < signed(b),
        a < b,
        a ^ b,
        signed(a) >> n if alt else a >> n,
        a | b,
        a & b,
    ][f] & MASK


def simulate(verilog, module, pins, out, rows):
    """The outputs for each row of inputs. `pins` are (name, width)."""
    regs = "".join(f"reg [{w - 1}:0] {n};" for n, w in pins)
    wires = "".join(f"wire [{w - 1}:0] {n};" for n, w in out)
    joins = ", ".join(f".{n}({n})" for n, _ in pins + out)
    steps = []
    for row in rows:
        steps += [f"{n} = {w}'d{v};" for (n, w), v in zip(pins, row)]
        steps.append('#1000 $display("%b", {' + ", ".join(n for n, _ in out) + "});")
    bench = f"module bench; {regs} {wires}\n{module} it({joins});\ninitial begin\n"
    bench += "\n".join(steps) + "\nend endmodule\n"
    with tempfile.TemporaryDirectory() as folder:
        folder = pathlib.Path(folder)
        (folder / "bench.v").write_text(bench)
        subprocess.run(
            ["iverilog", "-s", "bench", "-o", folder / "it", folder / "bench.v", verilog], check=True, stderr=subprocess.DEVNULL
        )
        text = subprocess.run(["vvp", folder / "it"], check=True, capture_output=True, text=True).stdout
    lines = text.split()
    assert len(lines) == len(rows), text[:500]
    return lines


def random_circuit(gates, timed):
    """Gates with delays, a few of which feed back. Returns the text and its steps."""
    inputs = 6
    wires = [f"i[{n}]" for n in range(inputs)]
    lines = []
    for g in range(gates):
        kind = random.choice("and nand or nor xor xnor not buf bufif0 bufif1 notif0 notif1 mux".split())
        count = {"not": 1, "buf": 1, "mux": 3}.get(kind, 2 if "if" in kind else random.randint(2, 4))
        pins = [random.choice(wires[-12:]) for _ in range(count)]
        if random.random() < 0.05:
            pins[0] = f"w[{random.randrange(gates)}]"
        # Verilog tells "0 or nothing" from "1 or nothing", and ICLP doesn't.
        if "if" in kind:
            pins[1] = random.choice(wires[:inputs])
        delay = ", ".join(str(random.randint(1, 4999)) for _ in range(random.randint(1, 3 if "if" in kind else 2)))
        delay = f"#({delay}) " if timed or random.random() < 0.6 else ""
        if kind == "mux":
            lines.append(f"    assign {delay}w[{g}] = {pins[0]} ? {pins[1]} : {pins[2]};")
        else:
            lines.append(f"    {kind} {delay}g{g}(w[{g}], {', '.join(pins)});")
        wires.append(f"w[{g}]")
    ports = f"input [{inputs - 1}:0] i, output [{gates - 1}:0] w"
    text = f"`timescale 1ps/1ps\nmodule it({ports});\n" + "\n".join(lines) + "\nendmodule\n"
    return text, [random.randrange(1 << inputs) for _ in range(25)]


def random_circuits(cli, folder, count):
    """How many random circuits were compared, and how many differ."""
    wrong = same = 0
    for n in range(count):
        gates, timed = random.choice([10, 40, 60]), n % 2 == 0
        text, steps = random_circuit(gates, timed)
        file = pathlib.Path(folder) / f"random{n}.v"
        file.write_text(text)
        done = subprocess.run(
            [cli, "simulate", file, "--steps", "; ".join(f"i={s}" for s in steps)], capture_output=True, text=True
        )
        # Something that goes round in a circle has no end to compare.
        if done.returncode:
            assert "never settles" in done.stdout, done.stderr
            continue
        mine = []
        for line in done.stdout.splitlines()[2:]:
            value, *after = line.split("|")[2].split()
            bits = value if len(value) == gates else f"{int(value, 0):0{gates}b}"
            mine.append((bits.lower(), round(float(after[0]) * 1000) if after and timed else 0))
        bench = f"`timescale 1ps/1ps\nmodule bench; reg [5:0] i; wire [{gates - 1}:0] w; it x(i, w); time last, start;\n"
        bench += "always @(w or i) last = $time;\ninitial begin i = 0; #4000000;\n"
        for s in steps:
            bench += f'start = $time; i = {s}; #4000000 $display("%b %0d", w, last > start && {int(timed)} ? last - start : 0);\n'
        (pathlib.Path(folder) / "bench.v").write_text(bench + "$finish; end endmodule\n")
        out = pathlib.Path(folder) / "it"
        subprocess.run(["iverilog", "-s", "bench", "-o", out, pathlib.Path(folder) / "bench.v", file], check=True)
        text = subprocess.run(["vvp", out], check=True, capture_output=True, text=True).stdout
        theirs = [(line.split()[0], int(line.split()[1])) for line in text.splitlines() if " " in line and line[0] in "01xz"]
        if mine == theirs:
            same += 1
            continue
        wrong += 1
        if wrong <= 3:
            step = next((i for i, (a, b) in enumerate(zip(mine, theirs)) if a != b), -1)
            print(f"{file.name}, step {step + 1}:\n    ICLP   {mine[step]}\n    Icarus {theirs[step]}")
    print(f"random circuits: {same + wrong} compared, {wrong} differ")
    return wrong == 0


def compare(name, got, wanted):
    wrong = [i for i, (g, w) in enumerate(zip(got, wanted)) if g != w]
    print(f"{name}: {len(got)} rows, {len(wrong)} wrong")
    for i in wrong[:3]:
        print(f"    row {i}: {got[i]} should be {wanted[i]}")
    return not wrong


def main():
    cli, *more = sys.argv[1:]
    random.seed(1)
    fine = True
    gates = {
        "inverter": lambda a, b: not a,
        "nand2": lambda a, b: not (a and b),
        "nor2": lambda a, b: not (a or b),
        "and2": lambda a, b: a and b,
        "or2": lambda a, b: a or b,
        "xor2": lambda a, b: a != b,
    }
    with tempfile.TemporaryDirectory() as folder:
        fine &= random_circuits(cli, folder, 300)

        def write(name):
            file = pathlib.Path(folder) / f"{name}.v"
            example = ROOT / "examples" / f"{name}.iclp"
            subprocess.run([cli, "netlist", example, file], check=True, stderr=subprocess.DEVNULL)
            return file

        for name, rule in gates.items():
            pins = [("A", 1), ("B", 1)][: 1 if name == "inverter" else 2]
            rows = [(a, b)[: len(pins)] for a in (0, 1) for b in (0, 1)]
            got = simulate(write(name), name, pins, [("Y", 1)], rows)
            wanted = [str(int(rule(*(r + (0,))[:2]))) for r in rows]
            fine &= compare(name, got, wanted)
        rows = [(random.randrange(256), random.randrange(256), random.randrange(2)) for _ in range(500)]
        pins = [("A", 8), ("B", 8), ("CIN", 1)]
        got = simulate(write("adder8"), "adder8", pins, [("COUT", 1), ("S", 8)], rows)
        fine &= compare("adder8", got, [f"{sum(r):09b}" for r in rows])
    for file in more:
        some = [0, 1, MASK, 1 << 31, MASK >> 1]
        number = lambda: random.choice([random.getrandbits(32), random.choice(some)])
        kinds = [(f, alt) for f in range(8) for alt in (0, 1) if not alt or f in (0, 5)]
        rows = [(number(), number(), *random.choice(kinds)) for _ in range(300)]
        pins = [("A", 32), ("B", 32), ("F", 3), ("ALT", 1)]
        got = simulate(file, "lesson", pins, [("Y", 32)], rows)
        wanted = [f"{alu(*r):032b}" for r in rows]
        fine &= compare(pathlib.Path(file).name, got, wanted)
    return 0 if fine else 1


if __name__ == "__main__":
    sys.exit(main())
