# SPDX-License-Identifier: GPL-2.0-or-later
"""Checks a design with rules of its own, along with the usual ones.

    python own_check.py ../adder2.iclp

A check is a function. It takes a cell, and returns the places that are wrong.
"""

import sys

import iclp


def lonely_contact(cell: iclp.Cell) -> iclp.Region:
    """A contact on its own. If it fails then so does the chip, so use two."""
    metal = cell.region("metal1")
    contacts = cell.region("contact")
    alone = cell.design.region()
    for wire in metal.pieces():
        inside = contacts & wire
        if len(inside.pieces()) == 1:
            alone |= inside
    return alone


def narrow_supply(cell: iclp.Cell) -> list[iclp.Problem]:
    """Looks at each wire by its name, which a design rule can't do."""
    problems = []
    for net in cell.nets():
        if net.name not in ("VDD", "GND"):
            continue
        thin = net.regions.get("metal1", cell.design.region()).narrower_than(4)
        if thin:
            problems.append(
                iclp.Problem(
                    "narrow_supply",
                    f"{net.name} is less than 4 wide in places.",
                    why="Supplies carry the current of every gate.",
                    where=thin,
                )
            )
    return problems


def main() -> None:
    design = iclp.open(sys.argv[1])
    problems = design.top.check(lonely_contact, narrow_supply)
    for problem in problems[:10]:
        print(problem)
    print(len(problems), "problems")


if __name__ == "__main__":
    main()
