#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-2.0-or-later
"""Compare ICLP's SKY130 with the official files and checkers.

Three things are checked:

1. Every standard cell of `sky130_fd_sc_hd` keeps ICLP's design rules.
2. The circuit that ICLP finds in it is the one in its netlist.
3. Copies of cells, each damaged a little at random, get the same marks from
   ICLP and from KLayout with the official rules. KLayout's rules leave out most
   of what is about transistors, so those are compared with Magic, if it is given.

This needs files that aren't part of ICLP: an open_pdks build of sky130A, such as
the `open_pdks.sky130a` package of the conda channel `litex-hub`, and the KLayout
program itself, not only its Python module. So it runs by hand, not in CI.

Usage:
    pip install klayout
    python scripts/check_sky130.py path/to/iclp-cli path/to/sky130A
        [--klayout PROGRAM] [--magic FOLDER] [--cells N] [--seed N] [--show RULE]

The Magic folder is the one that holds `magic/tcl/magic.tcl`.
"""

import argparse
import collections
import json
import os
import random
import re
import subprocess
import sys
import tempfile
import tomllib
from concurrent.futures import ThreadPoolExecutor

import klayout.db as kdb
import klayout.rdb as rdb

LIBRARY = "sky130_fd_sc_hd"
TECHNOLOGY = os.path.join(os.path.dirname(__file__), "..", "technologies", "sky130.toml")

# Cells with a reason to break a rule or to differ from their netlist.
BREAKS = {
    # Their metal only gets large enough when they are placed on a rail.
    "tapvgnd_1", "tapvgnd2_1",
}
DIFFERS = {
    # A label in the layout that shouldn't be there.
    "nor4bb_4",
    # A pin that isn't connected to anything.
    "lpflow_bleeder_1",
    # Two rails that are only joined through the wafer.
    "lpflow_lsbuf_lh_hl_isowell_tap_1", "lpflow_lsbuf_lh_hl_isowell_tap_2",
    "lpflow_lsbuf_lh_hl_isowell_tap_4", "lpflow_lsbuf_lh_isowell_4",
    "lpflow_lsbuf_lh_isowell_tap_1", "lpflow_lsbuf_lh_isowell_tap_2",
    "lpflow_lsbuf_lh_isowell_tap_4",
    # Resistors made of metal.
    "probe_p_8", "probec_p_8",
    # Its netlist uses a cell with the wrong number of pins.
    "macro_sparecell",
}

# How often to damage a layer. The numbers are those in GDSII files.
DAMAGE = {
    (64, 20): 1, (65, 20): 3, (65, 44): 1, (66, 20): 4, (66, 44): 4, (67, 20): 4,
    (67, 44): 2, (68, 20): 2, (78, 44): 1, (93, 44): 2, (94, 20): 2, (95, 20): 2,
}
STANDARD_CELL = (81, 4)
# The distance between damaged cells in nanometres, and how many are in a row.
PITCH, COLUMNS = 12000, 25

# What KLayout's official rules don't look for or, for enclosures "in one
# direction", don't report if the hole isn't covered at all.
MORE_THAN_KLAYOUT = {"li.5", "licon.17", "m1.5", "m2.5", "via.5a", "via2.5", "via3.5"}
# Mostly about transistors, so Magic is the one to ask.
MAGIC = {
    "difftap.2", "difftap.3", "difftap.8", "difftap.9", "nwell.2a", "poly.1a", "poly.2",
    "poly.4", "poly.7", "poly.8", "poly.11", "licon.5a", "licon.5c", "licon.8", "licon.8a",
    "licon.9", "licon.11", "licon.14", "nsd.5a", "psd.5a", "li.5",
}

MAGIC_SCRIPT = """
set argv [list -dnull -noconsole -rcfile {rc}]
set argc 4
source {folder}/magic/tcl/magic.tcl
namespace import -force ::magic::*
drc off
gds rescale false
gds drccheck no
gds read {gds}
load top
select top cell
expand
drc euclidean on
drc style drc(full)
drc check
drc catchup
set s [cif scale out]
set f [open {out} w]
foreach {{why boxes}} [drc listall why] {{
  foreach b $boxes {{
    puts $f "$why|[expr {{[lindex $b 0]*$s}}]|[expr {{[lindex $b 1]*$s}}]|[expr {{[lindex $b 2]*$s}}]|[expr {{[lindex $b 3]*$s}}]"
  }}
}}
close $f
quit -noprompt
"""


def run(*command, **more):
    return subprocess.run(command, capture_output=True, text=True, **more)


def check_cells(cli, gds):
    """The design rules, on the cells as they are."""
    result = run(cli, "drc", "--json", "--tech", "sky130", gds)
    if result.returncode not in (0, 1):
        sys.exit(result.stderr)
    cells = json.loads(result.stdout)["cells"]
    wrong = 0
    for c in cells:
        if c["violations"] and c["name"].split("__")[-1] not in BREAKS:
            wrong += 1
            print(f"FAIL {c['name']}: {c['violations'][0]['message']}")
    print(f"{len(cells)} cells checked, {wrong} break a rule for no known reason")
    return wrong


def check_circuits(cli, gds, netlist):
    names = re.findall(rf"^\.SUBCKT ({LIBRARY}__\w+)", open(netlist).read(), re.M | re.I)

    def compare(name):
        return name, run(cli, "lvs", gds, "--netlist", netlist, "--tech", "sky130", "--cell", name)

    with ThreadPoolExecutor(os.cpu_count()) as pool:
        results = list(pool.map(compare, names))
    same = wrong = empty = 0
    for name, r in results:
        if r.returncode == 0:
            same += 1
        elif "no transistors" in r.stderr:
            empty += 1
        elif name.split("__")[-1] not in DIFFERS:
            wrong += 1
            print(f"FAIL {name}:\n{r.stdout}{r.stderr}")
    print(f"{same} circuits are the same as their netlist, {wrong} differ for no known reason "
          f"({empty} have no transistors)")
    return wrong


def tower(rng, data):
    """A hole between two metals with wires around it, near the limits. The
    standard cells don't use metal 2 and above."""
    x = y = 5500

    def box(layer, w, h, dx=0, dy=0):
        x0, y0 = x + dx - w // 10 * 5, y + dy - h // 10 * 5
        data.setdefault(layer, []).append(kdb.Polygon(kdb.Box(x0, y0, x0 + w, y0 + h)))

    def nearly(v):
        return 5 * round((v + rng.choice([0, 0, 0, -30, -15, -10, -5, 5, 40])) / 5)

    level = rng.choice([1, 2, 3, 4])
    size, low, high, beside = {
        1: (150, (320, 260), (320, 260), 320),
        2: (200, (370, 280), (330, 800), 400),
        3: (200, (380, 320), (330, 800), 400),
        4: (800, (1180, 1180), (2000, 2000), 1600),
    }[level]
    below, above, hole = (67 + level, 20), (68 + level, 20), (67 + level, 44)
    side = nearly(size) if rng.random() < 0.2 else size
    box(hole, side, side)
    box(below, nearly(low[0]), nearly(low[1]))
    box(above, nearly(high[0]), nearly(high[1]))
    # Something next to it that may be wide.
    metal = rng.choice([level, level + 1])
    gap = nearly({1: rng.choice([140, 280]), 2: rng.choice([140, 280]),
                  3: rng.choice([300, 400]), 4: rng.choice([300, 400]), 5: 1600}[metal])
    width = rng.choice([300, 3000, 3005, 3200]) if metal < 5 else 1600
    height = rng.choice([2000, 3000, 3005, 3500])
    edge = (low[0], high[0])[metal - level]
    x0 = x + edge - edge // 10 * 5 + gap
    data[(67 + metal, 20)].append(kdb.Polygon(kdb.Box(x0, y - 600, x0 + width, y - 600 + height)))
    if rng.random() < 0.5:
        box(hole, size, size, nearly(beside))
    if rng.random() < 0.3:
        # A ring, with a hole that may be too small.
        w, h = 5 * rng.randrange(60, 90), 5 * rng.randrange(60, 90)
        ring = kdb.Region(kdb.Box(1000, 5000, 1800 + w, 5800 + h))
        ring -= kdb.Region(kdb.Box(1400, 5400, 1400 + w, 5400 + h))
        data.setdefault((rng.choice([68, 69]), 20), []).extend(ring.each())
    if rng.random() < 0.06:
        # Off the grid.
        data[above][-1] = data[above][-1].moved(rng.choice([1, 2, 3]), 0)


def damage(rng, data):
    """Changes one shape."""
    key = rng.choice([k for k in DAMAGE for _ in range(DAMAGE[k]) if data.get(k)])
    shapes = data[key]
    which = rng.randrange(len(shapes))
    shape, box = shapes[which], shapes[which].bbox()
    by = 5 * rng.choice([1, 2, 3, 5, 8, 12, 20, 30]) * rng.choice([-1, 1])
    how = rng.choice(["move", "side", "side", "side", "none", "copy"])
    if how == "move":
        shapes[which] = shape.moved(*rng.choice([(by, 0), (0, by)]))
    elif how == "copy":
        right, up = box.width() + abs(by), box.height() + abs(by)
        shapes.append(shape.moved(*rng.choice([(right, 0), (0, up), (right, up)])))
    elif how == "side":
        edge = rng.choice(list(shape.each_edge()))
        across = (abs(by), 0) if edge.dx() == 0 else (0, abs(by))
        strip = kdb.Region(edge.bbox().enlarged(*across))
        region = kdb.Region(shape)
        region = (region + strip if by > 0 else region - strip).merged()
        shapes[which:which + 1] = list(region.each())
    return f"{how} {key[0]}/{key[1]} {by}"


def damaged(gds, count, seed, out):
    rng = random.Random(seed)
    official = kdb.Layout()
    official.read(gds)

    def handy(cell):
        box, name = cell.bbox(), cell.name.split("__")[-1]
        small = box.width() < 4500 and box.height() < 3500
        return small and not re.search("lpflow|fill|tapvgnd", name) and LIBRARY in cell.name

    names = sorted(c.name for c in official.each_cell() if handy(c))
    made = kdb.Layout()
    made.dbu = 0.001
    top = made.create_cell("top")
    history = []
    for i in range(count):
        name = rng.choice(names)
        data = {}
        for index in official.layer_indexes():
            info = official.get_info(index)
            key = (info.layer, info.datatype)
            if key in DAMAGE or key == STANDARD_CELL:
                shapes = official.cell(name).begin_shapes_rec(index)
                data[key] = list(kdb.Region(shapes).each())
        if rng.random() < 0.4:
            data.pop(STANDARD_CELL, None)
        if rng.random() < 0.5:
            tower(rng, data)
        what = damage(rng, data)
        cell = made.create_cell(f"c{i}")
        for key, shapes in data.items():
            cell.shapes(made.layer(*key)).insert(kdb.Region(shapes).merged())
        at = kdb.Trans((i % COLUMNS) * PITCH, (i // COLUMNS) * PITCH)
        top.insert(kdb.CellInstArray(cell.cell_index(), at))
        history.append(f"{name}, {what}")
    made.write(out)
    return history


def place(x, y):
    """Which cell a point is in, in micrometres."""
    return int((x * 1000 + 2000) // PITCH) + COLUMNS * int((y * 1000 + 2000) // PITCH)


def within(cell, box):
    """A box in micrometres, seen from the corner of its cell."""
    x, y = cell % COLUMNS * PITCH / 1000, cell // COLUMNS * PITCH / 1000
    return (box[0] - x, box[1] - y, box[2] - x, box[3] - y)


def from_iclp(cli, gds):
    rules = tomllib.load(open(TECHNOLOGY, "rb"))["rule"]
    names = {r["id"]: [ref.split()[-1] for ref in r["references"]] for r in rules}
    result = run(cli, "drc", "--json", "--tech", "sky130", gds)
    if result.returncode not in (0, 1):
        sys.exit(result.stderr)
    found = collections.defaultdict(lambda: collections.defaultdict(list))
    everything = collections.defaultdict(list)
    for v in json.loads(result.stdout)["cells"][0]["violations"]:
        boxes = [[n / 1000 for n in box] for box in v["markers"]]
        x0, y0, x1, y1 = boxes[0]
        cell = place((x0 + x1) / 2, (y0 + y1) / 2)
        boxes = [within(cell, box) for box in boxes]
        everything[cell] += boxes
        rule = "grid" if v["rule"].startswith("grid.") else v["rule"]
        for name in names[rule]:
            found[name][cell].append((v["message"], boxes[0]))
    return found, everything, {n for all in names.values() for n in all}


def from_klayout(program, pdk, gds, folder):
    rules = os.path.join(pdk, "libs.tech", "klayout", "drc", "sky130A_mr.drc")
    report = os.path.join(folder, "klayout.xml")
    options = {"input": gds, "top_cell": "top", "report": report, "feol": 1, "beol": 1, "offgrid": 1}
    given = [word for k, v in options.items() for word in ("-rd", f"{k}={v}")]
    result = run(program, "-b", "-r", rules, *given, env={**os.environ, "QT_QPA_PLATFORM": "offscreen"})
    if result.returncode or not os.path.exists(report):
        sys.exit(f"KLayout failed:\n{result.stdout[-2000:]}{result.stderr[-2000:]}")
    db = rdb.ReportDatabase("")
    db.load(report)
    found = collections.defaultdict(lambda: collections.defaultdict(list))
    for item in db.each_item():
        name = db.category_by_id(item.category_id()).name()
        name = "x.1b" if "OFFGRID" in name else re.sub(r"_[ab](/b)?$", "", name.removeprefix("791_"))
        cell = db.cell_by_id(item.cell_id()).name()
        value = next(item.each_value())
        for kind in ("box", "polygon", "edge", "edge_pair"):
            if getattr(value, f"is_{kind}")():
                box = getattr(value, kind)()
                box = box if kind == "box" else box.bbox()
        middle = box.center()
        edges = (box.left, box.bottom, box.right, box.top)
        if cell == "top":
            cell = place(middle.x, middle.y)
            edges = within(cell, edges)
        else:
            cell = int(re.match(r"c(\d+)", cell)[1])
        found[name][cell].append((str(box), edges))
    return found


def from_magic(folder_of_magic, pdk, gds, folder):
    out, script = os.path.join(folder, "magic.txt"), os.path.join(folder, "magic.tcl")
    rc = os.path.join(pdk, "libs.tech", "magic", "sky130A.magicrc")
    with open(script, "w", encoding="utf-8") as f:
        f.write(MAGIC_SCRIPT.format(rc=rc, folder=folder_of_magic, gds=gds, out=out))
    env = {**os.environ, "CAD_ROOT": folder_of_magic, "PDK_ROOT": os.path.dirname(pdk)}
    result = run("tclsh8.6", script, cwd=folder, env=env, stdin=subprocess.DEVNULL)
    if not os.path.exists(out):
        sys.exit(f"Magic failed:\n{result.stdout[-2000:]}{result.stderr[-2000:]}")
    found = collections.defaultdict(lambda: collections.defaultdict(list))
    for line in open(out, encoding="utf-8"):
        why, *box = line.strip().split("|")
        x0, y0, x1, y1 = map(float, box)
        for name in re.findall(r"(?:diff/tap|[a-z]+\d?)\.\d+[a-z]*", why):
            name = re.sub("^diff/tap", "difftap", name)
            name = re.sub("^met", "m", name)
            name = re.sub("^([np]sd)m", r"\1", name)
            cell = place((x0 + x1) / 2, (y0 + y1) / 2)
            found[name][cell].append((why, within(cell, (x0, y0, x1, y1))))
    return found


# Two marks closer than this, in micrometres, are about the same place.
NEAR = 0.2


def near(a, b):
    return all(a[i] - NEAR <= b[i + 2] and b[i] - NEAR <= a[i + 2] for i in (0, 1))


def compare(ours, everything, theirs, who, rules, show, history):
    print(f"\n{'rule':10} {'both':>5} {'ICLP':>5} {who:>8}   cells marked by both, or only by one")
    missed, unseen = 0, []
    for rule in sorted(rules):
        a, b = set(ours[rule]), set(theirs[rule])
        missed += len(b - a)
        for c in b - a:
            alone = [(why, box) for why, box in theirs[rule][c]
                     if not any(near(box, other) for other in everything[c])]
            if alone:
                why, box = alone[0]
                at = ", ".join(f"{n:.3f}" for n in box)
                unseen.append(f"    {rule}: cell {c} ({history[c]}): {why} at {at}")
        if a or b:
            print(f"{rule:10} {len(a & b):5} {len(a - b):5} {len(b - a):8}")
        if rule in show:
            for only, cells, marks in (("ICLP", a - b, ours), (who, b - a, theirs)):
                for c in sorted(cells)[:5]:
                    print(f"    only {only}: cell {c} ({history[c]}): {marks[rule][c][0]}")
    print(f"{missed} marks of {who}'s that ICLP doesn't have under the same name. "
          f"ICLP marks nothing within {NEAR} µm of {len(unseen)} of them.")
    for line in unseen:
        print(line)


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawTextHelpFormatter)
    p.add_argument("cli")
    p.add_argument("pdk")
    p.add_argument("--klayout", default="klayout")
    p.add_argument("--magic")
    p.add_argument("--cells", type=int, default=1000)
    p.add_argument("--seed", type=int, default=1)
    p.add_argument("--show", action="append", default=[])
    args = p.parse_args()
    pdk = os.path.abspath(args.pdk)
    library = os.path.join(pdk, "libs.ref", LIBRARY)
    gds = os.path.join(library, "gds", f"{LIBRARY}.gds")
    netlist = os.path.join(library, "cdl", f"{LIBRARY}.cdl")

    wrong = check_cells(args.cli, gds) + check_circuits(args.cli, gds, netlist)

    with tempfile.TemporaryDirectory() as folder:
        broken = os.path.join(folder, "damaged.gds")
        history = damaged(gds, args.cells, args.seed, broken)
        with ThreadPoolExecutor() as pool:
            klayout = pool.submit(from_klayout, args.klayout, pdk, broken, folder)
            magic = args.magic and pool.submit(
                from_magic, os.path.abspath(args.magic), pdk, broken, folder)
            ours, everything, rules = from_iclp(args.cli, broken)
            klayout, magic = klayout.result(), magic and magic.result()
    both = {r for r in rules if r in klayout} - MORE_THAN_KLAYOUT
    compare(ours, everything, klayout, "KLayout", both, args.show, history)
    if magic:
        compare(ours, everything, magic, "Magic", MAGIC, args.show, history)
    print("\nTo look at the marks that only one has, use --show RULE.")
    return 1 if wrong else 0


if __name__ == "__main__":
    sys.exit(main())
