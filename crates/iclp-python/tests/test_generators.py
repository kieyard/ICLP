# SPDX-License-Identifier: GPL-2.0-or-later
"""Cells that are drawn from a few numbers."""

import json
import os
import pathlib
import subprocess
import sys
import tempfile
import unittest

import iclp

EXAMPLES = pathlib.Path(__file__).resolve().parents[3] / "examples/python/generators"
sys.path.append(str(EXAMPLES))

import guard_ring  # noqa: E402
import ring_oscillator  # noqa: E402


@iclp.generator(layer=["metal1", "metal2"])
def bar(cell, long=10, wide=4.0, layer="metal1", label=False):
    """A bar."""
    cell.draw_box(layer, 0, 0, long, wide)
    if label:
        cell.label("BAR", layer, 1, 1)


class Generators(unittest.TestCase):
    def setUp(self):
        self.design = iclp.Design()
        self.cell = self.design.new_cell("cell")

    def names(self):
        return sorted(c.name for c in self.design)

    def test_making_and_changing(self):
        a = bar.place(self.cell, (5, 5), long=20, rotate=90)
        self.assertEqual(a.box, (1, 5, 5, 25))
        self.assertEqual(bar.values(a), {"long": 20, "wide": 4.0, "layer": "metal1", "label": False})
        b = bar.place(self.cell, long=20, wide=4)
        self.assertEqual(a.cell, b.cell)
        bar.change(a, layer="metal2", label=True)
        self.assertEqual(bar.values(a.cell)["long"], 20)
        self.assertEqual((a.cell.shapes()[0].layer, b.cell.shapes()[0].layer), ("metal2", "metal1"))
        self.assertEqual(len(self.names()), 3)
        a.remove()
        b.remove()
        self.assertEqual(self.names(), ["cell"])
        self.assertIsNone(bar.values(self.cell))
        self.assertIsNone(ring_oscillator.not_gate.values(bar.make(self.design)))

    def test_it_is_saved_with_the_design(self):
        placed = bar.place(self.cell, long=3)
        with tempfile.TemporaryDirectory() as folder:
            path = pathlib.Path(folder) / "a.iclp"
            self.design.save(path)
            again = iclp.open(path)
        self.assertEqual(bar.values(again["cell"].placed()[0]), bar.values(placed))

    def test_mistakes(self):
        for values, why in [
            ({"long": 2.5}, "a whole number"),
            ({"long": True}, "a whole number"),
            ({"wide": float("nan")}, "ordinary number"),
            ({"layer": "poly"}, "can be 'metal1', 'metal2'"),
            ({"label": 1}, "True or False"),
        ]:
            with self.assertRaisesRegex(ValueError, why):
                bar.place(self.cell, **values)
        with self.assertRaisesRegex(TypeError, "no parameter 'length'"):
            bar.place(self.cell, length=3)
        with self.assertRaisesRegex(ValueError, "from 3 to 63 in steps of 2"):
            ring_oscillator.ring_oscillator.place(self.cell, stages=6)

        @iclp.generator
        def empty(cell):
            pass

        @iclp.generator
        def outside(cell):
            cell.design.new_cell("more").draw_box("metal1", 0, 0, 5, 5)

        with self.assertRaisesRegex(iclp.Error, "drew nothing"):
            empty.make(self.design)
        with self.assertRaisesRegex(iclp.Error, "made the cell 'more'"):
            outside.make(self.design)
        # None of them left anything behind.
        self.assertEqual(self.names(), ["cell"])

    def test_functions_that_wont_do(self):
        with self.assertRaisesRegex(TypeError, "needs a default"):
            iclp.generator(lambda cell, n: None)
        with self.assertRaisesRegex(TypeError, "can't be called 'rows'"):
            iclp.generator(lambda cell, rows=1: None)
        with self.assertRaisesRegex(TypeError, "no parameter 'm'"):
            iclp.generator(m=[1])(lambda cell, n=1: None)
        with self.assertRaisesRegex(ValueError, "can't be 4"):
            iclp.generator(n=range(3))(lambda cell, n=4: None)

    def test_ring_oscillators(self):
        for stages in (3, 5, 11):
            cell = ring_oscillator.ring_oscillator.make(self.design, stages=stages)
            self.assertEqual(cell.check(), [])
            self.assertEqual(cell.circuit_problems(), [])
            transistors = cell.transistors()
            self.assertEqual(len(transistors), 2 * stages)
            # Every gate drives the next one, and the last drives the first.
            nets = {n.name for n in cell.nets()}
            self.assertEqual(len(nets - {"VDD", "GND"}), stages)

    def test_guard_rings(self):
        for width, height, supply in [(10, 10, "GND"), (11, 37, "VDD"), (63, 17, "GND"), (40, 40, "VDD")]:
            cell = guard_ring.guard_ring.make(self.design, width=width, height=height, supply=supply)
            self.assertEqual(cell.check(), [])
            self.assertEqual(cell.circuit_problems(), [])
        ring = ring_oscillator.ring_oscillator.place(self.cell, (7, 9))
        around = guard_ring.around(self.cell, ring)
        self.assertEqual(self.cell.check(), [])
        self.assertLess(around.box[0], ring.box[0])


class InTheApp(unittest.TestCase):
    """The messages that the app sends and gets."""

    def ask(self, folder, *orders):
        done = subprocess.run(
            [sys.executable, "-c", "import iclp._app; iclp._app.main()"],
            input="".join(json.dumps(o) + "\n" for o in [{"list": str(folder)}, *orders]),
            capture_output=True,
            encoding="utf-8",
            env={**os.environ, "PYTHONPATH": os.pathsep.join([*sys.path[1:], str(folder)])},
            timeout=60,
        )
        return [json.loads(line) for line in done.stdout.splitlines()][1:]

    def test_the_examples(self):
        with tempfile.TemporaryDirectory() as out:
            result = pathlib.Path(out) / "made.iclp"
            make = {"generator": "python:guard_ring.guard_ring", "technology": "iclp-edu", "result": str(result)}
            found, made, bad = self.ask(
                EXAMPLES,
                {"make": 1, "values": {"width": 30}, **make},
                {"make": 2, "values": {"width": 3}, **make},
            )
            self.assertEqual(made, {"made": 1, "cell": "guard_ring_30_40_GND"})
            self.assertEqual(iclp.open(result).top.name, made["cell"])
        self.assertEqual(bad, {"made": 2, "why": "the space inside has to be at least 10 by 10"})
        self.assertEqual(found["broken"], [])
        self.assertEqual([g["name"] for g in found["generators"]], ["guard_ring", "not_gate", "ring_oscillator"])
        ring = found["generators"][2]
        self.assertEqual(ring["parameters"], [{"name": "stages", "default": 5, "whole": True, "range": [3, 63, 2]}])

    def test_files_that_are_no_good(self):
        with tempfile.TemporaryDirectory() as folder:
            files = {
                "a-b.py": "",
                "json.py": "",
                "late.py": "import iclp\n\n1 / 0\n",
                "typo.py": "import iclp\ndef f(:\n",
                "fine.py": "import iclp\n@iclp.generator\ndef f(cell, n=1):\n    cell.nope\n",
            }
            for name, text in files.items():
                (pathlib.Path(folder) / name).write_text(text)
            found, made = self.ask(
                folder, {"make": 1, "generator": "python:fine.f", "values": {}, "technology": "iclp-edu", "result": "x"}
            )
        broken = dict(found["broken"])
        self.assertIn("letters, digits", broken["a-b.py"])
        self.assertIn("that name already", broken["json.py"])
        self.assertEqual(broken["late.py"], "late.py, line 3: ZeroDivisionError: division by zero")
        self.assertIn("Line 2", broken["typo.py"])
        self.assertEqual([g["name"] for g in found["generators"]], ["f"])
        self.assertIn("fine.py, line 4", made["why"])
