#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-2.0-or-later
"""Compare the speed of GF180MCU gates in ICLP with GlobalFoundries' own transistor models.

It works like check_sky130_spice.py. The cells with 3.3 V transistors are from
`gf180mcu_osu_sc_gp9t3v3`, and the ones with 6 V transistors, which get 5 V here, are
from `gf180mcu_fd_sc_mcu7t5v0`.

This needs ngspice and an open_pdks build of gf180mcuC, which isn't part of ICLP. The
package `open_pdks.gf180mcuc` of the conda channel `litex-hub` has it. So it runs by
hand, not in CI.

Usage:
    pip install numpy
    python scripts/check_gf180mcu_spice.py path/to/iclp-cli path/to/gf180mcuC
"""

import os
import re
import sys
import tempfile

import check_sky130_spice as common

TECHNOLOGY = os.path.join(os.path.dirname(__file__), "..", "technologies", "gf180mcu.toml")
LIBRARIES = {
    "gf180mcu_osu_sc_gp9t3v3": (3.3, [
        "inv_1", "inv_4", "nand2_1", "nor2_1", "aoi21_1", "oai21_1", "and2_1", "buf_1",
        "xor2_1", "mux2_1"]),
    "gf180mcu_fd_sc_mcu7t5v0": (5.0, [
        "inv_1", "inv_4", "nand2_1", "nor2_1", "nand3_1", "nor3_1", "nand4_1", "xor2_1",
        "aoi21_1", "and2_1", "buf_1", "mux2_2", "addf_1"]),
}


def models(folder, _):
    """The start of a file that uses GlobalFoundries' models."""
    folder = os.path.join(folder, "libs.tech", "ngspice")
    return (f"* GlobalFoundries' models\n.include {folder}/design.ngspice\n"
            f".lib {folder}/sm141064.ngspice typical\n")


def main():
    if len(sys.argv) != 3:
        print(__doc__)
        return 2
    cli, pdk = (os.path.abspath(p) for p in sys.argv[1:])
    common.WHO, common.MODEL, common.LAYERS = "GlobalFoundries", "", ("comp",)
    common.MICRON, common.SQUARE, common.models = "u", "p", models
    failed = 0
    with tempfile.TemporaryDirectory() as folder:
        for library, (supply, cells) in LIBRARIES.items():
            print(f"\n{library} at {supply} V")
            text = open(TECHNOLOGY, encoding="utf-8").read()
            text = re.sub(r"^supply = .*$", f"supply = {supply}", text, flags=re.M)
            common.TECHNOLOGY = common.NAME = os.path.join(folder, f"{library}.toml")
            with open(common.NAME, "w", encoding="utf-8") as f:
                f.write(text)
            common.SUPPLY, common.PREFIX, common.CELLS = supply, library + "__", cells
            gds = os.path.join(pdk, "libs.ref", library, "gds", library + ".gds")
            sys.argv = [sys.argv[0], cli, gds, pdk]
            failed |= common.main()
    return failed


if __name__ == "__main__":
    sys.exit(main())
