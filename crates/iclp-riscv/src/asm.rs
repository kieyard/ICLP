// SPDX-License-Identifier: GPL-2.0-or-later
//! Turns the text of a program into instructions.
//!
//! It takes what other RISC-V assemblers take, as far as RV32I goes: labels,
//! the usual short forms such as `li` and `ret`, and data. Each problem says
//! which line it is in and what to do about it.

use crate::instruction::{Format, Instruction, Op, register};
use crate::{DATA, MEMORY};
use std::collections::BTreeMap;
use std::fmt;

/// One instruction of a program.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Placed {
    /// Where it is in memory.
    pub address: u32,
    /// Its bits.
    pub word: u32,
    /// The line it comes from, counted from 1.
    pub line: usize,
}

/// A program that is ready to run.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Program {
    /// The instructions, from address 0.
    pub code: Vec<Placed>,
    /// The data, from [`DATA`].
    pub data: Vec<u8>,
    /// The names of places.
    pub labels: BTreeMap<String, u32>,
}

impl Program {
    /// The instruction at an address.
    pub fn at(&self, address: u32) -> Option<&Placed> {
        let is_whole = address.is_multiple_of(4);
        self.code.get(address as usize / 4).filter(|_| is_whole)
    }

    /// The labels at an address.
    pub fn labels_at(&self, address: u32) -> impl Iterator<Item = &str> {
        let here = self.labels.iter().filter(move |(_, a)| **a == address);
        here.map(|(name, _)| name.as_str())
    }
}

/// Something in a program that can't be understood.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    /// Which line, counted from 1.
    pub line: usize,
    /// What is wrong, and what to do about it.
    pub text: String,
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Line {}: {}", self.line, self.text)
    }
}

/// Something that becomes instructions.
struct Statement {
    line: usize,
    name: String,
    args: Vec<String>,
    address: u32,
}

/// Assembles a program. If anything is wrong, all of the problems are returned,
/// from the top.
pub fn assemble(text: &str) -> Result<Program, Vec<Problem>> {
    let mut a = Assembler::default();
    let clean = without_comments(text);
    for (i, line) in clean.lines().enumerate() {
        for part in split(line, ';') {
            if let Err(text) = a.first_pass(part, i + 1) {
                a.problem(i + 1, text);
            }
        }
    }
    a.place_labels();
    if 4 * a.words > DATA {
        a.problem(
            1,
            "The program is too long. There is room for 2,048 instructions.".into(),
        );
    }
    if a.data.len() as u32 > MEMORY - DATA {
        a.problem(
            1,
            "There is too much data. The memory has 65,536 bytes.".into(),
        );
    }
    let mut code = Vec::new();
    for s in std::mem::take(&mut a.statements) {
        match a.second_pass(&s) {
            Ok(words) => {
                let words = words.into_iter().enumerate();
                code.extend(words.map(|(i, word)| Placed {
                    address: s.address + 4 * i as u32,
                    word,
                    line: s.line,
                }));
            }
            Err(text) => a.problem(s.line, text),
        }
    }
    for (line, at, bytes, value) in std::mem::take(&mut a.later) {
        match a.value(&value, 0).and_then(|n| fits(n, bytes)) {
            Ok(n) => {
                let all = n.to_le_bytes();
                a.data[at..at + bytes].copy_from_slice(&all[..bytes]);
            }
            Err(text) => a.problem(line, text),
        }
    }
    if !a.problems.is_empty() {
        a.problems.sort_by_key(|p| p.line);
        return Err(a.problems);
    }
    Ok(Program {
        code,
        data: a.data,
        labels: a.labels,
    })
}

#[derive(Default)]
struct Assembler {
    statements: Vec<Statement>,
    /// How many instructions there are so far.
    words: u32,
    data: Vec<u8>,
    /// Whether this is in `.data`.
    in_data: bool,
    labels: BTreeMap<String, u32>,
    /// Labels of what comes next, wherever that will be.
    waiting: Vec<(usize, String)>,
    constants: BTreeMap<String, i64>,
    /// Labels that are only a digit, such as `1:`, can be used many times.
    digits: Vec<(u32, u32)>,
    /// Data that can name a label further down: line, where, how many bytes.
    later: Vec<(usize, usize, usize, String)>,
    problems: Vec<Problem>,
}

/// Replaces comments by spaces, so that the lines stay as they are.
fn without_comments(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    let mut quote = None;
    while let Some(c) = chars.next() {
        match (quote, c) {
            (Some(_), '\\') => {
                out.push(c);
                out.extend(chars.next());
            }
            (Some(q), _) => {
                if c == q || c == '\n' {
                    quote = None;
                }
                out.push(c);
            }
            (None, '"' | '\'') => {
                quote = Some(c);
                out.push(c);
            }
            (None, '/') if chars.peek() == Some(&'*') => {
                chars.next();
                let mut last = ' ';
                for c in chars.by_ref() {
                    if c == '\n' {
                        out.push(c);
                    }
                    if (last, c) == ('*', '/') {
                        break;
                    }
                    last = c;
                }
                out.push(' ');
            }
            (None, '#' | '/') if c == '#' || chars.peek() == Some(&'/') => {
                while chars.next_if(|c| *c != '\n').is_some() {}
            }
            _ => out.push(c),
        }
    }
    out
}

/// Splits at a character, unless it is in quotes.
fn split(text: &str, at: char) -> Vec<&str> {
    let (mut out, mut from) = (Vec::new(), 0);
    let (mut quote, mut skip) = (None, false);
    for (i, c) in text.char_indices() {
        if skip {
            skip = false;
        } else if let Some(q) = quote {
            skip = c == '\\';
            if c == q {
                quote = None;
            }
        } else if c == '"' || c == '\'' {
            quote = Some(c);
        } else if c == at {
            out.push(text[from..i].trim());
            from = i + c.len_utf8();
        }
    }
    out.push(text[from..].trim());
    out
}

fn is_name(text: &str) -> bool {
    let first = |c: char| c.is_ascii_alphabetic() || matches!(c, '_' | '.' | '$');
    text.starts_with(first) && text.chars().all(|c| first(c) || c.is_ascii_digit())
}

/// What a text in quotes stands for.
fn unquote(text: &str) -> Result<Vec<u8>, String> {
    let inner = text.strip_prefix('"').and_then(|t| t.strip_suffix('"'));
    let inner = inner.ok_or("A text has to be in quotes, such as \"Hello\".")?;
    let mut out = Vec::new();
    let mut chars = inner.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            out.push(escaped(chars.next())?);
        } else {
            out.extend(c.to_string().bytes());
        }
    }
    Ok(out)
}

/// The character after a backslash.
fn escaped(c: Option<char>) -> Result<u8, String> {
    Ok(match c {
        Some('n') => b'\n',
        Some('t') => b'\t',
        Some('r') => b'\r',
        Some('0') => 0,
        Some(c @ ('\\' | '"' | '\'')) => c as u8,
        _ => return Err("After \\ comes n, t, r, 0, \\ or a quote.".into()),
    })
}

fn number(text: &str) -> Option<i64> {
    let text = text.replace('_', "");
    let lower = text.to_ascii_lowercase();
    let digits = |t: &str, base| i64::from_str_radix(t, base).ok();
    if let Some(hex) = lower.strip_prefix("0x") {
        return digits(hex, 16).filter(|_| !hex.starts_with(['+', '-']));
    }
    if let Some(bits) = lower.strip_prefix("0b") {
        return digits(bits, 2).filter(|_| !bits.starts_with(['+', '-']));
    }
    digits(&lower, 10).filter(|_| lower.starts_with(|c: char| c.is_ascii_digit()))
}

/// The upper 20 bits for `lui`, if the lower 12 are added with their sign.
fn upper(n: u32) -> u32 {
    n.wrapping_add(0x800) & 0xffff_f000
}

/// The lower 12 bits, with their sign.
fn lower(n: u32) -> i32 {
    n.wrapping_sub(upper(n)) as i32
}

/// How many letters have to be changed to get from one word to the other.
fn distance(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.chars().enumerate() {
        let mut corner = row[0];
        row[0] = i + 1;
        for (j, y) in b.iter().enumerate() {
            let here = (corner + usize::from(x != *y)).min(row[j].min(row[j + 1]) + 1);
            corner = std::mem::replace(&mut row[j + 1], here);
        }
    }
    row[b.len()]
}

/// The short forms, which aren't instructions themselves, with what they need.
const SHORT: [(&str, &str); 32] = [
    ("nop", "nop"),
    ("li", "li a0, 5"),
    ("la", "la a0, label"),
    ("mv", "mv a0, a1"),
    ("not", "not a0, a1"),
    ("neg", "neg a0, a1"),
    ("seqz", "seqz a0, a1"),
    ("snez", "snez a0, a1"),
    ("sltz", "sltz a0, a1"),
    ("sgtz", "sgtz a0, a1"),
    ("beqz", "beqz a0, label"),
    ("bnez", "bnez a0, label"),
    ("blez", "blez a0, label"),
    ("bgez", "bgez a0, label"),
    ("bltz", "bltz a0, label"),
    ("bgtz", "bgtz a0, label"),
    ("bgt", "bgt a0, a1, label"),
    ("ble", "ble a0, a1, label"),
    ("bgtu", "bgtu a0, a1, label"),
    ("bleu", "bleu a0, a1, label"),
    ("sgt", "sgt a0, a1, a2"),
    ("sgtu", "sgtu a0, a1, a2"),
    ("j", "j label"),
    ("jr", "jr ra"),
    ("ret", "ret"),
    ("call", "call label"),
    ("tail", "tail label"),
    ("lga", "lga a0, label"),
    ("lla", "lla a0, label"),
    ("zext.b", "zext.b a0, a1"),
    ("scall", "scall"),
    ("sbreak", "sbreak"),
];

/// How an instruction is written.
fn example(op: Op) -> String {
    let name = op.name();
    match op.format() {
        _ if op.is_bare() => name.into(),
        Format::R => format!("{name} a0, a1, a2"),
        Format::I if op.is_load() => format!("{name} a0, 4(sp)"),
        Format::I if op == Op::Jalr => format!("{name} ra, 0(a0)"),
        Format::I => format!("{name} a0, a1, 5"),
        Format::S => format!("{name} a0, 4(sp)"),
        Format::B => format!("{name} a0, a1, label"),
        Format::U => format!("{name} a0, 0x12345"),
        Format::J => format!("{name} ra, label"),
    }
}

/// Checks that a number has room in so many bytes.
fn fits(n: i64, bytes: usize) -> Result<i64, String> {
    let most = 1_i64 << (8 * bytes);
    match (-most / 2..most).contains(&n) {
        true => Ok(n),
        false => Err(format!("{n} doesn't fit into {bytes} bytes.")),
    }
}

/// The number as 32 bits with a sign. `0xFFFFFFFF` is \u{2212}1.
fn word(n: i64) -> Result<i32, String> {
    fits(n, 4)
        .map(|n| n as u32 as i32)
        .map_err(|_| format!("{n} doesn't fit into 32 bits."))
}

/// A register, by name.
fn reg(text: &str) -> Result<u8, String> {
    register(text).ok_or_else(|| match number(text) {
        Some(_) => format!("There should be a register instead of {text}, such as a0."),
        None if register(&text.to_lowercase()).is_some() => {
            format!(
                "Registers are written in small letters: {}.",
                text.to_lowercase()
            )
        }
        None => format!("{text} is not a register. They are x0 to x31, or names such as a0."),
    })
}

fn plain(op: Op, rd: u8, rs1: u8, rs2: u8, imm: i32) -> Instruction {
    Instruction {
        op,
        rd,
        rs1,
        rs2,
        imm,
    }
}

impl Assembler {
    fn problem(&mut self, line: usize, text: String) {
        self.problems.push(Problem { line, text });
    }

    /// The address of what comes next.
    fn here(&self) -> u32 {
        match self.in_data {
            true => DATA + self.data.len() as u32,
            false => 4 * self.words,
        }
    }

    fn place_labels(&mut self) {
        let here = self.here();
        for (line, name) in std::mem::take(&mut self.waiting) {
            if let Ok(digit) = name.parse() {
                self.digits.push((digit, here));
            } else if self.labels.insert(name.clone(), here).is_some() {
                self.problem(line, format!("There are two labels called {name}."));
            }
        }
    }

    /// Finds the labels, and how much room everything takes.
    fn first_pass(&mut self, text: &str, line: usize) -> Result<(), String> {
        let mut text = text.trim();
        while let Some((name, rest)) = text.split_once(':') {
            let is_digit = !name.is_empty() && name.chars().all(|c| c.is_ascii_digit());
            if !is_name(name.trim()) && !is_digit {
                break;
            }
            self.waiting.push((line, name.trim().to_owned()));
            text = rest.trim();
        }
        if text.is_empty() {
            return Ok(());
        }
        let at = text.find(char::is_whitespace).unwrap_or(text.len());
        let (name, rest) = (text[..at].to_lowercase(), text[at..].trim());
        let mut args = split(rest, ',');
        if rest.is_empty() {
            args.clear();
        }
        if name.starts_with('.') {
            return self.directive(&name, &args, line);
        }
        if let Some((name, value)) = text.split_once('=').filter(|(n, _)| is_name(n.trim())) {
            return self.constant(name.trim(), value.trim());
        }
        if self.in_data {
            return Err(format!(
                "{name} is in the data. Put .text before it, so that the program goes on."
            ));
        }
        self.place_labels();
        let words = match (name.as_str(), &args[..]) {
            ("li", [_, value]) => {
                // How long it is has to be clear now.
                let n = self
                    .value(value, self.here())
                    .map_err(|e| match is_name(value) {
                        true => format!("li needs a number. For the address of {value}, use la."),
                        false => e,
                    })?;
                let n = word(n)?;
                let is_short = (-2048..2048).contains(&n) || lower(n as u32) == 0;
                if is_short { 1 } else { 2 }
            }
            ("la" | "lla" | "lga", _) => 2,
            (load, [_, from]) if Op::named(load).is_some_and(Op::is_load) => {
                1 + u32::from(!from.contains('(') && register(from).is_none())
            }
            ("sb" | "sh" | "sw", [_, _, _]) => 2,
            _ => 1,
        };
        self.statements.push(Statement {
            line,
            name,
            args: args.iter().map(|a| (*a).to_owned()).collect(),
            address: 4 * self.words,
        });
        self.words += words;
        Ok(())
    }

    fn constant(&mut self, name: &str, value: &str) -> Result<(), String> {
        let n = self.value(value, self.here())?;
        self.constants.insert(name.to_owned(), n);
        Ok(())
    }

    /// Lines that begin with a dot.
    fn directive(&mut self, name: &str, args: &[&str], line: usize) -> Result<(), String> {
        let one = || match args {
            [one] => Ok(*one),
            _ => Err(format!("{name} needs one thing after it.")),
        };
        match name {
            ".text" | ".data" | ".rodata" | ".bss" | ".sdata" | ".sbss" => {
                self.place_labels();
                self.in_data = name != ".text";
            }
            ".section" => {
                self.place_labels();
                self.in_data = !args.first().is_some_and(|a| a.starts_with(".text"));
            }
            ".equ" | ".set" | ".equiv" => match args {
                [name, value] if is_name(name) => return self.constant(name, value),
                _ => return Err(format!("Write it like this: {name} SIZE, 10")),
            },
            ".word" | ".long" | ".4byte" if !self.in_data => {
                self.place_labels();
                for value in args {
                    self.statements.push(Statement {
                        line,
                        name: ".word".into(),
                        args: vec![(*value).to_owned()],
                        address: 4 * self.words,
                    });
                    self.words += 1;
                }
            }
            ".word" | ".long" | ".4byte" => self.numbers(args, 4, line)?,
            ".half" | ".short" | ".2byte" => self.numbers(args, 2, line)?,
            ".byte" => self.numbers(args, 1, line)?,
            ".string" | ".asciz" | ".ascii" => {
                self.needs_data(name)?;
                self.place_labels();
                for text in args {
                    self.data.extend(unquote(text)?);
                    if name != ".ascii" {
                        self.data.push(0);
                    }
                }
            }
            ".space" | ".zero" | ".skip" => {
                self.needs_data(name)?;
                self.place_labels();
                let n = self.value(one()?, 0)?;
                if !(0..=i64::from(MEMORY - DATA)).contains(&n) {
                    return Err(format!("There is no room for {n} bytes."));
                }
                self.data.resize(self.data.len() + n as usize, 0);
            }
            ".align" | ".p2align" | ".balign" => {
                let n = args.first().map(|a| self.value(a, 0)).transpose()?;
                let n = n.filter(|n| (0..=4096).contains(n)).unwrap_or(0) as u32;
                let bytes = if name == ".balign" { n } else { 1 << n.min(12) };
                // Instructions are always in line.
                if self.in_data && bytes > 0 {
                    let to = self.data.len().next_multiple_of(bytes as usize);
                    self.data.resize(to, 0);
                }
            }
            // What compilers write for a linker or a debugger.
            ".globl" | ".global" | ".local" | ".weak" | ".file" | ".option" | ".type" | ".size"
            | ".ident" | ".attribute" | ".loc" | ".addrsig" | ".end" => {}
            _ if name.starts_with(".cfi_") => {}
            _ => return Err(format!("ICLP doesn't know {name}.")),
        }
        Ok(())
    }

    fn needs_data(&self, name: &str) -> Result<(), String> {
        match self.in_data {
            true => Ok(()),
            false => Err(format!(
                "{name} is among the instructions. Put .data before it."
            )),
        }
    }

    /// Numbers in the data. They begin at a multiple of their size.
    fn numbers(&mut self, args: &[&str], bytes: usize, line: usize) -> Result<(), String> {
        self.needs_data("This number")?;
        self.data.resize(self.data.len().next_multiple_of(bytes), 0);
        self.place_labels();
        for value in args {
            let at = self.data.len();
            self.later.push((line, at, bytes, (*value).to_owned()));
            self.data.resize(at + bytes, 0);
        }
        Ok(())
    }

    /// Works out a number such as `12`, `'a'`, `SIZE*4` or `label+8`. `here` is
    /// what a dot stands for.
    fn value(&self, text: &str, here: u32) -> Result<i64, String> {
        let text = text.trim();
        for (name, part) in [("%hi(", true), ("%lo(", false)] {
            if let Some(inner) = text.strip_prefix(name).and_then(|t| t.strip_suffix(')')) {
                let n = self.value(inner, here)? as u32;
                return Ok(if part {
                    (upper(n) >> 12).into()
                } else {
                    lower(n).into()
                });
            }
        }
        let mut rest = text;
        let (mut sum, mut sign) = (0_i64, 1);
        let mut product: Option<i64> = None;
        loop {
            rest = rest.trim_start();
            while let Some(after) = rest.strip_prefix(['-', '+']) {
                if rest.starts_with('-') {
                    sign = -sign;
                }
                rest = after.trim_start();
            }
            let end = match rest.strip_prefix('\'') {
                Some(after) => {
                    let close = after
                        .char_indices()
                        .skip(1)
                        .find(|(i, c)| *c == '\'' && !(*i == 1 && after.starts_with('\\')));
                    close.map_or(rest.len(), |(i, _)| i + 2)
                }
                None => rest.find(['+', '-', '*', ' ']).unwrap_or(rest.len()),
            };
            let n = self.term(&rest[..end], here)?;
            let n = product.take().unwrap_or(1).checked_mul(n);
            let n = n.filter(|n| n.abs() < 1 << 40);
            let n = n.ok_or_else(|| format!("{text} is too large."))?;
            rest = rest[end..].trim_start();
            if let Some(after) = rest.strip_prefix('*') {
                (product, rest) = (Some(n), after);
                continue;
            }
            sum += sign * n;
            sign = 1;
            if rest.is_empty() {
                return Ok(sum);
            }
            if !rest.starts_with(['+', '-']) {
                return Err(format!("ICLP can't read {text}. Is a comma missing?"));
            }
        }
    }

    fn term(&self, text: &str, here: u32) -> Result<i64, String> {
        if let Some(n) = number(text) {
            return Ok(n);
        }
        if text == "." {
            return Ok(here.into());
        }
        if let Some(inner) = text.strip_prefix('\'').and_then(|t| t.strip_suffix('\'')) {
            let mut chars = inner.chars();
            return match (chars.next(), chars.next(), chars.next()) {
                (Some('\\'), c @ Some(_), None) => escaped(c).map(i64::from),
                (Some(c), None, None) if c != '\\' => Ok(u32::from(c).into()),
                _ => Err("Between single quotes goes one character, such as 'A'.".into()),
            };
        }
        if let Some(n) = self.constants.get(text) {
            return Ok(*n);
        }
        if let Some(n) = self.labels.get(text) {
            return Ok((*n).into());
        }
        // 1f is the next label 1, and 1b the last one.
        for (way, forwards) in [('f', true), ('b', false)] {
            let Some(digit) = text.strip_suffix(way).and_then(|t| t.parse::<u32>().ok()) else {
                continue;
            };
            let mut all = self.digits.iter().filter(|(d, _)| *d == digit);
            let found = match forwards {
                true => all.find(|(_, at)| *at > here),
                false => all.rfind(|(_, at)| *at <= here),
            };
            return found.map(|(_, at)| i64::from(*at)).ok_or_else(|| {
                let place = if forwards { "after" } else { "before" };
                format!("There is no label {digit}: {place} this line.")
            });
        }
        if text.is_empty() {
            return Err("A number or a label is missing.".into());
        }
        if register(text).is_some() {
            return Err(format!(
                "{text} is a register, but there should be a number or a label here."
            ));
        }
        let near = self.labels.keys().find(|l| distance(l, text) == 1);
        Err(match near {
            Some(l) => format!("There is no label called {text}. Did you mean {l}?"),
            None if is_name(text) => format!("There is no label called {text}."),
            None => format!("{text} is not a number."),
        })
    }

    /// The offset and the register of something like `8(sp)`.
    fn place(&self, text: &str, here: u32) -> Result<(i32, u8), String> {
        let open = text.rfind('(').filter(|_| text.ends_with(')'));
        let Some(open) = open else {
            return Err(match register(text) {
                Some(_) => format!("Write 0({text}) for the address in {text}."),
                None => format!("An address is written like 8(sp), not {text}."),
            });
        };
        let r = reg(text[open + 1..text.len() - 1].trim())?;
        let offset = text[..open].trim();
        let offset = if offset.is_empty() {
            0
        } else {
            self.value(offset, here)?
        };
        Ok((self.short("The offset", offset)?, r))
    }

    /// Checks that a number has room in 12 bits.
    fn short(&self, what: &str, n: i64) -> Result<i32, String> {
        // 0xFFFFFFF0 is a way to write a negative number.
        let n = if (0xffff_f800..=0xffff_ffff).contains(&n) {
            n - (1 << 32)
        } else {
            n
        };
        match (-2048..2048).contains(&n) {
            true => Ok(n as i32),
            false => Err(format!(
                "{what} {n} doesn't fit. There are 12 bits for it, so it can be from \u{2212}2048 \
                 to 2047."
            )),
        }
    }

    /// How far a branch goes to its label.
    fn way(&self, text: &str, here: u32, bits: u32) -> Result<i32, String> {
        let far = self.value(text, here)? - i64::from(here);
        let most = 1 << (bits - 1);
        if far % 2 != 0 {
            return Err(format!(
                "{text} is at an odd address, so there can't be an instruction."
            ));
        }
        if !(-most..most).contains(&far) {
            return Err(format!(
                "{text} is {} bytes away. A branch can only go {most} bytes. Branch around a j \
                 instead.",
                far.abs()
            ));
        }
        Ok(far as i32)
    }

    /// Makes the instructions.
    fn second_pass(&self, s: &Statement) -> Result<Vec<u32>, String> {
        if s.name == ".word" {
            return Ok(vec![word(self.value(&s.args[0], s.address)?)? as u32]);
        }
        let made = match Op::named(&s.name) {
            Some(op) => self.instruction(op, s)?,
            None => self.short_form(s)?,
        };
        Ok(made.iter().map(Instruction::encode).collect())
    }

    fn instruction(&self, op: Op, s: &Statement) -> Result<Vec<Instruction>, String> {
        let args: Vec<&str> = s.args.iter().map(String::as_str).collect();
        let here = s.address;
        let one = |i| Ok(vec![i]);
        match (op.format(), &args[..]) {
            (_, []) if op.is_bare() => {
                one(plain(op, 0, 0, 0, if op == Op::Fence { 0xff } else { 0 }))
            }
            // Which kinds of access wait makes no difference here.
            (_, [_, _]) if op == Op::Fence => one(plain(op, 0, 0, 0, 0xff)),
            (Format::R, [d, a, b]) => {
                if number(b.trim_start_matches('-')).is_some() {
                    let other = Op::named(&format!("{}i", op.name()));
                    return Err(match other {
                        Some(i) => format!(
                            "{} needs three registers. For the number {b}, use {}.",
                            op.name(),
                            i.name()
                        ),
                        None if op == Op::Sub => {
                            format!("sub needs three registers. Use addi with \u{2212}{b}.")
                        }
                        None => format!("{} needs three registers.", op.name()),
                    });
                }
                one(plain(op, reg(d)?, reg(a)?, reg(b)?, 0))
            }
            (Format::I, [d, from]) if op.is_load() => {
                let d = reg(d)?;
                if from.contains('(') || register(from).is_some() {
                    let (offset, r) = self.place(from, here)?;
                    return one(plain(op, d, r, 0, offset));
                }
                if d == 0 {
                    return Err(
                        "The address has to go through the register, so x0 won't do.".into(),
                    );
                }
                let far = (self.value(from, here)? as u32).wrapping_sub(here);
                let first = plain(Op::Auipc, d, 0, 0, upper(far) as i32);
                Ok(vec![first, plain(op, d, d, 0, lower(far))])
            }
            (Format::S, [b, to]) => {
                let b = reg(b)?;
                if !to.contains('(') && is_name(to) && register(to).is_none() {
                    return Err(format!(
                        "To store at a label, name a register for the address too: {} {}, {to}, t0",
                        op.name(),
                        args[0]
                    ));
                }
                let (offset, r) = self.place(to, here)?;
                one(plain(op, 0, r, b, offset))
            }
            (Format::S, [b, to, through]) => {
                let (b, t) = (reg(b)?, reg(through)?);
                if b == t || t == 0 {
                    return Err(format!(
                        "The address goes through {through}, so what is stored can't be in it. Use \
                         another register, such as t0 or t1."
                    ));
                }
                let far = (self.value(to, here)? as u32).wrapping_sub(here);
                let first = plain(Op::Auipc, t, 0, 0, upper(far) as i32);
                Ok(vec![first, plain(op, 0, t, b, lower(far))])
            }
            (_, [a]) if op == Op::Jalr => one(plain(op, 1, reg(a)?, 0, 0)),
            (_, [d, to]) if op == Op::Jalr => {
                let d = reg(d)?;
                if register(to).is_some() {
                    return one(plain(op, d, reg(to)?, 0, 0));
                }
                let (offset, r) = self.place(to, here)?;
                one(plain(op, d, r, 0, offset))
            }
            (Format::I, [d, a, n]) if !op.is_load() && !op.is_bare() => {
                let (d, a) = (reg(d)?, reg(a)?);
                if register(n).is_some() {
                    let other = op.name().trim_end_matches('i');
                    return Err(format!(
                        "{} needs a number at the end. For the register {n}, use {}.",
                        op.name(),
                        if op == Op::Sltiu { "sltu" } else { other }
                    ));
                }
                let n = self.value(n, here)?;
                if op.is_shift() {
                    return match (0..32).contains(&n) {
                        true => one(plain(op, d, a, 0, n as i32)),
                        false => Err(format!("A shift goes from 0 to 31 places, not {n}.")),
                    };
                }
                one(plain(op, d, a, 0, self.short("The number", n)?))
            }
            (Format::B, [a, b, to]) => one(plain(op, 0, reg(a)?, reg(b)?, self.way(to, here, 13)?)),
            (Format::U, [d, n]) => {
                let (d, n) = (reg(d)?, self.value(n, here)?);
                match (0..1 << 20).contains(&n) {
                    true => one(plain(op, d, 0, 0, (n << 12) as u32 as i32)),
                    false => Err(format!(
                        "{n} doesn't fit. There are 20 bits for it, so it can be from 0 to 0xFFFFF."
                    )),
                }
            }
            (Format::J, [to]) => one(plain(op, 1, 0, 0, self.way(to, here, 21)?)),
            (Format::J, [d, to]) => one(plain(op, reg(d)?, 0, 0, self.way(to, here, 21)?)),
            _ => Err(format!("Write it like this: {}", example(op))),
        }
    }

    /// Instructions that are another way to write one or two others.
    fn short_form(&self, s: &Statement) -> Result<Vec<Instruction>, String> {
        let args: Vec<&str> = s.args.iter().map(String::as_str).collect();
        let here = s.address;
        let one = |i| Ok(vec![i]);
        let near = |to: &str| self.way(to, here, 13);
        let far = |to: &str| self.way(to, here, 21);
        match (s.name.as_str(), &args[..]) {
            ("nop", []) => one(plain(Op::Addi, 0, 0, 0, 0)),
            ("li", [d, n]) => {
                let (d, n) = (reg(d)?, word(self.value(n, here)?)?);
                if (-2048..2048).contains(&n) {
                    return one(plain(Op::Addi, d, 0, 0, n));
                }
                let mut out = vec![plain(Op::Lui, d, 0, 0, upper(n as u32) as i32)];
                if lower(n as u32) != 0 {
                    out.push(plain(Op::Addi, d, d, 0, lower(n as u32)));
                }
                Ok(out)
            }
            ("la" | "lla" | "lga", [d, to]) => {
                let d = reg(d)?;
                let far = (self.value(to, here)? as u32).wrapping_sub(here);
                let first = plain(Op::Auipc, d, 0, 0, upper(far) as i32);
                Ok(vec![first, plain(Op::Addi, d, d, 0, lower(far))])
            }
            ("mv", [d, a]) => one(plain(Op::Addi, reg(d)?, reg(a)?, 0, 0)),
            ("not", [d, a]) => one(plain(Op::Xori, reg(d)?, reg(a)?, 0, -1)),
            ("neg", [d, a]) => one(plain(Op::Sub, reg(d)?, 0, reg(a)?, 0)),
            ("seqz", [d, a]) => one(plain(Op::Sltiu, reg(d)?, reg(a)?, 0, 1)),
            ("snez", [d, a]) => one(plain(Op::Sltu, reg(d)?, 0, reg(a)?, 0)),
            ("sltz", [d, a]) => one(plain(Op::Slt, reg(d)?, reg(a)?, 0, 0)),
            ("sgtz", [d, a]) => one(plain(Op::Slt, reg(d)?, 0, reg(a)?, 0)),
            ("zext.b", [d, a]) => one(plain(Op::Andi, reg(d)?, reg(a)?, 0, 255)),
            ("sgt", [d, a, b]) => one(plain(Op::Slt, reg(d)?, reg(b)?, reg(a)?, 0)),
            ("sgtu", [d, a, b]) => one(plain(Op::Sltu, reg(d)?, reg(b)?, reg(a)?, 0)),
            ("beqz", [a, to]) => one(plain(Op::Beq, 0, reg(a)?, 0, near(to)?)),
            ("bnez", [a, to]) => one(plain(Op::Bne, 0, reg(a)?, 0, near(to)?)),
            ("blez", [a, to]) => one(plain(Op::Bge, 0, 0, reg(a)?, near(to)?)),
            ("bgez", [a, to]) => one(plain(Op::Bge, 0, reg(a)?, 0, near(to)?)),
            ("bltz", [a, to]) => one(plain(Op::Blt, 0, reg(a)?, 0, near(to)?)),
            ("bgtz", [a, to]) => one(plain(Op::Blt, 0, 0, reg(a)?, near(to)?)),
            ("bgt", [a, b, to]) => one(plain(Op::Blt, 0, reg(b)?, reg(a)?, near(to)?)),
            ("ble", [a, b, to]) => one(plain(Op::Bge, 0, reg(b)?, reg(a)?, near(to)?)),
            ("bgtu", [a, b, to]) => one(plain(Op::Bltu, 0, reg(b)?, reg(a)?, near(to)?)),
            ("bleu", [a, b, to]) => one(plain(Op::Bgeu, 0, reg(b)?, reg(a)?, near(to)?)),
            ("j" | "tail", [to]) => one(plain(Op::Jal, 0, 0, 0, far(to)?)),
            ("call", [to]) => one(plain(Op::Jal, 1, 0, 0, far(to)?)),
            ("jr", [a]) => one(plain(Op::Jalr, 0, reg(a)?, 0, 0)),
            ("ret", []) => one(plain(Op::Jalr, 0, 1, 0, 0)),
            ("scall", []) => one(plain(Op::Ecall, 0, 0, 0, 0)),
            ("sbreak", []) => one(plain(Op::Ebreak, 0, 0, 0, 0)),
            _ => Err(unknown(&s.name)),
        }
    }
}

/// What to say about a name that isn't an instruction, or a short form without
/// what it needs.
fn unknown(name: &str) -> String {
    if let Some((_, example)) = SHORT.iter().find(|(n, _)| *n == name) {
        return format!("Write it like this: {example}");
    }
    if ["mul", "div", "rem"].iter().any(|m| name.starts_with(m)) {
        return format!(
            "{name} isn't part of RV32I, which has no instruction to multiply or divide. Add and \
             shift instead."
        );
    }
    if matches!(name, "subi") {
        return "There is no subi. Use addi with a negative number.".into();
    }
    if matches!(name, "ld" | "sd" | "lwu" | "addw" | "addiw") {
        return format!("{name} is for processors with 64 bits. This one has 32.");
    }
    let all = Op::ALL.iter().map(|o| o.name());
    let all = all.chain(SHORT.iter().map(|(n, _)| *n));
    let near = all.map(|n| (distance(n, name), n)).min();
    match near.filter(|(d, _)| *d == 1 && name.len() > 1) {
        Some((_, n)) => format!("There is no instruction {name}. Did you mean {n}?"),
        None => format!("There is no instruction {name}."),
    }
}
