# SPDX-License-Identifier: GPL-2.0-or-later
"""A guard ring around a space of any size, for iclp-edu."""

import iclp

THICK = 6  # lambda


@iclp.generator(supply=["GND", "VDD"])
def guard_ring(cell, width=40, height=40, supply="GND"):
    """Taps and metal all around a space. It keeps the silicon inside at the supply, and
    catches stray current. For PMOS transistors, choose VDD: then there is an n-well too."""
    if width < 10 or height < 10:
        raise ValueError("the space inside has to be at least 10 by 10")
    x0, y0, x1, y1 = -THICK, -THICK, width + THICK, height + THICK
    for layer in ("tap", "metal1"):
        cell.draw_box(layer, x0, y0, x1, 0)
        cell.draw_box(layer, x0, height, x1, y1)
        cell.draw_box(layer, x0, 0, 0, height)
        cell.draw_box(layer, width, 0, x1, height)
    if supply == "VDD":
        cell.draw_box("nwell", x0 - 3, y0 - 3, x1 + 3, y1 + 3)

    # Contacts all along the middle of each side.
    for x in places(x0 + 2, x1 - 4):
        for y in (y0 + 2, height + 2):
            cell.draw_box("contact", x, y, x + 2, y + 2)
    for y in places(4, height - 6):
        for x in (x0 + 2, width + 2):
            cell.draw_box("contact", x, y, x + 2, y + 2)
    cell.label(supply, "metal1", width / 2, y0 + 3)


def places(first, last, step=6):
    """Numbers from the first one to the last, no closer than `step`."""
    steps = max((last - first) // step, 1)
    return sorted({first + (last - first) * i // steps for i in range(steps + 1)})


def around(cell, *things, gap=6, **values):
    """In a script: draws a ring around these shapes or placed cells."""
    boxes = [thing.box for thing in things]
    x0, y0 = min(b[0] for b in boxes) - gap, min(b[1] for b in boxes) - gap
    x1, y1 = max(b[2] for b in boxes) + gap, max(b[3] for b in boxes) + gap
    return guard_ring.place(cell, (x0, y0), width=round(x1 - x0), height=round(y1 - y0), **values)
