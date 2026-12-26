# SPDX-License-Identifier: GPL-2.0-or-later
"""Builds a 4-bit counter out of nothing but NAND gates, and draws all its wires.

Every row is one bit. Under its gates is a channel, with a metal1 track for each wire, and
metal2 goes down to it from the gates. On the left, metal2 joins the rows.
"""

import collections
import pathlib
import sys

import iclp

EXAMPLES = pathlib.Path(__file__).resolve().parents[1]
BITS = 4
PITCH = 8  # from one wire to the next, in lambda


class Row(list):
    """Gates side by side: the names of the wires at their A, B and Y."""

    def __init__(self, bit):
        super().__init__()
        self.bit = bit

    def nand(self, a, b, y=None):
        y = y or f"n{self.bit}.{len(self)}"
        self.append((a, b, y))
        return y

    def inverse(self, a, y=None):
        return self.nand(a, a, y)

    def xor(self, a, b):
        both = self.nand(a, b)
        return self.nand(self.nand(a, both), self.nand(both, b))

    def latch(self, d, is_open, q):
        """Q follows D while it is open, and remembers it otherwise."""
        put = self.nand(d, is_open)
        clear = self.nand(put, is_open)
        other = f"not {q}"
        self.nand(put, other, q)
        self.nand(q, clear, other)

    def flip_flop(self, d, q):
        """Two latches, of which one is open at a time. So Q only changes when CLK rises."""
        self.latch(d, self.inverse("CLK"), f"{q}.first")
        self.latch(f"{q}.first", "CLK", q)


def counter(bits):
    """The rows of gates. A bit flips if all the bits below it are 1."""
    rows = []
    for i in range(bits):
        row = Row(i)
        if i == 0:
            row.inverse("RST", "RUN")
            total = row.inverse("Q0")
        else:
            total = row.xor(f"Q{i}", f"C{i}")
        row.flip_flop(row.inverse(row.nand(total, "RUN")), f"Q{i}")
        if i == 0:
            row.inverse(row.inverse("Q0"), "C1")
        elif i + 1 < bits:
            row.inverse(row.nand(f"Q{i}", f"C{i}"), f"C{i + 1}")
        rows.append(row)
    return rows


def draw(cell, rows):
    nand = cell.design["nand2"]
    _, _, wide, tall = nand.box
    pin_at = [nand.labels(name)[0].at for name in "ABY"]
    used = collections.Counter(net for row in rows for net in {n for gate in row for n in gate})
    trunks = ["GND", "VDD"] + sorted(net for net, times in used.items() if times > 1)
    trunk_x = {net: -PITCH * (i + 1) for i, net in enumerate(trunks)}
    ends = collections.defaultdict(list)
    named = set()

    top = 0
    for row in rows:
        # Where each wire has to reach, from left to right.
        stops = collections.defaultdict(list)
        for i, gate in enumerate(row):
            for net, (x, y) in zip(gate, pin_at):
                stops[net].append((i * wide + x, y))
        tracks = []  # how far each has been used
        for net in sorted(stops, key=lambda n: trunk_x.get(n, min(stops[n])[0])):
            left = trunk_x.get(net, min(stops[net])[0])
            right = max(stops[net])[0]
            free = [i for i, end in enumerate(tracks) if end + PITCH <= left]
            track = free[0] if free else len(tracks)
            tracks[track:track + 1] = [right]
            y = top - PITCH * (track + 1)
            cell.draw_wire("metal1", [(left, y), (right, y)], width=4)
            for x, pin_y in stops[net]:
                cell.place_contacts("via1", "metal1", at=(x, top + pin_y))
                cell.place_contacts("via1", "metal1", at=(x, y))
                cell.draw_wire("metal2", [(x, top + pin_y), (x, y)], width=4)
            if net in trunk_x:
                ends[net].append((left, y))
            if net not in named and (net in ("CLK", "RST") or net[0] == "Q" and net[1:].isdigit()):
                named.add(net)
                cell.label(net, "metal1", left, y)
        for i in range(len(row)):
            cell.place(nand, (i * wide, top))
        for net, y in ("GND", 2), ("VDD", tall - 2):
            cell.draw_wire("metal1", [(trunk_x[net], top + y), (0, top + y)], width=4)
            ends[net].append((trunk_x[net], top + y))
        top -= PITCH * (len(tracks) + 1) + tall
    for net, places in ends.items():
        for x, y in places:
            cell.place_contacts("via1", "metal1", at=(x, y))
        ys = [y for _, y in places]
        x = trunk_x[net]
        cell.draw_wire("metal2", [(x, min(ys)), (x, max(ys))], width=4)
        if net in ("GND", "VDD"):
            cell.label(net, "metal1", *places[0])


design = iclp.open(EXAMPLES / "nand2.iclp")
cell = design.new_cell("counter4")
draw(cell, counter(BITS))
print(len(cell.transistors()), "transistors, and", len(cell.check()), "broken design rules")

sim = cell.simulator()
sim.set(RST=1)
sim.tick()
sim.set(RST=0)
for _ in range(20):
    print(sim.number("Q"), end=" ")
    sim.tick()
print()

path = sys.argv[1] if len(sys.argv) > 1 else "counter4.iclp"
design.save(path)
print("saved", path)
