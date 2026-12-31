#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-2.0-or-later
"""Check that ICLP and KLayout find the same circuit in a layout.

Both work out which shapes are joined and where the transistors are, in the
example designs and in random ones. They must agree on every wire (the area it
covers on every layer, and its names) and on every transistor (its kind, width
and length, and the wires at its gate, source and drain).

KLayout also reads the SPICE netlist ICLP writes for each example, and must find
that it is the same circuit as the one it worked out itself.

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
GDS = {"ndiff": 2, "pdiff": 3, "tap": 20, "poly": 4, "contact": 5, "metal1": 6, "via1": 7, "metal2": 8}
JOINS = [
    ("contact", ["ndiff", "pdiff", "tap", "poly", "metal1"]),
    ("via1", ["metal1", "metal2"]),
]


DEVICES = {"nmos": "ndiff", "pmos": "pdiff"}


def klayout_circuit(path):
    """The circuit of the only top cell, and KLayout's own netlist of it."""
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
    gates = {}
    # Diffusion under poly is a transistor's channel, not a wire.
    for device, name in DEVICES.items():
        gates[device] = l2n.make_layer(name + "_gate")
        gates[device].insert(layers[name] & poly)
        cut = l2n.make_layer(name + "_cut")
        cut.insert(layers[name] - poly)
        layers[name] = cut
        l2n.extract_devices(
            kdb.DeviceExtractorMOS3Transistor(device),
            {"SD": cut, "G": gates[device], "P": poly},
        )
    for name, region in layers.items():
        l2n.connect(region)
        l2n.connect(region, labels[name])
    for via, others in JOINS:
        for other in others:
            l2n.connect(layers[via], layers[other])
    l2n.extract_netlist()
    netlist = l2n.netlist()
    nets = {}
    circuit = netlist.circuit_by_name(top.name)
    for net in circuit.each_net() if circuit else []:
        areas = []
        for name, region in layers.items():
            area = l2n.shapes_of_net(net, region, True).merged().area()
            if area:
                areas.append((name, area))
        if areas:
            names = sorted(set(net.name.split(","))) if net.name else []
            nets[net.cluster_id] = (names, tuple(sorted(areas)))
    transistors = []
    for d in circuit.each_device() if circuit else []:
        at = [nets[d.net_for_terminal(t).cluster_id] for t in "SGD"]
        # The length is the area divided by the width. Areas are whole numbers,
        # so comparing those avoids rounding.
        w, l = (d.parameter(p) * 1000 for p in "WL")
        size = [round(2 * w), round(w * l)]
        # Source and drain can be either way round.
        transistors.append((d.device_class().name, *size, at[1], sorted([at[0], at[2]])))
    return (sorted(nets.values()), sorted(transistors)), netlist.dup()


def iclp_circuit(cli, path):
    text = subprocess.run([cli, "nets", "--json", path], check=True, capture_output=True, text=True)
    [cell] = json.loads(text.stdout)["cells"]
    nets = [(n["names"], tuple(sorted(n["area_dbu2"].items()))) for n in cell["nets"]]
    transistors = [
        (
            t["kind"],
            round(2 * t["width_dbu"]),
            round(t["width_dbu"] * t["length_dbu"]),
            nets[t["gate"]],
            sorted([nets[t["source"]], nets[t["drain"]]]),
        )
        for t in cell["transistors"]
    ]
    return sorted(nets), sorted(transistors)


class ThreeTerminals(kdb.NetlistSpiceReaderDelegate):
    """Reads transistors without their body, which the layout doesn't show."""

    def element(self, circuit, el, name, model, value, nets, params):
        cls = circuit.netlist().device_class_by_name(model)
        if cls is None:
            cls = kdb.DeviceClassMOS3Transistor()
            cls.name = model
            circuit.netlist().add(cls)
        device = circuit.create_device(cls, name)
        for terminal, net in zip("DGS", nets):
            device.connect_terminal(terminal, net)
        for p in "WL":
            device.set_parameter(p, params[p] * 1e6)
        return True


def same_netlist(cli, path, expected, tmp):
    """Whether the SPICE netlist ICLP writes is the circuit KLayout found."""
    sp = os.path.join(tmp, "design.sp")
    subprocess.run([cli, "netlist", path, sp], check=True, capture_output=True)
    written = kdb.Netlist()
    written.read(sp, kdb.NetlistSpiceReader(ThreeTerminals()))
    [circuit] = written.each_circuit()
    [other] = expected.each_circuit()
    pins = sorted(p.name() for p in circuit.each_pin())
    names = sorted(n.name.upper() for n in other.each_net() if n.name)
    comparer = kdb.NetlistComparer()
    comparer.same_circuits(expected.circuit_by_name(other.name), circuit)
    return comparer.compare(expected, written) and pins == names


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
    bad = wires = transistors = 0
    with tempfile.TemporaryDirectory() as tmp:
        gds = os.path.join(tmp, "design.gds")

        def compare(label):
            ours = iclp_circuit(cli, gds)
            theirs, netlist = klayout_circuit(gds)
            wrong = 0
            for what, a, b in zip(("wires", "transistors"), ours, theirs):
                if a != b:
                    wrong = 1
                    print(f"FAIL {label}: ICLP finds {len(a)} {what} and KLayout {len(b)}")
                    for n in [n for n in a if n not in b][:3]:
                        print(f"  only ICLP:    {n}")
                    for n in [n for n in b if n not in a][:3]:
                        print(f"  only KLayout: {n}")
            return [len(x) for x in ours], wrong, netlist

        for d in designs:
            info = subprocess.run([cli, "info", "--json", d], check=True, capture_output=True, text=True)
            info = json.loads(info.stdout)
            technology = info["technology"]
            if not any(c["flat_shapes"] for c in info["cells"]):
                print(f"skip {d}: it is only a schematic")
                continue
            if technology in ("sky130", "gf180mcu"):
                print(f"skip {d}: check_{technology}.py is for its technology")
                continue
            subprocess.run([cli, "convert", d, gds], check=True, capture_output=True)
            (n, m), wrong, netlist = compare(d)
            if not wrong and not same_netlist(cli, gds, netlist, tmp):
                wrong = 1
                print(f"FAIL {d}: the SPICE netlist is a different circuit")
            bad += wrong
            if not wrong:
                print(f"ok   {d}: {n} wires, {m} transistors, same netlist")
        for seed in range(count):
            random_design(random.Random(seed), gds)
            (n, m), wrong, _ = compare(f"random design {seed}")
            wires += n
            transistors += m
            bad += wrong
    print(
        f"{count} random designs with {wires} wires and {transistors} transistors; "
        f"{bad} designs differ"
    )
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
