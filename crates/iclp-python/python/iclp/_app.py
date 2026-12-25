# SPDX-License-Identifier: GPL-2.0-or-later
"""The Python end of the console in the ICLP app.

The app starts Python with this module and talks to it in lines of JSON. For each
command, it gives the design as it is now and some code to run. This end sends back
what the code prints and, if the code changed the design, a file with the new one.
"""

import ast
import builtins
import importlib
import io
import json
import linecache
import os
import pathlib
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


def forget_modules(folders: list) -> None:
    """Has the modules in these folders read again when they are next imported, as they
    could have been changed."""
    for name, module in list(sys.modules.items()):
        file = getattr(module, "__file__", None)
        if file and os.path.dirname(file) in folders:
            del sys.modules[name]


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
        self.generators = {}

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
        folders = [os.path.dirname(path), os.environ.get("ICLP_MODULES", "")]
        forget_modules([f for f in folders if f])
        argv, folders = sys.argv, list(sys.path)
        sys.argv = [path]
        sys.path.insert(0, os.path.dirname(path))
        try:
            exec(code, names)
        finally:
            sys.argv = argv
            sys.path[:] = folders

    def list_generators(self, folder: str) -> None:
        """Tells the app which generators are in the files of a folder."""
        found, broken = [], []
        for path in sorted(pathlib.Path(folder).glob("*.py")):
            name = path.stem
            if not name.isidentifier():
                broken.append([path.name, "Use only letters, digits and _ in the name of the file."])
                continue
            try:
                module = importlib.import_module(name)
            except Exception as e:
                broken.append([path.name, short(e)])
                continue
            if not (module.__file__ and os.path.samefile(module.__file__, path)):
                broken.append([path.name, "Python has a module with that name already. Give the file another one."])
                continue
            for thing in vars(module).values():
                if isinstance(thing, iclp.Generator) and thing.__module__ == name:
                    self.generators[thing.id] = thing
                    found.append(described(thing))
        self.send({"generators": found, "broken": broken})

    def make(self, order: dict) -> None:
        """Draws a cell with a generator, in a design of its own."""
        answer = {"made": order["make"]}
        try:
            generator = self.generators[order["generator"]]
            design = iclp.Design(order["technology"])
            values = {p.name: fitting(p, order["values"]) for p in generator.parameters}
            answer["cell"] = generator.make(design, **values).name
            design._give(order["result"])
        except Exception as e:
            answer["why"] = short(e)
        self.send(answer)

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


def described(generator: iclp.Generator) -> dict:
    """What the app needs to show a form for a generator."""
    parameters = []
    for p in generator.parameters:
        about = {"name": p.name, "default": p.default, "whole": type(p.default) is int}
        if isinstance(p.choices, range):
            about["range"] = [p.choices[0], p.choices[-1], p.choices.step]
        elif p.choices is not None:
            about["choices"] = list(p.choices)
        parameters.append(about)
    about = " ".join((generator.__doc__ or "").split())
    return {"id": generator.id, "name": generator.__name__, "about": about, "parameters": parameters}


def fitting(p, values: dict):
    """A value as it came from the app, which writes 2.0 as 2."""
    value = values.get(p.name, p.default)
    return float(value) if type(p.default) is float and type(value) is int else value


def short(e: Exception) -> str:
    """An error in a line or two, with the place if the message doesn't explain itself."""
    text = str(e) or type(e).__name__
    if isinstance(e, (ValueError, iclp.Error)):
        return text
    if isinstance(e, SyntaxError):
        return f"Line {e.lineno}: {e.msg}"
    text = f"{type(e).__name__}: {text}"
    # The last place that isn't in this package.
    package = os.path.dirname(__file__)
    places = [p for p in traceback.extract_tb(e.__traceback__) if not p.filename.startswith((package, "<"))]
    return f"{os.path.basename(places[-1].filename)}, line {places[-1].lineno}: {text}" if places else text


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
        order = json.loads(line)
        if "list" in order:
            host.list_generators(order["list"])
        elif "make" in order:
            host.make(order)
        else:
            host.run(order)
