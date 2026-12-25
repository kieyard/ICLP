// SPDX-License-Identifier: GPL-2.0-or-later
//! Technologies that build on another one with `extends`.
//!
//! The files are combined before anything is worked out, so a file that only
//! changes `lambda` rescales every rule it inherits.

use crate::load::{Problem, TechError};
use toml::{Table, Value};

/// How many files can build on one another.
const DEEPEST: usize = 10;

/// The parts of a file that are lists of named things, and what names them.
const LISTS: [(&str, &str); 5] = [
    ("layer", "name"),
    ("derived", "name"),
    ("connect", "via"),
    ("device", "name"),
    ("rule", "id"),
];

/// Combines `file` with the technology it extends, if any, and gives the name of
/// the one that extends nothing. `source` finds the text of a technology by the
/// name given in `extends`.
pub(crate) fn resolve(
    file: Table,
    source: &dyn Fn(&str) -> Option<String>,
    warnings: &mut Vec<Problem>,
) -> Result<(Table, String), TechError> {
    // From this file back to the one that extends nothing.
    let mut files = vec![file];
    while let Some(name) = parent(files.last().expect("never empty")) {
        let name = name.to_owned();
        let wrong = |message: String| {
            TechError::Invalid(vec![Problem {
                location: "[technology] extends".into(),
                message,
            }])
        };
        if files.len() == DEEPEST {
            return Err(wrong(format!(
                "more than {DEEPEST} technologies extend one another; is one of them \
                 extending itself?"
            )));
        }
        let text = source(&name).ok_or_else(|| {
            wrong(format!(
                "can't find the technology {name:?}; ICLP comes with: {}",
                crate::BUNDLED.join(", ")
            ))
        })?;
        let table = toml::from_str(&text)
            .map_err(|e| TechError::Syntax(format!("in {name}, which this extends: {e}")))?;
        files.push(table);
    }
    let mut problems = Vec::new();
    let mut whole = files.pop().expect("never empty");
    let root = whole.get("technology").and_then(|t| t.get("name"));
    let root = root.and_then(Value::as_str).unwrap_or_default().to_owned();
    while let Some(file) = files.pop() {
        // Only the last file's own changes are worth a warning.
        let mut found = Vec::new();
        combine(&mut whole, file, &mut problems, &mut found);
        if files.is_empty() {
            warnings.extend(found);
        }
    }
    if problems.is_empty() {
        Ok((whole, root))
    } else {
        Err(TechError::Invalid(problems))
    }
}

fn parent(file: &Table) -> Option<&str> {
    file.get("technology")?.get("extends")?.as_str()
}

/// Applies `file` on top of `base`.
fn combine(
    base: &mut Table,
    file: Table,
    problems: &mut Vec<Problem>,
    warnings: &mut Vec<Problem>,
) {
    let mut problem = |location: String, message: String| {
        problems.push(Problem { location, message });
    };
    // The new file's description is its own.
    if let Some(Value::Table(info)) = base.get_mut("technology") {
        info.remove("description");
        info.remove("remove_rules");
    }
    for (key, value) in file {
        let list = LISTS.iter().find(|l| l.0 == key);
        let (Some((_, id)), Value::Array(items)) = (list, &value) else {
            merge(base, key, value);
            continue;
        };
        let old = base
            .entry(key.clone())
            .or_insert_with(|| Value::Array(Vec::new()));
        let Value::Array(old) = old else {
            continue;
        };
        let mut seen = Vec::new();
        for item in items.clone() {
            let name = item.get(id).and_then(Value::as_str).map(str::to_owned);
            let same = |v: &&mut Value| {
                name.is_some() && v.get(id).and_then(Value::as_str) == name.as_deref()
            };
            let place = format!("{key} {:?}", name.as_deref().unwrap_or("?"));
            if name.is_some() {
                if seen.contains(&name) {
                    problem(
                        place,
                        format!("this {id} is used more than once in this file"),
                    );
                    continue;
                }
                seen.push(name.clone());
            }
            match (old.iter_mut().find(same), item) {
                (Some(Value::Table(before)), Value::Table(after)) => {
                    let differs = |k: &str| after.get(k).is_some_and(|v| before.get(k) != Some(v));
                    if (differs("min") || differs("size")) && !after.contains_key("summary") {
                        warnings.push(Problem {
                            location: place,
                            message: "the distance has changed but `summary` hasn't, so the \
                                      explanation may give the old one"
                                .into(),
                        });
                    }
                    if differs("kind") {
                        // A different sort of rule needs different settings.
                        *before = after;
                    } else {
                        for (k, v) in after {
                            merge(before, k, v);
                        }
                    }
                }
                (_, item) => old.push(item),
            }
        }
    }
    let removed: Vec<Value> = base
        .get("technology")
        .and_then(|t| t.get("remove_rules"))
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    if let Some(Value::Array(rules)) = base.get_mut("rule") {
        for id in removed {
            let before = rules.len();
            rules.retain(|r| r.get("id") != Some(&id));
            if rules.len() == before {
                problem(
                    "[technology] remove_rules".into(),
                    format!("there is no rule called {id}"),
                );
            }
        }
    }
}

/// Sets a value. Tables, such as a layer's style, are combined, unless the new
/// one is of another `kind`, which has settings of its own.
fn merge(into: &mut Table, key: String, value: Value) {
    match (into.get_mut(&key), value) {
        (Some(Value::Table(old)), Value::Table(new))
            if new.get("kind").is_none_or(|k| old.get("kind") == Some(k)) =>
        {
            for (k, v) in new {
                merge(old, k, v);
            }
        }
        (_, value) => {
            into.insert(key, value);
        }
    }
}
