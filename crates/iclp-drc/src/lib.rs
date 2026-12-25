// SPDX-License-Identifier: GPL-2.0-or-later
//! Design rule checking (DRC) for ICLP.
//!
//! [`check`] measures a cell against every rule of a technology and returns
//! the places that break one, with the distance found, the distance needed and
//! where to look. The explanation of each rule (its summary, the reason it
//! exists and how to fix it) lives in the technology file; use
//! [`Violation::rule`] to find it.
//!
//! ```
//! use iclp_db::{Document, Library, Shape};
//! use iclp_geom::Rect;
//!
//! let tech = iclp_tech::bundled("iclp-edu").unwrap();
//! let mut doc = Document::new(Library::new("demo", 1000));
//! let poly = doc.layer("poly");
//! let mut edit = doc.edit("draw");
//! let cell = edit.create_cell("top").unwrap();
//! // 1λ (100 DBU) wide: too narrow, because poly must be at least 2λ.
//! edit.add_shape(cell, poly, Shape::Rect(Rect::new(0, 0, 100, 1000))).unwrap();
//! edit.commit();
//!
//! let report = iclp_drc::check(doc.library(), cell, &tech).unwrap();
//! assert_eq!(report.violations.len(), 1);
//! assert_eq!(tech.rules[report.violations[0].rule].id, "poly.width");
//! ```
//!
//! What "too close" means:
//! - Shapes on one layer that overlap or share an edge are one shape, so it
//!   doesn't matter how a wire was put together.
//! - Distances are straight-line, also between corners.
//! - Notches in a single shape must meet the spacing rule too.
//!
//! The hierarchy is flattened first, so mistakes between neighbouring cells
//! are found. The layout is then cut into tiles that are checked at the same
//! time, on every processor core. Shapes with diagonal edges aren't supported yet: rules on their
//! layers are skipped and listed in [`Report::unchecked`].

mod check;
mod describe;
mod examples;
mod gaps;
mod tiles;
pub mod what_happens;

pub use check::{Measured, Memory, Report, Violation, check, check_again};
pub use describe::{describe, describe_length};
pub use examples::{try_rule, wrong_examples};
pub use what_happens::{has_picture, what_happens};

/// Why a check could not run.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum DrcError {
    /// The design and the technology use different database units, so their
    /// lengths can't be compared.
    #[error(
        "the design uses {design} database units per µm but the technology uses {technology}; \
         they must match to check the rules"
    )]
    UnitsDiffer {
        /// Units per µm in the design.
        design: u32,
        /// Units per µm in the technology.
        technology: u32,
    },
}
