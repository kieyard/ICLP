// SPDX-License-Identifier: GPL-2.0-or-later
//! Names in a schematic that stand for several wires at once.
//!
//! `A[7:0]` is the eight wires A7 to A0. Several names can be put together with
//! commas, and `GND*3` is the same wire three times. So `A[6:0],GND` is A,
//! moved up by one bit. The highest bit is always written first.

use crate::Label;

/// The most wires that one name can stand for.
pub const MOST_WIRES: usize = 1024;

/// A[7:0] in its parts: the A, the 7 and the 0.
fn range(text: &str) -> Option<(&str, u32, u32)> {
    let (stem, rest) = text.strip_suffix(']')?.split_once('[')?;
    let (from, to) = rest.split_once(':')?;
    let number = |t: &str| {
        let digits = t.bytes().all(|b| b.is_ascii_digit());
        t.parse::<u32>().ok().filter(|_| digits)
    };
    (!stem.is_empty()).then_some((stem, number(from)?, number(to)?))
}

/// GND*3 in its parts: the GND and the 3.
fn times(text: &str) -> (&str, usize) {
    let split = text.rsplit_once('*');
    let split = split.and_then(|(name, n)| Some((name, n.parse().ok()?)));
    split
        .filter(|(name, n)| !name.is_empty() && *n > 0)
        .unwrap_or((text, 1))
}

/// The wires that a name in a schematic stands for, in the order in which they
/// are written: from the highest bit down. Most names are for one wire. No more
/// than [`MOST_WIRES`] are listed, and one more if there are too many.
pub fn wire_names(name: &str) -> Vec<String> {
    let mut out = Vec::new();
    for item in name.split(',') {
        let (item, count) = times(item);
        let left = (MOST_WIRES + 1).saturating_sub(out.len());
        let once: Vec<String> = match range(item) {
            Some((stem, from, to)) if from >= to => {
                let all = (to..=from).rev().take(left);
                all.map(|n| format!("{stem}{n}")).collect()
            }
            Some((stem, from, to)) => {
                let all = (from..=to).take(left);
                all.map(|n| format!("{stem}{n}")).collect()
            }
            None => vec![item.to_owned()],
        };
        let all = once.len().saturating_mul(count).min(left);
        out.extend(once.into_iter().cycle().take(all));
    }
    out
}

/// Whether this can be a name in a schematic: a [valid label](Label::is_valid),
/// or several of them as described in [`wire_names`].
pub fn is_wire_name(text: &str) -> bool {
    text.chars().count() <= Label::LONGEST
        && text.split(',').all(Label::is_valid)
        && wire_names(text).len() <= MOST_WIRES
}

/// The nearest name for a schematic to what somebody typed. `None` if there
/// isn't one.
pub fn clean_wire_name(text: &str) -> Option<String> {
    let items = text.split(',').filter_map(Label::clean);
    let all = items.collect::<Vec<String>>().join(",");
    is_wire_name(&all).then_some(all)
}

/// The name of a wire in a form that is the same for all ways to write it: in
/// small letters, and with `a3` for `A[3]`.
pub fn wire_key(name: &str) -> String {
    let plain = name.strip_suffix(']').and_then(|n| n.split_once('['));
    let plain = plain.filter(|(stem, n)| {
        !stem.is_empty() && !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit())
    });
    match plain {
        Some((stem, n)) => format!("{stem}{n}"),
        None => name.to_owned(),
    }
    .to_ascii_lowercase()
}

/// The letters and the number of A7 or A[7]. A07 isn't another way to write it.
fn numbered(name: &str) -> Option<(&str, u32)> {
    let inside = name.strip_suffix(']').and_then(|n| n.split_once('['));
    let (stem, digits) = inside.unwrap_or_else(|| {
        let stem = name.trim_end_matches(|c: char| c.is_ascii_digit());
        (stem, &name[stem.len()..])
    });
    let plain = digits == "0" || !digits.starts_with(['0', '+']);
    (plain && !stem.is_empty()).then(|| Some((stem, digits.parse().ok()?)))?
}

/// The shortest way to write the names of some wires, from the highest bit
/// down: `A[7:0]` for A7 to A0. Fewer than `least` are left as they are.
pub fn short_name(names: &[&str], least: usize) -> String {
    let mut items: Vec<String> = Vec::new();
    let mut at = 0;
    while at < names.len() {
        let rest = &names[at..];
        let same = rest.iter().take_while(|n| **n == rest[0]).count();
        let down = numbered(rest[0]).map_or(1, |(stem, first)| {
            let wanted = (0..=first).rev().map(|n| Some((stem, n)));
            let pairs = rest.iter().zip(wanted);
            pairs.take_while(|(n, w)| numbered(n) == *w).count()
        });
        if same > 1 {
            items.push(format!("{}*{same}", rest[0]));
            at += same;
        } else if down >= least.max(2)
            && let (Some((stem, high)), Some((_, low))) =
                (numbered(rest[0]), numbered(rest[down - 1]))
        {
            items.push(format!("{stem}[{high}:{low}]"));
            at += down;
        } else {
            items.push(rest[0].to_owned());
            at += 1;
        }
    }
    items.join(",")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_name_can_stand_for_many_wires() {
        for (name, wires) in [
            ("A", "A"),
            ("A7", "A7"),
            ("A[7]", "A[7]"),
            ("A[3:0]", "A3 A2 A1 A0"),
            ("A[0:2]", "A0 A1 A2"),
            ("A[5:5]", "A5"),
            ("A[2:0],GND", "A2 A1 A0 GND"),
            ("GND*3,LT", "GND GND GND LT"),
            ("A[1:0]*2", "A1 A0 A1 A0"),
            ("A[x:0]", "A[x:0]"),
            ("A[+1:0]", "A[+1:0]"),
            ("*3", "*3"),
            ("A*0", "A*0"),
        ] {
            assert_eq!(wire_names(name).join(" "), wires, "{name}");
            assert!(is_wire_name(name), "{name}");
        }
    }

    #[test]
    fn what_makes_no_sense_is_not_a_name() {
        for name in [
            "",
            "A,",
            ",",
            "A B",
            "A[4294967295:0]",
            "A*4294967295",
            "A[1023:0],B",
        ] {
            assert!(!is_wire_name(name), "{name}");
            assert!(wire_names(name).len() <= MOST_WIRES + 1, "{name}");
        }
        assert!(is_wire_name("A[1023:0]"));
        for (typed, name) in [
            (" A[6:0], GND ", Some("A[6:0],GND")),
            ("A,,B", Some("A,B")),
            ("my wire", Some("my_wire")),
            (" , ", None),
            ("A[9999:0]", None),
        ] {
            assert_eq!(clean_wire_name(typed).as_deref(), name, "{typed}");
        }
    }

    #[test]
    fn names_are_written_the_short_way() {
        for (names, short) in [
            ("A3 A2 A1 A0", "A[3:0]"),
            ("n1[2] n1[1] n1[0]", "n1[2:0]"),
            ("A2 A1 GND GND B7", "A[2:1],GND*2,B7"),
            ("A0 A1", "A0,A1"),
            ("A01 A00", "A01,A00"),
            ("CLK", "CLK"),
        ] {
            let list: Vec<&str> = names.split(' ').collect();
            assert_eq!(short_name(&list, 2), short);
        }
        assert_eq!(short_name(&["S1", "S0"], 4), "S1,S0");
        assert_eq!(wire_key("A[3]"), wire_key("a3"));
        assert_ne!(wire_key("A[x]"), wire_key("ax"));
    }
}
