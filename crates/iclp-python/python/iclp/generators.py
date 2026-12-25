# SPDX-License-Identifier: GPL-2.0-or-later
"""Cells that are drawn from a few numbers.

    import iclp

    @iclp.generator(stages=range(3, 32, 2))
    def ring_oscillator(cell, stages=5):
        "NOT gates in a ring."
        ...

    ring_oscillator.place(cell, (0, 0), stages=7)

The numbers are kept with the cell, so it can be drawn again with others.
"""

from __future__ import annotations

import functools
import inspect
import json
import pathlib
import re
from collections.abc import Callable, Sequence
from typing import Any, NamedTuple

from ._native import Cell, Design, Error, Placed

Value = bool | int | float | str

_LONGEST_NAME = 48


class Parameter(NamedTuple):
    """Something that a generator can be asked for."""

    name: str
    default: Value
    choices: range | tuple[Value, ...] | None

    def check(self, value: Any) -> Value:
        """The value as the generator gets it."""
        kind = type(self.default)
        if kind is float and type(value) is int:
            value = float(value)
        if type(value) is not kind:
            what = {bool: "True or False", int: "a whole number", float: "a number", str: "text"}[kind]
            raise ValueError(f"{self.name} has to be {what}, not {value!r}")
        if kind is float and not abs(value) < float("inf"):
            raise ValueError(f"{self.name} has to be an ordinary number, not {value}")
        if self.choices is not None and value not in self.choices:
            if isinstance(self.choices, range):
                first, last, step = self.choices[0], self.choices[-1], self.choices.step
                steps = f" in steps of {step}" if step != 1 else ""
                raise ValueError(f"{self.name} goes from {first} to {last}{steps}, so it can't be {value}")
            raise ValueError(f"{self.name} can be {', '.join(map(repr, self.choices))}, not {value!r}")
        return value


class Generator:
    """A function that draws a cell from a few numbers. `iclp.generator` makes one."""

    def __init__(self, function: Callable[..., None], version: int, choices: dict[str, Sequence[Value]]):
        functools.update_wrapper(self, function)
        self.function = function
        self.version = version
        module = function.__module__
        if module in ("__main__", "__console__"):
            module = pathlib.Path(function.__code__.co_filename).stem
        # What is written in the design, so that it can be found again.
        self.id = f"python:{module}.{function.__name__}"
        given = list(inspect.signature(function).parameters.values())
        if not given:
            raise TypeError(f"{function.__name__} needs a first parameter for the cell to draw in")
        self.parameters = [self._parameter(p, choices.pop(p.name, None)) for p in given[1:]]
        if choices:
            raise TypeError(f"{function.__name__} has no parameter {next(iter(choices))!r}")

    def _parameter(self, p: inspect.Parameter, choices: Sequence[Value] | None) -> Parameter:
        if type(p.default) not in (bool, int, float, str):
            raise TypeError(f"{p.name} needs a default that is a number, text, True or False, such as {p.name}=5")
        if p.name in _TAKEN:
            raise TypeError(f"a parameter can't be called {p.name!r}, as `place` has one with that name")
        if choices is not None and not isinstance(choices, range):
            choices = tuple(choices)
        out = Parameter(p.name, p.default, choices)
        if choices is not None:
            for value in (p.default, *(() if isinstance(choices, range) else choices)):
                out.check(value)
        return out

    def __call__(self, cell: Cell, *args: Any, **kwargs: Any) -> None:
        """Draws straight into a cell, as the function itself does."""
        self.function(cell, *args, **kwargs)

    def __repr__(self) -> str:
        return f"<Generator {self.__name__}>"

    def check(self, values: dict[str, Any]) -> dict[str, Value]:
        """All values, with the defaults for those that aren't given."""
        known = {p.name for p in self.parameters}
        for name in values:
            if name not in known:
                raise TypeError(f"{self.__name__} has no parameter {name!r}: it has {', '.join(sorted(known)) or 'none'}")
        return {p.name: p.check(values.get(p.name, p.default)) for p in self.parameters}

    def make(self, design: Design, **values: Value) -> Cell:
        """A cell of this design that is drawn with these values. If there is one that is
        just the same, it is that one."""
        checked = self.check(values)
        # In a design of its own, so that a mistake halfway leaves nothing behind.
        own = design._blank()
        cell = own.new_cell(self._cell_name(checked))
        self.function(cell, **checked)
        for other in own:
            if other != cell and other._made is None:
                raise Error(
                    f"{self.__name__} made the cell {other.name!r}. A generator draws in the cell that it "
                    "gets. For cells inside that, use another generator."
                )
        if cell.box is None:
            raise Error(f"{self.__name__} drew nothing")
        cell._made = (self.id, self.version, {k: json.dumps(v) for k, v in checked.items()})
        return design._bring(cell)

    def place(
        self,
        cell: Cell,
        at: tuple[float, float] = (0, 0),
        *,
        rotate: int = 0,
        mirror: bool = False,
        columns: int = 1,
        rows: int = 1,
        pitch: tuple[float, float] | None = None,
        name: str | None = None,
        **values: Value,
    ) -> Placed:
        """Makes a cell with these values, and places it in `cell`."""
        made = self.make(cell.design, **values)
        return cell.place(made, at, rotate=rotate, mirror=mirror, columns=columns, rows=rows, pitch=pitch, name=name)

    def values(self, placed: Placed | Cell) -> dict[str, Value] | None:
        """What a cell was drawn with, or `None` if this generator didn't draw it."""
        cell = placed.cell if isinstance(placed, Placed) else placed
        made = cell._made
        if made is None or made[0] != self.id:
            return None
        return {name: json.loads(value) for name, value in made[2].items()}

    def change(self, placed: Placed, **values: Value) -> None:
        """Draws a placed cell again with other values. Those that aren't given stay as
        they are. Other places that show the same cell don't change."""
        now = self.values(placed)
        if now is None:
            raise Error(f"{placed!r} wasn't drawn by {self.__name__}")
        known = {p.name for p in self.parameters}
        kept = {name: value for name, value in now.items() if name in known}
        placed._show(self.make(placed.cell.design, **{**kept, **values}))

    def _cell_name(self, values: dict[str, Value]) -> str:
        words = [self.__name__, *(str(v) for v in values.values())]
        words = [re.sub(r"[^A-Za-z0-9_]", "_", w.replace("-", "m").replace(".", "p")) for w in words]
        return "_".join(words)[:_LONGEST_NAME]


# The names that `place` uses itself.
_TAKEN = {"self", "cell", "at", "rotate", "mirror", "columns", "rows", "pitch", "name", "design", "placed"}


def generator(*args: Any, version: int = 1, **choices: Sequence[Value]) -> Any:
    """Makes a generator of a function that draws in the cell that it gets.

    Each other parameter of the function needs a default, which also says whether it is a
    whole number (`5`), a number (`2.0`), text (`"poly"`) or a choice (`True`). A `range` or a
    list says what it can be: `@iclp.generator(stages=range(3, 32, 2))`.

    Give a higher `version` when the function starts to draw something else for the same
    values.
    """
    if args:
        (function,) = args
        return Generator(function, version, choices)
    return lambda function: Generator(function, version, choices)
