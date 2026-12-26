// SPDX-License-Identifier: GPL-2.0-or-later
use std::fmt;

/// A logic formula, such as `not (A and B)`.
///
/// It can use `not`, `and`, `or`, `xor`, brackets, the names of signals, and 0
/// and 1. Mixing `and`, `or` and `xor` needs brackets, so that nobody has to
/// remember which comes first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Formula {
    /// Always the same.
    Constant(bool),
    /// A signal, by name.
    Signal(String),
    /// 1 when the inside is 0.
    Not(Box<Formula>),
    /// 1 when all are 1.
    And(Vec<Formula>),
    /// 1 when any is 1.
    Or(Vec<Formula>),
    /// 1 when an odd number are 1.
    Xor(Vec<Formula>),
}

impl Formula {
    /// Reads a formula.
    pub fn parse(text: &str) -> Result<Formula, String> {
        let spaced = text.replace('(', " ( ").replace(')', " ) ");
        let words: Vec<&str> = spaced.split_whitespace().collect();
        let mut rest = &words[..];
        let out = joined(&mut rest)?;
        match rest.first() {
            None => Ok(out),
            Some(&")") => Err("there is a ) without a (".into()),
            Some(w) => Err(format!("expected and, or or xor before {w:?}")),
        }
    }

    /// Reads `output = formula`.
    pub fn parse_assignment(text: &str) -> Result<(String, Formula), String> {
        let (name, formula) = text
            .split_once('=')
            .ok_or("write it as output = formula, for example Y = not A")?;
        let name = name.trim();
        if name.is_empty() {
            return Err("there is no name before the =".into());
        }
        Ok((name.to_owned(), Formula::parse(formula)?))
    }

    /// Adds the names of its signals to a list.
    pub(crate) fn names(&self, out: &mut Vec<String>) {
        match self {
            Formula::Constant(_) => {}
            Formula::Signal(name) => out.push(name.clone()),
            Formula::Not(inside) => inside.names(out),
            Formula::And(parts) | Formula::Or(parts) | Formula::Xor(parts) => {
                parts.iter().for_each(|p| p.names(out));
            }
        }
    }

    /// Works the formula out as far as it can be, from signals that may not be
    /// known: `A and B` is 0 as soon as one of them is.
    pub fn known(&self, signal: &dyn Fn(&str) -> Option<bool>) -> Option<bool> {
        // `end` if any part is that, or the opposite if all are known.
        let until = |parts: &[Formula], end: bool| {
            let all: Vec<Option<bool>> = parts.iter().map(|p| p.known(signal)).collect();
            match all.contains(&Some(end)) {
                true => Some(end),
                false => (!all.contains(&None)).then_some(!end),
            }
        };
        match self {
            Formula::Constant(v) => Some(*v),
            Formula::Signal(name) => signal(name),
            Formula::Not(inside) => inside.known(signal).map(|v| !v),
            Formula::And(parts) => until(parts, false),
            Formula::Or(parts) => until(parts, true),
            Formula::Xor(parts) => parts
                .iter()
                .try_fold(false, |odd, p| Some(odd ^ p.known(signal)?)),
        }
    }

    /// Works the formula out. `signal` gives the value of each signal, and the
    /// error is the name of one that it doesn't know.
    pub fn value(&self, signal: &dyn Fn(&str) -> Option<bool>) -> Result<bool, String> {
        let all = |parts: &[Formula]| -> Result<Vec<bool>, String> {
            parts.iter().map(|p| p.value(signal)).collect()
        };
        Ok(match self {
            Formula::Constant(v) => *v,
            Formula::Signal(name) => signal(name).ok_or_else(|| name.clone())?,
            Formula::Not(inside) => !inside.value(signal)?,
            Formula::And(parts) => all(parts)?.iter().all(|v| *v),
            Formula::Or(parts) => all(parts)?.iter().any(|v| *v),
            Formula::Xor(parts) => all(parts)?.iter().filter(|v| **v).count() % 2 == 1,
        })
    }
}

/// Parts joined by the same word.
fn joined(rest: &mut &[&str]) -> Result<Formula, String> {
    let first = part(rest)?;
    let is_word = |w: &str| ["and", "or", "xor"].contains(&w.to_lowercase().as_str());
    let Some(word) = rest
        .first()
        .filter(|w| is_word(w))
        .map(|w| w.to_lowercase())
    else {
        return Ok(first);
    };
    let mut parts = vec![first];
    while let Some(next) = rest.first().filter(|w| is_word(w)) {
        if next.to_lowercase() != word {
            return Err(format!(
                "use brackets to say which comes first, {word} or {next}"
            ));
        }
        *rest = &rest[1..];
        parts.push(part(rest)?);
    }
    Ok(match word.as_str() {
        "and" => Formula::And(parts),
        "or" => Formula::Or(parts),
        _ => Formula::Xor(parts),
    })
}

fn part(rest: &mut &[&str]) -> Result<Formula, String> {
    let Some((word, after)) = rest.split_first() else {
        return Err("the formula stops too soon".into());
    };
    *rest = after;
    match word.to_lowercase().as_str() {
        "not" => Ok(Formula::Not(Box::new(part(rest)?))),
        "(" => {
            let inside = joined(rest)?;
            match rest.split_first() {
                Some((&")", after)) => {
                    *rest = after;
                    Ok(inside)
                }
                Some((w, _)) => Err(format!("expected and, or, xor or ) before {w:?}")),
                None => Err("there is a ( without a )".into()),
            }
        }
        "0" => Ok(Formula::Constant(false)),
        "1" => Ok(Formula::Constant(true)),
        ")" | "and" | "or" | "xor" => Err(format!("expected a signal before {word:?}")),
        _ => Ok(Formula::Signal((*word).to_owned())),
    }
}

impl fmt::Display for Formula {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let list = |f: &mut fmt::Formatter<'_>, parts: &[Formula], word: &str| {
            for (i, p) in parts.iter().enumerate() {
                if i > 0 {
                    write!(f, " {word} ")?;
                }
                match p {
                    Formula::And(_) | Formula::Or(_) | Formula::Xor(_) => write!(f, "({p})")?,
                    _ => write!(f, "{p}")?,
                }
            }
            Ok(())
        };
        match self {
            Formula::Constant(v) => write!(f, "{}", u8::from(*v)),
            Formula::Signal(name) => f.write_str(name),
            Formula::Not(p) => match **p {
                Formula::And(_) | Formula::Or(_) | Formula::Xor(_) => write!(f, "not ({p})"),
                _ => write!(f, "not {p}"),
            },
            Formula::And(parts) => list(f, parts, "and"),
            Formula::Or(parts) => list(f, parts, "or"),
            Formula::Xor(parts) => list(f, parts, "xor"),
        }
    }
}
