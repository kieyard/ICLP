// SPDX-License-Identifier: GPL-2.0-or-later
//! Reading and writing ICLP designs.
//!
//! These formats are supported:
//!
//! | Format | Extension | Read | Write | Module |
//! |---|---|---|---|---|
//! | Native ICLP layout (RON text) | `.iclp` | yes | yes | [`native`] |
//! | GDSII stream, the industry's exchange format | `.gds` | yes | yes | [`gds`] |
//! | OASIS, the compact successor to GDSII | `.oas` | yes | yes | [`oasis`] |
//! | CIF, a simple text format from 1980 | `.cif` | yes | yes | [`cif`] |
//! | Files saved by the original Python ICLP | `.txt` | yes | no | [`legacy`] |
//! | Pictures | `.svg`, `.png` | no | yes | [`picture`] |
//!
//! Every reader returns a [`Loaded`] value: the [`Library`] plus a list of
//! plain-English warnings about anything that was skipped or changed. A
//! reader never drops geometry silently.
//!
//! ```
//! use iclp_db::{Document, Library, Shape};
//! use iclp_geom::Rect;
//!
//! let mut doc = Document::new(Library::new("demo", 1000).with_technology("iclp-edu"));
//! let poly = doc.layer("poly");
//! let mut ed = doc.edit("Draw gate");
//! let gate = ed.create_cell("gate").unwrap();
//! ed.add_shape(gate, poly, Shape::Rect(Rect::new(0, 0, 200, 1000))).unwrap();
//! ed.commit();
//!
//! let text = iclp_io::native::to_string(doc.library());
//! let loaded = iclp_io::native::from_str(&text).unwrap();
//! assert_eq!(loaded.library.technology(), Some("iclp-edu"));
//! assert!(loaded.warnings.is_empty());
//! ```

mod build;
pub mod cif;
mod files;
pub mod gds;
pub mod legacy;
pub mod native;
pub mod oasis;
pub mod picture;

pub use files::{open, save, technology};

use iclp_db::{CellId, Library};
use std::collections::HashSet;
use std::path::Path;

/// A design read from a file.
#[derive(Debug, Clone)]
pub struct Loaded {
    /// The design.
    pub library: Library,
    /// Things the reader skipped or changed, in plain English. Empty when the
    /// file was read exactly.
    pub warnings: Vec<String>,
}

/// Why a file could not be read or written.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// The operating system refused to read or write the file.
    #[error("could not access the file: {0}")]
    Io(#[from] std::io::Error),
    /// A native `.iclp` file could not be understood.
    #[error("not a valid .iclp file: {0}")]
    Native(String),
    /// A GDSII file is damaged or uses something ICLP does not support.
    #[error("GDSII problem at byte {offset}: {message}")]
    Gds {
        /// Byte offset of the record that caused the problem.
        offset: u64,
        /// What went wrong.
        message: String,
    },
    /// The design cannot be expressed in GDSII.
    #[error("cannot export to GDSII: {0}")]
    GdsExport(String),
    /// An OASIS file is damaged or uses something ICLP does not support.
    #[error("OASIS problem at byte {offset}: {message}")]
    Oasis {
        /// Byte offset of the record that caused the problem, or of the
        /// compressed block that it is in.
        offset: u64,
        /// What went wrong.
        message: String,
    },
    /// The design cannot be expressed in OASIS.
    #[error("cannot export to OASIS: {0}")]
    OasisExport(String),
    /// A CIF file is damaged or uses something ICLP does not support.
    #[error("CIF problem on line {line}: {message}")]
    Cif {
        /// 1-based line number.
        line: usize,
        /// What went wrong.
        message: String,
    },
    /// The design cannot be expressed in CIF.
    #[error("cannot export to CIF: {0}")]
    CifExport(String),
    /// A legacy Python ICLP file could not be understood.
    #[error("legacy ICLP file, line {line}: {message}")]
    Legacy {
        /// 1-based line number.
        line: usize,
        /// What went wrong.
        message: String,
    },
    /// The file is readable but describes an impossible design, such as two
    /// cells with the same name or a cell that contains itself.
    #[error("invalid design: {0}")]
    Design(String),
    /// The file's extension does not name a format ICLP knows.
    #[error("unknown file type {0:?}; expected .iclp, .gds, .oas, .cif or .txt")]
    UnknownFormat(String),
}

/// A file format, chosen from a file's extension.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    /// Native `.iclp`.
    Native,
    /// GDSII `.gds` / `.gdsii` / `.gds2`.
    Gds,
    /// OASIS `.oas` / `.oasis`.
    Oasis,
    /// CIF `.cif`.
    Cif,
    /// Legacy Python ICLP `.txt` (read only).
    Legacy,
}

impl Format {
    /// Picks the format from a path's extension (case-insensitive).
    pub fn from_path(path: &Path) -> Result<Format, Error> {
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        match ext.as_str() {
            "iclp" => Ok(Format::Native),
            "gds" | "gdsii" | "gds2" => Ok(Format::Gds),
            "oas" | "oasis" => Ok(Format::Oasis),
            "cif" => Ok(Format::Cif),
            "txt" => Ok(Format::Legacy),
            _ => Err(Error::UnknownFormat(path.display().to_string())),
        }
    }
}

/// Cells in an order where every cell comes after the cells it places.
pub(crate) fn bottom_up(lib: &Library) -> Vec<CellId> {
    fn visit(lib: &Library, id: CellId, seen: &mut HashSet<CellId>, out: &mut Vec<CellId>) {
        if !seen.insert(id) {
            return;
        }
        if let Some(cell) = lib.cell(id) {
            for (_, inst) in cell.instances() {
                visit(lib, inst.cell, seen, out);
            }
        }
        out.push(id);
    }
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for (id, _) in lib.cells() {
        visit(lib, id, &mut seen, &mut out);
    }
    out
}

/// Writes a file under another name and then renames it, so that a failure
/// part way doesn't spoil the old one.
pub fn replace_file(path: &Path, bytes: &[u8]) -> Result<(), Error> {
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(&tmp, path)?;
    Ok(())
}
