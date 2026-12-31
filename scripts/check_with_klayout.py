#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-2.0-or-later
"""Check that KLayout sees exactly the design ICLP meant to export.

For each source design (.iclp, .txt, .gds or .oas), ICLP converts it to GDSII and
KLayout reads the result. What `iclp-cli info --json` reports for the
*source* must match what KLayout sees in the export: cell names, top cells,
bounding boxes, flattened shape counts, the merged area of every layer in
every cell, labels, and, for top cells, the geometry itself (an XOR that must be
empty, so an instance mirrored the wrong way fails). This checks the writer.

Then KLayout writes the layout out again and ICLP reads KLayout's file; that
must match the source too, which checks the reader against an independent
writer.

The same is done with OASIS files. The geometry must also survive a trip through CIF, both ways, if the technology has
names for that format.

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

# The short names in technologies/iclp-edu.toml.
CIF_NAMES = {
    "nwell": "NW", "ndiff": "ND", "pdiff": "PD", "tap": "TP", "poly": "PO",
    "contact": "CO", "metal1": "M1", "via1": "V1", "metal2": "M2",
}


def iclp_info(cli, path):
    out = subprocess.run(
        [cli, "info", "--json", "--geometry", path], check=True, capture_output=True, text=True
    ).stdout
    return json.loads(out)


def iclp_summary(info):
    """{cell: (top, bbox, flat_shapes, {gds_layer: area}, labels)} from iclp-cli."""
    return {
        c["name"]: (
            c["top"],
            tuple(c["bbox"]) if c["bbox"] else None,
            c["flat_shapes"],
            {l["gds"]: l["area_dbu2"] for l in c["layers"]},
            sorted((l["text"], l["gds"], *l["at"]) for l in c["labels"]),
        )
        for c in info["cells"]
    }


def klayout_labels(layout, cell, layer_name):
    """Every label written directly in a cell."""
    return sorted(
        (s.text_string, layer_name(layout.get_info(li)), s.text_pos.x, s.text_pos.y)
        for li in layout.layer_indexes()
        for s in cell.shapes(li).each(kdb.Shapes.STexts)
    )


def klayout_box(cell):
    """The bounding box of a cell's shapes. KLayout's own includes labels."""
    box = kdb.Box()
    for li in cell.layout().layer_indexes():
        box += kdb.Region(cell.begin_shapes_rec(li)).bbox()
    return box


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
                flat += not it.shape().is_text()
                it.next()
            region = kdb.Region(cell.begin_shapes_rec(li))
            region.merge()
            area = region.area()
            if area:
                areas[f"{info.layer}/{info.datatype}"] = area
        box = klayout_box(cell)
        bbox = None if box.empty() else (box.left, box.bottom, box.right, box.top)
        labels = klayout_labels(layout, cell, lambda i: f"{i.layer}/{i.datatype}")
        out[cell.name] = (cell.cell_index() in tops, bbox, flat, areas, labels)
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


def cif_problems(cli, info, layout, tmp):
    """Differences after ICLP writes CIF and KLayout reads it, and back again."""
    source = os.path.join(tmp, "iclp.gds")
    ours, theirs = os.path.join(tmp, "iclp.cif"), os.path.join(tmp, "klayout.cif")
    subprocess.run([cli, "convert", source, ours], check=True, capture_output=True)
    seen = kdb.Layout()
    seen.read(ours)
    problems = []
    if {c.name for c in seen.each_cell()} != {c["name"] for c in info["cells"]}:
        problems.append("KLayout sees different cells in ICLP's CIF")
    seen.write(theirs)
    back = iclp_info(cli, theirs)
    for c in info["cells"]:
        same = next((b for b in back["cells"] if b["name"] == c["name"]), None)
        if same is None:
            problems.append(f"cell {c['name']} is missing from KLayout's CIF")
            continue
        labels = sorted((l["text"], CIF_NAMES[l["layer"]], *l["at"]) for l in c["labels"])
        if klayout_labels(seen, seen.cell(c["name"]), lambda i: i.name) != labels:
            problems.append(f"cell {c['name']}: KLayout sees different labels in ICLP's CIF")
        if sorted((l["text"], CIF_NAMES[l["layer"]], *l["at"]) for l in same["labels"]) != labels:
            problems.append(f"cell {c['name']}: the labels differ in KLayout's CIF")
        for l in c["layers"]:
            numbers = [int(v) for v in l["gds"].split("/")]
            want = kdb.Region(layout.cell(c["name"]).begin_shapes_rec(layout.find_layer(*numbers)))
            name = CIF_NAMES[l["name"]]
            li = next((i for i in seen.layer_indexes() if seen.get_info(i).name == name), None)
            got = kdb.Region() if li is None else kdb.Region(seen.cell(c["name"]).begin_shapes_rec(li))
            if not (want ^ got).is_empty():
                problems.append(f"cell {c['name']} layer {l['name']}: KLayout sees different shapes")
            areas = {b["name"]: b["area_dbu2"] for b in same["layers"]}
            if areas.get(l["name"]) != l["area_dbu2"]:
                problems.append(f"cell {c['name']} layer {l['name']}: area differs in KLayout's CIF")
    return problems


def compare(label, ours, theirs):
    problems = []
    if set(ours) != set(theirs):
        problems.append(f"cells differ: ICLP {sorted(ours)} vs KLayout {sorted(theirs)}")
    for name in sorted(set(ours) & set(theirs)):
        for field, a, b in zip(("top", "bbox", "flat shapes", "areas", "labels"), ours[name], theirs[name]):
            if a != b:
                problems.append(f"cell {name}: {field} ICLP {a} vs KLayout {b}")
    for p in problems:
        print(f"  FAIL {label}: {p}")
    return not problems


def round_trip(cli, source, info, exported):
    """Whether KLayout and ICLP see the same in a file that ICLP exports, and in
    the one that KLayout makes of it."""
    subprocess.run([cli, "convert", source, exported], check=True, capture_output=True)
    ending = os.path.splitext(exported)[1]
    theirs, layout = klayout_summary(exported)
    good = compare(f"KLayout reading ICLP's {ending}", iclp_summary(info), theirs)
    for p in geometry_problems(info, layout):
        print(f"  FAIL geometry in ICLP's {ending}: {p}")
        good = False

    rewritten = os.path.join(os.path.dirname(exported), "klayout" + ending)
    layout.write(rewritten)
    back_info = iclp_info(cli, rewritten)
    good &= compare(f"ICLP reading KLayout's {ending}", iclp_summary(back_info), theirs)
    back_layout = kdb.Layout()
    back_layout.read(rewritten)
    for p in geometry_problems(back_info, back_layout):
        print(f"  FAIL geometry in KLayout's {ending}: {p}")
        good = False
    return good


def main():
    if len(sys.argv) < 3:
        print(__doc__)
        return 2
    cli, sources = sys.argv[1], sys.argv[2:]
    ok = True
    print(f"KLayout {getattr(kdb, '__version__', '')}".strip())
    for source in sources:
        info = iclp_info(cli, source)
        if not any(c["flat_shapes"] for c in info["cells"]):
            print(f"skip {source}: it is only a schematic")
            continue
        ours = iclp_summary(info)
        with tempfile.TemporaryDirectory() as tmp:
            good = True
            for ending in ("gds", "oas"):
                good &= round_trip(cli, source, info, os.path.join(tmp, "iclp." + ending))
            if info["technology"] == "iclp-edu":
                layout = kdb.Layout()
                layout.read(os.path.join(tmp, "iclp.gds"))
                for p in cif_problems(cli, info, layout, tmp):
                    print(f"  FAIL CIF: {p}")
                    good = False

        cells = len(ours)
        shapes = sum(v[2] for v in ours.values() if v[0])
        print(f"{'ok  ' if good else 'FAIL'} {source}: {cells} cells, {shapes} flattened shapes in top cells")
        ok &= good
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
