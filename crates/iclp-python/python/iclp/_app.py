# SPDX-License-Identifier: GPL-2.0-or-later
"""The Python end of the console in the ICLP app.

The app starts Python with this module and talks to it in lines of JSON. For each
command, it gives the design as it is now and some code to run. This end sends back
what the code prints and, if the code changed the design, a file with the new one.
"""

import ast
import builtins
import io
import json
import linecache
import os
import sys
import traceback

import iclp


class Printed(io.TextIOBase):
    """Sends what is printed to the app."""

    def __init__(self, send, kind: str):
        self.send = send
        self.kind = kind

    def writable(self) -> bool:
        return True

    def write(self, text: str) -> int:
        if text:
            self.send({self.kind: text})
        return len(text)


def boxes(design: iclp.Design, thing) -> list:
    """Where something is, in database units."""
    if thing is None:
        return []
    if isinstance(thing, iclp.Region):
        return thing._steps()
    if isinstance(thing, iclp.Problem):
        return boxes(design, thing.where)
    if isinstance(thing, iclp.Net):
        return [b for r in thing.regions.values() for b in r._steps()]
    if isinstance(thing, iclp.Comparison):
        return boxes(design, thing.differences)
    if isinstance(thing, (iclp.Shape, iclp.Placed)):
        return boxes(design, thing.box)
    if isinstance(thing, tuple) and len(thing) == 4 and all(isinstance(n, (int, float)) for n in thing):
        return design.region([thing])._steps()
    if isinstance(thing, (list, tuple, set)):
        return [b for t in thing for b in boxes(design, t)]
    raise TypeError(f"show() can't show {type(thing).__name__}: give it regions, problems, nets, shapes or boxes")


class Host:
    def __init__(self, send):
        self.send = send
        self.design = None
        self.cell = None
        # What the console remembers from one command to the next.
        self.names = {"__name__": "__console__", "iclp": iclp, "show": self.show}
        self.count = 0

    def show(self, *things) -> None:
        """Marks places on the canvas: regions, problems, nets, shapes or boxes.
        `show()` takes the marks away."""
        self.send({"show": boxes(self.design, list(things))})

    def follow(self, order: dict) -> None:
        """Takes over the design that is open in the app."""
        if order.get("new") or self.design is None:
            self.design = iclp.Design(order["technology"])
            self.names["design"] = self.design
            self.cell = None
        if order.get("design"):
            self.design._take(order["design"])
        cell = self.design[order["cell"]]
        # Only when another cell is opened, so that the name can be used for
        # something else.
        if cell != self.cell:
            self.cell = cell
            self.names["cell"] = cell

    def console(self, code: str) -> None:
        """Runs code, and prints what the last line gives, if anything."""
        self.count += 1
        name = f"<console {self.count}>"
        linecache.cache[name] = (len(code), None, code.splitlines(True), name)
        tree = compile(code, name, "exec", ast.PyCF_ONLY_AST)
        last = tree.body.pop() if tree.body and isinstance(tree.body[-1], ast.Expr) else None
        exec(compile(tree, name, "exec"), self.names)
        if last is not None:
            value = eval(compile(ast.Expression(last.value), name, "eval"), self.names)
            if value is not None:
                self.names["_"] = value
                print(repr(value))

    def script(self, path: str) -> None:
        """Runs a file, as `python file.py` would, with the open design to hand."""
        with builtins.open(path, "rb") as file:
            code = compile(file.read(), path, "exec")
        names = {
            "__name__": "__main__",
            "__file__": path,
            "__builtins__": builtins,
            "iclp": iclp,
            "show": self.show,
            "design": self.design,
            "cell": self.cell,
        }
        linecache.checkcache(path)
        argv, folders = sys.argv, list(sys.path)
        sys.argv = [path]
        sys.path.insert(0, os.path.dirname(path))
        try:
            exec(code, names)
        finally:
            sys.argv = argv
            sys.path[:] = folders

    def run(self, order: dict) -> None:
        answer = {"done": True, "failed": False}
        # First, as the app's own mistakes shouldn't look like the script's.
        self.follow(order)
        before = self.design._edits
        # There is nobody to type. `exit()` closes it, so it is new each time.
        sys.stdin = io.StringIO()
        try:
            os.chdir(order["folder"])
        except OSError:
            pass
        try:
            if "script" in order:
                self.script(order["script"])
            else:
                self.console(order["code"])
        except SystemExit as e:
            if isinstance(e.code, str):
                print(e.code, file=sys.stderr)
            answer["failed"] = e.code not in (None, 0)
        except BaseException as e:
            answer["failed"] = True
            print(explained(e), file=sys.stderr, end="")
        # What came before a mistake is kept, as undo takes it all back.
        if self.design._edits != before:
            self.design._give(order["result"])
            answer["changed"] = True
        self.send(answer)


def explained(e: BaseException) -> str:
    """The error and the way to it, without the part that is in this file."""
    tb = e.__traceback__
    while tb and tb.tb_frame.f_code.co_filename == __file__:
        tb = tb.tb_next
    if tb is None and not isinstance(e, SyntaxError):
        tb = e.__traceback__
    return "".join(traceback.format_exception(type(e), e, tb))


def main() -> None:
    # Programs that a script starts write to the usual output, which has to stay
    # out of the way of the messages for the app.
    app = os.fdopen(os.dup(1), "w", encoding="ascii", newline="\n")
    os.dup2(2, 1)
    orders = os.fdopen(os.dup(0), encoding="utf-8")
    nothing = os.open(os.devnull, os.O_RDONLY)
    os.dup2(nothing, 0)
    os.close(nothing)

    def send(message: dict) -> None:
        app.write(json.dumps(message) + "\n")
        app.flush()

    sys.stdout = Printed(send, "out")
    sys.stderr = Printed(send, "err")
    sys.path[:] = [p for p in sys.path if p]
    host = Host(send)
    send({"ready": sys.version.split()[0]})
    for line in orders:
        host.run(json.loads(line))
