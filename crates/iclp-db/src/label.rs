// SPDX-License-Identifier: GPL-2.0-or-later
use crate::LayerId;
use iclp_geom::Point;

/// A name written on the layout. It names the wire under it: whatever is
/// drawn on [`layer`](Self::layer) at [`at`](Self::at).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Label {
    /// The layer of the wire it names.
    pub layer: LayerId,
    /// The name, e.g. `"VDD"`.
    pub text: String,
    /// Where it is.
    pub at: Point,
    /// Whether the wire is a pin: somewhere the outside world connects to the
    /// cell. Labels that aren't pins only name wires inside it.
    pub pin: bool,
}

impl Label {
    /// The most characters a label can have.
    pub const LONGEST: usize = 100;

    fn allowed(c: char) -> bool {
        !c.is_whitespace() && !c.is_control() && !matches!(c, ';' | '(' | ')' | ',' | '"' | '\'')
    }

    /// Whether `text` can be a label. Names have no spaces, and none of the
    /// punctuation that netlists and layout formats give a meaning to.
    /// Brackets for numbered wires, as in `A[0]` and `A<0>`, are fine.
    pub fn is_valid(text: &str) -> bool {
        !text.is_empty() && text.chars().count() <= Self::LONGEST && text.chars().all(Self::allowed)
    }

    /// The nearest valid label to `text`, with an underscore in place of
    /// anything not allowed. `None` if there is nothing left of it.
    pub fn clean(text: &str) -> Option<String> {
        let clean: String = text
            .trim()
            .chars()
            .take(Self::LONGEST)
            .map(|c| if Self::allowed(c) { c } else { '_' })
            .collect();
        (!clean.is_empty()).then_some(clean)
    }
}
