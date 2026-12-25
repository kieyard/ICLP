# SPDX-License-Identifier: GPL-2.0-or-later
"""Draws an inverter, checks everything about it, and saves it.

    python inverter.py [inverter.iclp]
"""

import sys

import iclp


def draw(design: iclp.Design) -> iclp.Cell:
    """Two transistors, one above the other. All numbers are in lambda."""
    cell = design.new_cell("inverter")
    cell.place_transistor("nmos", at=(0, 0))
    cell.place_transistor("pmos", at=(0, 30))

    # One wire joins the gates, with a contact for the input.
    cell.draw_wire("poly", [(0, 4), (0, 26)])
    cell.place_contacts("contact", "poly", at=(-3, 13))
    cell.label("A", "metal1", -3, 13)

    # Another joins the drains, which are on the right. That is the output.
    cell.draw_wire("metal1", [(4, 0), (4, 30)], width=4)
    cell.label("Y", "metal1", 4, 15)

    # The sources go to the supplies, and so does the silicon below.
    cell.draw_box("metal1", -11, -12, 11, -8)
    cell.draw_wire("metal1", [(-4, 0), (-4, -10)], width=4)
    cell.place_tap("nmos", at=(6, -10))
    cell.label("GND", "metal1", -9, -10)

    cell.draw_box("metal1", -11, 42, 11, 46)
    cell.draw_wire("metal1", [(-4, 30), (-4, 44)], width=4)
    cell.place_tap("pmos", at=(6, 44))
    cell.label("VDD", "metal1", -9, 44)
    cell.draw_box("nwell", -11, 23, 11, 49)
    return cell


def main() -> None:
    design = iclp.Design("iclp-edu")
    cell = draw(design)

    problems = cell.check() + cell.circuit_problems()
    for problem in problems:
        print(problem)
    print("design rules:", "broken" if problems else "all kept")

    print("circuit:", "an inverter" if cell.compare("inverter") else "something else")
    print()
    print(cell.truth_table())

    if len(sys.argv) > 1:
        design.save(sys.argv[1])
        print()
        print("saved", sys.argv[1])


if __name__ == "__main__":
    main()
