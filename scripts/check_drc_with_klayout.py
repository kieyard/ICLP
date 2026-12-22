#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-2.0-or-later
"""Compare ICLP's design rule checker with KLayout's on random layouts.

Hundreds of small random cells are checked by both tools. For every cell and
every rule they must agree on whether it is broken and, for the distance
rules, on where: each place one tool marks must be next to one that the other
marks. The random seed is fixed, so a failure can be repeated.

Usage:
    pip install klayout
    python scripts/check_drc_with_klayout.py path/to/iclp-cli [cells] [seed]
"""

import json
import os
import random
import subprocess
import sys
import tempfile

import klayout.db as kdb

LAYERS = ["a", "b"]
RULES = {
    "a.width": ('kind = "width"\nlayer = "a"\nmin = "0.05 um"', 50),
    "a.space": ('kind = "spacing"\nlayer = "a"\nmin = "0.05 um"', 50),
    "a.b.space": ('kind = "spacing"\nlayer = "a"\nother = "b"\nmin = "0.04 um"', 40),
    "b.in.a": ('kind = "enclosure"\ninner = "b"\nouter = "a"\nmin = "0.03 um"', 30),
    "a.area": ('kind = "area"\nlayer = "a"\nmin = "0.01 um2"', 10000),
}


def technology():
    out = ['[technology]\nname = "random"\ndbu_per_micron = 1000\n']
    for i, name in enumerate(LAYERS):
        out.append(
            f'[[layer]]\nname = "{name}"\ngds = {{ layer = {i + 1}, datatype = 0 }}\n'
            'style = { color = "#808080" }\n'
        )
    for rule, (body, _) in RULES.items():
        out.append(f'[[rule]]\nid = "{rule}"\n{body}\n')
    return "\n".join(out)


def random_cell(rng):
    """A few rectangles on a coarse grid, so that near misses, exact limits,
    shared edges and touching corners all come up often."""
    shapes = []
    for layer, count in (("a", rng.randint(1, 7)), ("b", rng.randint(0, 4))):
        for _ in range(count):
            x, y = rng.randrange(0, 300, 10), rng.randrange(0, 300, 10)
            w, h = rng.randrange(10, 160, 10), rng.randrange(10, 160, 10)
            shapes.append((layer, x, y, x + w, y + h))
    return shapes


def native(cells):
    out = ['(format: "iclp-layout", format_version: 1, name: "random", technology: None, '
           'dbu_per_micron: 1000, layers: ["a", "b"], cells: [']
    for i, shapes in enumerate(cells):
        rects = "".join(
            f'Rect(layer: "{l}", rect: ({x0}, {y0}, {x1}, {y1})),' for l, x0, y0, x1, y1 in shapes
        )
        out.append(f'(name: "c{i}", shapes: [{rects}], instances: []),')
    out.append("])")
    return "".join(out)


def region(shapes, layer):
    r = kdb.Region()
    r.min_coherence = True  # like ICLP, don't join pieces that only touch at a corner
    for l, *box in shapes:
        if l == layer:
            r.insert(kdb.Box(*box))
    r.merge()
    return r


def boxes(pairs):
    return [p.bbox() for p in pairs.each()]


def klayout_drc(shapes):
    a, b = region(shapes, "a"), region(shapes, "b")
    metric = {"metrics": kdb.Region.Euclidian}
    outside_pieces = kdb.Region([p for p in b.each() if not (kdb.Region(p) - a).is_empty()])
    corner_touches = [
        # KLayout sees no gap where two pieces touch at a corner; ICLP says 0.
        kdb.Box(v, v) for v in touching_corners(a)
    ]
    touching = lambda x, y: [p.bbox() for p in (x & y).each()]
    return {
        # Where a shape touches itself at a point, KLayout says zero width and
        # ICLP says zero spacing.
        "a.width": [
            p.bbox() for p in a.width_check(RULES["a.width"][1], **metric).each() if p.distance() > 0
        ],
        "a.space": boxes(a.space_check(RULES["a.space"][1], **metric)) + corner_touches,
        "a.b.space": boxes(a.separation_check(outside_pieces, RULES["a.b.space"][1], **metric))
        + touching(a, outside_pieces),
        "b.in.a": boxes(b.enclosed_check(a, RULES["b.in.a"][1], **metric))
        + [p.bbox() for p in (b - a).each()],
        "a.area": [p.bbox() for p in a.each() if p.area() < RULES["a.area"][1]],
    }


def touching_corners(r):
    """Points where two separate pieces, or two parts of one, meet corner to corner."""
    out = []
    points = {(p.x, p.y) for poly in r.each() for p in poly.each_point_hull()}
    points |= {(p.x, p.y) for poly in r.each() for h in range(poly.holes()) for p in poly.each_point_hole(h)}
    for x, y in points:
        q = [
            not (r & kdb.Region(kdb.Box(x + dx, y + dy, x + dx + 1, y + dy + 1))).is_empty()
            for dx, dy in ((-1, -1), (0, -1), (-1, 0), (0, 0))
        ]
        if q in ([True, False, False, True], [False, True, True, False]):
            out.append(kdb.Point(x, y))
    return out


def near(box, others):
    grown = box.enlarged(1, 1)
    return any(grown.touches(o) for o in others)


def main():
    if len(sys.argv) < 2:
        print(__doc__)
        return 2
    cli = sys.argv[1]
    count = int(sys.argv[2]) if len(sys.argv) > 2 else 2000
    rng = random.Random(int(sys.argv[3]) if len(sys.argv) > 3 else 1)
    cells = [random_cell(rng) for _ in range(count)]
    with tempfile.TemporaryDirectory() as tmp:
        tech, design = os.path.join(tmp, "random.toml"), os.path.join(tmp, "random.iclp")
        with open(tech, "w", encoding="utf-8") as f:
            f.write(technology())
        with open(design, "w", encoding="utf-8") as f:
            f.write(native(cells))
        run = subprocess.run(
            [cli, "drc", "--json", "--tech", tech, design], capture_output=True, text=True
        )
        if run.returncode not in (0, 1):
            print(run.stderr)
            return 1
        ours = {c["name"]: c["violations"] for c in json.loads(run.stdout)["cells"]}

    failures = 0
    broken = dict.fromkeys(RULES, 0)
    for i, shapes in enumerate(cells):
        theirs = klayout_drc(shapes)
        for rule in RULES:
            mine = [
                kdb.Box(*m) for v in ours[f"c{i}"] if v["rule"] == rule for m in v["markers"]
            ]
            broken[rule] += bool(theirs[rule])
            extra = [b for b in mine if not near(b, theirs[rule])]
            missed = [b for b in theirs[rule] if not near(b, mine)]
            if extra or missed:
                failures += 1
                if failures <= 10:
                    print(f"FAIL cell {i}, {rule}: only ICLP {[str(b) for b in extra]}, "
                          f"only KLayout {[str(b) for b in missed]}\n     shapes {shapes}")
    summary = ", ".join(f"{r} {n}" for r, n in broken.items())
    print(f"{count} random cells, {failures} disagreements (cells breaking each rule: {summary})")
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main())
