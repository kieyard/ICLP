// SPDX-License-Identifier: GPL-2.0-or-later
//! Technologies that people make themselves: a small file that builds on another
//! one. Changing it leaves everything else in the file as it was, notes included.

use crate::extends;
use crate::load::{Problem, TechError};
use std::path::{Path, PathBuf};
use toml_edit::{Array, ArrayOfTables, DocumentMut, InlineTable, Item, Table, Value, value};

/// The kinds of rule that can be written by hand, with what each one says.
pub const RULE_KINDS: [(&str, &str); 9] = [
    ("width", "Shapes are wide enough"),
    ("spacing", "Gaps are wide enough"),
    ("enclosure", "One layer surrounds another"),
    ("extension", "One layer goes on past another"),
    ("landing", "Shapes lie wholly on another layer"),
    ("exact_size", "Shapes are squares of one size"),
    ("area", "Shapes are large enough"),
    ("enclosed_area", "Holes are large enough"),
    ("rectangle", "Shapes are rectangles"),
];

/// A rule as it is written in a file.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct RuleText {
    /// Its name, such as `metal2.width`.
    pub id: String,
    /// One of [`RULE_KINDS`].
    pub kind: String,
    /// The layer it is about: the inner one for an enclosure.
    pub layer: String,
    /// The other layer, for kinds that have one. Spacing can do without.
    pub other: String,
    /// The layers to land on.
    pub on: Vec<String>,
    /// The least that is allowed or, for `exact_size`, the only size.
    pub amount: String,
    /// An enclosure that is only for places where the layers overlap.
    pub where_overlapping: bool,
    /// The rule in one line.
    pub summary: String,
    /// The reason for it.
    pub why: String,
    /// What to do about it.
    pub fix: String,
    /// Small layouts that should keep the rule, or break it.
    pub examples: Vec<ExampleText>,
}

/// A small layout as it is written in a file, in lambda or, for a technology
/// without one, in micrometres.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ExampleText {
    /// Whether it keeps the rule.
    pub keeps: bool,
    /// Rectangles: a layer, and its left, bottom, right and top edges.
    pub shapes: Vec<(String, [f64; 4])>,
}

/// A derived layer as it is written in a file.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct LayerText {
    /// Its name.
    pub name: String,
    /// How to work it out, such as `poly and ndiff`.
    pub formula: String,
    /// What it is.
    pub description: String,
    /// Its colour, such as `#00A0A0`.
    pub color: String,
}

/// The setting that names the other layer of a kind of rule, if it has one.
fn other_key(kind: &str) -> Option<&'static str> {
    match kind {
        "spacing" => Some("other"),
        "enclosure" => Some("outer"),
        "extension" => Some("past"),
        _ => None,
    }
}

fn layer_key(kind: &str) -> &'static str {
    match kind {
        "enclosure" => "inner",
        _ => "layer",
    }
}

fn amount_key(kind: &str) -> Option<&'static str> {
    match kind {
        "exact_size" => Some("size"),
        "landing" | "rectangle" | "grid" => None,
        _ => Some("min"),
    }
}

/// How people write a length: `4 lambda` is `4λ`.
pub fn pretty(amount: &str) -> String {
    let end = amount
        .find(|c: char| !(c.is_ascii_digit() || c == '.' || c == ' '))
        .unwrap_or(amount.len());
    let (number, unit) = amount.split_at(end);
    let number = number.trim();
    let square = unit.ends_with('2') || unit.ends_with('²');
    let two = if square { "²" } else { "" };
    match unit.trim_end_matches(['2', '²', '^']) {
        "lambda" | "λ" => format!("{number}λ{two}"),
        "um" | "µm" | "μm" => format!("{number} µm{two}"),
        "nm" => format!("{number} nm{two}"),
        _ => amount.trim().to_owned(),
    }
}

fn capital(name: &str) -> String {
    let mut chars = name.chars();
    let first = chars.next().map(|c| c.to_uppercase().to_string());
    first.unwrap_or_default() + chars.as_str()
}

impl RuleText {
    /// Whether this kind of rule is about two layers.
    pub fn has_other(&self) -> bool {
        other_key(&self.kind).is_some()
    }

    /// Whether this kind of rule has a distance or an area.
    pub fn has_amount(&self) -> bool {
        amount_key(&self.kind).is_some()
    }

    /// Whether the amount is an area.
    pub fn is_area(&self) -> bool {
        matches!(self.kind.as_str(), "area" | "enclosed_area")
    }

    /// The rule in plain words, worked out from its settings.
    pub fn plain_summary(&self) -> String {
        let (layer, amount) = (capital(&self.layer), pretty(&self.amount));
        let other = &self.other;
        match self.kind.as_str() {
            "width" => format!("{layer} must be at least {amount} wide."),
            "spacing" if other.is_empty() || *other == self.layer => {
                format!("{layer} shapes must be at least {amount} apart, unless they are joined.")
            }
            "spacing" => format!("{layer} must be at least {amount} from {other}."),
            "enclosure" => format!(
                "{} must surround {} by at least {amount} on every side.",
                capital(other),
                self.layer
            ),
            "extension" => format!("{layer} must go on for at least {amount} past {other}."),
            "landing" => format!("{layer} must lie wholly on {}.", self.on.join(" or ")),
            "exact_size" => format!("{layer} must be exactly {amount} × {amount}."),
            "area" => format!(
                "Every piece of {} must cover at least {amount}.",
                self.layer
            ),
            "enclosed_area" => {
                format!("Every hole in {} must cover at least {amount}.", self.layer)
            }
            "rectangle" => format!("{layer} must be plain rectangles."),
            _ => String::new(),
        }
    }

    fn from_table(t: &toml::Table) -> RuleText {
        let text = |key: &str| t.get(key).and_then(|v| v.as_str()).unwrap_or("").to_owned();
        let kind = text("kind");
        let list =
            |v: &toml::Value| -> Vec<toml::Value> { v.as_array().cloned().unwrap_or_default() };
        let number = |v: &toml::Value| v.as_float().or_else(|| v.as_integer().map(|i| i as f64));
        let shape = |v: &toml::Value| match list(v).as_slice() {
            [layer, x0, y0, x1, y1] => Some((
                layer.as_str()?.to_owned(),
                [number(x0)?, number(y0)?, number(x1)?, number(y1)?],
            )),
            _ => None,
        };
        let example = |v: &toml::Value| ExampleText {
            keeps: v.get("keeps").and_then(|k| k.as_bool()).unwrap_or(false),
            shapes: v
                .get("shapes")
                .map(|s| list(s).iter().filter_map(shape).collect())
                .unwrap_or_default(),
        };
        RuleText {
            id: text("id"),
            layer: text(layer_key(&kind)),
            other: other_key(&kind).map(text).unwrap_or_default(),
            amount: amount_key(&kind).map(text).unwrap_or_default(),
            on: t
                .get("on")
                .map(|v| {
                    let names = list(v);
                    names
                        .iter()
                        .filter_map(|n| Some(n.as_str()?.to_owned()))
                        .collect()
                })
                .unwrap_or_default(),
            where_overlapping: t
                .get("where_overlapping")
                .and_then(|v| v.as_bool())
                .unwrap_or(false),
            summary: text("summary"),
            why: text("why").trim().to_owned(),
            fix: text("fix"),
            examples: t
                .get("examples")
                .map(|v| list(v).iter().map(example).collect())
                .unwrap_or_default(),
            kind,
        }
    }

    /// Writes it over `t`. Settings that this doesn't know about stay, unless the
    /// rule is of another kind now.
    fn write(&self, t: &mut Table) {
        if t.get("kind").and_then(Item::as_str) != Some(self.kind.as_str()) {
            t.clear();
        }
        let mut set = |key: &str, to: Option<Value>| match to {
            // Its place in the file and the notes beside it stay.
            Some(to) => match t.get_mut(key).and_then(Item::as_value_mut) {
                Some(old)
                    if old.as_str().is_some()
                        && old.as_str().map(str::trim) == to.as_str().map(str::trim) => {}
                Some(old) => {
                    let decor = old.decor().clone();
                    *old = to;
                    *old.decor_mut() = decor;
                }
                None => t[key] = Item::Value(to),
            },
            None => {
                t.remove(key);
            }
        };
        let text = |s: &str| (!s.trim().is_empty()).then(|| Value::from(s));
        set("id", Some(Value::from(self.id.trim())));
        set("kind", Some(Value::from(self.kind.as_str())));
        set(
            layer_key(&self.kind),
            Some(Value::from(self.layer.as_str())),
        );
        if let Some(key) = other_key(&self.kind) {
            set(key, text(&self.other));
        }
        if let Some(key) = amount_key(&self.kind) {
            set(key, Some(Value::from(self.amount.trim())));
        }
        if self.kind == "landing" {
            set("on", Some(self.on.iter().map(String::as_str).collect()));
        }
        if self.kind == "enclosure" {
            let only = self.where_overlapping.then(|| Value::from(true));
            set("where_overlapping", only);
        }
        set("summary", text(&self.summary));
        set("why", text(&self.why));
        set("fix", text(&self.fix));
        set("examples", examples_value(&self.examples));
    }

    /// Writes only what is different from `old`, the rule as another technology
    /// has it.
    fn write_changes(&self, old: &RuleText, t: &mut Table) {
        self.write(t);
        let mut drop = |key: Option<&str>, same: bool| {
            if let Some(key) = key.filter(|_| same) {
                t.remove(key);
            }
        };
        drop(Some("kind"), true);
        drop(Some(layer_key(&self.kind)), true);
        drop(other_key(&self.kind), true);
        drop(Some("on"), true);
        drop(Some("where_overlapping"), true);
        drop(amount_key(&self.kind), self.amount == old.amount);
        drop(Some("summary"), self.summary == old.summary);
        drop(Some("why"), self.why == old.why);
        drop(Some("fix"), self.fix == old.fix);
        drop(Some("examples"), self.examples == old.examples);
    }
}

/// One example on each line.
fn examples_value(examples: &[ExampleText]) -> Option<Value> {
    if examples.is_empty() {
        return None;
    }
    let mut all = Array::new();
    for e in examples {
        let mut shapes = Array::new();
        for (layer, edges) in &e.shapes {
            let mut shape = Array::new();
            shape.push(layer.as_str());
            for v in edges {
                // Whole numbers are easier to read without a point.
                match v.fract() == 0.0 && v.abs() < 1e15 {
                    true => shape.push(*v as i64),
                    false => shape.push(*v),
                }
            }
            shapes.push(shape);
        }
        let mut one = InlineTable::new();
        one.insert("keeps", e.keeps.into());
        one.insert("shapes", shapes.into());
        let mut one = Value::from(one);
        one.decor_mut().set_prefix("\n    ");
        all.push_formatted(one);
    }
    all.set_trailing("\n");
    all.set_trailing_comma(true);
    Some(all.into())
}

/// A technology file that is being changed.
#[derive(Debug, Clone)]
pub struct OwnTech {
    doc: DocumentMut,
}

fn wrong(location: &str, message: &str) -> TechError {
    TechError::Invalid(vec![Problem {
        location: location.into(),
        message: message.into(),
    }])
}

impl OwnTech {
    /// A new technology that builds on `base` and changes nothing yet.
    pub fn new(name: &str, base: &str) -> OwnTech {
        let mut doc = DocumentMut::new();
        let mut info = Table::new();
        info["name"] = value(name);
        info["extends"] = value(base);
        info["description"] = value(format!("{base}, with rules of my own."));
        info.decor_mut().set_prefix(
            "# A technology made in ICLP. Everything in the one that it extends is still here,\n\
             # apart from what this file changes.\n\n",
        );
        doc["technology"] = Item::Table(info);
        OwnTech { doc }
    }

    /// Reads a file.
    pub fn read(src: &str) -> Result<OwnTech, TechError> {
        let doc: DocumentMut = src
            .parse()
            .map_err(|e: toml_edit::TomlError| TechError::Syntax(e.to_string()))?;
        for key in ["rule", "derived"] {
            if doc.get(key).is_some_and(|i| !i.is_array_of_tables()) {
                return Err(wrong(key, &format!("write [[{key}]], with two brackets")));
            }
        }
        if doc.get("technology").is_some_and(|i| !i.is_table()) {
            return Err(wrong(
                "technology",
                "write [technology], on a line of its own",
            ));
        }
        Ok(OwnTech { doc })
    }

    /// The text to save.
    pub fn text(&self) -> String {
        self.doc.to_string()
    }

    /// The technology it builds on.
    pub fn base(&self) -> Option<&str> {
        self.doc.get("technology")?.get("extends")?.as_str()
    }

    fn entries(&self, key: &str) -> impl Iterator<Item = &Table> {
        let list = self.doc.get(key).and_then(Item::as_array_of_tables);
        list.into_iter().flatten()
    }

    fn entries_mut(&mut self, key: &str) -> &mut ArrayOfTables {
        let new = || Item::ArrayOfTables(ArrayOfTables::new());
        let item = self.doc.entry(key).or_insert_with(new);
        item.as_array_of_tables_mut()
            .expect("read() checked that it is one")
    }

    /// The entry called `name`, made if there is none. The file keeps its order.
    fn entry(&mut self, key: &str, id: &str, name: &str) -> &mut Table {
        let list = self.entries_mut(key);
        let is = |t: &Table| t.get(id).and_then(Item::as_str) == Some(name);
        let found = list.iter().position(is);
        let i = found.unwrap_or_else(|| {
            let mut table = Table::new();
            table.decor_mut().set_prefix("\n");
            list.push(table);
            list.len() - 1
        });
        list.get_mut(i).expect("it was just found")
    }

    fn remove(&mut self, key: &str, id: &str, name: &str) {
        self.entries_mut(key)
            .retain(|t| t.get(id).and_then(Item::as_str) != Some(name));
    }

    fn names(&self, key: &str, id: &str) -> Vec<String> {
        let names = self.entries(key).filter_map(|t| t.get(id)?.as_str());
        names.map(str::to_owned).collect()
    }

    /// The rules that this file adds or changes.
    pub fn rule_ids(&self) -> Vec<String> {
        self.names("rule", "id")
    }

    /// Adds a rule, or puts it in place of the one called `was`.
    pub fn set_rule(&mut self, rule: &RuleText, was: Option<&str>) {
        let entry = self.entry("rule", "id", was.unwrap_or(&rule.id));
        rule.write(entry);
    }

    /// Changes a rule of the technology it builds on. `old` is the rule there.
    pub fn change_rule(&mut self, rule: &RuleText, old: &RuleText) {
        if rule == old {
            return self.remove_rule(&old.id);
        }
        // Whatever this doesn't know about stays too.
        let entry = self.entry("rule", "id", &old.id);
        if entry.get("kind").is_none() {
            entry["kind"] = value(old.kind.as_str());
        }
        rule.write_changes(old, entry);
    }

    /// Takes out a rule, or the changes to one.
    pub fn remove_rule(&mut self, id: &str) {
        self.remove("rule", "id", id);
    }

    /// The rules of the technology it builds on that this one does without.
    pub fn left_out(&self) -> Vec<String> {
        let list = self
            .doc
            .get("technology")
            .and_then(|t| t.get("remove_rules"));
        let names = list.and_then(Item::as_array).into_iter().flatten();
        names.filter_map(|v| Some(v.as_str()?.to_owned())).collect()
    }

    /// Does without a rule of the technology it builds on, or takes it back.
    pub fn leave_out(&mut self, id: &str, out: bool) {
        let mut ids = self.left_out();
        ids.retain(|i| i != id);
        if out {
            self.remove_rule(id);
            ids.push(id.to_owned());
        }
        let info = &mut self.doc["technology"];
        match ids.is_empty() {
            true => {
                if let Some(t) = info.as_table_mut() {
                    t.remove("remove_rules");
                }
            }
            false => info["remove_rules"] = value(ids.iter().collect::<Array>()),
        }
    }

    /// The layers that this file works out from others.
    pub fn layers(&self) -> Vec<LayerText> {
        let read = |t: &Table| {
            let text = |key: &str| t.get(key).and_then(Item::as_str).unwrap_or("").to_owned();
            let style = t.get("style").and_then(|s| s.get("color"));
            LayerText {
                name: text("name"),
                formula: text("formula"),
                description: text("description"),
                color: style.and_then(Item::as_str).unwrap_or("").to_owned(),
            }
        };
        self.entries("derived").map(read).collect()
    }

    /// Adds a layer, or puts it in place of the one called `was`.
    pub fn set_layer(&mut self, layer: &LayerText, was: Option<&str>) {
        let t = self.entry("derived", "name", was.unwrap_or(&layer.name));
        t["name"] = value(layer.name.trim());
        t["formula"] = value(layer.formula.trim());
        t["description"] = value(layer.description.trim());
        match t.get_mut("style").and_then(Item::as_table_like_mut) {
            Some(style) => {
                style.insert("color", value(layer.color.as_str()));
            }
            None => {
                let mut style = InlineTable::new();
                style.insert("color", layer.color.as_str().into());
                style.insert("alpha", 0.6.into());
                t["style"] = value(style);
            }
        }
    }

    /// Takes out a layer that this file added.
    pub fn remove_layer(&mut self, name: &str) {
        self.remove("derived", "name", name);
    }
}

/// The rules of a technology as they are written, those that it takes from the
/// one it builds on included. Rules about the grid are left out, as they are
/// about the whole technology.
pub fn rule_texts(
    src: &str,
    source: &dyn Fn(&str) -> Option<String>,
) -> Result<Vec<RuleText>, TechError> {
    let file = toml::from_str(src).map_err(|e| TechError::Syntax(e.to_string()))?;
    let (whole, _) = extends::resolve(file, source, &mut Vec::new())?;
    let rules = whole.get("rule").and_then(|r| r.as_array());
    let rules = rules.into_iter().flatten().filter_map(|r| r.as_table());
    let rules = rules.map(RuleText::from_table);
    Ok(rules.filter(|r| r.kind != "grid").collect())
}

/// Whether a technology can be kept in a file of this name, on every kind of
/// computer. Designs name their technology, so this must not lead to a file
/// somewhere else.
pub fn is_file_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    let port = lower
        .strip_prefix("com")
        .or_else(|| lower.strip_prefix("lpt"));
    let device = matches!(lower.as_str(), "con" | "prn" | "aux" | "nul")
        || port.is_some_and(|p| p.len() == 1 && p.chars().all(|c| c.is_ascii_digit()));
    let plain = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
    !name.is_empty() && name.len() <= 60 && name.chars().all(plain) && !device
}

/// Finds the file of a technology, `NAME.toml`, in the first of the folders that
/// has it.
pub fn find_file(name: &str, folders: &[&Path]) -> Option<PathBuf> {
    let file = format!("{name}.toml");
    let paths = folders.iter().map(|f| f.join(&file));
    is_file_name(name)
        .then(|| paths.into_iter().find(|p| p.is_file()))
        .flatten()
}

/// The text of a technology by name: one that comes with ICLP, or one in one of
/// the folders.
pub fn find_source(name: &str, folders: &[&Path]) -> Option<String> {
    match crate::bundled_source(name) {
        Some(text) => Some(text.to_owned()),
        None => std::fs::read_to_string(find_file(name, folders)?).ok(),
    }
}
