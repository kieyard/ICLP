// SPDX-License-Identifier: GPL-2.0-or-later
use crate::{CellId, EditError, MOST_WIRES, is_wire_name};
use iclp_geom::{Coord, Point, Transform};

/// A drawing of a circuit with symbols and wires. Positions are in steps of its
/// own grid, which have nothing to do with sizes on the chip.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct Schematic {
    /// The symbols.
    pub parts: Vec<SchematicPart>,
    /// The wires, in straight pieces.
    pub wires: Vec<Segment>,
}

/// A symbol in a [`Schematic`].
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SchematicPart {
    /// What it stands for.
    pub symbol: Symbol,
    /// Where it is, and which way round.
    pub place: Transform,
}

/// What a part of a [`Schematic`] stands for.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Symbol {
    /// A transistor.
    Transistor {
        /// Its kind, by the name that the technology has for it.
        device: String,
        /// The channel's width, in database units.
        width: Coord,
        /// The channel's length, in database units.
        length: Coord,
    },
    /// Another cell, with pins on the left and on the right, each from the top
    /// down. The pins are written down here, so that wires stay on them when
    /// the cell changes. Supplies are left out, as they are joined by name.
    ///
    /// A pin such as `A[7:0]` stands for eight, as in
    /// [`wire_names`](crate::wire_names).
    Cell {
        /// The cell.
        cell: CellId,
        /// The names of the pins on the left, usually the inputs.
        left: Vec<String>,
        /// The names of the pins on the right, usually the outputs.
        right: Vec<String>,
        /// How many cells this one symbol stands for: at least 1. A pin takes
        /// a wire for each of them, or one that all of them share.
        copies: u32,
    },
    /// A supply. Everything on one of the same name is joined.
    Supply(String),
    /// A pin of the cell, by its name. Like a [`Name`](Self::Name), it can stand
    /// for several.
    Pin(String),
    /// A name for a wire inside the cell, or for several as in
    /// [`wire_names`](crate::wire_names). Wires with the same name are joined.
    Name(String),
}

impl Symbol {
    /// The name that it gives to the wire it is on.
    pub fn name(&self) -> Option<&str> {
        match self {
            Symbol::Transistor { .. } | Symbol::Cell { .. } => None,
            Symbol::Supply(n) | Symbol::Pin(n) | Symbol::Name(n) => Some(n),
        }
    }
}

/// A straight piece of wire in a [`Schematic`]: level or upright.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Segment {
    a: Point,
    b: Point,
}

impl Segment {
    /// A piece between two different points, one straight beside or above the
    /// other. `None` for any others.
    pub fn new(a: Point, b: Point) -> Option<Segment> {
        let straight = (a.x == b.x) != (a.y == b.y);
        straight.then(|| Segment {
            a: a.min(b),
            b: a.max(b),
        })
    }

    /// Its ends: the left or lower one first.
    pub fn ends(&self) -> [Point; 2] {
        [self.a, self.b]
    }

    /// Whether it is level, rather than upright.
    pub fn is_level(&self) -> bool {
        self.a.y == self.b.y
    }

    /// Whether a point is on it, its ends included.
    pub fn contains(&self, p: Point) -> bool {
        (self.a.x..=self.b.x).contains(&p.x) && (self.a.y..=self.b.y).contains(&p.y)
    }
}

impl Schematic {
    /// The furthest from the middle that anything can be, in steps.
    pub const FURTHEST: Coord = 100_000;

    /// Whether there is nothing in it.
    pub fn is_empty(&self) -> bool {
        self.parts.is_empty() && self.wires.is_empty()
    }

    /// The cells that it has symbols of. One can come up more than once.
    pub fn cells(&self) -> impl Iterator<Item = CellId> + '_ {
        self.parts.iter().filter_map(|p| match p.symbol {
            Symbol::Cell { cell, .. } => Some(cell),
            _ => None,
        })
    }

    /// Checks sizes, names and positions.
    pub(crate) fn check(&self) -> Result<(), EditError> {
        let bad = |why: &str| Err(EditError::InvalidSchematic(why.to_owned()));
        for p in &self.parts {
            match &p.symbol {
                Symbol::Transistor { width, length, .. } if *width <= 0 || *length <= 0 => {
                    return bad("a transistor needs a width and a length");
                }
                Symbol::Cell { copies, .. } if !(1..=MOST_WIRES as u32).contains(copies) => {
                    return bad("there are too many copies of a cell, or none");
                }
                Symbol::Cell { left, right, .. } => {
                    let bad = left.iter().chain(right).find(|n| !is_wire_name(n));
                    if let Some(n) = bad {
                        return Err(EditError::InvalidLabel(n.clone()));
                    }
                }
                s => {
                    if let Some(n) = s.name().filter(|n| !is_wire_name(n)) {
                        return Err(EditError::InvalidLabel(n.to_owned()));
                    }
                }
            }
        }
        let parts = self.parts.iter().map(|p| p.place.offset);
        let ends = self.wires.iter().flat_map(Segment::ends);
        let far = |v: Coord| !(-Self::FURTHEST..=Self::FURTHEST).contains(&v);
        match parts.chain(ends).any(|p| far(p.x) || far(p.y)) {
            true => bad("something in it is too far away"),
            false => Ok(()),
        }
    }
}
