// SPDX-License-Identifier: GPL-2.0-or-later
//! The numbers, texts and lists of points that OASIS records are made of.
//!
//! Whole numbers take as few bytes as they can: seven bits of the number in
//! each byte, the smallest first, with the top bit set in all but the last.

use iclp_geom::Point;

/// The first bytes of every OASIS file.
pub(crate) const MAGIC: &[u8] = b"%SEMI-OASIS\r\n";

/// Record types.
pub(crate) mod rt {
    pub const PAD: u64 = 0;
    pub const START: u64 = 1;
    pub const END: u64 = 2;
    pub const CELLNAME: u64 = 3;
    pub const CELLNAME_NUMBERED: u64 = 4;
    pub const TEXTSTRING: u64 = 5;
    pub const TEXTSTRING_NUMBERED: u64 = 6;
    pub const PROPNAME: u64 = 7;
    pub const PROPNAME_NUMBERED: u64 = 8;
    pub const PROPSTRING: u64 = 9;
    pub const PROPSTRING_NUMBERED: u64 = 10;
    pub const LAYERNAME: u64 = 11;
    pub const LAYERNAME_TEXT: u64 = 12;
    pub const CELL_NUMBERED: u64 = 13;
    pub const CELL: u64 = 14;
    pub const XYABSOLUTE: u64 = 15;
    pub const XYRELATIVE: u64 = 16;
    pub const PLACEMENT: u64 = 17;
    pub const PLACEMENT_TURNED: u64 = 18;
    pub const TEXT: u64 = 19;
    pub const RECTANGLE: u64 = 20;
    pub const POLYGON: u64 = 21;
    pub const PATH: u64 = 22;
    pub const TRAPEZOID: u64 = 23;
    pub const TRAPEZOID_A: u64 = 24;
    pub const TRAPEZOID_B: u64 = 25;
    pub const CTRAPEZOID: u64 = 26;
    pub const CIRCLE: u64 = 27;
    pub const PROPERTY: u64 = 28;
    pub const PROPERTY_AGAIN: u64 = 29;
    pub const XNAME: u64 = 30;
    pub const XNAME_NUMBERED: u64 = 31;
    pub const XELEMENT: u64 = 32;
    pub const XGEOMETRY: u64 = 33;
    pub const CBLOCK: u64 = 34;
}

/// The checksum that ends a file: the CRC-32 that ZIP and PNG files use.
pub(crate) fn crc32(bytes: &[u8]) -> u32 {
    const TABLE: [u32; 256] = {
        let mut table = [0; 256];
        let mut i = 0;
        while i < 256 {
            let mut c = i as u32;
            let mut k = 0;
            while k < 8 {
                c = if c & 1 == 1 {
                    0xEDB8_8320 ^ (c >> 1)
                } else {
                    c >> 1
                };
                k += 1;
            }
            table[i] = c;
            i += 1;
        }
        table
    };
    !bytes
        .iter()
        .fold(!0, |c, &b| TABLE[usize::from((c as u8) ^ b)] ^ (c >> 8))
}

/// Builds records.
#[derive(Default)]
pub(crate) struct Writer {
    pub buf: Vec<u8>,
}

impl Writer {
    pub fn byte(&mut self, b: u8) {
        self.buf.push(b);
    }

    pub fn number(&mut self, mut v: u64) {
        while v >= 0x80 {
            self.buf.push(v as u8 | 0x80);
            v >>= 7;
        }
        self.buf.push(v as u8);
    }

    /// A number that can be negative: its sign is the lowest bit.
    pub fn signed(&mut self, v: i64) {
        self.number(v.unsigned_abs() << 1 | u64::from(v < 0));
    }

    pub fn string(&mut self, s: &str) {
        self.number(s.len() as u64);
        self.buf.extend_from_slice(s.as_bytes());
    }

    /// A step in any direction. The eight main directions have a shorter form.
    pub fn step(&mut self, d: Point) {
        let (x, y) = (d.x.unsigned_abs(), d.y.unsigned_abs());
        if x == 0 || y == 0 || x == y {
            let direction = match (d.x.signum(), d.y.signum()) {
                (0 | 1, 0) => 0,
                (0, 1) => 1,
                (-1, 0) => 2,
                (0, -1) => 3,
                (1, 1) => 4,
                (-1, 1) => 5,
                (-1, -1) => 6,
                _ => 7,
            };
            self.number(x.max(y) << 4 | direction << 1);
        } else {
            self.number(x << 2 | u64::from(d.x < 0) << 1 | 1);
            self.signed(d.y);
        }
    }

    /// The corners of a polygon or the points of a wire, after the first.
    pub fn points(&mut self, points: &[Point], closed: bool) {
        let n = points.len();
        let edges = if closed { n } else { n - 1 };
        let level = |i: usize| points[i].y == points[(i + 1) % n].y;
        let upright = |i: usize| points[i].x == points[(i + 1) % n].x;
        // Edges that take turns to be level and upright need one number each,
        // and the last corner of a polygon follows from the others.
        let turns = |first: usize| {
            (0..edges).all(|i| if i % 2 == first { level(i) } else { upright(i) })
                && (!closed || n.is_multiple_of(2))
        };
        let kind = (0..2).find(|&first| turns(first));
        let listed = if closed && kind.is_some() { n - 1 } else { n };
        self.number(kind.map_or(4, |k| k as u64));
        self.number(listed as u64 - 1);
        for i in 1..listed {
            let d = points[i] - points[i - 1];
            match kind {
                Some(_) => self.signed(d.x + d.y),
                None => self.step(d),
            }
        }
    }
}

/// How far the reader is in some bytes: the file, or a block of it that was
/// compressed.
pub(crate) struct Reader<'a> {
    pub bytes: &'a [u8],
    pub pos: usize,
}

/// The kinds of delta in a list of points.
#[derive(Clone, Copy)]
enum Step {
    Level,
    Upright,
    Main4,
    Main8,
    Any,
}

impl<'a> Reader<'a> {
    pub fn is_done(&self) -> bool {
        self.pos >= self.bytes.len()
    }

    pub fn take(&mut self, n: u64) -> Result<&'a [u8], String> {
        let rest = &self.bytes[self.pos..];
        let taken = usize::try_from(n).ok().and_then(|n| rest.get(..n));
        let taken = taken.ok_or("the data ends in the middle of a record")?;
        self.pos += taken.len();
        Ok(taken)
    }

    pub fn byte(&mut self) -> Result<u8, String> {
        Ok(self.take(1)?[0])
    }

    pub fn number(&mut self) -> Result<u64, String> {
        let mut v = 0u64;
        let mut shift = 0;
        loop {
            let b = self.byte()?;
            let part = u64::from(b & 0x7F);
            // Zeros at the end are allowed, but make a number no bigger.
            if part != 0 {
                if shift >= 64 || (part << shift) >> shift != part {
                    return Err("a number is too large".into());
                }
                v |= part << shift;
            }
            if b & 0x80 == 0 {
                return Ok(v);
            }
            shift += 7;
        }
    }

    pub fn signed(&mut self) -> Result<i64, String> {
        let v = self.number()?;
        let size = (v >> 1) as i64;
        Ok(if v & 1 == 1 { -size } else { size })
    }

    pub fn string(&mut self) -> Result<String, String> {
        let n = self.number()?;
        Ok(String::from_utf8_lossy(self.take(n)?).into_owned())
    }

    pub fn real(&mut self) -> Result<f64, String> {
        let kind = self.number()?;
        self.real_of(kind)
    }

    pub fn real_of(&mut self, kind: u64) -> Result<f64, String> {
        Ok(match kind {
            0 => self.number()? as f64,
            1 => -(self.number()? as f64),
            2 => 1.0 / self.number()? as f64,
            3 => -1.0 / self.number()? as f64,
            4 => self.number()? as f64 / self.number()? as f64,
            5 => -(self.number()? as f64) / self.number()? as f64,
            6 => {
                let b = self.take(4)?.try_into().expect("four bytes");
                f64::from(f32::from_le_bytes(b))
            }
            7 => f64::from_le_bytes(self.take(8)?.try_into().expect("eight bytes")),
            k => return Err(format!("unknown type of number {k}")),
        })
    }

    /// Along one of the main directions, of which there are `2^bits`.
    fn along(v: u64, bits: u32) -> Point {
        let far = (v >> bits) as i64;
        match v & ((1 << bits) - 1) {
            0 => Point::new(far, 0),
            1 => Point::new(0, far),
            2 => Point::new(-far, 0),
            3 => Point::new(0, -far),
            4 => Point::new(far, far),
            5 => Point::new(-far, far),
            6 => Point::new(-far, -far),
            _ => Point::new(far, -far),
        }
    }

    /// A step in any direction.
    pub fn step(&mut self) -> Result<Point, String> {
        let v = self.number()?;
        if v & 1 == 0 {
            return Ok(Self::along(v >> 1, 3));
        }
        let x = (v >> 2) as i64;
        Ok(Point::new(if v & 2 == 0 { x } else { -x }, self.signed()?))
    }

    fn step_of(&mut self, kind: Step) -> Result<Point, String> {
        Ok(match kind {
            Step::Level => Point::new(self.signed()?, 0),
            Step::Upright => Point::new(0, self.signed()?),
            Step::Main4 => Self::along(self.number()?, 2),
            Step::Main8 => Self::along(self.number()?, 3),
            Step::Any => self.step()?,
        })
    }

    /// The corners of a polygon or the points of a wire. They are relative to
    /// the first, which is included.
    pub fn points(&mut self, closed: bool) -> Result<Vec<Point>, String> {
        let kind = self.number()?;
        let n = self.number()?;
        let far = || "a point is too far away".to_owned();
        let mut at = Point::new(0, 0);
        let mut speed = Point::new(0, 0);
        let mut out = vec![at];
        for i in 0..n {
            let step = match kind {
                0 | 1 if i % 2 == kind => Step::Level,
                0 | 1 => Step::Upright,
                2 => Step::Main4,
                3 => Step::Main8,
                4 | 5 => Step::Any,
                k => return Err(format!("unknown type of point list {k}")),
            };
            let mut d = self.step_of(step)?;
            if kind == 5 {
                speed = checked_add(speed, d).ok_or_else(far)?;
                d = speed;
            }
            at = checked_add(at, d).ok_or_else(far)?;
            out.push(at);
        }
        if closed && kind < 2 {
            if n < 2 || n % 2 == 1 {
                return Err(format!(
                    "a polygon has a list of {n} edges, which can't close"
                ));
            }
            // The last corner is where the edges back to the first one meet.
            out.push(if kind == 0 {
                Point::new(0, at.y)
            } else {
                Point::new(at.x, 0)
            });
        }
        Ok(out)
    }
}

/// The furthest that two things in a design can be apart.
pub(crate) const FURTHEST: i64 = u32::MAX as i64;

/// The sum of two distances. `None` if that is further than two things can be
/// apart, so that nothing that is calculated with it later overflows.
pub(crate) fn checked_add(a: Point, b: Point) -> Option<Point> {
    let sum = |a: i64, b: i64| {
        let v = a.checked_add(b)?;
        (-FURTHEST..=FURTHEST).contains(&v).then_some(v)
    };
    Some(Point::new(sum(a.x, b.x)?, sum(a.y, b.y)?))
}

/// Whether a design can have something here.
pub(crate) fn in_reach(p: Point) -> bool {
    i32::try_from(p.x).is_ok() && i32::try_from(p.y).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(bytes: &[u8]) -> Reader<'_> {
        Reader { bytes, pos: 0 }
    }

    #[test]
    fn numbers_take_as_few_bytes_as_they_can() {
        for (v, bytes) in [
            (0, vec![0]),
            (127, vec![127]),
            (128, vec![0x80, 1]),
            (16383, vec![0xFF, 0x7F]),
            (16384, vec![0x80, 0x80, 1]),
        ] {
            let mut w = Writer::default();
            w.number(v);
            assert_eq!(w.buf, bytes);
        }
        for v in [0, 1, -1, 63, -64, 1 << 40, -(1 << 40), i64::MAX, -i64::MAX] {
            let mut w = Writer::default();
            w.signed(v);
            assert_eq!(read(&w.buf).signed(), Ok(v));
        }
        assert_eq!(read(&[0x81, 0x80, 0]).number(), Ok(1));
        assert!(read(&[0xFF; 11]).number().is_err());
        assert!(read(&[0x80]).number().is_err());
    }

    #[test]
    fn real_numbers_can_be_written_in_eight_ways() {
        let mut half = vec![6];
        half.extend(0.5f32.to_le_bytes());
        let mut tenth = vec![7];
        tenth.extend(0.1f64.to_le_bytes());
        for (bytes, v) in [
            (vec![0, 5], 5.0),
            (vec![1, 5], -5.0),
            (vec![2, 4], 0.25),
            (vec![3, 4], -0.25),
            (vec![4, 3, 4], 0.75),
            (vec![5, 3, 4], -0.75),
            (half, 0.5),
            (tenth, 0.1),
        ] {
            assert_eq!(read(&bytes).real(), Ok(v));
        }
        assert!(read(&[8, 1]).real().is_err());
    }

    #[test]
    fn steps_and_lists_of_points_survive() {
        let p = |x, y| Point::new(x, y);
        for d in [
            p(0, 0),
            p(5, 0),
            p(0, 5),
            p(-5, 0),
            p(0, -5),
            p(5, 5),
            p(-5, 5),
            p(-5, -5),
            p(5, -5),
            p(5, -7),
            p(-300, 2),
        ] {
            let mut w = Writer::default();
            w.step(d);
            assert_eq!(read(&w.buf).step(), Ok(d));
        }
        let corner = [p(0, 0), p(20, 0), p(20, 10), p(10, 10), p(10, 30), p(0, 30)];
        let up = [p(0, 0), p(0, 9), p(4, 9), p(4, 0)];
        let slanted = [p(0, 0), p(10, 0), p(3, 7)];
        for (points, kind, closed) in [
            (&corner[..], 0, true),
            (&up[..], 1, true),
            (&slanted[..], 4, true),
            (&corner[..5], 0, false),
            (&up[..], 1, false),
            (&slanted[..], 4, false),
        ] {
            let mut w = Writer::default();
            w.points(points, closed);
            assert_eq!(w.buf[0], kind);
            assert_eq!(read(&w.buf).points(closed).unwrap(), points);
        }
        // Steps that say how much the step before changes.
        let mut w = Writer::default();
        w.number(5);
        w.number(3);
        for d in [p(10, 0), p(0, 5), p(-10, 0)] {
            w.step(d);
        }
        let bent = [p(0, 0), p(10, 0), p(20, 5), p(20, 10)];
        assert_eq!(read(&w.buf).points(true).unwrap(), bent);
        assert!(read(&[0, 3, 2, 2, 2]).points(true).is_err());
        assert!(read(&[9, 1, 2]).points(true).is_err());
    }

    #[test]
    fn the_checksum_is_the_usual_one() {
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
    }
}
