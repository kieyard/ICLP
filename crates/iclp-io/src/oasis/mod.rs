// SPDX-License-Identifier: GPL-2.0-or-later
//! OASIS, the compact successor to GDSII (SEMI standard P39).
//!
//! It holds the same things as a GDSII file, and also knows layers by number, so
//! it uses the same [`LayerMap`]. Files are much smaller: numbers only take the
//! bytes they need, a shape leaves out what is the same as in the last one,
//! copies are stored once, and the rest can be compressed.
//!
//! ICLP writes rectangles, polygons, wires, placed cells, arrays and labels,
//! compresses every cell, and ends with a checksum. All records are understood
//! when reading. As with GDSII, all labels are read as pins, and circles, scaled
//! cells, other than quarter turns and wires with unusual ends are refused,
//! because ICLP can't represent them exactly.

mod code;
mod read;
mod write;

pub use read::read;
pub use write::write;

use crate::gds::{LayerMap, best_match};
use crate::{Error, Loaded};
use iclp_db::Library;
use iclp_tech::Technology;
use std::path::Path;

/// Writes a library to an OASIS file.
pub fn save(lib: &Library, map: &LayerMap, path: &Path) -> Result<(), Error> {
    crate::replace_file(path, &write(lib, map)?)
}

/// Reads an OASIS file.
pub fn load(path: &Path, map: &LayerMap) -> Result<Loaded, Error> {
    read(&std::fs::read(path)?, map)
}

/// Reads an OASIS file with the technology that fits its layer numbers best, in
/// the same way as [`gds::load_matching`](crate::gds::load_matching).
pub fn load_matching(path: &Path, first: &Technology) -> Result<(Loaded, Technology), Error> {
    let bytes = std::fs::read(path)?;
    best_match(first, &|map| read(&bytes, map))
}
