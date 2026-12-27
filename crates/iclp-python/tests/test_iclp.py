# SPDX-License-Identifier: GPL-2.0-or-later
"""What scripts can do. Run it with `python scripts/check_python.py`."""

import pathlib
import runpy
import shutil
import tempfile
import threading
import unittest
import warnings

import iclp

ROOT = pathlib.Path(__file__).resolve().parents[3]
EXAMPLES = ROOT / "examples"


def example(name: str) -> iclp.Cell:
    return iclp.open(EXAMPLES / f"{name}.iclp").top


class Drawing(unittest.TestCase):
    def setUp(self):
        self.design = iclp.Design()
        self.cell = self.design.new_cell("cell")

    def test_shapes(self):
        c = self.cell
        box = c.draw_box("metal1", 4, 2, 0, 0)
        self.assertEqual((box.kind, box.layer, box.box), ("box", "metal1", (0, 0, 4, 2)))
        self.assertIsNone(box.width)
        ell = c.draw_polygon("poly", [(0, 0), (6, 0), (6, 2), (2, 2), (2, 8), (0, 8)])
        self.assertEqual((ell.kind, len(ell.points)), ("polygon", 6))
        wire = c.draw_wire("metal1", [(0, 10), (10, 10)], width=4)
        self.assertEqual((wire.kind, wire.width, wire.box), ("wire", 4, (-2, 8, 12, 12)))
        flush = c.draw_wire("metal1", [(0, 20), (10, 20)], 4, square_ends=False)
        self.assertEqual(flush.box, (0, 18, 10, 22))
        self.assertEqual(len(c.shapes()), 4)
        self.assertEqual(len(c.shapes("poly")), 1)
        self.assertEqual(c.shapes("metal2"), [])
        self.assertEqual([s.kind for s in c.shapes(box=(0, 18, 10, 22))], ["wire"])
        self.assertEqual(c.shapes("poly", box=(0, 0, 4, 2)), [])
        box.move(1, 1.5)
        self.assertEqual(box.box, (1, 1.5, 5, 3.5))
        box.remove()
        self.assertEqual(len(c.shapes("metal1")), 2)
        with self.assertRaisesRegex(iclp.Error, "this shape was removed"):
            box.box
        self.assertEqual(repr(box), "<Shape: removed>")

    def test_a_wire_is_as_narrow_as_the_rules_allow(self):
        for layer in ("poly", "metal1", "metal2"):
            cell = self.design.new_cell(layer)
            cell.draw_wire(layer, [(0, 0), (20, 0)])
            self.assertEqual(cell.check(), [])
            cell.draw_wire(layer, [(0, 50), (20, 50)], width=1)
            self.assertIn(f"{layer}.width", [p.rule for p in cell.check()])

    def test_mistakes_are_explained(self):
        c = self.cell
        for wrong, says in [
            (lambda: c.draw_box("metal9", 0, 0, 1, 1), "The layers to draw on are: nwell"),
            (lambda: c.draw_box("gate", 0, 0, 1, 1), "you can't draw on it"),
            (lambda: c.draw_box("poly", 0, 0, 0, 5), "nothing in it"),
            (lambda: c.draw_box("poly", 0, 0, 0.3333, 5), "smallest there is"),
            (lambda: c.draw_box("poly", 0, 0, float("nan"), 5), "too big"),
            (lambda: c.draw_box("poly", 0, 0, 1e30, 5), "too big"),
            (lambda: c.draw_wire("poly", [(0, 0), (0, 0)]), "at least 2 points"),
            (lambda: c.draw_wire("poly", [(0, 0), (1, 0)], width=-1), "more than 0"),
            (lambda: c.draw_polygon("poly", [(0, 0), (1, 0)]), "at least 3 corners"),
            (lambda: c.draw_polygon("poly", [(0, 0), (2, 2), (2, 0), (0, 2)]), "don't cross"),
            (lambda: c.place_transistor("npn"), "The kinds are: nmos, pmos"),
            (lambda: c.place(c, rotate=45), "0, 90, 180 or 270"),
            (lambda: iclp.Design("sky130", unit="lambda"), "no lambda"),
            (lambda: iclp.Design(unit="inch"), '"lambda" or "um"'),
            (lambda: self.design.save(), "say where"),
            (lambda: self.design.save("a.svg"), "cell.picture"),
        ]:
            with self.assertRaisesRegex(ValueError, says):
                wrong()
        self.assertEqual(c.shapes(), [])

    def test_lengths_that_are_a_little_out_are_fine(self):
        box = self.cell.draw_box("poly", 0, 0, 0.1 + 0.2, 1)
        self.assertEqual(box.box, (0, 0, 0.3, 1))

    def test_labels(self):
        label = self.cell.label("A", "metal1", 1, 2)
        inside = self.cell.label("n<1>", "poly", 3, 4, pin=False)
        self.assertEqual((label.text, label.layer, label.at, label.pin), ("A", "metal1", (1, 2), True))
        self.assertFalse(inside.pin)
        with self.assertRaisesRegex(iclp.Error, "can't be a label"):
            self.cell.label("a b", "metal1", 0, 0)
        self.cell.label("A", "metal1", 9, 9)
        self.assertEqual(len(self.cell.labels("A")), 2)
        self.assertEqual(self.cell.labels(at=(9, 9))[0].text, "A")
        self.cell.labels("A", at=(9, 9))[0].remove()
        label.move(1, -1)
        self.assertEqual((label.at, label.text, label.pin), ((2, 1), "A", True))
        label.remove()
        self.assertEqual([l.text for l in self.cell.labels()], ["n<1>"])

    def test_placing(self):
        child = self.design.new_cell("child")
        child.draw_box("metal1", 0, 0, 6, 4)
        one = self.cell.place(child, (10, 20), rotate=90, name="first")
        self.assertEqual((one.at, one.rotate, one.mirror, one.name), ((10, 20), 90, False, "first"))
        self.assertEqual(one.box, (6, 20, 10, 26))
        upside_down = self.cell.place(child, mirror=True)
        self.assertEqual(upside_down.box, (0, -4, 6, 0))
        many = self.cell.place(child, (100, 0), columns=3, rows=2)
        self.assertEqual((many.columns, many.rows, many.box), (3, 2, (100, 0, 118, 8)))
        apart = self.cell.place(child, columns=2, pitch=(10, 0))
        self.assertEqual(apart.box, (0, 0, 16, 4))
        self.assertEqual(one.cell, child)
        self.assertEqual(len(self.cell.placed()), 4)
        self.assertEqual(self.cell.region("metal1").box, (0, -4, 118, 26))
        self.assertEqual(self.cell.placed("child", at=(10, 20))[0].name, "first")
        self.assertEqual((len(self.cell.placed("child")), self.cell.placed("cell")), (4, []))
        for t in [(r, m) for r in (0, 90, 180, 270) for m in (False, True)]:
            placed = self.cell.place(child, rotate=t[0], mirror=t[1])
            self.assertEqual((placed.rotate, placed.mirror), t)
        with self.assertRaisesRegex(iclp.Error, 'placing "cell" in "child"'):
            child.place(self.cell)
        with self.assertRaisesRegex(iclp.Error, 'still placed in "cell"'):
            child.remove()
        with self.assertRaisesRegex(ValueError, "another design"):
            self.cell.place(iclp.Design().new_cell("other"))

    def test_parts_made_the_same_way_share_a_cell(self):
        for at in [(0, 0), (40, 0)]:
            self.cell.place_transistor("nmos", 8, fingers=2, at=at)
        self.assertEqual(len(self.design), 2)
        self.assertEqual([t.width for t in self.cell.transistors()], [8] * 4)
        self.assertEqual(self.cell.check(), [])
        # It goes away with the last of them.
        first, second = self.cell.placed()
        first.remove()
        self.assertEqual(len(self.design), 2)
        second.remove()
        self.assertEqual([c.name for c in self.design], ["cell"])
        contacts = self.cell.place_contacts("contact", "poly", 1, 3, rotate=90)
        x0, y0, x1, y1 = contacts.box
        self.assertGreater(x1 - x0, y1 - y0)

    def test_cells(self):
        d = self.design
        self.assertIn("cell", d)
        self.assertEqual(d["cell"], self.cell)
        self.assertEqual(d.top, self.cell)
        self.cell.name = "better"
        self.assertEqual([c.name for c in d], ["better"])
        self.assertIsNone(self.cell.box)
        with self.assertRaises(KeyError):
            d["cell"]
        d.new_cell("two")
        with self.assertRaisesRegex(iclp.Error, "better, two"):
            d.top
        self.assertEqual(len({*d.cells, *d.cells}), 2)
        self.cell.remove()
        with self.assertRaisesRegex(iclp.Error, "this cell was removed"):
            self.cell.name
        for use in (self.cell.check, self.cell.nets, self.cell.shapes, self.cell.truth_table):
            with self.assertRaisesRegex(iclp.Error, "this cell was removed"):
                use()
        self.assertTrue(iclp.Design())


class Regions(unittest.TestCase):
    def setUp(self):
        self.design = iclp.Design()

    def region(self, *boxes):
        return self.design.region(boxes)

    def test_combining(self):
        a, b = self.region((0, 0, 4, 4)), self.region((2, 0, 6, 4))
        self.assertEqual((a & b).boxes(), [(2, 0, 4, 4)])
        self.assertEqual((a | b).area, 24)
        self.assertEqual((a - b).box, (0, 0, 2, 4))
        self.assertEqual((a ^ b).area, 16)
        self.assertEqual(a | b, self.region((0, 0, 6, 4)))
        self.assertFalse(a - a)
        self.assertIsNone((a - a).box)
        self.assertTrue(a.contains(1, 1) and not a.contains(5, 1))
        self.assertEqual(a.moved(1, 2).box, (1, 2, 5, 6))
        self.assertEqual(a.grow(1).box, (-1, -1, 5, 5))
        self.assertFalse(a.shrink(2))

    def test_pieces(self):
        two = self.region((0, 0, 2, 2), (10, 0, 12, 2))
        self.assertEqual([p.box for p in two.pieces()], [(0, 0, 2, 2), (10, 0, 12, 2)])
        self.assertEqual(two.touching(self.region((1, 1, 5, 5))).box, (0, 0, 2, 2))

    def test_widths_are_exact(self):
        # One step is 0.01 lambda, and it makes the difference.
        for width, narrow in [(2.99, True), (3, False), (3.01, False)]:
            wire = self.region((0, 0, width, 50))
            self.assertEqual(bool(wire.narrower_than(3)), narrow, width)
            if narrow:
                self.assertEqual(wire.narrower_than(3), wire)
            pair = self.region((-9, 0, 0, 50), (width, 0, width + 9, 50))
            gaps = pair.gaps_narrower_than(3)
            self.assertEqual(gaps, wire if narrow else self.region())
        neck = self.region((0, 0, 10, 10), (10, 4, 20, 6), (20, 0, 30, 10))
        self.assertEqual(neck.narrower_than(3).boxes(), [(10, 4, 20, 6)])


class Checking(unittest.TestCase):
    def test_rules(self):
        cell = iclp.Design().new_cell("bad")
        cell.draw_box("metal1", 0, 0, 1, 20)
        (problem,) = cell.check()
        self.assertEqual((problem.rule, problem.box), ("metal1.width", (0, 0, 1, 20)))
        self.assertTrue(problem.why and problem.fix and problem.where)
        self.assertFalse(problem.advice)
        self.assertRegex(str(problem), r"^metal1\.width: .* At \(0, 0, 1, 20\)\.$")

    def test_own_checks(self):
        cell = iclp.Design().new_cell("mine")
        cell.draw_box("metal1", 0, 0, 10, 10)
        cell.draw_box("metal1", 40, 0, 50, 10)

        def too_big(c):
            """Nothing may be
            this big."""
            return c.region("metal1")

        found = cell.check(too_big, lambda c: None, lambda c: [iclp.Problem("a", "b")])
        self.assertEqual([p.rule for p in found], ["too_big", "too_big", "a"])
        self.assertEqual(found[0].text, "Nothing may be this big.")
        self.assertEqual([p.box for p in found], [(0, 0, 10, 10), (40, 0, 50, 10), None])
        with self.assertRaisesRegex(TypeError, "should return a Region"):
            cell.check(lambda c: 3)
        with self.assertRaises(ZeroDivisionError):
            cell.check(lambda c: 1 / 0)

    def test_slanted_edges_are_not_passed_over_in_silence(self):
        cell = iclp.Design().new_cell("slanted")
        cell.draw_polygon("metal1", [(0, 0), (20, 0), (0, 20)])
        with self.assertWarnsRegex(UserWarning, "left out: metal1"):
            cell.check()
        with self.assertRaisesRegex(iclp.Error, "slanted"):
            cell.region("metal1")

    def test_circuit_problems(self):
        cell = iclp.Design().new_cell("odd")
        cell.draw_box("metal1", 0, 0, 20, 4)
        cell.label("A", "metal1", 1, 1)
        cell.label("B", "metal1", 19, 1)
        cell.label("lost", "metal1", 50, 50)
        found = {p.rule: p for p in cell.circuit_problems()}
        self.assertEqual(sorted(found), ["joined", "stray"])
        self.assertTrue(found["stray"].where.contains(50, 50))


class Circuits(unittest.TestCase):
    def test_transistors_and_nets(self):
        cell = example("inverter")
        kinds = sorted(t.kind for t in cell.transistors())
        self.assertEqual(kinds, ["nmos", "pmos"])
        nmos = next(t for t in cell.transistors() if t.kind == "nmos")
        self.assertEqual((nmos.gate, {nmos.source, nmos.drain}), ("A", {"GND", "Y"}))
        nets = {n.name: n for n in cell.nets()}
        self.assertEqual(sorted(nets), ["A", "GND", "VDD", "Y"])
        self.assertTrue(nets["A"].regions["poly"])
        self.assertIn(".subckt inverter", cell.spice().lower())

    def test_wires_without_a_label_have_names_too(self):
        cell = example("full_adder")
        names = [n.name for n in cell.nets()]
        self.assertEqual(len(set(names)), len(names))
        self.assertIn("n1", names)
        netlist = cell.spice().split()
        for t in cell.transistors():
            self.assertTrue({t.gate, t.source, t.drain} <= set(names) & set(netlist))
        sim = cell.simulator(A=1, B=0, CIN=0)
        self.assertIn(sim["n1"], (0, 1, "X", "Z"))

    def test_comparing(self):
        cell = example("nand2")
        self.assertIn("nand2", iclp.circuits())
        self.assertTrue(cell.compare("nand2"))
        self.assertTrue(cell.compare(cell.spice()))
        self.assertTrue(cell.compare(cell.verilog()))
        self.assertTrue(cell.compare("module m(input A, B, output Y);\n  nand (Y, A, B);\nendmodule"))
        wrong = cell.compare("nor2")
        self.assertFalse(wrong.same)
        self.assertTrue(wrong.differences[0].text)
        self.assertTrue(example("xor2").compare(EXAMPLES / "netlists" / "xor2.sp"))
        self.assertTrue(cell.has_schematic)
        self.assertTrue(cell.compare())
        plain = cell.design.new_cell("plain")
        self.assertFalse(plain.has_schematic)
        with self.assertRaisesRegex(ValueError, "no schematic"):
            plain.compare()
        with self.assertRaisesRegex(ValueError, "neither"):
            cell.compare("nand3.sp")

    def test_speed(self):
        nand = example("nand2").speed()
        self.assertIsNone(nand.period)
        self.assertTrue(0 < nand.ready < 1)
        self.assertEqual(nand.path[-1], "Y")
        counter = example("counter4").speed()
        self.assertTrue(counter.ready < counter.period < 5)
        self.assertGreater(counter.setup + counter.hold, 0)
        self.assertIn("MHz", str(counter))

    def test_truth_table(self):
        table = example("nand2").truth_table()
        self.assertEqual((table.inputs, table.outputs, len(table)), (["A", "B"], ["Y"], 4))
        self.assertEqual(table.rows[3], {"A": 1, "B": 1, "Y": 0})
        self.assertEqual(table.gate("Y"), "NAND")
        self.assertEqual(table.wrong("Y = not (A and B)"), [])
        self.assertEqual(table.wrong("Y = not A"), [{"A": 1, "B": 0, "Y": 1}])
        self.assertEqual(str(table).splitlines()[:3], ["A B | Y", "----+--", "0 0 | 1"])
        with self.assertRaises(KeyError):
            table.wrong("Z = A")
        with self.assertRaisesRegex(ValueError, "brackets"):
            table.wrong("Y = A and B or A")

    def test_simulator(self):
        cell = example("nand2")
        self.assertEqual(cell.simulate(A=1, B=1), {"Y": 0})
        self.assertEqual(cell.simulate(A=0), {"Y": 1})
        sim = cell.simulator()
        self.assertEqual(sim["Y"], "X")
        sim.set({"A": 1}, B=0)
        self.assertEqual((sim["Y"], sim["A"], sim["VDD"]), (1, 1, 1))
        self.assertIn("VDD", " ".join(sim.explain("Y")))
        # A mistake changes nothing.
        with self.assertRaises(KeyError):
            sim.set(A=0, B=1, C=1)
        self.assertEqual((sim["A"], sim["B"]), (1, 0))
        with self.assertRaisesRegex(ValueError, "supply"):
            sim.set(VDD=0)
        with self.assertRaisesRegex(ValueError, "0, 1 or None"):
            sim.set(A=2)
        sim.set(A=None)
        self.assertEqual(sim["A"], "Z")

    def test_clock(self):
        sim = iclp.open(EXAMPLES / "counter4.iclp")["counter4"].simulator()
        self.assertEqual(sim.inputs, ["CLK", "RST"])
        sim.tick()
        self.assertIsNone(sim.number("Q"))
        sim.set(RST=1)
        sim.tick()
        sim.set(RST=0)
        sim.tick(13)
        self.assertEqual((sim.number("Q"), sim["CLK"]), (13, 0))
        sim.tick(5, clock="CLK")
        self.assertEqual(sim.number("Q"), 2)
        with self.assertRaisesRegex(KeyError, "no wire called S0"):
            sim.number("S")
        with self.assertRaisesRegex(ValueError, "no input called CLK"):
            example("nand2").simulator().tick()

    @unittest.skipUnless(shutil.which("ngspice"), "ngspice isn't installed")
    def test_delays(self):
        delays = example("inverter").delays()
        self.assertEqual(sorted((d.output, d.rises, d.because["A"]) for d in delays), [("Y", False, 1), ("Y", True, 0)])
        for d in delays:
            self.assertTrue(0 < d.ps < 1000 and d.slope_ps > 0, d)
        slower = example("inverter").delays(load=30, step=5)
        self.assertGreater(slower[0].ps, delays[0].ps)

    def test_delays_need_pins(self):
        with self.assertRaisesRegex(iclp.Error, "pins"):
            iclp.Design().new_cell("empty").delays()


class Files(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.folder = pathlib.Path(folder.name)

    def test_every_format(self):
        for ending in ("iclp", "gds", "oas", "cif"):
            path = self.folder / f"adder.{ending}"
            design = iclp.open(EXAMPLES / "full_adder.iclp")
            design.save(path)
            with warnings.catch_warnings():
                warnings.simplefilter("error")
                again = iclp.open(path)
            self.assertEqual(again.technology, "iclp-edu")
            self.assertEqual(again.warnings, [])
            self.assertTrue(again.top.compare("full_adder"), ending)

    def test_saving_again(self):
        design = iclp.Design()
        design.new_cell("one")
        design.save(self.folder / "a.iclp")
        design.new_cell("two")
        design.save()
        self.assertEqual(len(iclp.open(self.folder / "a.iclp")), 2)

    def test_pictures(self):
        cell = example("nand2")
        cell.picture(self.folder / "a.svg")
        cell.picture(self.folder / "a.png")
        cell.flow_picture(self.folder / "flow.svg", A=1, B=0)
        self.assertIn("</svg>", (self.folder / "a.svg").read_text())
        self.assertIn("</svg>", (self.folder / "flow.svg").read_text())
        self.assertEqual((self.folder / "a.png").read_bytes()[1:4], b"PNG")
        with self.assertRaisesRegex(ValueError, ".svg or .png"):
            cell.picture(self.folder / "a.jpg")
        with self.assertRaisesRegex(iclp.Error, "empty"):
            iclp.Design().new_cell("empty").picture(self.folder / "b.svg")

    def test_what_was_skipped_is_said(self):
        path = self.folder / "odd.iclp"
        text = (EXAMPLES / "inverter.iclp").read_text()
        path.write_text(text.replace("iclp-edu", "somewhere-else"))
        with self.assertWarnsRegex(UserWarning, "somewhere-else"):
            design = iclp.open(path)
        self.assertEqual(len(design.warnings), 1)

    def test_other_technologies(self):
        self.assertEqual(iclp.technologies(), ["iclp-edu", "sky130", "gf180mcu"])
        sky = iclp.open(EXAMPLES / "sky130_inverter.iclp")
        self.assertEqual((sky.technology, sky.unit), ("sky130", "um"))
        self.assertEqual(sky.top.truth_table().gate("Y"), "NOT")
        self.assertEqual(iclp.Design(str(EXAMPLES / "my-tech.toml")).unit, "lambda")
        micron = iclp.open(EXAMPLES / "inverter.iclp", unit="um").top.box
        scaled = example("inverter").box
        self.assertAlmostEqual(micron[2] / scaled[2], 0.1)

    def test_bad_files(self):
        with self.assertRaisesRegex(iclp.Error, "missing.iclp"):
            iclp.open(self.folder / "missing.iclp")
        with self.assertRaisesRegex(iclp.Error, "unknown file type"):
            iclp.open("design.doc")


class Threads(unittest.TestCase):
    def test_threads_can_share_a_design(self):
        design = iclp.open(EXAMPLES / "adder8.iclp")
        wrong = []

        def work(n):
            try:
                cell = design.new_cell(f"t{n}")
                cell.place(design["adder8"])
                for i in range(5):
                    cell.draw_box("metal2", 9000 + 9 * i, 0, 9004 + 9 * i, 9)
                    if len(cell.transistors()) != 256 or cell.check():
                        wrong.append(n)
            except Exception as e:
                wrong.append(e)

        threads = [threading.Thread(target=work, args=(n,), daemon=True) for n in range(4)]
        for t in threads:
            t.start()
        for t in threads:
            t.join(60)
        self.assertEqual((wrong, [t.is_alive() for t in threads]), ([], [False] * 4))


class Examples(unittest.TestCase):
    def test_inverter(self):
        draw = runpy.run_path(str(EXAMPLES / "python" / "inverter.py"))["draw"]
        cell = draw(iclp.Design())
        self.assertEqual(cell.check() + cell.circuit_problems(), [])
        self.assertTrue(cell.compare("inverter"))
        self.assertEqual(cell.truth_table().gate("Y"), "NOT")

    def test_own_check(self):
        checks = runpy.run_path(str(EXAMPLES / "python" / "own_check.py"))
        cell = iclp.Design().new_cell("wires")
        cell.draw_box("metal1", 0, 0, 20, 3)
        cell.draw_box("contact", 1, 1, 3, 3)
        cell.label("VDD", "metal1", 10, 1)
        self.assertEqual(checks["lonely_contact"](cell).box, (1, 1, 3, 3))
        self.assertEqual(checks["narrow_supply"](cell)[0].box, (0, 0, 20, 3))
        cell.draw_box("contact", 6, 1, 8, 3)
        cell.draw_box("metal1", 0, 0, 20, 4)
        self.assertFalse(checks["lonely_contact"](cell))
        self.assertEqual(checks["narrow_supply"](cell), [])


if __name__ == "__main__":
    unittest.main()
