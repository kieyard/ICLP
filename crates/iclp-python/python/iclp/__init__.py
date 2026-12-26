# SPDX-License-Identifier: GPL-2.0-or-later
"""ICLP from Python: draw, check, compare and simulate chip layouts.

    import iclp

    design = iclp.open("adder.iclp")
    for cell in design:
        for problem in cell.check():
            print(cell.name, problem)

Start with `Design` or `open`. Numbers are in lambda if the technology has one,
and otherwise in micrometres.
"""

from ._native import (
    Cell,
    Comparison,
    Delay,
    Design,
    Error,
    Label,
    Net,
    Placed,
    Problem,
    Region,
    Shape,
    Simulator,
    Speed,
    Transistor,
    TruthTable,
    __version__,
    circuits,
    open,
    technologies,
)
from .generators import Generator, generator

__all__ = [
    "Cell",
    "Comparison",
    "Delay",
    "Design",
    "Error",
    "Generator",
    "Label",
    "Net",
    "Placed",
    "Problem",
    "Region",
    "Shape",
    "Simulator",
    "Speed",
    "Transistor",
    "TruthTable",
    "__version__",
    "circuits",
    "generator",
    "open",
    "technologies",
]
