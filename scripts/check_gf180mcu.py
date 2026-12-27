#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-2.0-or-later
"""Compare ICLP's GF180MCU with the official files and checker.

It works like check_sky130.py, on the standard cells from GlobalFoundries, which are
made of 6 V transistors, and on those from Oklahoma State University for 3.3 V:

1. Every cell keeps ICLP's design rules, or breaks one that KLayout reports as well.
2. The circuit that ICLP finds in it is the one in its netlist.
3. Copies of cells, each damaged a little at random, get the same marks from
   ICLP and from KLayout with the official rules.

This needs files that aren't part of ICLP: an open_pdks build of gf180mcuC, such as
the `open_pdks.gf180mcuc` package of the conda channel `litex-hub`, and the KLayout
program itself, not only its Python module. So it runs by hand, not in CI.

Usage:
    pip install klayout
    python scripts/check_gf180mcu.py path/to/iclp-cli path/to/gf180mcuC
        [--klayout PROGRAM] [--cells N] [--seed N] [--show RULE]
"""

import argparse
import collections
import json
import os
import random
import re
import sys
import tempfile
import tomllib
from concurrent.futures import ThreadPoolExecutor

import klayout.db as kdb
import klayout.rdb as rdb

import check_sky130 as common

TECHNOLOGY = os.path.join(os.path.dirname(__file__), "..", "technologies", "gf180mcu.toml")
LIBRARIES = ["gf180mcu_fd_sc_mcu7t5v0", "gf180mcu_fd_sc_mcu9t5v0",
             "gf180mcu_osu_sc_gp9t3v3", "gf180mcu_osu_sc_gp12t3v3"]
# Its netlist leaves out the supply pins.
DIFFERS = {"gf180mcu_osu_sc_gp12t3v3__aoi22_1"}
# The parts of the official rules that are about layers that ICLP has.
DECK = ["nwell", "comp", "dualgate", "poly2", "nplus", "pplus", "contact", "metal1", "via1",
        "metal2", "via2", "metal3", "via3", "metal4", "via4", "metaltop", "geom"]
SETTINGS = {
    "feol": "true", "beol": "true", "offgrid": "true", "conn_drc": "false",
    "split_deep": "false", "thr": "4", "metal_level": "5LM", "metal_top": "9K",
    "mim_option": "B", "run_mode": "flat", "verbose": "false",
}
# How often to damage a layer. The numbers are those in GDSII files.
DAMAGE = {
    (21, 0): 2, (22, 0): 4, (30, 0): 5, (31, 0): 3, (32, 0): 3, (33, 0): 4, (34, 0): 4,
    (35, 0): 1, (36, 0): 1, (55, 0): 2, (112, 1): 1,
}
# The distance between damaged cells in nanometres, and how many are in a row.
PITCH, COLUMNS = 16000, 25


def own_name(name):
    """A name for a rule that both sides have: DF.1a_3.3V is DF.1a_LV in the rules."""
    name = re.sub(r"_(LV|3\.3V)$", "", name)
    return re.sub(r"_(MV|5V|6V|5V/6V)$", "_MV", name)


def netlist_of(pdk, library, folder):
    """The netlists of a library, with the names that ICLP's transistors have."""
    path = os.path.join(pdk, "libs.ref", library, "spice", f"{library}.spice")
    text = open(path, encoding="utf-8").read().replace("nfet_03p3", "nfet_03v3")
    path = os.path.join(folder, f"{library}.spice")
    with open(path, "w", encoding="utf-8") as f:
        f.write(text.replace("pfet_03p3", "pfet_03v3"))
    return path


def check_circuits(cli, gds, netlist):
    names = re.findall(r"^\.subckt (\S+)", open(netlist, encoding="utf-8").read(), re.M | re.I)

    def compare(name):
        return name, common.run(
            cli, "lvs", gds, "--netlist", netlist, "--tech", "gf180mcu", "--cell", name)

    with ThreadPoolExecutor(os.cpu_count()) as pool:
        results = list(pool.map(compare, names))
    same = wrong = empty = 0
    for name, r in results:
        if r.returncode == 0:
            same += 1
        elif "no transistors" in r.stderr:
            empty += 1
        elif name not in DIFFERS:
            wrong += 1
            print(f"FAIL {name}:\n{r.stdout}{r.stderr}")
    print(f"{same} circuits are the same as their netlist, {wrong} differ for no known reason "
          f"({empty} have no transistors)")
    return wrong


def side_by_side(cells, out):
    """A layout with each of these lists of shapes in a square of its own."""
    made = kdb.Layout()
    made.dbu = 0.001
    top = made.create_cell("top")
    for i, data in enumerate(cells):
        at = kdb.Trans((i % COLUMNS) * PITCH, (i // COLUMNS) * PITCH)
        for key, shapes in data.items():
            region = kdb.Region(shapes).merged().transformed(at)
            top.shapes(made.layer(*key)).insert(region)
    made.write(out)


def shapes_of(official, cell):
    data = {}
    for index in official.layer_indexes():
        info = official.get_info(index)
        region = kdb.Region(official.cell(cell).begin_shapes_rec(index))
        # Text can come with a small box, which isn't part of the layout.
        if info.datatype != 10 and not region.is_empty():
            data[(info.layer, info.datatype)] = list(region.each())
    return data


def handy(official):
    """The cells that fit in a square."""
    names = []
    for cell in official.each_cell():
        box = cell.bbox()
        if cell.name.startswith("gf180mcu_") and not box.empty():
            if box.width() < PITCH - 5000 and box.height() < PITCH - 5000:
                names.append(cell.name)
    return sorted(names)


def tower(rng, data):
    """Holes between two metals with wires around them, near the limits. The
    standard cells hardly use metal 2 and above."""
    x = y = 9000

    def box(layer, w, h, dx=0, dy=0):
        x0, y0 = x + dx - w // 10 * 5, y + dy - h // 10 * 5
        data.setdefault(layer, []).append(kdb.Polygon(kdb.Box(x0, y0, x0 + w, y0 + h)))

    def nearly(v):
        return 5 * round((v + rng.choice([0, 0, 0, -30, -15, -10, -5, 5, 40])) / 5)

    level = rng.choice([1, 2, 3, 4])
    metals = [(34, 0), (36, 0), (42, 0), (46, 0), (81, 0)]
    below, above = metals[level - 1], metals[level]
    hole = [(35, 0), (38, 0), (40, 0), (41, 0)][level - 1]
    side = nearly(260) if rng.random() < 0.2 else 260
    box(hole, side, side)
    around = [(380, 280), (340, 340), (900, 260), (280, 380)]
    low, high = rng.choice(around), rng.choice(around)
    if rng.random() < 0.5:
        low, high = (w + 200 for w in low), (w + 300 for w in high)
    low, high = tuple(low), tuple(high)
    box(below, nearly(low[0]), nearly(low[1]))
    box(above, nearly(high[0]), nearly(high[1]))
    metal = rng.choice([0, 1])
    gap = nearly(rng.choice([460, 600]) if level + metal == 5 else rng.choice([230, 280, 300]))
    width = rng.choice([300, 440, 700])
    edge = (low[0], high[0])[metal]
    x0 = x + edge - edge // 10 * 5 + gap
    height = rng.choice([400, 700, 1500])
    data[metals[level - 1 + metal]].append(
        kdb.Polygon(kdb.Box(x0, y - 300, x0 + width, y - 300 + height)))
    if rng.random() < 0.5:
        box(hole, 260, 260, nearly(520))
    if rng.random() < 0.06:
        # Off the grid.
        data[above][-1] = data[above][-1].moved(rng.choice([1, 2, 3]), 0)


def damaged(files, count, seed, out):
    rng = random.Random(seed)
    libraries = []
    for gds in files:
        official = kdb.Layout()
        official.read(gds)
        libraries.append((official, handy(official)))
    cells, history = [], []
    for _ in range(count):
        official, names = rng.choice(libraries)
        name = rng.choice(names)
        data = shapes_of(official, name)
        if rng.random() < 0.5:
            tower(rng, data)
        what = common.damage(rng, data)
        cells.append(data)
        history.append(f"{name}, {what}")
    side_by_side(cells, out)
    return history


def from_iclp(cli, gds):
    rules = tomllib.load(open(TECHNOLOGY, "rb"))["rule"]
    names = {r["id"]: [own_name(ref.split()[-1]) for ref in r["references"]] for r in rules}
    result = common.run(cli, "drc", "--json", "--tech", "gf180mcu", gds)
    if result.returncode not in (0, 1):
        sys.exit(result.stderr)
    found = collections.defaultdict(lambda: collections.defaultdict(list))
    everything = collections.defaultdict(list)
    for v in json.loads(result.stdout)["cells"][0]["violations"]:
        boxes = [[n / 1000 for n in box] for box in v["markers"]]
        x0, y0, x1, y1 = boxes[0]
        cell = common.place((x0 + x1) / 2, (y0 + y1) / 2)
        boxes = [common.within(cell, box) for box in boxes]
        everything[cell] += boxes
        rule = "grid" if v["rule"].startswith("grid.") else v["rule"]
        for name in names[rule]:
            found[name][cell].append((v["message"], boxes[0]))
    return found, everything, {n for all in names.values() for n in all}


def from_klayout(program, pdk, gds, folder):
    parts = os.path.join(pdk, "libs.tech", "klayout", "drc", "rule_decks")
    read = lambda name: open(os.path.join(parts, f"{name}.drc"), encoding="utf-8").read()
    for name, text in (("layers_def", read("layers_def")),
                       ("main", "\n".join(read(n) for n in ["main", *DECK, "tail"]))):
        with open(os.path.join(folder, f"{name}.drc"), "w", encoding="utf-8") as f:
            f.write(text)
    report = os.path.join(folder, "klayout.xml")
    options = {"input": gds, "topcell": "top", "report": report, **SETTINGS}
    given = [word for k, v in options.items() for word in ("-rd", f"{k}={v}")]
    result = common.run(program, "-b", "-r", os.path.join(folder, "main.drc"), *given,
                        env={**os.environ, "QT_QPA_PLATFORM": "offscreen"})
    if result.returncode or not os.path.exists(report):
        sys.exit(f"KLayout failed:\n{result.stdout[-2000:]}{result.stderr[-2000:]}")
    db = rdb.ReportDatabase("")
    db.load(report)
    found = collections.defaultdict(lambda: collections.defaultdict(list))
    for item in db.each_item():
        name = db.category_by_id(item.category_id()).name()
        name = "GRID" if "OFFGRID" in name else own_name(name)
        value = next(item.each_value())
        for kind in ("box", "polygon", "edge", "edge_pair"):
            if getattr(value, f"is_{kind}")():
                box = getattr(value, kind)()
                box = box if kind == "box" else box.bbox()
        middle = box.center()
        cell = common.place(middle.x, middle.y)
        edges = common.within(cell, (box.left, box.bottom, box.right, box.top))
        found[name][cell].append((str(box), edges))
    return found


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawTextHelpFormatter)
    p.add_argument("cli")
    p.add_argument("pdk")
    p.add_argument("--klayout", default="klayout")
    p.add_argument("--cells", type=int, default=1000)
    p.add_argument("--seed", type=int, default=1)
    p.add_argument("--show", action="append", default=[])
    args = p.parse_args()
    common.PITCH, common.COLUMNS, common.DAMAGE = PITCH, COLUMNS, DAMAGE
    pdk = os.path.abspath(args.pdk)
    files = [os.path.join(pdk, "libs.ref", x, "gds", f"{x}.gds") for x in LIBRARIES]

    wrong = 0
    with tempfile.TemporaryDirectory() as folder:
        for library, gds in zip(LIBRARIES, files):
            print(f"\n{library}")
            wrong += check_circuits(args.cli, gds, netlist_of(pdk, library, folder))
        whole, broken = (os.path.join(folder, n) for n in ("whole.gds", "damaged.gds"))
        names, cells = [], []
        for gds in files:
            official = kdb.Layout()
            official.read(gds)
            for name in handy(official):
                names.append(name)
                cells.append(shapes_of(official, name))
        side_by_side(cells, whole)
        history = damaged(files, args.cells, args.seed, broken)
        for gds, about in ((whole, names), (broken, history)):
            within = os.path.join(folder, os.path.basename(gds)[:-4])
            os.mkdir(within)
            with ThreadPoolExecutor() as pool:
                klayout = pool.submit(from_klayout, args.klayout, pdk, gds, within)
                ours, everything, rules = from_iclp(args.cli, gds)
                klayout = klayout.result()
            if gds == whole:
                marked = {c for cells in klayout.values() for c in cells}
                alone = sorted(names[c] for c in everything if c not in marked)
                wrong += len(alone)
                print(f"\n{len(names)} cells as they are: ICLP marks {len(everything)}, "
                      f"and only ICLP marks {len(alone)}: {', '.join(alone)}")
            else:
                print(f"\n{args.cells} damaged cells")
            common.compare(ours, everything, klayout, "KLayout", rules, args.show, about)
            left = sorted(set(klayout) - rules)
            print("Rules that KLayout marks and ICLP leaves out:", ", ".join(left))
    return 1 if wrong else 0


if __name__ == "__main__":
    sys.exit(main())
