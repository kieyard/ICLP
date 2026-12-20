#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-2.0-or-later
"""Check that KLayout sees exactly the design ICLP meant to export.

For each source design (.iclp, .txt or .gds), ICLP converts it to GDSII and
KLayout reads the result. What `iclp-cli info --json` reports for the
*source* must match what KLayout sees in the export: cell names, top cells,
bounding boxes, flattened shape counts, the merged area of every layer in
every cell, and, for top cells, the geometry itself (an XOR that must be
empty, so an instance mirrored the wrong way fails). This checks the writer.

Then KLayout writes the layout out again and ICLP reads KLayout's file; that
must match the source too, which checks the reader against an independent
writer.

Usage:
    pip install klayout
    python scripts/check_with_klayout.py path/to/iclp-cli design.iclp [more designs ...]
"""

import json
import os
import subprocess
import sys
import tempfile

import klayout.db as kdb


def iclp_info(cli, path):
    out = subprocess.run(
        [cli, "info", "--json", "--geometry", path], check=True, capture_output=True, text=True
    ).stdout
    return json.loads(out)


def iclp_summary(info):
    """{cell: (top, bbox, flat_shapes, {gds_layer: area})} from iclp-cli."""
    return {
        c["name"]: (
            c["top"],
            tuple(c["bbox"]) if c["bbox"] else None,
            c["flat_shapes"],
            {l["gds"]: l["area_dbu2"] for l in c["layers"]},
        )
        for c in info["cells"]
    }


def klayout_summary(path):
    layout = kdb.Layout()
    layout.read(path)
    tops = {c.cell_index() for c in layout.top_cells()}
    out = {}
    for cell in layout.each_cell():
        areas = {}
        flat = 0
        for li in layout.layer_indexes():
            info = layout.get_info(li)
            it = cell.begin_shapes_rec(li)
            while not it.at_end():
                flat += 1
                it.next()
            region = kdb.Region(cell.begin_shapes_rec(li))
            region.merge()
            area = region.area()
            if area:
                areas[f"{info.layer}/{info.datatype}"] = area
        box = cell.bbox()
        bbox = None if box.empty() else (box.left, box.bottom, box.right, box.top)
        out[cell.name] = (cell.cell_index() in tops, bbox, flat, areas)
    return out, layout


def geometry_problems(info, layout):
    """Layers of top cells where ICLP's and KLayout's flattened shapes differ."""
    problems = []
    for c in info["cells"]:
        if not c["top"]:
            continue
        cell = layout.cell(c["name"])
        for l in c["layers"]:
            if "rects" not in l:
                continue
            ours = kdb.Region()
            for x0, y0, x1, y1 in l["rects"]:
                ours.insert(kdb.Box(x0, y0, x1, y1))
            layer, datatype = (int(v) for v in l["gds"].split("/"))
            li = layout.find_layer(layer, datatype)
            theirs = kdb.Region(cell.begin_shapes_rec(li)) if li is not None else kdb.Region()
            diff = ours ^ theirs
            if not diff.is_empty():
                problems.append(
                    f"cell {c['name']} layer {l['name']}: geometry differs over {diff.area()} DBU²"
                )
    return problems


def compare(label, ours, theirs):
    problems = []
    if set(ours) != set(theirs):
        problems.append(f"cells differ: ICLP {sorted(ours)} vs KLayout {sorted(theirs)}")
    for name in sorted(set(ours) & set(theirs)):
        for field, a, b in zip(("top", "bbox", "flat shapes", "areas"), ours[name], theirs[name]):
            if a != b:
                problems.append(f"cell {name}: {field} ICLP {a} vs KLayout {b}")
    for p in problems:
        print(f"  FAIL {label}: {p}")
    return not problems


def main():
    if len(sys.argv) < 3:
        print(__doc__)
        return 2
    cli, sources = sys.argv[1], sys.argv[2:]
    ok = True
    print(f"KLayout {getattr(kdb, '__version__', '')}".strip())
    for source in sources:
        info = iclp_info(cli, source)
        ours = iclp_summary(info)
        with tempfile.TemporaryDirectory() as tmp:
            exported = os.path.join(tmp, "iclp.gds")
            subprocess.run([cli, "convert", source, exported], check=True, capture_output=True)
            theirs, layout = klayout_summary(exported)
            good = compare("KLayout reading ICLP's export", ours, theirs)
            for p in geometry_problems(info, layout):
                print(f"  FAIL geometry in ICLP's export: {p}")
                good = False

            rewritten = os.path.join(tmp, "klayout.gds")
            layout.write(rewritten)
            back_info = iclp_info(cli, rewritten)
            good &= compare("ICLP reading KLayout's file", iclp_summary(back_info), theirs)
            back_layout = kdb.Layout()
            back_layout.read(rewritten)
            for p in geometry_problems(back_info, back_layout):
                print(f"  FAIL geometry in KLayout's file: {p}")
                good = False

        cells = len(ours)
        shapes = sum(v[2] for v in ours.values() if v[0])
        print(f"{'ok  ' if good else 'FAIL'} {source}: {cells} cells, {shapes} flattened shapes in top cells")
        ok &= good
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
