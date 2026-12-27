// SPDX-License-Identifier: GPL-2.0-or-later
//! The small part of Markdown that lesson texts use: paragraphs, `##`
//! headings, `-` and `1.` lists, `>` notes, code between lines of three
//! backticks, and **bold**, *italic* and `code` inside the others.

/// A block of text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Block {
    /// Ordinary text.
    Paragraph(Vec<Span>),
    /// A heading inside a step.
    Heading(Vec<Span>),
    /// A list item with its marker: "•" or "1.".
    Item(String, Vec<Span>),
    /// An aside, shown set apart, such as "The full story".
    Note(Vec<Span>),
    /// Lines of a program, just as they are.
    Code(String),
}

/// A run of text in one style.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Span {
    /// The text.
    pub text: String,
    /// How it looks.
    pub style: Style,
}

/// How a [`Span`] looks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Style {
    /// Plain.
    Plain,
    /// `**bold**`
    Bold,
    /// `*italic*`
    Italic,
    /// `` `code` ``, used for layer and rule names.
    Code,
}

/// Splits a text into blocks. Lines that follow each other belong together;
/// a blank line starts a new paragraph.
pub fn parse(text: &str) -> Vec<Block> {
    #[derive(Clone, PartialEq)]
    enum Kind {
        Paragraph,
        Heading,
        Item(String),
        Note,
        Code,
    }
    let mut raw: Vec<(Kind, String)> = Vec::new();
    let mut open = false;
    let mut code = false;
    for line in text.lines() {
        if line.trim() == "```" {
            code = !code;
            open = false;
            if code {
                raw.push((Kind::Code, String::new()));
            }
            continue;
        }
        if let (true, Some((_, lines))) = (code, raw.last_mut()) {
            if !lines.is_empty() {
                lines.push('\n');
            }
            lines.push_str(line.trim_end());
            continue;
        }
        let line = line.trim();
        if line.is_empty() {
            open = false;
            continue;
        }
        let number = line
            .split_once(". ")
            .filter(|(n, _)| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
        let (kind, rest) = if let Some(rest) = line.strip_prefix("## ") {
            (Some(Kind::Heading), rest)
        } else if let Some(rest) = line.strip_prefix("- ") {
            (Some(Kind::Item("•".into())), rest)
        } else if let Some((n, rest)) = number {
            (Some(Kind::Item(format!("{n}."))), rest)
        } else if let Some(rest) = line.strip_prefix('>') {
            let continues = open && raw.last().is_some_and(|(k, _)| *k == Kind::Note);
            ((!continues).then_some(Kind::Note), rest.trim_start())
        } else {
            ((!open).then_some(Kind::Paragraph), line)
        };
        match (kind, raw.last_mut()) {
            (None, Some((_, last))) => {
                last.push(' ');
                last.push_str(rest);
            }
            (kind, _) => {
                open = kind != Some(Kind::Heading);
                raw.push((kind.unwrap_or(Kind::Paragraph), rest.to_owned()));
            }
        }
    }
    raw.into_iter()
        .map(|(kind, text)| match kind {
            Kind::Paragraph => Block::Paragraph(spans(&text)),
            Kind::Heading => Block::Heading(spans(&text)),
            Kind::Item(marker) => Block::Item(marker, spans(&text)),
            Kind::Note => Block::Note(spans(&text)),
            Kind::Code => Block::Code(text),
        })
        .collect()
}

/// Splits a line into styled runs. A marker with no partner is plain text.
fn spans(text: &str) -> Vec<Span> {
    let mut out: Vec<Span> = Vec::new();
    let mut plain = String::new();
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        let found = [
            ("**", Style::Bold),
            ("*", Style::Italic),
            ("`", Style::Code),
        ]
        .into_iter()
        .find_map(|(mark, style)| {
            let inside = rest.strip_prefix(mark)?;
            let end = inside.find(mark)?;
            let word = &inside[..end];
            // "2 * 3 * 4" is not italic.
            (!word.is_empty() && !word.starts_with(' ') && !word.ends_with(' '))
                .then(|| (word, style, &inside[end + mark.len()..]))
        });
        match found {
            Some((word, style, after)) => {
                if !plain.is_empty() {
                    out.push(Span {
                        text: std::mem::take(&mut plain),
                        style: Style::Plain,
                    });
                }
                out.push(Span {
                    text: word.to_owned(),
                    style,
                });
                rest = after;
            }
            None => {
                plain.push(c);
                rest = &rest[c.len_utf8()..];
            }
        }
    }
    if !plain.is_empty() {
        out.push(Span {
            text: plain,
            style: Style::Plain,
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn show(b: &Block) -> String {
        let join = |s: &[Span]| {
            s.iter()
                .map(|s| match s.style {
                    Style::Plain => s.text.clone(),
                    Style::Bold => format!("<b>{}</b>", s.text),
                    Style::Italic => format!("<i>{}</i>", s.text),
                    Style::Code => format!("<c>{}</c>", s.text),
                })
                .collect::<String>()
        };
        match b {
            Block::Paragraph(s) => format!("p {}", join(s)),
            Block::Heading(s) => format!("h {}", join(s)),
            Block::Item(m, s) => format!("{m} {}", join(s)),
            Block::Note(s) => format!("n {}", join(s)),
            Block::Code(s) => format!("c {s}"),
        }
    }

    #[test]
    fn code_stays_as_it_is() {
        let text = "In C:\n```\nint a = 2 * 3;\n    a *= b;\n```\nThat's it.";
        let got: Vec<String> = parse(text).iter().map(show).collect();
        assert_eq!(
            got,
            ["p In C:", "c int a = 2 * 3;\n    a *= b;", "p That's it."]
        );
    }

    #[test]
    fn blocks_and_styles() {
        let text = "One **bold** line\nand `poly.width`, 2 * 3 * 4.\n\n## Do this\nDraw *it*.\n\
                    - a\n  more a\n- b\n1. first\n\n> The full\n> story\n\nEnd ** here";
        let got: Vec<String> = parse(text).iter().map(show).collect();
        assert_eq!(
            got,
            [
                "p One <b>bold</b> line and <c>poly.width</c>, 2 * 3 * 4.",
                "h Do this",
                "p Draw <i>it</i>.",
                "• a more a",
                "• b",
                "1. first",
                "n The full story",
                "p End ** here",
            ]
        );
    }
}
