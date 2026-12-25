# SPDX-License-Identifier: GPL-2.0-or-later
"""A ring oscillator with as many stages as you like, for iclp-edu."""

import iclp

WIDE = 22  # from one NOT gate to the next, in lambda


@iclp.generator
def not_gate(cell):
    """A NOT gate that joins others like it, side by side."""
    cell.place_transistor("nmos", at=(0, 0))
    cell.place_transistor("pmos", at=(0, 30))
    cell.draw_wire("poly", [(0, 4), (0, 26)])
    cell.place_contacts("contact", "poly", at=(-3, 13))
    cell.draw_wire("metal1", [(4, 0), (4, 30)], width=4)

    cell.draw_box("metal1", -11, -12, 11, -8)
    cell.draw_wire("metal1", [(-4, 0), (-4, -10)], width=4)
    cell.place_tap("nmos", at=(6, -10))
    cell.draw_box("metal1", -11, 42, 11, 46)
    cell.draw_wire("metal1", [(-4, 30), (-4, 44)], width=4)
    cell.place_tap("pmos", at=(6, 44))
    cell.draw_box("nwell", -11, 23, 11, 49)


@iclp.generator(stages=range(3, 64, 2))
def ring_oscillator(cell, stages=5):
    """An odd number of NOT gates in a ring, so it never comes to rest. More stages make it
    slower."""
    for i in range(stages):
        not_gate.place(cell, (i * WIDE, 0), name=f"N{i + 1}")
        if i > 0:
            cell.draw_wire("metal1", [(i * WIDE - 18, 13), (i * WIDE - 3, 13)], width=4)

    # The way back goes over the others, on metal2.
    end = (stages - 1) * WIDE + 4
    cell.place_contacts("via1", "metal1", at=(-3, 13))
    cell.place_contacts("via1", "metal1", at=(end, 13))
    cell.draw_wire("metal2", [(-3, 13), (end, 13)], width=4)

    cell.label("OUT", "metal1", end, 20)
    cell.label("GND", "metal1", 0, -10)
    cell.label("VDD", "metal1", 0, 44)
