# SPDX-License-Identifier: GPL-2.0-or-later
"""Prints a line about each design: how big it is, and whether it keeps the rules.

    python report.py ../*.iclp
"""

import sys

import iclp


def main() -> None:
    print(f"{'design':<24}{'transistors':>12}{'area, um2':>12}  rules")
    for path in sys.argv[1:]:
        # Micrometres, so that different technologies can be compared.
        cell = iclp.open(path, unit="um").top
        x0, y0, x1, y1 = cell.box or (0, 0, 0, 0)
        area = (x1 - x0) * (y1 - y0)
        mistakes = [p for p in cell.check() if not p.advice]
        rules = f"{len(mistakes)} broken" if mistakes else "all kept"
        print(f"{cell.name:<24}{len(cell.transistors()):>12}{area:>12.1f}  {rules}")


if __name__ == "__main__":
    main()
