#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-2.0-or-later
"""Check that ICLP reads every kind of OASIS record in the same way as KLayout.

No program uses all of the format when it writes a file, so this makes random files
byte by byte: all kinds of shapes, lists of points and repetitions, relative
positions, names with and without numbers, compressed blocks, and records that
leave out whatever is the same as before. KLayout reads each one directly, and
ICLP turns it into GDSII and into OASIS, which KLayout reads too. All three must
have the same cells, labels and shapes.

Usage:
    pip install klayout
    python scripts/check_oasis_with_klayout.py path/to/iclp-cli [how many] [seed]
"""

import os
import random
import struct
import subprocess
import sys
import tempfile
import zlib

import klayout.db as kdb

# Numbers that no technology uses, as ICLP keeps some labels with their wires.
LAYERS = [(900, 0), (901, 0), (901, 5), (30000, 7)]


def number(v):
    out = bytearray()
    while v >= 0x80:
        out.append(v & 0x7F | 0x80)
        v >>= 7
    return bytes(out) + bytes([v])


def signed(v):
    return number(abs(v) << 1 | (v < 0))


def string(s):
    return number(len(s)) + s.encode()


DIRECTIONS = [(1, 0), (0, 1), (-1, 0), (0, -1), (1, 1), (-1, 1), (-1, -1), (1, -1)]


class Maker:
    """Makes one file. `last` is what records can leave out."""

    def __init__(self, rng):
        self.rng = rng
        self.last = {}
        self.relative = False
        self.names_at_end = rng.random() < 0.5

    def step(self, x, y):
        """A step in any direction, in the short form or the long one."""
        far = max(abs(x), abs(y))
        for i, (dx, dy) in enumerate(DIRECTIONS):
            if (x, y) == (dx * far, dy * far) and self.rng.random() < 0.7:
                return number(far << 4 | i << 1)
        return number(abs(x) << 2 | (x < 0) << 1 | 1) + signed(y)

    def keep(self, key, value, encode, chance=0.6):
        """Bytes for a value, or none if it is the same as the last one."""
        if self.last.get(key) == value and self.rng.random() < chance:
            return None
        self.last[key] = value
        return encode(value)

    def often_same(self, key, new):
        """Often what was there last, so that there is something to leave out."""
        if key in self.last and self.rng.random() < 0.4:
            return self.last[key]
        return new()

    def layer(self, names=("layer", "datatype")):
        if all(n in self.last for n in names) and self.rng.random() < 0.4:
            return b"", 0
        values = self.rng.choice(LAYERS)
        parts = [self.keep(n, v, number) for n, v in zip(names, values)]
        bits = (parts[0] is not None) | (parts[1] is not None) << 1
        return b"".join(p for p in parts if p is not None), bits

    def place(self, what, bits):
        """A position and maybe a repetition."""
        rng = self.rng
        x0, y0 = self.last.get(what, (0, 0))
        x, y = rng.randrange(-5000, 5000), rng.randrange(-5000, 5000)
        out, info = b"", 0
        if rng.random() < 0.8:
            out += signed(x - x0 if self.relative else x)
            info |= bits[0]
        else:
            x = x0
        if rng.random() < 0.8:
            out += signed(y - y0 if self.relative else y)
            info |= bits[1]
        else:
            y = y0
        self.last[what] = (x, y)
        if rng.random() < 0.3:
            out += self.repetition()
            info |= bits[2]
        return out, info

    def repetition(self):
        rng = self.rng
        first = 0 if self.last.get("repetition") else 1
        kind = rng.randrange(first, 12)
        self.last["repetition"] = True
        n, m = rng.randrange(2, 5), rng.randrange(2, 5)
        far = lambda: rng.randrange(0, 900)
        way = lambda: self.step(rng.randrange(-900, 900), rng.choice([0, rng.randrange(-900, 900)]))
        out = number(kind)
        if kind == 1:
            out += number(n - 2) + number(m - 2) + number(far()) + number(far())
        elif kind in (2, 3):
            out += number(n - 2) + number(far())
        elif kind in (4, 5, 6, 7):
            out += number(n - 2)
            if kind in (5, 7):
                out += number(rng.randrange(1, 9))
            out += b"".join(number(far()) for _ in range(n - 1))
        elif kind == 8:
            out += number(n - 2) + number(m - 2) + way() + way()
        elif kind == 9:
            out += number(n - 2) + way()
        elif kind in (10, 11):
            out += number(n - 2)
            if kind == 11:
                out += number(rng.randrange(1, 9))
            out += b"".join(way() for _ in range(n - 1))
        return out

    def corners(self, closed):
        """A list of points whose polygon doesn't cross itself: a staircase, or a
        few points around the middle."""
        rng = self.rng
        kind = rng.randrange(6)
        side = lambda: rng.randrange(1, 400)
        if kind < 2 or kind == 2:
            # Steps that only go up and to the right, so the way back is free.
            steps = 2 * rng.randrange(1, 5)
            deltas = [side() for _ in range(steps)]
            if kind < 2:
                return number(kind) + number(steps) + b"".join(signed(d) for d in deltas)
            out = [number(d << 2 | i % 2) for i, d in enumerate(deltas)]
            if closed:
                out.append(number(sum(deltas[0::2]) << 2 | 2))
            return number(2) + number(len(out)) + b"".join(out)
        if kind == 3:
            # An octagon.
            a, b = side(), side()
            out = [number(d << 3 | w) for w, d in zip((0, 4, 1, 5, 2, 6, 3), (a, b) * 4)]
            if not closed:
                out = out[: rng.randrange(1, 7)]
            return number(3) + number(len(out)) + b"".join(out)
        # Four corners at any angle.
        points = [(0, 0), (side(), -side()), (400 + side(), 400 + side()), (-side(), side())]
        deltas = [(q[0] - p[0], q[1] - p[1]) for p, q in zip(points, points[1:])]
        if kind == 5:
            deltas = [
                (d[0] - e[0], d[1] - e[1]) for d, e in zip(deltas, [(0, 0)] + deltas)
            ]
        return number(kind) + number(len(deltas)) + b"".join(self.step(*d) for d in deltas)

    def element(self, cells):
        rng = self.rng
        kind = rng.choice([17, 18, 19, 20, 20, 21, 22, 23, 24, 25, 26, 26, 15])
        if kind == 15:
            self.relative = rng.random() < 0.5
            return number(16 if self.relative else 15)
        if kind in (17, 18):
            if not cells:
                return b""
            i = self.often_same("cell", lambda: rng.randrange(len(cells)))
            i = i if i < len(cells) else 0
            numbered = rng.random() < 0.5
            cell = self.keep("cell", i, lambda i: number(cells[i][1]) if numbered else string(cells[i][0]))
            info = 0 if cell is None else 0x80 | numbered << 6
            out = cell or b""
            turns = rng.randrange(4)
            info |= rng.random() < 0.5
            if kind == 17:
                info |= turns << 1
            else:
                if rng.random() < 0.5:
                    info |= 4
                    out += rng.choice([b"\x00\x01", b"\x07" + struct.pack("<d", 1.0)])
                if rng.random() < 0.7:
                    info |= 2
                    out += rng.choice(
                        [number(0) + number(90 * turns), b"\x06" + struct.pack("<f", 90.0 * turns)]
                    )
            where, bits = self.place("cell at", (0x20, 0x10, 0x08))
            return number(kind) + bytes([info | bits]) + out + where
        if kind == 19:
            i = self.often_same("text", lambda: rng.randrange(3))
            # KLayout 0.30.14 gets a name wrong that follows a number whose name
            # comes later in the file, so those files have only numbers.
            numbered = self.names_at_end or rng.random() < 0.5
            text = self.keep("text", i, lambda i: number(i) if numbered else string(f"T{i}"))
            info = 0 if text is None else 0x40 | numbered << 5
            layer, bits = self.layer(("text layer", "text type"))
            info |= bits
            where, bits = self.place("text at", (0x10, 0x08, 0x04))
            return number(kind) + bytes([info | bits]) + (text or b"") + layer + where
        layer, info = self.layer()
        out = layer
        size = lambda: rng.randrange(1, 600)
        if kind == 20:
            w = self.often_same("w", size)
            square = rng.random() < 0.3
            h = w if square else self.often_same("h", size)
            part = self.keep("w", w, number)
            info |= (part is not None) << 6
            out += part or b""
            if square:
                info |= 0x80
                self.last["h"] = w
            else:
                part = self.keep("h", h, number)
                info |= (part is not None) << 5
                out += part or b""
        elif kind in (21, 22):
            if kind == 22:
                half = self.keep("half", self.often_same("half", size), number)
                if half is not None:
                    info |= 0x40
                    out += half
                half = self.last["half"]
                if self.last.get("ends") != (half, half) and self.last.get("ends") != (0, 0) or rng.random() < 0.5:
                    info |= 0x80
                    end = rng.choice([0, half])
                    code = rng.choice([1, 3]) if end == 0 else rng.choice([2, 3])
                    out += number(code << 2 | code)
                    if code == 3:
                        out += signed(end) * 2
                    self.last["ends"] = (end, end)
            key = f"points {kind}"
            if key not in self.last or rng.random() < 0.6:
                info |= 0x20
                out += self.corners(kind == 21)
                self.last[key] = True
        elif kind in (23, 24, 25):
            upright = rng.random() < 0.5
            w, h = size(), size()
            long = h if upright else w
            a, b = rng.randrange(-long // 2, long // 2 + 1), rng.randrange(-long // 2, long // 2 + 1)
            info |= upright << 7
            for bit, key, v in ((0x40, "w", w), (0x20, "h", h)):
                self.last[key] = v
                info |= bit
                out += number(v)
            out += signed(a) if kind != 25 else b""
            out += signed(b) if kind != 24 else b""
        elif kind == 26:
            t = rng.randrange(26)
            part = self.keep("trapezoid", t, number)
            info |= (part is not None) << 7
            out += part or b""
            w, h = size(), size()
            if t < 8:
                w += 2 * h
            elif t < 16:
                h += 2 * w
            if t not in (20, 21):
                info |= 0x40
                out += number(w)
                self.last["w"] = w
            else:
                self.last["w"] = None
            if t < 16 or t in (20, 21, 24):
                info |= 0x20
                out += number(h)
                self.last["h"] = h
            else:
                self.last["h"] = None
            # Sizes that follow from the kind of trapezoid aren't left out later.
            for key in ("w", "h"):
                if self.last[key] is None:
                    del self.last[key]
        where, bits = self.place("at", (0x10, 0x08, 0x04))
        out = number(kind) + bytes([info | bits]) + out + where
        if rng.random() < 0.1:
            out += b"\x1c\x14\x01p\x08\x05" + (b"\x1d" if rng.random() < 0.5 else b"")
        return out

    def file(self):
        rng = self.rng
        names = [f"C{i}" for i in range(rng.randrange(1, 5))]
        numbers = rng.sample(range(200), len(names)) if rng.random() < 0.5 else list(range(len(names)))
        cells = list(zip(names, numbers))
        implied = numbers == list(range(len(names)))
        table = b"".join(
            (b"\x03" + string(n)) if implied else (b"\x04" + string(n) + number(i)) for n, i in cells
        )
        table += b"".join(b"\x05" + string(f"T{i}") for i in range(3))
        body = b"" if self.names_at_end else table
        for i, (name, n) in enumerate(cells):
            body += rng.choice([b"\x0d" + number(n), b"\x0e" + string(name)])
            self.last, self.relative = {}, False
            for _ in range(rng.randrange(1, 4)):
                part = b"".join(self.element(cells[:i]) for _ in range(rng.randrange(1, 12)))
                if part and rng.random() < 0.4:
                    c = zlib.compressobj(9, zlib.DEFLATED, -15)
                    small = c.compress(part) + c.flush()
                    part = b"\x22\x00" + number(len(part)) + number(len(small)) + small
                body += part + b"\x00" * rng.randrange(2)
        body += table if self.names_at_end else b""
        out = b"%SEMI-OASIS\r\n\x01\x031.0"
        out += rng.choice([b"\x00" + number(1000), b"\x07" + struct.pack("<d", 1000.0)])
        tables = bytes(12)
        late = rng.random() < 0.5
        out += (b"\x01" if late else b"\x00" + tables) + body
        scheme = rng.randrange(3)
        end = b"\x02" + (tables if late else b"")
        padding = 256 - len(end) - 2 - 1 - (4 if scheme else 0)
        out += end + number(padding) + bytes(padding) + bytes([scheme])
        if scheme:
            total = zlib.crc32(out) if scheme == 1 else sum(out) & 0xFFFFFFFF
            out += struct.pack("<I", total)
        return out


def differences(one, two):
    a, b = kdb.Layout(), kdb.Layout()
    a.read(one)
    b.read(two)
    names = lambda layout: {c.name for c in layout.each_cell()}
    if names(a) != names(b):
        return [f"cells {names(a)} and {names(b)}"]
    out = []
    for name in sorted(names(a)):
        for layer, datatype in LAYERS:
            shapes, texts = [], []
            for layout in (a, b):
                li = layout.layer(layer, datatype)
                cell = layout.cell(name)
                shapes.append(kdb.Region(cell.begin_shapes_rec(li)))
                found = [s for s in cell.shapes(li).each(kdb.Shapes.STexts)]
                # KLayout keeps only one of several copies in the same place.
                texts.append(sorted({(s.text_string, s.text_pos.x, s.text_pos.y) for s in found}))
            wrong = (shapes[0] ^ shapes[1]).merged()
            if wrong.area():
                out.append(f"cell {name} layer {layer}/{datatype}: shapes differ in {wrong.bbox()}")
            if texts[0] != texts[1]:
                out.append(f"cell {name} layer {layer}/{datatype}: {texts[0]} and {texts[1]}")
    return out


def main():
    if len(sys.argv) < 2:
        print(__doc__)
        return 2
    cli = sys.argv[1]
    count = int(sys.argv[2]) if len(sys.argv) > 2 else 500
    seed = int(sys.argv[3]) if len(sys.argv) > 3 else 1
    bad = shapes = 0
    with tempfile.TemporaryDirectory() as tmp:
        source = os.path.join(tmp, "random.oas")
        for i in range(seed, seed + count):
            data = Maker(random.Random(i)).file()
            with open(source, "wb") as f:
                f.write(data)
            problems = []
            try:
                for ending in ("gds", "oas"):
                    out = os.path.join(tmp, "iclp." + ending)
                    run = subprocess.run([cli, "convert", source, out], capture_output=True, text=True)
                    if run.returncode:
                        problems.append(f"ICLP: {run.stderr.strip()}")
                    else:
                        problems += [f"{ending}: {p}" for p in differences(source, out)]
            except RuntimeError as e:
                problems.append(f"KLayout: {e}")
            shapes += len(data)
            if problems:
                bad += 1
                if bad <= 10:
                    print(f"FAIL file {i}: " + "; ".join(problems[:3]))
    print(f"{count - bad} of {count} random files are the same ({shapes:,} bytes)")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
