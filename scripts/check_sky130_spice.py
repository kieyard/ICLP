#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-2.0-or-later
"""Compare the speed of SKY130 gates in ICLP with SkyWater's own transistor models.

ICLP writes the ngspice file for a standard cell. A copy gets SkyWater's models in
place of ICLP's, with the same wires and the diffusion that is in the layout, and
both are simulated for every combination of the inputs. What leaks when nothing
changes is compared too, for the simplest cells.

This needs ngspice and files that aren't part of ICLP: the layouts of
`sky130_fd_sc_hd`, and SkyWater's library of models `sky130_fd_pr` (the PyPI package
`sky130` has both). So it runs by hand, not in CI.

Usage:
    pip install numpy
    python scripts/check_sky130_spice.py path/to/iclp-cli cells.gds path/to/sky130_fd_pr
"""

import os
import re
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor

import numpy as np

TECHNOLOGY = os.path.join(os.path.dirname(__file__), "..", "technologies", "sky130.toml")
CELLS = ["inv_1", "inv_4", "nand2_1", "nor2_1", "nand3_1", "nor3_1", "nand4_1",
         "xor2_1", "a21oi_1", "and2_1", "buf_1", "mux2_1", "fa_1"]
LOADS = [3, 20]  # fF
LEAKS = ["inv_1", "nand2_1", "nor2_1"]
# For the combination that leaks most. Where two transistors in a row are off, the
# currents are tiny, and ICLP's simple models don't follow SkyWater's.
WORST_LEAK = 0.1
STEP, EDGE, SUPPLY = 1e-9, 20e-12, 1.8
WORST = 0.15
# What scripts/check_gf180mcu_spice.py has other values for.
NAME, WHO, PREFIX, MODEL = "sky130", "SkyWater", "sky130_fd_sc_hd__", "sky130_fd_pr__"
LAYERS = ("diff", "tap")
# After lengths and areas in SkyWater's models.
MICRON, SQUARE = "", ""
TRANSISTOR = re.compile(
    r"^M(\d+) (\S+) (\S+) (\S+) (\S+) (\S+)_model W=(\S+)u L=(\S+)u$", re.M)


def technology(area, edge):
    """The technology with another capacitance for diffusion."""
    text = open(TECHNOLOGY, encoding="utf-8").read()
    for layer in LAYERS:
        at = text.index(f'[[layer]]\nname = "{layer}"\n')
        start = text.index("capacitance", at)
        end = text.index("\n", start)
        text = f"{text[:start]}capacitance = {{ area = {area}.0, edge = {edge}.0 }}{text[end:]}"
    return text


def capacitors(deck):
    out = {}
    for net, value in re.findall(r"^C\S+ (\S+) \S+ (\S+)f$", deck, re.M):
        out[net] = out.get(net, 0) + float(value)
    return out


def models(folder, devices):
    """The start of a file that uses SkyWater's models."""
    out = "* SkyWater's models\n.param mc_mm_switch=0\n.param mc_pr_switch=0\n"
    for d in devices:
        start = os.path.join(folder, "cells", d, f"sky130_fd_pr__{d}__")
        typical = "tt.corner.spice" if d == "pfet_01v8" else "tt.pm3.spice"
        for end in (typical, "mismatch.corner.spice"):
            out += f'.include "{start}{end}"\n'
    return out + f'.include "{os.path.join(folder, "models", "all.spice")}"\n'


def simulate(deck, outputs, path, also=""):
    wanted = " ".join([f"v({n})" for n in outputs] + [also])
    control = f".control\nrun\nset wr_singlescale\nwrdata {path}.txt {wanted}\n.endc\n.end\n"
    with open(path, "w", encoding="utf-8") as f:
        f.write(deck.replace(".end\n", control))
    r = subprocess.run(["ngspice", "-b", path], capture_output=True, text=True, timeout=300)
    if not os.path.exists(path + ".txt"):
        sys.exit(f"ngspice failed:\n{r.stdout[-1500:]}{r.stderr[-1500:]}")
    table = np.loadtxt(path + ".txt")
    return table[:, 0], table[:, 1:]


def delays(time, volts):
    """{(step, output, rises): delay in ps} for every change of an output."""
    out = {}
    for step in range(1, round(time[-1] / STEP)):
        now = (time >= step * STEP - 1e-12) & (time < (step + 1) * STEP - 1e-12)
        for k in range(volts.shape[1]):
            t, high = time[now], volts[now, k] > SUPPLY / 2
            if high[0] != high[-1]:
                i = np.argmax(high != high[0])
                a, b = volts[now, k][i - 1:i + 1]
                at = t[i - 1] + (SUPPLY / 2 - a) / (b - a) * (t[i] - t[i - 1])
                out[step, k, bool(high[-1])] = (at - step * STEP - EDGE / 2) * 1e12
    return out


def compare(cli, gds, library, folder, cell, load):
    def deck(tech, load=load):
        path = os.path.join(folder, f"{cell}_{load}_{os.path.basename(tech)}.cir")
        subprocess.run([cli, "spice", gds, path, "--cell", PREFIX + cell,
                        "--tech", tech, "--load", str(load)], check=True, capture_output=True)
        return open(path, encoding="utf-8").read()

    mine, bare = deck(NAME), deck(os.path.join(folder, "none.toml"))
    # The outputs are the wires that get the load.
    usual, more = capacitors(mine), capacitors(deck(NAME, load + 1000))
    outputs = [n for n in more if more[n] - usual.get(n, 0) > 900]

    # SkyWater's models want to know how much diffusion each transistor has.
    # Those on the same wire share it by their width.
    wires = capacitors(bare)
    area = capacitors(deck(os.path.join(folder, "area.toml")))
    edge = capacitors(deck(os.path.join(folder, "edge.toml")))
    width = {}
    for _, drain, _, source, _, _, w, _ in TRANSISTOR.findall(bare):
        for net in (drain, source):
            width[net] = width.get(net, 0) + float(w)

    def real(m):
        i, drain, gate, source, body, kind, w, length = m.groups()

        def share(net):
            if net in ("0", "high"):  # It doesn't change, so its size doesn't matter.
                return 0.27 * float(w), 2 * float(w)
            part = float(w) / width[net]
            return tuple((c.get(net, 0) - wires.get(net, 0)) * part for c in (area, edge))

        (ad, pd), (as_, ps) = share(drain), share(source)
        return (f"X{i} {drain} {gate} {source} {body} {MODEL}{kind} w={w}{MICRON} "
                f"l={length}{MICRON} ad={ad:.5f}{SQUARE} pd={pd:.4f}{MICRON} "
                f"as={as_:.5f}{SQUARE} ps={ps:.4f}{MICRON}")

    kinds = sorted({t[5] for t in TRANSISTOR.findall(bare)})
    theirs = re.sub(r"^\.model.*\n", "", TRANSISTOR.sub(real, bare), flags=re.M)
    theirs = theirs.replace("* Written by ICLP\n", models(library, kinds))

    path = os.path.join(folder, f"{cell}_{load}")
    a = delays(*simulate(mine, outputs, path + "_iclp"))
    b = delays(*simulate(theirs, outputs, path + "_official"))
    if a.keys() != b.keys():
        sys.exit(f"{cell}: the outputs don't change at the same steps")
    return [(rises, a[k], b[k]) for k in a for rises in [k[2]]]


def leaks(cli, gds, library, folder, cell):
    """What comes out of the supply at rest, in pA: ICLP, SkyWater."""
    path = os.path.join(folder, f"{cell}_rest")
    subprocess.run([cli, "spice", gds, path + ".cir", "--cell", PREFIX + cell,
                    "--tech", NAME, "--rest"], check=True, capture_output=True)
    mine = open(path + ".cir", encoding="utf-8").read()
    kinds = sorted({t[5] for t in TRANSISTOR.findall(mine)})
    real = rf"X\1 \2 \3 \4 \5 {MODEL}\6 w=\g<7>{MICRON} l=\g<8>{MICRON}"
    theirs = re.sub(r"^\.model.*\n", "", TRANSISTOR.sub(real, mine), flags=re.M)
    theirs = theirs.replace("* Written by ICLP\n", models(library, kinds))
    found = [simulate(deck, [], path + end, "i(vsupply)")[1][:, 0] * -1e12
             for end, deck in (("_iclp", mine), ("_official", theirs))]
    return list(zip(*found))


def main():
    if len(sys.argv) != 4:
        print(__doc__)
        return 2
    cli, gds, library = (os.path.abspath(p) for p in sys.argv[1:])
    ratios = []
    with tempfile.TemporaryDirectory() as folder:
        for name, numbers in {"none": (0, 0), "area": (1, 0), "edge": (0, 1)}.items():
            with open(os.path.join(folder, name + ".toml"), "w", encoding="utf-8") as f:
                f.write(technology(*numbers))
        cases = [(c, load) for c in CELLS for load in LOADS]
        with ThreadPoolExecutor(os.cpu_count()) as pool:
            results = pool.map(lambda c: compare(cli, gds, library, folder, *c), cases)
            print(f"average delays in ps: ICLP, {WHO}")
            for (cell, load), found in zip(cases, results):
                line = f"{cell:8} {load:3} fF"
                for word, up in (("rise", True), ("fall", False)):
                    pairs = np.array([(a, b) for rises, a, b in found if rises == up])
                    line += f"   {word} {pairs[:, 0].mean():6.1f} {pairs[:, 1].mean():6.1f}"
                print(line)
                ratios += [a / b for _, a, b in found]
            print(f"what leaks for each combination of the inputs, in pA: ICLP, {WHO}")
            found = list(pool.map(lambda c: leaks(cli, gds, library, folder, c), LEAKS))
            for cell, rows in zip(LEAKS, found):
                print(f"{cell:8}" + "".join(f"  {a:7.3f} {b:7.3f}" for a, b in rows))
    leak = max(abs(max(a for a, _ in rows) / max(b for _, b in rows) - 1) for rows in found)
    off = np.abs(np.array(ratios) - 1)
    print(f"{len(off)} delays: half are within {np.median(off):.1%}, and all within {off.max():.1%}")
    print(f"the most that each cell leaks: all within {leak:.1%}")
    return 1 if off.max() > WORST or leak > WORST_LEAK else 0


if __name__ == "__main__":
    sys.exit(main())
