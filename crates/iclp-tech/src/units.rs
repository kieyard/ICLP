// SPDX-License-Identifier: GPL-2.0-or-later
//! Parsing lengths and areas written in tech files, such as `"0.21 um"`,
//! `"210 nm"` or `"2 lambda"`, into exact database units.
//!
//! Decimal numbers are parsed exactly (never through floating point), and a
//! value that does not land exactly on the database grid is an error rather
//! than being silently rounded.

use iclp_geom::{Area, Coord};

/// Unit settings needed to resolve a length.
#[derive(Debug, Clone, Copy)]
pub struct Units {
    /// Database units per micrometre.
    pub dbu_per_micron: u32,
    /// One lambda in DBU, if the technology uses scalable rules.
    pub lambda: Option<Coord>,
}

/// An exact non-negative decimal: `mantissa / 10^scale`.
#[derive(Debug, Clone, Copy)]
struct Decimal {
    mantissa: i128,
    scale: u32,
}

fn parse_decimal(s: &str) -> Result<Decimal, String> {
    let (int, frac) = s.split_once('.').unwrap_or((s, ""));
    if int.is_empty() && frac.is_empty()
        || !int.chars().all(|c| c.is_ascii_digit())
        || !frac.chars().all(|c| c.is_ascii_digit())
    {
        return Err(format!("{s:?} is not a number"));
    }
    if int.len() + frac.len() > 30 {
        return Err(format!("{s:?} has too many digits"));
    }
    let digits = format!("{int}{frac}");
    Ok(Decimal {
        mantissa: digits
            .parse()
            .map_err(|_| format!("{s:?} is not a number"))?,
        scale: frac.len() as u32,
    })
}

/// Splits `"0.21 um"`, `"0.21um"` or `"2λ"` into number and unit.
fn split_number(s: &str) -> Result<(Decimal, &str), String> {
    let s = s.trim();
    let end = s
        .find(|c: char| !(c.is_ascii_digit() || c == '.'))
        .unwrap_or(s.len());
    let (num, unit) = s.split_at(end);
    if num.is_empty() {
        return Err(format!(
            "{s:?} should start with a number, e.g. \"0.15 um\""
        ));
    }
    Ok((parse_decimal(num)?, unit.trim()))
}

/// Computes `d * num / den` exactly, or explains why it is not a whole number.
fn exact(d: Decimal, num: i128, den: i128, what: &str, original: &str) -> Result<i128, String> {
    let den = den * 10i128.pow(d.scale);
    let n = d.mantissa * num;
    if n % den != 0 {
        return Err(format!(
            "{original:?} is not a whole number of database units ({what}); \
             use a value on the {what} grid"
        ));
    }
    Ok(n / den)
}

/// Parses a length into DBU. Accepted units: `nm`, `um`/`µm`, `lambda`/`λ`.
pub fn parse_length(s: &str, u: Units) -> Result<Coord, String> {
    let (d, unit) = split_number(s)?;
    let dbu = i128::from(u.dbu_per_micron);
    let v = match unit {
        "nm" => exact(d, dbu, 1000, "1 DBU", s)?,
        "um" | "µm" | "μm" => exact(d, dbu, 1, "1 DBU", s)?,
        "lambda" | "λ" => {
            let l = u.lambda.ok_or_else(|| {
                format!("{s:?} uses lambda, but the technology does not define `lambda`")
            })?;
            exact(d, i128::from(l), 1, "1 DBU", s)?
        }
        "" => return Err(format!("{s:?} needs a unit: nm, um or lambda")),
        other => {
            return Err(format!(
                "unknown length unit {other:?} in {s:?}: use nm, um or lambda"
            ));
        }
    };
    Coord::try_from(v).map_err(|_| format!("{s:?} is too large"))
}

/// Parses an area into square DBU. Accepted units: `nm2`, `um2`, `lambda2`
/// (also written with `^2` or `²`).
pub fn parse_area(s: &str, u: Units) -> Result<Area, String> {
    let (d, unit) = split_number(s)?;
    let base = unit
        .strip_suffix("^2")
        .or_else(|| unit.strip_suffix('²'))
        .or_else(|| unit.strip_suffix('2'))
        .ok_or_else(|| format!("{s:?} needs an area unit: nm2, um2 or lambda2"))?;
    let dbu = i128::from(u.dbu_per_micron);
    match base {
        "nm" => exact(d, dbu * dbu, 1_000_000, "1 DBU²", s),
        "um" | "µm" | "μm" => exact(d, dbu * dbu, 1, "1 DBU²", s),
        "lambda" | "λ" => {
            let l = i128::from(u.lambda.ok_or_else(|| {
                format!("{s:?} uses lambda, but the technology does not define `lambda`")
            })?);
            exact(d, l * l, 1, "1 DBU²", s)
        }
        other => Err(format!(
            "unknown area unit {other:?} in {s:?}: use nm2, um2 or lambda2"
        )),
    }
}
