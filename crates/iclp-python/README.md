# `iclp` for Python

Draw, check, compare and simulate chip layouts from a script. It is the same code as the ICLP
app, so both find the same mistakes and read the same files.

```python
import iclp

design = iclp.open("adder.iclp")
for cell in design:
    for problem in cell.check():
        print(cell.name, problem)
        print("  why:", problem.why)
        print("  fix:", problem.fix)
```

## In the app

The **Script** menu needs Python 3.10 or later on your computer. Nothing else has to be
installed: this package comes with the app.

- **Console** runs what you type on the open design. `cell` is the open cell, `design` is all of
  it, and `iclp` is this package. An empty line ends a loop, and the up arrow brings back what you
  typed before.
- **Run Script…** runs a file, with the same names to hand.
- **Record a Script** writes what you draw as Python, so that you can do it again or change it.
- `show(...)` marks places on the drawing: regions, problems, nets, shapes, placed cells or boxes.
  `show()` takes the marks away.

Whatever the code did to the design is one step to undo. If you draw while it runs, then your
drawing stays and the code's changes are left out. **Stop** ends code that takes too long, and
Python forgets its variables.

Scripts can do everything that you can on your computer, such as reading and deleting files. Only
run those that you trust.

## Installing it for use without the app

It isn't on PyPI yet, so build it from the repository. You need Rust and Python 3.10 or later:

```
python -m venv .venv
.venv/bin/pip install ./crates/iclp-python      # on Windows: .venv\Scripts\pip
.venv/bin/python examples/python/inverter.py
```

`help(iclp.Cell)` describes everything a cell can do, and editors show types and complete names.

## Numbers

Numbers are in lambda if the technology has one, as in `iclp-edu`, and otherwise in
micrometres, as in `sky130`. These are the numbers that lessons and rules use. For micrometres
whatever the technology is, use `iclp.open(path, unit="um")` or `iclp.Design(unit="um")`.
`design.unit` says which it is.

Boxes are `(x0, y0, x1, y1)` and places are `(x, y)`.

## Drawing

```python
design = iclp.Design("iclp-edu")
cell = design.new_cell("mine")

cell.draw_box("metal1", 0, 0, 20, 4)
cell.draw_wire("metal1", [(2, 2), (2, 30), (18, 30)])      # as narrow as the rules allow
cell.draw_polygon("poly", [(0, 40), (6, 40), (6, 42), (2, 42), (2, 48), (0, 48)])
cell.label("A", "metal1", 2, 2)

cell.place_transistor("nmos", width=8, fingers=2, at=(50, 0))
cell.place_contacts("contact", "poly", at=(50, 20))

row = design.new_cell("row")
row.place(cell, (0, 0), columns=4)                          # side by side
row.place(cell, (0, 200), rotate=90, mirror=True)

design.save("mine.iclp")                                    # or .gds, .oas, .cif
row.picture("row.svg")                                      # or .png
```

Drawing gives you the shape, label or placed cell, with `move` and `remove`. `cell.shapes()`,
`cell.labels()` and `cell.placed()` list what is there.

## Checking

| | |
|---|---|
| `cell.check()` | Problems with the design rules. An empty list means there are none |
| `cell.circuit_problems()` | Names that are joined or apart, stray labels, and gates that don't work |
| `cell.compare("nand2")` | Whether it is the circuit it should be (LVS): one of `iclp.circuits()`, a SPICE or Verilog file, or without a name the cell's own schematic |

### Checks of your own

A check is a function. It takes the cell and returns where it is wrong, as a region. Its name
is the name of the rule, and its docstring says what is wrong:

```python
def wide_metal(cell):
    """Metal wider than 30 needs slots, or it can bulge when it is polished."""
    return cell.region("metal1").shrink(15).grow(15)

for problem in cell.check(wide_metal):
    print(problem)
```

It can also return a list of `iclp.Problem`s, or `None`. `examples/python/own_check.py` has more.

`cell.region("metal1")` is the area that a layer covers, with everything that is placed in the
cell. It also takes the layers that ICLP works out, such as `gate`. With regions you can:

- combine them: `a & b` (in both), `a | b` (in either), `a - b` (only in `a`), `a ^ b` (in just one);
- change them: `grow`, `shrink`, `moved`, `touching`;
- measure them: `area`, `box`, `boxes()`, `pieces()`, `narrower_than(3)`, `gaps_narrower_than(3)`.

## The circuit

```python
for t in cell.transistors():
    print(t.name, t.kind, t.width, t.gate, t.source, t.drain)

print(cell.spice())                                         # a netlist
print(cell.verilog())                                       # the same as Verilog

table = cell.truth_table()
print(table)
print(table.wrong("Y = not (A and B)"))                     # the rows that aren't that

print(cell.simulate(A=1, B=0))                              # {'Y': 1}
sim = cell.simulator(A=1, B=0)                              # remembers, so it can follow a latch
sim.set(B=1)
print(sim["Y"], sim.explain("Y"))

print(cell.speed())                                         # how fast a clock can be, estimated

for delay in cell.delays():                                 # needs ngspice
    print(delay)
```

## Cells from a few numbers

A generator is a function that draws a cell. Its other parameters are the numbers to choose, and
each needs a default:

```python
import iclp

@iclp.generator(layer=["metal1", "metal2"], teeth=range(2, 50))
def comb(cell, teeth=5, layer="metal1", wide=4.0):
    """A bar with teeth."""
    cell.draw_box(layer, 0, 0, teeth * 2 * wide - wide, wide)
    for i in range(teeth):
        cell.draw_box(layer, i * 2 * wide, wide, i * 2 * wide + wide, 30)

design = iclp.Design()
top = design.new_cell("top")
placed = comb.place(top, (0, 0), teeth=8)
comb.change(placed, layer="metal2")
print(comb.values(placed))
```

- `5` is a whole number, `4.0` a number, `"metal1"` text and `True` a choice. A `range` or a list
  says what it can be. For anything else, raise a `ValueError` that says what is wrong.
- The numbers are saved with the cell. Cells that are made with the same ones are one cell.
- A generator only draws in the cell that it gets. For cells inside that, use another generator,
  as [`ring_oscillator.py`](../../examples/python/generators/ring_oscillator.py) does.

**In the app:** put the file in your folder of generators with **Place > My Generators > Add a
file…**. Then there is a form for its numbers, and you can place it with a click. Select a placed
one to change its numbers. After you have changed the file, press **Read again**, and then **Draw
it again** on the cells that should follow. Scripts in the app can import the file too.

ICLP only runs generators from that folder, never ones that come with a design. A design that you
get from someone else has the shapes in it, so it opens without the generator.

## When something can't be done

A wrong name or number is a `ValueError` or a `KeyError`. `iclp.Error` is for the rest, such as
a file that can't be read or a cell that would be inside itself. When ICLP has to leave something
out, such as a layer with slanted edges, it gives a Python warning.

## Working on it

`src/` is the Rust half (the module `iclp._native`), and `python/iclp/` is the Python half.
`_app.py` is the other end of the app's console, which runs Python as a program of its own.
When you add something, add its types to `_native.pyi` too: a test compares the two.

```
cargo build -p iclp-python
python scripts/check_python.py
```

The app looks for the library in its own folder, so `cargo build -p iclp-python` is also what the
console needs when you build ICLP yourself.
