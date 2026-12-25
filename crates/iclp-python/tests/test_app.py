# SPDX-License-Identifier: GPL-2.0-or-later
"""The Python end of the app's console."""

import json
import pathlib
import subprocess
import sys
import tempfile
import unittest

import iclp


class Console(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.folder = pathlib.Path(folder.name)
        self.program = subprocess.Popen(
            [sys.executable, "-c", "import iclp._app; iclp._app.main()"],
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            encoding="utf-8",
        )
        self.addCleanup(self.close)
        self.assertIn("ready", json.loads(self.program.stdout.readline()))
        self.app = iclp.Design()
        self.app.new_cell("top").draw_box("metal1", 0, 0, 10, 10)
        self.new = True

    def close(self):
        self.program.stdin.close()
        self.program.wait(10)
        self.program.stdout.close()
        self.program.stderr.close()

    def run_order(self, **order):
        """Does what the app does, and returns what came back."""
        design, result = self.folder / "design.iclp", self.folder / "result.iclp"
        self.app._give(design)
        order = {
            "new": self.new,
            "technology": "iclp-edu",
            "design": str(design),
            "cell": "top",
            "folder": str(self.folder),
            "result": str(result),
            **order,
        }
        self.new = False
        self.program.stdin.write(json.dumps(order) + "\n")
        self.program.stdin.flush()
        out = {"out": "", "err": "", "show": None}
        while True:
            message = json.loads(self.program.stdout.readline())
            if "done" in message:
                break
            for kind, value in message.items():
                out[kind] = value if kind == "show" else out[kind] + value
        if message.get("changed"):
            self.app._take(result)
        return {**out, **message}

    def test_values_are_printed_and_remembered(self):
        self.assertEqual(self.run_order(code="a = 6\na * 7")["out"], "42\n")
        self.assertEqual(self.run_order(code="_ + a")["out"], "48\n")
        self.assertEqual(self.run_order(code="None")["out"], "")
        self.assertEqual(self.run_order(code="'λ'")["out"], "'λ'\n")
        self.assertEqual(self.run_order(code="cell, design['top']")["out"], '(<Cell "top">, <Cell "top">)\n')

    def test_both_ends_change_the_same_design(self):
        done = self.run_order(code="box = cell.draw_box('poly', 0, 20, 10, 30)")
        self.assertTrue(done["changed"] and not done["failed"])
        self.assertEqual(self.app["top"].shapes("poly")[0].box, (0, 20, 10, 30))
        # What is drawn in the app comes to the console, and `box` is still good.
        self.app["top"].draw_box("metal2", 0, 0, 5, 5)
        done = self.run_order(code="box.move(1, 0)\nlen(cell.shapes())")
        self.assertEqual(done["out"], "3\n")
        self.assertEqual(self.app["top"].shapes("poly")[0].box, (1, 20, 11, 30))
        self.assertNotIn("changed", self.run_order(code="cell.check()"))

    def test_names_can_be_used_for_something_else(self):
        self.run_order(code="cell = 5")
        self.assertEqual(self.run_order(code="cell")["out"], "5\n")
        self.app.new_cell("other")
        self.assertEqual(self.run_order(code="cell", cell="other")["out"], '<Cell "other">\n')

    def test_mistakes(self):
        done = self.run_order(code="cell.draw_box('poly', 0, 0, 4, 4)\n1 / 0")
        self.assertTrue(done["failed"] and done["changed"])
        self.assertEqual(done["err"].splitlines()[1].strip(), 'File "<console 1>", line 2, in <module>')
        self.assertIn("1 / 0", done["err"])
        self.assertTrue(done["err"].endswith("ZeroDivisionError: division by zero\n"))
        said = self.run_order(code="for")["err"]
        self.assertIn("SyntaxError", said)
        self.assertNotIn("Traceback", said)
        self.assertNotIn("_app.py", self.run_order(code="design['x']")["err"])
        self.assertFalse(self.run_order(code="exit()")["failed"])
        self.assertIn("EOFError", self.run_order(code="input()")["err"])
        self.assertEqual(self.run_order(code="1")["out"], "1\n")

    def test_scripts(self):
        script = self.folder / "draw.py"
        (self.folder / "helper.py").write_text("SIZE = 7\n")
        script.write_text(
            "import sys, helper\n"
            "if __name__ == '__main__':\n"
            "    cell.draw_box('poly', 0, 0, helper.SIZE, 4)\n"
            "    print(sys.argv[0] == __file__)\n"
            "    mine = 1\n"
        )
        done = self.run_order(script=str(script))
        self.assertEqual((done["out"], done["err"]), ("True\n", ""))
        self.assertEqual(self.app["top"].shapes("poly")[0].box, (0, 0, 7, 4))
        self.assertIn("NameError", self.run_order(code="mine")["err"])
        self.assertIn("FileNotFoundError", self.run_order(script="gone.py")["err"])

    def test_the_example(self):
        examples = pathlib.Path(__file__).resolve().parents[3] / "examples"
        self.app = iclp.open(examples / "nand2.iclp")
        done = self.run_order(script=str(examples / "python/mark_lonely_contacts.py"), cell="nand2")
        self.assertEqual((done["out"], done["err"]), ("7 of 7 contacts are on their own\n", ""))
        self.assertEqual(len(done["show"]), 7)

    def test_show(self):
        def shown(code):
            return self.run_order(code=code)["show"]

        self.assertEqual(shown("show(cell.region('metal1'))"), [[0, 0, 1000, 1000]])
        self.assertEqual(shown("show((1, 1, 2, 2), cell.shapes())"), [[100, 100, 200, 200], [0, 0, 1000, 1000]])
        self.assertEqual(shown("show(cell.nets(), cell.check())"), [[0, 0, 1000, 1000]])
        self.assertEqual(shown("show()"), [])
        self.assertIn("can't show int", self.run_order(code="show(3)")["err"])

    def test_programs_that_a_script_starts_dont_get_in_the_way(self):
        done = self.run_order(code=f"import subprocess\nsubprocess.run([{sys.executable!r}, '-c', 'print(1)']).returncode")
        self.assertEqual(done["out"], "0\n")

    def test_another_design(self):
        self.run_order(code="old = design")
        self.new = True
        self.app = iclp.Design()
        self.app.new_cell("top")
        self.assertEqual(self.run_order(code="len(cell.shapes()), design == old")["out"], "(0, False)\n")
