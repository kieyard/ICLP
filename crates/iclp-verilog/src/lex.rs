// SPDX-License-Identifier: GPL-2.0-or-later
//! Splits Verilog into words, numbers and signs.

/// The widest number that is read, in bits.
const WIDEST: usize = 65_536;

/// A number: its bits from the lowest up, with `None` for x and z. If no width
/// is given, it takes on that of its surroundings.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Number {
    pub bits: Vec<Option<bool>>,
    pub sized: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Token {
    /// A word that can be a keyword.
    Word(String),
    /// A name in the form `\a+b `, which can't be one.
    Escaped(String),
    Number(Number),
    /// A number with a point, which only delays have.
    Real(f64),
    Text(String),
    Sign(&'static str),
    /// `(* name = value *)`
    Notes(Vec<(String, String)>),
}

/// The words of a file, each with its line.
#[derive(Debug, Default)]
pub(crate) struct Words {
    pub tokens: Vec<(usize, Token)>,
    /// How long a delay of 1 is, in seconds.
    pub unit: f64,
    /// Whether every wire has to be declared.
    pub strict: bool,
}

/// The longest first, so that `~^` isn't read as `~` and `^`.
const SIGNS: [&str; 46] = [
    "<<<", ">>>", "===", "!==", "&&", "||", "~&", "~|", "~^", "^~", "==", "!=", "<=", ">=", "<<",
    ">>", "**", "+:", "-:", "->", "(", ")", "[", "]", "{", "}", ",", ";", ":", ".", "#", "=", "~",
    "&", "|", "^", "!", "?", "+", "-", "*", "/", "%", "<", ">", "@",
];

fn is_name(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_' || c == '$'
}

/// The digits after `'b`, `'h` and so on, as bits.
fn digits(base: char, text: &str) -> Option<Vec<Option<bool>>> {
    let per = match base {
        'b' => 1,
        'o' => 3,
        'h' => 4,
        'd' => {
            let n: u128 = text.parse().ok()?;
            let used = (128 - n.leading_zeros() as usize).max(1);
            return Some((0..used).map(|i| Some(n >> i & 1 == 1)).collect());
        }
        _ => return None,
    };
    let mut out = Vec::new();
    for c in text.chars().rev() {
        match c {
            'x' | 'X' | 'z' | 'Z' | '?' => out.extend(std::iter::repeat_n(None, per)),
            c => {
                let n = c.to_digit(1 << per)?;
                out.extend((0..per).map(|i| Some(n >> i & 1 == 1)));
            }
        }
    }
    (!out.is_empty()).then_some(out)
}

/// `1ns`, in seconds.
fn seconds(text: &str) -> Option<f64> {
    let text = text.trim();
    let split = text.find(|c: char| !c.is_ascii_digit())?;
    let unit = match text[split..].trim() {
        "s" => 1.0,
        "ms" => 1e-3,
        "us" => 1e-6,
        "ns" => 1e-9,
        "ps" => 1e-12,
        "fs" => 1e-15,
        _ => return None,
    };
    let count: f64 = text[..split].parse().ok()?;
    (count > 0.0).then_some(count * unit)
}

struct Lexer<'a> {
    rest: &'a str,
    line: usize,
}

impl<'a> Lexer<'a> {
    fn fail<T>(&self, why: impl std::fmt::Display) -> Result<T, String> {
        Err(format!("line {}: {why}", self.line))
    }

    /// Goes on by so many bytes, which have been looked at.
    fn skip(&mut self, count: usize) -> &'a str {
        let (now, rest) = self.rest.split_at(count);
        self.line += now.matches('\n').count();
        self.rest = rest;
        now
    }

    fn take(&mut self, wanted: impl Fn(char) -> bool) -> &'a str {
        let end = self.rest.find(|c| !wanted(c));
        self.skip(end.unwrap_or(self.rest.len()))
    }

    /// Up to and with `end`.
    fn until(&mut self, end: &str, what: &str) -> Result<&'a str, String> {
        match self.rest.find(end) {
            Some(at) => {
                let found = self.skip(at);
                self.skip(end.len());
                Ok(found)
            }
            None => self.fail(format!("this {what} has no end")),
        }
    }

    fn space(&mut self) -> Result<(), String> {
        loop {
            self.take(char::is_whitespace);
            if self.rest.starts_with("//") {
                self.take(|c| c != '\n');
            } else if self.rest.starts_with("/*") {
                self.skip(2);
                self.until("*/", "comment")?;
            } else {
                return Ok(());
            }
        }
    }

    /// A line for the tool that reads the file, such as `` `timescale 1ns/1ps ``.
    fn directive(&mut self, out: &mut Words) -> Result<(), String> {
        self.skip(1);
        let name = self.take(is_name);
        let line = self.take(|c| c != '\n');
        let line = line.split("//").next().unwrap_or("");
        match name {
            "timescale" => match line.split('/').next().and_then(seconds) {
                Some(unit) => out.unit = unit,
                None => return self.fail("a time scale looks like `timescale 1ns/1ps"),
            },
            "default_nettype" => out.strict = line.trim() == "none",
            "celldefine" | "endcelldefine" | "resetall" | "line" | "pragma" => {}
            "include" => return self.fail("other files aren't read, so put it all in one"),
            _ => return self.fail(format!("`{name} can't be read")),
        }
        Ok(())
    }

    fn number(&mut self) -> Result<Token, String> {
        let first = self
            .take(|c| c.is_ascii_digit() || c == '_')
            .replace('_', "");
        let point = self.rest.strip_prefix('.');
        if point.is_some_and(|r| r.starts_with(|c: char| c.is_ascii_digit())) && !first.is_empty() {
            self.skip(1);
            let after = self.take(|c| c.is_ascii_digit());
            let number = format!("{first}.{after}").parse();
            return number.map(Token::Real).or_else(|e| self.fail(e));
        }
        let spaces = self.rest.trim_start_matches([' ', '\t']);
        let Some(based) = spaces.strip_prefix('\'') else {
            let Some(bits) = digits('d', &first) else {
                return self.fail(format!("{first} is too large"));
            };
            return Ok(Token::Number(Number { bits, sized: false }));
        };
        self.skip(self.rest.len() - based.len());
        self.take(|c| c == 's' || c == 'S');
        let base = self.rest.chars().next().unwrap_or(' ');
        if !base.is_ascii_alphabetic() {
            return self.fail("a number looks like 8'hFF or 4'b0101");
        }
        self.skip(1);
        self.take(|c| c == ' ' || c == '\t');
        let text = self.take(|c| c.is_ascii_alphanumeric() || c == '_' || c == '?');
        let bits = digits(base.to_ascii_lowercase(), &text.replace('_', ""));
        let Some(mut bits) = bits else {
            return self.fail(format!("'{base}{text} isn't a number"));
        };
        let sized = !first.is_empty();
        if sized {
            let width = first.parse().unwrap_or(0);
            if !(1..=WIDEST).contains(&width) {
                return self.fail(format!("a number can't have {first} bits"));
            }
            // An x or a z at the front goes on.
            let fill = match bits.last() {
                Some(None) => None,
                _ => Some(false),
            };
            bits.resize(width, fill);
        }
        Ok(Token::Number(Number { bits, sized }))
    }

    /// `name = value, name` up to the end of the notes.
    fn notes(&mut self) -> Result<Token, String> {
        let text = self.until("*)", "note")?;
        let pairs = text.split(',').map(|p| {
            let (name, value) = p.split_once('=').unwrap_or((p, "1"));
            let value = value.trim().trim_matches('"');
            (name.trim().to_owned(), value.to_owned())
        });
        Ok(Token::Notes(pairs.collect()))
    }

    fn token(&mut self) -> Result<Token, String> {
        let c = self.rest.chars().next().unwrap_or(' ');
        if c.is_ascii_digit() || c == '\'' {
            return self.number();
        }
        if is_name(c) {
            return Ok(Token::Word(self.take(is_name).to_owned()));
        }
        if c == '\\' {
            self.skip(1);
            let name = self.take(|c| !c.is_whitespace());
            return match name.is_empty() {
                true => self.fail("there is a \\ without a name"),
                false => Ok(Token::Escaped(name.to_owned())),
            };
        }
        if c == '"' {
            self.skip(1);
            return Ok(Token::Text(self.until("\"", "text")?.to_owned()));
        }
        if self.rest.starts_with("(*") && !self.rest[2..].trim_start().starts_with(')') {
            self.skip(2);
            return self.notes();
        }
        match SIGNS.iter().find(|s| self.rest.starts_with(**s)) {
            Some(sign) => {
                self.skip(sign.len());
                Ok(Token::Sign(sign))
            }
            None => self.fail(format!("{c:?} doesn't belong here")),
        }
    }
}

pub(crate) fn words(text: &str) -> Result<Words, String> {
    let mut lexer = Lexer {
        rest: text,
        line: 1,
    };
    let mut out = Words {
        unit: 1e-9,
        ..Words::default()
    };
    loop {
        lexer.space()?;
        if lexer.rest.is_empty() {
            return Ok(out);
        }
        if lexer.rest.starts_with('`') {
            lexer.directive(&mut out)?;
            continue;
        }
        let line = lexer.line;
        let token = lexer.token()?;
        out.tokens.push((line, token));
    }
}
