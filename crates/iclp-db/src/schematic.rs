// SPDX-License-Identifier: GPL-2.0-or-later
use crate::{EditError, Label};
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
    /// A supply. Everything on one of the same name is joined.
    Supply(String),
    /// A pin of the cell, by its name.
    Pin(String),
    /// A name for a wire inside the cell. Wires with the same name are joined.
    Name(String),
}

impl Symbol {
    /// The name that it gives to the wire it is on.
    pub fn name(&self) -> Option<&str> {
        match self {
            Symbol::Transistor { .. } => None,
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

    /// Checks sizes, names and positions.
    pub(crate) fn check(&self) -> Result<(), EditError> {
        let bad = |why: &str| Err(EditError::InvalidSchematic(why.to_owned()));
        for p in &self.parts {
            match &p.symbol {
                Symbol::Transistor { width, length, .. } if *width <= 0 || *length <= 0 => {
                    return bad("a transistor needs a width and a length");
                }
                s => {
                    if let Some(n) = s.name().filter(|n| !Label::is_valid(n)) {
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
