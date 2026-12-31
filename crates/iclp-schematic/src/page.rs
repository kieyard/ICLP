// SPDX-License-Identifier: GPL-2.0-or-later
use crate::symbol::pins;
use iclp_db::{Schematic, SchematicPart, Segment, Symbol};
use iclp_geom::{Orientation, Point, Transform};

/// Fills a schematic with symbols, one after the other, whose wires are joined by
/// their names.
#[derive(Debug, Clone, Default)]
pub struct Page {
    s: Schematic,
    at: [i64; 2],
    tall: i64,
    width: i64,
}

/// How much room a symbol needs, with the names on its pins.
struct Room {
    left: i64,
    right: i64,
    up: i64,
    down: i64,
}

fn room(own: &[Point], wires: &[String]) -> Room {
    // About as wide as the names are when they are written.
    let long = |left: bool| {
        let mut most = 2;
        for (p, w) in own.iter().zip(wires) {
            if (p.x < 0) == left {
                most = most.max(w.len() as i64 * 2 / 3 + 2);
            }
        }
        most
    };
    let reach = |f: fn(&Point) -> i64| own.iter().map(f).max().unwrap_or(0);
    Room {
        left: long(true) + reach(|p| -p.x),
        right: reach(|p| p.x) + long(false),
        up: reach(|p| p.y),
        down: reach(|p| -p.y),
    }
}

impl Page {
    /// An empty page. Its rows are about this wide.
    pub fn new(width: i64) -> Page {
        Page {
            width,
            ..Page::default()
        }
    }

    /// Puts a symbol exactly there.
    pub fn put(&mut self, symbol: Symbol, at: Point) {
        self.s.parts.push(SchematicPart {
            symbol,
            place: Transform::new(Orientation::R0, at),
        });
    }

    /// Puts a symbol there, with a name on each of its pins.
    pub fn put_named(&mut self, symbol: Symbol, at: Point, wires: &[String]) {
        let own = own_pins(&symbol);
        self.put(symbol, at);
        for (p, w) in own.iter().zip(wires) {
            let on = Point::new(at.x + p.x, at.y + p.y);
            // A name is written to the right, so on the left there is a line for it.
            let away = match p.x < 0 {
                true => w.len() as i64 / 2 + 1,
                false => 0,
            };
            let end = Point::new(on.x - away, on.y);
            self.s.wires.extend(Segment::new(end, on));
            self.put(Symbol::Name(w.clone()), end);
        }
    }

    /// Puts a symbol after the last one, with a name on each of its pins.
    pub fn add(&mut self, symbol: Symbol, wires: &[String]) {
        let r = room(&own_pins(&symbol), wires);
        if self.at[0] > 0 && self.at[0] + r.left + r.right > self.width {
            self.next_row();
        }
        let at = Point::new(self.at[0] + r.left, self.at[1] - r.up);
        self.at[0] += r.left + r.right;
        self.tall = self.tall.max(r.up + r.down + 2);
        self.put_named(symbol, at, wires);
    }

    /// The next symbol goes at the left again.
    pub fn next_row(&mut self) {
        self.at = [0, self.at[1] - self.tall - 3];
        self.tall = 0;
    }

    /// Puts symbols below each other, in columns of up to `most`. The next ones go
    /// beside them.
    pub fn add_columns(&mut self, parts: Vec<(Symbol, Vec<String>)>, most: usize) {
        for column in parts.chunks(most.max(1)) {
            let rooms: Vec<Room> = column
                .iter()
                .map(|(s, wires)| room(&own_pins(s), wires))
                .collect();
            let widest = |f: fn(&Room) -> i64| rooms.iter().map(f).max().unwrap_or(0);
            let x = self.at[0] + widest(|r| r.left);
            let mut y = self.at[1];
            for ((symbol, wires), r) in column.iter().zip(&rooms) {
                self.put_named(symbol.clone(), Point::new(x, y - r.up), wires);
                y -= r.up + r.down + 4;
            }
            self.at[0] = x + widest(|r| r.right) + 1;
            self.tall = self.tall.max(self.at[1] - y);
        }
    }

    /// Leaves room on the right of what is there. Returns where it ends.
    pub fn skip(&mut self, by: i64) -> i64 {
        self.at[0] += by;
        self.at[0]
    }

    /// What is on it.
    pub fn finish(self) -> Schematic {
        self.s
    }
}

fn own_pins(symbol: &Symbol) -> Vec<Point> {
    pins(&SchematicPart {
        symbol: symbol.clone(),
        place: Transform::new(Orientation::R0, Point::ORIGIN),
    })
}
