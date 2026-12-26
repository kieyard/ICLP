#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-2.0-or-later
"""Tests the `iclp` Python package, and runs its examples.

    cargo build -p iclp-python
    python scripts/check_python.py [the folder that cargo built in]

It puts the package together in a temporary folder, so nothing is installed.
"""

import os
import pathlib
import shutil
import subprocess
import sys
import tempfile

ROOT = pathlib.Path(__file__).resolve().parent.parent
# What cargo calls the library on Linux, macOS and Windows, and what Python does.
NAMES = {
    "libiclp_python.so": "_native.abi3.so",
    "libiclp_python.dylib": "_native.abi3.so",
    "iclp_python.dll": "_native.pyd",
}


def main() -> int:
    built = pathlib.Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "target" / "debug"
    library = next((built / n for n in NAMES if (built / n).exists()), None)
    if library is None:
        print(f"there is no library in {built}: run cargo build -p iclp-python", file=sys.stderr)
        return 2
    with tempfile.TemporaryDirectory() as folder:
        package = pathlib.Path(folder) / "iclp"
        skip = shutil.ignore_patterns("__pycache__", "_native.*so", "_native.pyd")
        shutil.copytree(ROOT / "crates/iclp-python/python/iclp", package, ignore=skip)
        shutil.copy(library, package / NAMES[library.name])

        env = {**os.environ, "PYTHONPATH": folder, "PYTHONDONTWRITEBYTECODE": "1"}
        examples = ROOT / "examples"
        designs = [str(p) for p in sorted(examples.glob("*.iclp"))]
        runs = [
            ["-m", "unittest", "discover", "-s", str(ROOT / "crates/iclp-python/tests")],
            [str(examples / "python/inverter.py"), str(pathlib.Path(folder) / "inverter.iclp")],
            [str(examples / "python/counter.py"), str(pathlib.Path(folder) / "counter4.iclp")],
            [str(examples / "python/own_check.py"), str(examples / "adder2.iclp")],
            [str(examples / "python/report.py"), *designs],
        ]
        failed = [r for r in runs if subprocess.run([sys.executable, *r], env=env).returncode]
    for run in failed:
        print("failed:", " ".join(run), file=sys.stderr)
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
