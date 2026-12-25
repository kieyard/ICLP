# SPDX-License-Identifier: GPL-2.0-or-later
"""The type stubs describe what is really there."""

import ast
import inspect
import pathlib
import unittest

import iclp

STUBS = pathlib.Path(iclp.__file__).with_name("_native.pyi")


def written(node: ast.FunctionDef) -> list[tuple[str, bool]]:
    """The parameters in a stub: each name, and whether it can be left out."""
    a = node.args
    places = a.posonlyargs + a.args
    needed = len(places) - len(a.defaults)
    out = [(p.arg, i >= needed) for i, p in enumerate(places)]
    out += [(a.vararg.arg, False)] if a.vararg else []
    out += [(p.arg, d is not None) for p, d in zip(a.kwonlyargs, a.kw_defaults)]
    out += [(a.kwarg.arg, False)] if a.kwarg else []
    return [p for p in out if p[0] not in ("self", "cls")]


def real(function: object) -> list[tuple[str, bool]]:
    parameters = inspect.signature(function).parameters.values()
    return [(p.name, p.default is not p.empty) for p in parameters if p.name != "self"]


# These are written in Python, where their types are too.
IN_PYTHON = ["Generator", "generator"]


class Stubs(unittest.TestCase):
    def test_everything_is_the_same(self):
        found = {}
        for node in ast.parse(STUBS.read_text()).body:
            if isinstance(node, ast.FunctionDef):
                found[node.name] = None
                self.assertEqual(written(node), real(getattr(iclp, node.name)), node.name)
            elif isinstance(node, ast.ClassDef) and node.name != "Error":
                found[node.name] = None
                self.same_class(node, getattr(iclp, node.name))
        self.assertEqual(sorted([*found, *IN_PYTHON, "Error", "__version__"]), sorted(iclp.__all__))

    def same_class(self, node: ast.ClassDef, real_class: type):
        names = set()
        for item in node.body:
            if isinstance(item, ast.AnnAssign):
                names.add(item.target.id)
                continue
            names.add(item.name)
            where = f"{node.name}.{item.name}"
            if item.name.startswith("__") and item.name != "__new__":
                self.assertTrue(hasattr(real_class, item.name), where)
            elif item.name == "__new__":
                self.assertEqual(written(item), real(real_class), where)
            elif not item.decorator_list:
                self.assertEqual(written(item), real(getattr(real_class, item.name)), where)
        there = {n for n in dir(real_class) if not n.startswith("_")}
        self.assertEqual(there, {n for n in names if not n.startswith("_")}, node.name)

    def test_everything_is_described(self):
        for name in iclp.__all__:
            thing = getattr(iclp, name)
            if name == "__version__":
                continue
            self.assertTrue(inspect.getdoc(thing), name)
            if isinstance(thing, type) and name != "Error":
                for member in dir(thing):
                    if not member.startswith("_"):
                        self.assertTrue(inspect.getdoc(getattr(thing, member)), f"{name}.{member}")
