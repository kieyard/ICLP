// SPDX-License-Identifier: GPL-2.0-or-later
//! Reads modules, with their wires and what is in them.

use crate::lex::{Number, Token, words};
use iclp_tech::Channel;
use std::collections::HashMap;

/// How deep brackets can be inside each other.
const DEEPEST: usize = 100;

/// Which way a pin goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    /// Into the module.
    Input,
    /// Out of it.
    Output,
    /// Both ways.
    Inout,
}

/// A gate that Verilog knows by itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Gate {
    /// 1 if all inputs are.
    And,
    /// 0 if all inputs are 1.
    Nand,
    /// 1 if any input is.
    Or,
    /// 0 if any input is 1.
    Nor,
    /// 1 if an odd number of inputs are.
    Xor,
    /// 0 if an odd number of inputs are 1.
    Xnor,
    /// The opposite.
    Not,
    /// The same.
    Buf,
    /// The first input while the second is 0, and nothing otherwise.
    Bufif0,
    /// The first input while the second is 1, and nothing otherwise.
    Bufif1,
    /// The opposite of the first input while the second is 0.
    Notif0,
    /// The opposite of the first input while the second is 1.
    Notif1,
    /// The second input if the first is 1, or else the third: `a ? b : c`.
    Mux,
    /// The same as its input, also if nothing drives it: `assign` with a delay.
    Assign,
}

impl Gate {
    /// What it is called in Verilog.
    pub fn name(self) -> &'static str {
        match self {
            Gate::And => "and",
            Gate::Nand => "nand",
            Gate::Or => "or",
            Gate::Nor => "nor",
            Gate::Xor => "xor",
            Gate::Xnor => "xnor",
            Gate::Not => "not",
            Gate::Buf => "buf",
            Gate::Bufif0 => "bufif0",
            Gate::Bufif1 => "bufif1",
            Gate::Notif0 => "notif0",
            Gate::Notif1 => "notif1",
            Gate::Mux => "?:",
            Gate::Assign => "assign with a delay",
        }
    }

    fn named(name: &str) -> Option<Gate> {
        use Gate::*;
        let all = [
            And, Nand, Or, Nor, Xor, Xnor, Not, Buf, Bufif0, Bufif1, Notif0, Notif1,
        ];
        all.into_iter().find(|g| g.name() == name)
    }
}

/// The highest and the lowest number of `[7:0]`, in the order they are written.
pub(crate) type Range = (u32, u32);

pub(crate) fn width((a, b): Range) -> usize {
    a.abs_diff(b) as usize + 1
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Wire {
    pub range: Option<Range>,
    pub direction: Option<Direction>,
    /// Which level it always has.
    pub supply: Option<bool>,
}

#[derive(Debug, Clone)]
pub(crate) enum Expr {
    Name(String),
    Bits(String, Range),
    Number(Number),
    Join(Vec<Expr>),
    Repeat(usize, Box<Expr>),
    /// Bit by bit: not, and with more than one part also and, or and so on.
    Each(Gate, Vec<Expr>),
    /// All bits together, with one bit as the result.
    All(Gate, Box<Expr>),
    /// `==`, or `!=` if it is false.
    Same(bool, Box<[Expr; 2]>),
    Choose(Box<[Expr; 3]>),
}

/// How long a gate takes to go to 1, to 0 and to nothing, in seconds.
pub(crate) type Delay = Option<[f64; 3]>;

#[derive(Debug, Clone)]
pub(crate) enum Joins {
    Named(Vec<(String, Option<Expr>)>),
    Order(Vec<Option<Expr>>),
}

#[derive(Debug, Clone)]
pub(crate) enum What {
    Gate(Gate, Delay),
    Switch(Channel, Vec<(String, String)>, Delay),
    Module(String),
}

#[derive(Debug, Clone)]
pub(crate) enum Item {
    Part {
        what: What,
        name: String,
        copies: Option<Range>,
        joins: Joins,
        line: usize,
    },
    Assign {
        to: Expr,
        from: Expr,
        delay: Delay,
        line: usize,
    },
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Module {
    pub name: String,
    pub ports: Vec<String>,
    /// Its wires, and the order they come in.
    pub wires: HashMap<String, Wire>,
    pub order: Vec<String>,
    pub items: Vec<Item>,
}

/// A Verilog file.
#[derive(Debug, Clone)]
pub struct Source {
    pub(crate) modules: Vec<Module>,
    /// Whether every wire has to be declared.
    pub(crate) strict: bool,
}

impl Source {
    /// The names of its modules, in the order they come in.
    pub fn modules(&self) -> impl Iterator<Item = &str> {
        self.modules.iter().map(|m| m.name.as_str())
    }

    pub(crate) fn find(&self, name: &str) -> Option<&Module> {
        self.modules.iter().find(|m| m.name == name)
    }
}

/// Words that describe what a circuit does.
const BEHAVIOUR: [&str; 24] = [
    "always",
    "always_comb",
    "always_ff",
    "always_latch",
    "assert",
    "begin",
    "case",
    "event",
    "for",
    "function",
    "generate",
    "genvar",
    "if",
    "initial",
    "integer",
    "logic",
    "real",
    "reg",
    "task",
    "time",
    "while",
    "defparam",
    "localparam",
    "parameter",
];

/// Words that can't be names. [`BEHAVIOUR`] and gates can't either.
const KEYWORDS: [&str; 34] = [
    "assign",
    "automatic",
    "cmos",
    "const",
    "default",
    "edge",
    "else",
    "end",
    "endcase",
    "endfunction",
    "endgenerate",
    "endmodule",
    "endprimitive",
    "endspecify",
    "endtask",
    "inout",
    "input",
    "module",
    "negedge",
    "nmos",
    "output",
    "pmos",
    "posedge",
    "primitive",
    "signed",
    "specify",
    "supply0",
    "supply1",
    "table",
    "tran",
    "tranif0",
    "tranif1",
    "tri",
    "wire",
];

/// More words that some tools keep for themselves.
const RESERVED: [&str; 26] = [
    "bit", "byte", "casex", "casez", "char", "class", "deassign", "disable", "do", "endclass",
    "enum", "force", "forever", "fork", "int", "join", "large", "medium", "pulldown", "pullup",
    "release", "repeat", "small", "string", "var", "wait",
];

/// Whether a name has to be written as `\name ` in Verilog.
pub(crate) fn needs_escape(name: &str) -> bool {
    let good = name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_');
    !good || is_keyword(name) || RESERVED.contains(&name)
}

fn is_keyword(word: &str) -> bool {
    KEYWORDS.contains(&word) || BEHAVIOUR.contains(&word) || Gate::named(word).is_some()
}

struct Parser {
    tokens: Vec<(usize, Token)>,
    at: usize,
    unit: f64,
    depth: usize,
}

/// Reads structural Verilog.
pub fn read(text: &str) -> Result<Source, String> {
    let words = words(text)?;
    let mut parser = Parser {
        tokens: words.tokens,
        at: 0,
        unit: words.unit,
        depth: 0,
    };
    let mut modules: Vec<Module> = Vec::new();
    loop {
        parser.notes();
        if parser.at == parser.tokens.len() {
            break;
        }
        let line = parser.line();
        if !parser.word("module") {
            return parser.fail(format!(
                "a module should start here, but there is {}",
                parser.shown()
            ));
        }
        let module = parser.module()?;
        if modules.iter().any(|m| m.name == module.name) {
            return Err(format!(
                "line {line}: there are two modules {}",
                module.name
            ));
        }
        modules.push(module);
    }
    match modules.is_empty() {
        true => Err("there is no module in it".into()),
        false => Ok(Source {
            modules,
            strict: words.strict,
        }),
    }
}

impl Parser {
    fn line(&self) -> usize {
        let last = self.tokens.len().saturating_sub(1);
        self.tokens.get(self.at.min(last)).map_or(1, |t| t.0)
    }

    fn fail<T>(&self, why: impl std::fmt::Display) -> Result<T, String> {
        Err(format!("line {}: {why}", self.line()))
    }

    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.at).map(|t| &t.1)
    }

    /// The next word or sign, for messages.
    fn shown(&self) -> String {
        match self.peek() {
            None => "the end of the file".into(),
            Some(Token::Word(w) | Token::Escaped(w)) => w.clone(),
            Some(Token::Sign(s)) => (*s).into(),
            Some(Token::Text(t)) => format!("\"{t}\""),
            Some(Token::Number(_) | Token::Real(_)) => "a number".into(),
            Some(Token::Notes(_)) => "(*".into(),
        }
    }

    fn is(&self, sign: &str) -> bool {
        matches!(self.peek(), Some(Token::Sign(s)) if *s == sign)
    }

    fn sign(&mut self, sign: &str) -> bool {
        let found = self.is(sign);
        self.at += usize::from(found);
        found
    }

    fn need(&mut self, sign: &str) -> Result<(), String> {
        match self.sign(sign) {
            true => Ok(()),
            false => {
                // What is missing usually belongs to the line before.
                let before = self.tokens.get(self.at.saturating_sub(1));
                let line = before.map_or(1, |t| t.0);
                let shown = self.shown();
                Err(format!(
                    "line {line}: there should be a {sign} before {shown}"
                ))
            }
        }
    }

    fn word(&mut self, word: &str) -> bool {
        let found = matches!(self.peek(), Some(Token::Word(w)) if w == word);
        self.at += usize::from(found);
        found
    }

    fn name(&mut self, what: &str) -> Result<String, String> {
        let name = match self.peek() {
            Some(Token::Escaped(w)) => w.clone(),
            Some(Token::Word(w)) if !is_keyword(w) => w.clone(),
            _ => {
                let shown = self.shown();
                return self.fail(format!("{what} should be here, but there is {shown}"));
            }
        };
        self.at += 1;
        Ok(name)
    }

    fn notes(&mut self) -> Vec<(String, String)> {
        let mut out = Vec::new();
        while let Some(Token::Notes(n)) = self.peek() {
            out.extend(n.iter().cloned());
            self.at += 1;
        }
        out
    }

    /// A number that has to be known when reading.
    fn count(&mut self) -> Result<u32, String> {
        if let Some(Token::Number(n)) = self.peek() {
            let value = n.bits.iter().rev().try_fold(0u32, |all, b| {
                all.checked_mul(2)?.checked_add(u32::from((*b)?))
            });
            if let Some(value) = value {
                self.at += 1;
                return Ok(value);
            }
        }
        let shown = self.shown();
        self.fail(format!("a number should be here, but there is {shown}"))
    }

    /// `[7:0]`, if there is one.
    fn range(&mut self) -> Result<Option<Range>, String> {
        if !self.sign("[") {
            return Ok(None);
        }
        let from = self.count()?;
        self.need(":")?;
        let to = self.count()?;
        self.need("]")?;
        if width((from, to)) > 65_536 {
            return self.fail("that is too many wires for one name");
        }
        Ok(Some((from, to)))
    }

    /// The time in a delay, or the middle one of `1:2:3`.
    fn time(&mut self) -> Result<f64, String> {
        let mut all = Vec::new();
        loop {
            if let Some(Token::Real(n)) = self.peek() {
                all.push(*n);
                self.at += 1;
            } else {
                all.push(f64::from(self.count()?));
            }
            if !self.sign(":") {
                break;
            }
        }
        match all[..] {
            [one] | [_, one, _] => Ok(one * self.unit),
            _ => self.fail("a delay is one number, or three as in 1:2:3"),
        }
    }

    /// `#1` or `#(1, 2)`, if there is one.
    fn delay(&mut self) -> Result<Delay, String> {
        if !self.sign("#") {
            return Ok(None);
        }
        if !self.sign("(") {
            return Ok(Some([self.time()?; 3]));
        }
        let mut all = vec![self.time()?];
        while self.sign(",") {
            all.push(self.time()?);
        }
        self.need(")")?;
        match all[..] {
            [one] => Ok(Some([one; 3])),
            [up, down] => Ok(Some([up, down, up.min(down)])),
            [up, down, off] => Ok(Some([up, down, off])),
            _ => self.fail("a gate has up to three delays"),
        }
    }

    /// Input, output or inout, if that comes next.
    fn direction(&mut self) -> Option<Direction> {
        let all = [
            ("input", Direction::Input),
            ("output", Direction::Output),
            ("inout", Direction::Inout),
        ];
        all.into_iter().find(|(w, _)| self.word(w)).map(|(_, d)| d)
    }

    fn behaviour<T>(&self) -> Result<T, String> {
        let shown = self.shown();
        let settings = ["parameter", "localparam", "defparam"];
        if settings.contains(&shown.as_str()) {
            return self.fail(format!(
                "{shown} can't be read. Write the numbers themselves"
            ));
        }
        self.fail(format!(
            "{shown} describes what a circuit does. ICLP reads what it is made of. Yosys can \
             turn one into the other"
        ))
    }

    fn is_behaviour(&self) -> bool {
        matches!(self.peek(), Some(Token::Word(w)) if BEHAVIOUR.contains(&w.as_str()))
    }

    /// Adds a wire, or what is said about one a second time.
    fn declare(&self, m: &mut Module, name: &str, new: Wire) -> Result<(), String> {
        let Some(old) = m.wires.get_mut(name) else {
            m.order.push(name.to_owned());
            m.wires.insert(name.to_owned(), new);
            return Ok(());
        };
        let twice = old.direction.is_some() == new.direction.is_some();
        if twice || (old.range != new.range) {
            return self.fail(match twice {
                true => format!("{name} is there twice"),
                false => format!("{name} has another width than before"),
            });
        }
        old.direction = old.direction.or(new.direction);
        old.supply = old.supply.or(new.supply);
        Ok(())
    }

    fn module(&mut self) -> Result<Module, String> {
        let mut m = Module {
            name: self.name("the name of the module")?,
            ..Module::default()
        };
        if self.is("#") {
            return self.fail("settings with # can't be read. Write the numbers themselves");
        }
        if self.sign("(") && !self.sign(")") {
            self.ports(&mut m)?;
            self.need(")")?;
        }
        self.need(";")?;
        while !self.word("endmodule") {
            if self.at == self.tokens.len() {
                return self.fail(format!("the endmodule of {} is missing", m.name));
            }
            self.item(&mut m)?;
        }
        for port in &m.ports {
            if m.wires.get(port).is_none_or(|w| w.direction.is_none()) {
                return self.fail(format!(
                    "{} doesn't say if {port} is an input or an output",
                    m.name
                ));
            }
        }
        let extra = m.order.iter().find(|n| {
            let is_pin = m.wires[*n].direction.is_some();
            is_pin && !m.ports.contains(n)
        });
        match extra {
            Some(n) => self.fail(format!("{n} isn't in the list of pins of {}", m.name)),
            None => Ok(m),
        }
    }

    /// The pins in the brackets behind a module's name.
    fn ports(&mut self, m: &mut Module) -> Result<(), String> {
        let mut now = None;
        loop {
            self.notes();
            if let Some(d) = self.direction() {
                if self.is_behaviour() {
                    return self.behaviour();
                }
                let _ = self.word("wire") || self.word("tri");
                self.word("signed");
                now = Some((d, self.range()?));
            }
            let name = self.name("the name of a pin")?;
            if m.ports.contains(&name) {
                return self.fail(format!("{name} is there twice"));
            }
            m.ports.push(name.clone());
            if let Some((direction, range)) = now {
                let wire = Wire {
                    range,
                    direction: Some(direction),
                    supply: None,
                };
                self.declare(m, &name, wire)?;
            }
            if !self.sign(",") {
                return Ok(());
            }
        }
    }

    fn item(&mut self, m: &mut Module) -> Result<(), String> {
        let notes = self.notes();
        if self.sign(";") {
            return Ok(());
        }
        if self.is_behaviour() {
            return self.behaviour();
        }
        if self.word("specify") {
            // Only about times, for other tools.
            while !self.word("endspecify") {
                if self.at == self.tokens.len() {
                    return self.fail("the endspecify is missing");
                }
                self.at += 1;
            }
            return Ok(());
        }
        if self.word("assign") {
            let delay = self.delay()?;
            loop {
                let line = self.line();
                let to = self.primary()?;
                self.need("=")?;
                let from = self.expr()?;
                m.items.push(Item::Assign {
                    to,
                    from,
                    delay,
                    line,
                });
                if !self.sign(",") {
                    return self.need(";");
                }
            }
        }
        let direction = self.direction();
        let supply = [("supply0", false), ("supply1", true)];
        let supply = supply.into_iter().find(|(w, _)| self.word(w));
        if self.is_behaviour() {
            return self.behaviour();
        }
        let is_wire = self.word("wire") || self.word("tri");
        if direction.is_some() || supply.is_some() || is_wire {
            self.word("signed");
            let range = self.range()?;
            let delay = self.delay()?;
            loop {
                let line = self.line();
                let name = self.name("the name of a wire")?;
                let wire = Wire {
                    range,
                    direction,
                    supply: supply.map(|s| s.1),
                };
                self.declare(m, &name, wire)?;
                if self.is("[") {
                    return self.fail("lists of wires can't be read, only wires like [7:0] x");
                }
                if self.sign("=") {
                    let from = self.expr()?;
                    m.items.push(Item::Assign {
                        to: Expr::Name(name),
                        from,
                        delay,
                        line,
                    });
                }
                if !self.sign(",") {
                    return self.need(";");
                }
            }
        }
        self.parts(m, notes)
    }

    /// One or more gates, transistors or modules of the same kind.
    fn parts(&mut self, m: &mut Module, notes: Vec<(String, String)>) -> Result<(), String> {
        let kind = match self.peek() {
            Some(Token::Word(w)) => w.clone(),
            _ => String::new(),
        };
        let channel = match kind.as_str() {
            "nmos" | "tranif1" => Some(Channel::N),
            "pmos" | "tranif0" => Some(Channel::P),
            _ => None,
        };
        let what = if let Some(c) = channel {
            self.at += 1;
            What::Switch(c, notes, self.delay()?)
        } else if let Some(g) = Gate::named(&kind) {
            self.at += 1;
            What::Gate(g, self.delay()?)
        } else {
            let name = self.name("a wire, a gate or a module")?;
            if self.is("#") {
                return self.fail("settings with # can't be read. Write the numbers themselves");
            }
            What::Module(name)
        };
        let is_module = matches!(what, What::Module(_));
        loop {
            let line = self.line();
            // Gates don't need a name.
            let mut name = String::new();
            if is_module || !self.is("(") {
                name = self.name("the name of this part")?;
            }
            let copies = self.range()?;
            self.need("(")?;
            let joins = self.joins()?;
            if !is_module && matches!(joins, Joins::Named(_)) {
                return self.fail(format!("the pins of {kind} have no names"));
            }
            m.items.push(Item::Part {
                what: what.clone(),
                name,
                copies,
                joins,
                line,
            });
            if !self.sign(",") {
                return self.need(";");
            }
        }
    }

    /// What is on the pins, up to the closing bracket.
    fn joins(&mut self) -> Result<Joins, String> {
        if self.sign(")") {
            return Ok(Joins::Order(Vec::new()));
        }
        if self.is(".") {
            let mut out: Vec<(String, Option<Expr>)> = Vec::new();
            loop {
                self.need(".")?;
                let pin = self.name("the name of a pin")?;
                self.need("(")?;
                let expr = match self.is(")") {
                    true => None,
                    false => Some(self.expr()?),
                };
                self.need(")")?;
                if out.iter().any(|(n, _)| *n == pin) {
                    return self.fail(format!("pin {pin} is there twice"));
                }
                out.push((pin, expr));
                if !self.sign(",") {
                    self.need(")")?;
                    return Ok(Joins::Named(out));
                }
            }
        }
        let mut out = Vec::new();
        loop {
            out.push(match self.is(",") || self.is(")") {
                true => None,
                false => Some(self.expr()?),
            });
            if !self.sign(",") {
                self.need(")")?;
                return Ok(Joins::Order(out));
            }
        }
    }

    fn expr(&mut self) -> Result<Expr, String> {
        self.depth += 1;
        if self.depth > DEEPEST {
            return self.fail("there are too many brackets inside each other");
        }
        let first = self.either(0)?;
        let out = if self.sign("?") {
            let yes = self.expr()?;
            self.need(":")?;
            Expr::Choose(Box::new([first, yes, self.expr()?]))
        } else {
            first
        };
        self.depth -= 1;
        Ok(out)
    }

    /// Two or more values with a sign between them. The signs that hold less
    /// tightly come first.
    fn either(&mut self, level: usize) -> Result<Expr, String> {
        const LEVELS: [&[&str]; 6] = [
            &["||"],
            &["&&"],
            &["|"],
            &["^", "~^", "^~"],
            &["&"],
            &["==", "!="],
        ];
        let Some(signs) = LEVELS.get(level) else {
            return self.value();
        };
        let mut left = self.either(level + 1)?;
        while let Some(sign) = signs.iter().find(|s| self.is(s)) {
            self.at += 1;
            let right = self.either(level + 1)?;
            let any = |e: Expr| Expr::All(Gate::Or, Box::new(e));
            left = match *sign {
                "||" => Expr::Each(Gate::Or, vec![any(left), any(right)]),
                "&&" => Expr::Each(Gate::And, vec![any(left), any(right)]),
                "|" => Expr::Each(Gate::Or, vec![left, right]),
                "^" => Expr::Each(Gate::Xor, vec![left, right]),
                "&" => Expr::Each(Gate::And, vec![left, right]),
                "==" => Expr::Same(true, Box::new([left, right])),
                "!=" => Expr::Same(false, Box::new([left, right])),
                _ => Expr::Each(Gate::Xnor, vec![left, right]),
            };
        }
        if let Some(Token::Sign(s)) = self.peek()
            && [
                "+", "-", "*", "/", "%", "<", ">", "<=", ">=", "<<", ">>", ">>>", "<<<", "**",
            ]
            .contains(s)
        {
            return self.fail(format!(
                "{s} says what to work out, but not with which gates. Yosys can turn it into gates"
            ));
        }
        Ok(left)
    }

    fn value(&mut self) -> Result<Expr, String> {
        let all = [
            ("~&", Gate::Nand),
            ("~|", Gate::Nor),
            ("~^", Gate::Xnor),
            ("^~", Gate::Xnor),
            ("&", Gate::And),
            ("|", Gate::Or),
            ("^", Gate::Xor),
            ("!", Gate::Nor),
        ];
        let not = self.sign("~");
        let all = (!not).then(|| all.into_iter().find(|(s, _)| self.sign(s)));
        let all = all.flatten();
        if !not && all.is_none() {
            return self.primary();
        }
        self.depth += 1;
        if self.depth > DEEPEST {
            return self.fail("there are too many signs in a row");
        }
        let of = self.value()?;
        self.depth -= 1;
        Ok(match all {
            Some((_, gate)) => Expr::All(gate, Box::new(of)),
            None => Expr::Each(Gate::Not, vec![of]),
        })
    }

    fn primary(&mut self) -> Result<Expr, String> {
        if self.sign("(") {
            let inside = self.expr()?;
            self.need(")")?;
            return Ok(inside);
        }
        if self.sign("{") {
            // {4{a}} or {a, b}
            if matches!(self.peek(), Some(Token::Number(_)))
                && matches!(self.tokens.get(self.at + 1), Some((_, Token::Sign("{"))))
            {
                let times = self.count()? as usize;
                self.need("{")?;
                let inside = self.list()?;
                self.need("}")?;
                if times == 0 {
                    return self.fail("0 copies of something are nothing");
                }
                return Ok(Expr::Repeat(times, Box::new(inside)));
            }
            return self.list();
        }
        if let Some(Token::Number(n)) = self.peek() {
            let n = n.clone();
            self.at += 1;
            return Ok(Expr::Number(n));
        }
        let name = self.name("a wire")?;
        if !self.sign("[") {
            return Ok(Expr::Name(name));
        }
        let from = self.count()?;
        let to = match self.sign(":") {
            true => self.count()?,
            false => from,
        };
        self.need("]")?;
        Ok(Expr::Bits(name, (from, to)))
    }

    /// Values with commas between them, up to the closing bracket.
    fn list(&mut self) -> Result<Expr, String> {
        let mut out = vec![self.expr()?];
        while self.sign(",") {
            out.push(self.expr()?);
        }
        self.need("}")?;
        Ok(Expr::Join(out))
    }
}
