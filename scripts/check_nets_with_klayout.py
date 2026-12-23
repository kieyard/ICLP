#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-2.0-or-later
"""Check that ICLP and KLayout find the same wires in a layout.

Both work out which shapes are joined, in the example designs and in random
ones. They must agree on every wire: how many there are, the area each covers
on every layer, and its names.

Usage:
    pip install klayout
    python scripts/check_nets_with_klayout.py path/to/iclp-cli RANDOM_DESIGNS design.iclp [more ...]
"""

import json
import os
import random
import subprocess
import sys
import tempfile

import klayout.db as kdb

# From technologies/iclp-edu.toml.
GDS = {"ndiff": 2, "pdiff": 3, "poly": 4, "contact": 5, "metal1": 6, "via1": 7, "metal2": 8}
JOINS = [
    ("contact", ["ndiff", "pdiff", "poly", "metal1"]),
    ("via1", ["metal1", "metal2"]),
]


def klayout_nets(path):
    """Sorted [(names, ((layer, area), ...))] for the only top cell."""
    layout = kdb.Layout()
    layout.read(path)
    top = layout.top_cell()
    # Only the labels in the cell itself name its wires, not those in the cells
    # placed in it.
    for cell in layout.each_cell():
        if cell.cell_index() != top.cell_index():
            for li in layout.layer_indexes():
                for text in [s for s in cell.shapes(li).each() if s.is_text()]:
                    text.delete()
    top.flatten(-1, True)
    l2n = kdb.LayoutToNetlist(kdb.RecursiveShapeIterator(layout, top, []))
    layers, labels = {}, {}
    for name, number in GDS.items():
        li = layout.layer(number, 0)
        layers[name] = l2n.make_layer(li, name)
        labels[name] = l2n.make_text_layer(li, name + "_text")
    poly = layers["poly"]
    # Diffusion under poly is a transistor's channel, not a wire.
    for name in ("ndiff", "pdiff"):
        cut = layers[name] - poly
        l2n.register(cut, name + "_cut")
        layers[name] = cut
    for name, region in layers.items():
        l2n.connect(region)
        l2n.connect(region, labels[name])
    for via, others in JOINS:
        for other in others:
            l2n.connect(layers[via], layers[other])
    l2n.extract_netlist()
    out = []
    circuit = l2n.netlist().circuit_by_name(top.name)
    for net in circuit.each_net() if circuit else []:
        areas = []
        for name, region in layers.items():
            area = l2n.shapes_of_net(net, region, True).merged().area()
            if area:
                areas.append((name, area))
        if areas:
            names = sorted(set(net.name.split(","))) if net.name else []
            out.append((names, tuple(sorted(areas))))
    return sorted(out)


def iclp_nets(cli, path):
    text = subprocess.run([cli, "nets", "--json", path], check=True, capture_output=True, text=True)
    [cell] = json.loads(text.stdout)["cells"]
    return sorted((n["names"], tuple(sorted(n["area_dbu2"].items()))) for n in cell["nets"])


def random_design(rng, path):
    """Wires and contacts scattered closely enough to touch often."""
    layout = kdb.Layout()
    top = layout.create_cell("top")
    # KLayout also joins shapes that only touch: a hole along the edge of a
    # wire, or two shapes corner to corner. ICLP doesn't, as nothing would flow
    # there. So each layer has edge positions of its own (by their remainder
    # when divided by 7), and shapes that would meet at a corner are left out.
    # Those cases have tests in crates/iclp-extract.
    span = rng.choice([3000, 6000, 12000]) // 7
    for i, (name, number) in enumerate(GDS.items()):
        shapes = top.shapes(layout.layer(number, 0))
        boxes = []
        for _ in range(rng.randint(5, 60)):
            x, y = 7 * rng.randrange(span) + i, 7 * rng.randrange(span) + i
            long = 7 * rng.randrange(43, 430)
            if name in ("contact", "via1"):
                w = h = 203
            else:
                w, h = rng.choice([(long, 301), (301, long)])
            box = kdb.Box(x, y, x + w, y + h)
            corner = any(
                (box.left == o.right or box.right == o.left)
                and (box.bottom == o.top or box.top == o.bottom)
                for o in boxes
            )
            if not corner:
                boxes.append(box)
                shapes.insert(box)
    layout.write(path)


def main():
    if len(sys.argv) < 3:
        print(__doc__)
        return 2
    cli, count, designs = sys.argv[1], int(sys.argv[2]), sys.argv[3:]
    print(f"KLayout {getattr(kdb, '__version__', '')}".strip())
    bad = total = 0
    with tempfile.TemporaryDirectory() as tmp:
        gds = os.path.join(tmp, "design.gds")

        def compare(label):
            ours, theirs = iclp_nets(cli, gds), klayout_nets(gds)
            if ours == theirs:
                return len(ours), 0
            print(f"FAIL {label}: ICLP finds {len(ours)} wires and KLayout {len(theirs)}")
            for n in [n for n in ours if n not in theirs][:3]:
                print(f"  only ICLP:    {n}")
            for n in [n for n in theirs if n not in ours][:3]:
                print(f"  only KLayout: {n}")
            return len(ours), 1

        for d in designs:
            subprocess.run([cli, "convert", d, gds], check=True, capture_output=True)
            n, wrong = compare(d)
            bad += wrong
            if not wrong:
                print(f"ok   {d}: {n} wires")
        for seed in range(count):
            random_design(random.Random(seed), gds)
            n, wrong = compare(f"random design {seed}")
            total += n
            bad += wrong
    print(f"{count} random designs with {total} wires; {bad} designs differ")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
