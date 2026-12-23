// SPDX-License-Identifier: GPL-2.0-or-later
//! The GDSII record layer: every GDSII file is a sequence of records, each a
//! big-endian 16-bit length (including the 4-byte header), a record type
//! byte, a data type byte, and the data.

/// Record types used by ICLP. Names follow the GDSII specification.
#[allow(missing_docs)]
pub(crate) mod rt {
    pub const HEADER: u8 = 0x00;
    pub const BGNLIB: u8 = 0x01;
    pub const LIBNAME: u8 = 0x02;
    pub const UNITS: u8 = 0x03;
    pub const ENDLIB: u8 = 0x04;
    pub const BGNSTR: u8 = 0x05;
    pub const STRNAME: u8 = 0x06;
    pub const ENDSTR: u8 = 0x07;
    pub const BOUNDARY: u8 = 0x08;
    pub const PATH: u8 = 0x09;
    pub const SREF: u8 = 0x0A;
    pub const AREF: u8 = 0x0B;
    pub const TEXT: u8 = 0x0C;
    pub const LAYER: u8 = 0x0D;
    pub const DATATYPE: u8 = 0x0E;
    pub const WIDTH: u8 = 0x0F;
    pub const XY: u8 = 0x10;
    pub const ENDEL: u8 = 0x11;
    pub const SNAME: u8 = 0x12;
    pub const COLROW: u8 = 0x13;
    pub const TEXTTYPE: u8 = 0x16;
    pub const STRING: u8 = 0x19;
    pub const NODE: u8 = 0x15;
    pub const STRANS: u8 = 0x1A;
    pub const MAG: u8 = 0x1B;
    pub const ANGLE: u8 = 0x1C;
    pub const PATHTYPE: u8 = 0x21;
    pub const BOX: u8 = 0x2D;
    pub const PROPATTR: u8 = 0x2B;
    pub const BGNEXTN: u8 = 0x30;
    pub const ENDEXTN: u8 = 0x31;
}

/// GDSII data types.
pub(crate) mod dt {
    pub const NONE: u8 = 0;
    pub const BITS: u8 = 1;
    pub const I16: u8 = 2;
    pub const I32: u8 = 3;
    pub const REAL8: u8 = 5;
    pub const ASCII: u8 = 6;
}

/// Encodes a number as a GDSII 8-byte real: sign bit, 7-bit excess-64
/// exponent of 16, and a 56-bit fraction. (GDSII predates IEEE floating point.)
pub(crate) fn f64_to_real8(v: f64) -> u64 {
    if v == 0.0 || !v.is_finite() {
        return 0;
    }
    let sign = if v < 0.0 { 1u64 << 63 } else { 0 };
    let mut m = v.abs();
    let mut e: i32 = 64;
    // Multiplying and dividing by 16 is exact in binary floating point.
    while m >= 1.0 {
        m /= 16.0;
        e += 1;
    }
    while m < 1.0 / 16.0 {
        m *= 16.0;
        e -= 1;
    }
    let mut mant = (m * (1u64 << 56) as f64).round() as u64;
    if mant >= 1u64 << 56 {
        mant >>= 4;
        e += 1;
    }
    if !(0..=127).contains(&e) {
        return 0;
    }
    sign | ((e as u64) << 56) | mant
}

/// Decodes a GDSII 8-byte real.
pub(crate) fn real8_to_f64(bits: u64) -> f64 {
    let sign = if bits >> 63 == 1 { -1.0 } else { 1.0 };
    let e = ((bits >> 56) & 0x7f) as i32 - 64;
    let mant = (bits & ((1u64 << 56) - 1)) as f64;
    // value = mant / 2^56 × 16^e. Scaling by a power of two is exact, so the
    // only rounding is converting the 56-bit fraction to 53 bits.
    sign * mant * 2f64.powi(4 * e - 56)
}

/// Builds a GDSII byte stream.
#[derive(Default)]
pub(crate) struct RecordWriter {
    pub buf: Vec<u8>,
}

impl RecordWriter {
    fn header(&mut self, rtype: u8, dtype: u8, len: usize) {
        let total = u16::try_from(len + 4).expect("record length checked by caller");
        self.buf.extend_from_slice(&total.to_be_bytes());
        self.buf.push(rtype);
        self.buf.push(dtype);
    }

    pub fn none(&mut self, rtype: u8) {
        self.header(rtype, dt::NONE, 0);
    }

    pub fn bits(&mut self, rtype: u8, v: u16) {
        self.header(rtype, dt::BITS, 2);
        self.buf.extend_from_slice(&v.to_be_bytes());
    }

    pub fn i16s(&mut self, rtype: u8, v: &[i16]) {
        self.header(rtype, dt::I16, v.len() * 2);
        for x in v {
            self.buf.extend_from_slice(&x.to_be_bytes());
        }
    }

    pub fn i32s(&mut self, rtype: u8, v: &[i32]) {
        self.header(rtype, dt::I32, v.len() * 4);
        for x in v {
            self.buf.extend_from_slice(&x.to_be_bytes());
        }
    }

    pub fn reals(&mut self, rtype: u8, v: &[f64]) {
        self.header(rtype, dt::REAL8, v.len() * 8);
        for x in v {
            self.buf.extend_from_slice(&f64_to_real8(*x).to_be_bytes());
        }
    }

    /// Strings are padded with a NUL to an even length.
    pub fn string(&mut self, rtype: u8, s: &str) {
        let bytes = s.as_bytes();
        let padded = bytes.len() + bytes.len() % 2;
        self.header(rtype, dt::ASCII, padded);
        self.buf.extend_from_slice(bytes);
        if bytes.len() % 2 == 1 {
            self.buf.push(0);
        }
    }
}

/// One record read from a stream.
pub(crate) struct Record<'a> {
    /// Byte offset of the record header in the file.
    pub offset: u64,
    pub rtype: u8,
    pub data: &'a [u8],
}

impl Record<'_> {
    pub fn i16s(&self) -> Vec<i16> {
        self.data
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&c| i16::from_be_bytes(c))
            .collect()
    }

    pub fn i32s(&self) -> Vec<i32> {
        self.data
            .as_chunks::<4>()
            .0
            .iter()
            .map(|&c| i32::from_be_bytes(c))
            .collect()
    }

    pub fn reals(&self) -> Vec<f64> {
        self.data
            .as_chunks::<8>()
            .0
            .iter()
            .map(|&c| real8_to_f64(u64::from_be_bytes(c)))
            .collect()
    }

    pub fn bits(&self) -> u16 {
        match self.data {
            [a, b, ..] => u16::from_be_bytes([*a, *b]),
            _ => 0,
        }
    }

    /// The text, without trailing NUL padding.
    pub fn string(&self) -> String {
        let end = self.data.iter().rposition(|&b| b != 0).map_or(0, |i| i + 1);
        String::from_utf8_lossy(&self.data[..end]).into_owned()
    }
}

/// Splits a byte stream into records.
pub(crate) struct RecordReader<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> RecordReader<'a> {
    pub fn new(bytes: &'a [u8]) -> Self {
        RecordReader { bytes, pos: 0 }
    }

    /// The next record, `Ok(None)` at the end of the data, or an error
    /// message with the offending offset.
    pub fn next_record(&mut self) -> Result<Option<Record<'a>>, (u64, String)> {
        let rest = &self.bytes[self.pos..];
        if rest.is_empty() {
            return Ok(None);
        }
        let offset = self.pos as u64;
        if rest.len() < 4 {
            return Err((offset, "the file ends in the middle of a record".into()));
        }
        let len = u16::from_be_bytes([rest[0], rest[1]]) as usize;
        if len == 0 && rest.iter().all(|&b| b == 0) {
            // Some tools pad the file to a block size with zeros.
            self.pos = self.bytes.len();
            return Ok(None);
        }
        if len < 4 || len % 2 == 1 {
            return Err((offset, format!("invalid record length {len}")));
        }
        if rest.len() < len {
            return Err((offset, "the file ends in the middle of a record".into()));
        }
        self.pos += len;
        Ok(Some(Record {
            offset,
            rtype: rest[2],
            data: &rest[4..len],
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn real8_matches_known_encodings() {
        // The UNITS values for a 1 nm database unit, byte for byte as KLayout
        // 0.30 writes them.
        assert_eq!(f64_to_real8(1e-3), 0x3E41_8937_4BC6_A7F0);
        assert_eq!(f64_to_real8(1e-9), 0x3944_B82F_A09B_5A54);
        // Some older tools truncate the decimal value instead, which differs
        // only beyond f64 precision; those files must read the same.
        for (v, bits) in [
            (1e-3, 0x3E41_8937_4BC6_A7EF_u64),
            (1e-9, 0x3944_B82F_A09B_5A51),
        ] {
            assert!((real8_to_f64(bits) - v).abs() <= v * 1e-15);
        }
        assert_eq!(f64_to_real8(1.0), 0x4110_0000_0000_0000);
        assert_eq!(f64_to_real8(-2.0), 0xC120_0000_0000_0000);
        assert_eq!(f64_to_real8(0.0), 0);
    }

    #[test]
    fn real8_round_trips() {
        for v in [1e-3, 1e-9, 90.0, 0.5, 1.0 / 3.0, 12345.678, -7.25, 1e-12] {
            let back = real8_to_f64(f64_to_real8(v));
            assert!((back - v).abs() <= v.abs() * 1e-15, "{v} became {back}");
        }
    }

    #[test]
    fn strings_are_padded_and_trimmed() {
        let mut w = RecordWriter::default();
        w.string(rt::STRNAME, "INV");
        assert_eq!(w.buf, [0, 8, rt::STRNAME, dt::ASCII, b'I', b'N', b'V', 0]);
        let mut r = RecordReader::new(&w.buf);
        let rec = r.next_record().unwrap().unwrap();
        assert_eq!(rec.string(), "INV");
        assert!(r.next_record().unwrap().is_none());
    }

    #[test]
    fn truncated_stream_is_reported() {
        let mut r = RecordReader::new(&[0, 8, 6, 6, b'A']);
        assert!(r.next_record().is_err());
    }
}
