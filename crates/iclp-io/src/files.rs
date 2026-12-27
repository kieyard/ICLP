// SPDX-License-Identifier: GPL-2.0-or-later
//! Opening and saving a design by the name of its file, along with the
//! technology that it was made for.

use crate::picture::{Picture, PictureFormat};
use crate::{Error, Format, Loaded, cif, gds, legacy, native, oasis};
use iclp_db::{CellId, Library};
use iclp_tech::Technology;
use iclp_tech::own::{find_file, find_source};
use std::path::Path;

/// Finds a technology: one that comes with ICLP, by its name, or else a file.
pub fn technology(spec: &str) -> Result<Technology, String> {
    if let Some(t) = iclp_tech::bundled(spec) {
        return Ok(t);
    }
    let text = std::fs::read_to_string(spec).map_err(|e| {
        format!(
            "{spec:?} is neither a bundled technology ({}) nor a readable file: {e}",
            iclp_tech::BUNDLED.join(", ")
        )
    })?;
    // `extends` can name a bundled technology or a file next to this one.
    let folder = Path::new(spec).parent().unwrap_or(Path::new(""));
    let source = |name: &str| {
        find_source(name, &[folder]).or_else(|| std::fs::read_to_string(folder.join(name)).ok())
    };
    Technology::from_toml_with(&text, &source).map_err(|e| format!("{spec}: {e}"))
}

/// Reads a design in any format, with its technology.
///
/// `tech` is a [`technology()`] to use. Without one, it is the technology that the
/// design names, which can be in a file beside it or, for GDSII and OASIS files, the one
/// whose layers fit best. If there is none, it is `iclp-edu`.
pub fn open(path: &Path, tech: Option<&str>) -> Result<(Loaded, Technology), String> {
    let fail = |e: Error| format!("{}: {e}", path.display());
    let chosen = || technology(tech.unwrap_or("iclp-edu"));
    match Format::from_path(path).map_err(fail)? {
        Format::Native => {
            let mut loaded = native::load(path).map_err(fail)?;
            let named = loaded.library.technology().map(str::to_owned);
            let t = match (tech, named) {
                (None, Some(named)) if iclp_tech::bundled(&named).is_some() => technology(&named)?,
                (None, Some(named)) => {
                    let folder = path.parent().unwrap_or(Path::new(""));
                    match find_file(&named, &[folder]) {
                        Some(file) => technology(&file.to_string_lossy())?,
                        None => {
                            loaded.warnings.push(format!(
                                "this design was made for the technology {named:?}, which isn't \
                                 beside it; using iclp-edu instead"
                            ));
                            chosen()?
                        }
                    }
                }
                _ => chosen()?,
            };
            Ok((loaded, t))
        }
        Format::Gds if tech.is_none() => gds::load_matching(path, &chosen()?).map_err(fail),
        Format::Gds => {
            let t = chosen()?;
            let map = gds::LayerMap::from_technology(&t);
            Ok((gds::load(path, &map).map_err(fail)?, t))
        }
        Format::Oasis if tech.is_none() => oasis::load_matching(path, &chosen()?).map_err(fail),
        Format::Oasis => {
            let t = chosen()?;
            let map = gds::LayerMap::from_technology(&t);
            Ok((oasis::load(path, &map).map_err(fail)?, t))
        }
        Format::Cif => {
            let t = chosen()?;
            let map = cif::LayerMap::from_technology(&t);
            Ok((cif::load(path, &map).map_err(fail)?, t))
        }
        Format::Legacy => {
            let t = chosen()?;
            Ok((legacy::load(path, &t).map_err(fail)?, t))
        }
    }
}

/// Writes a design in the format that the name of the file asks for. A picture
/// (`.svg` or `.png`) is of one cell, which it needs; the others have them all.
pub fn save(
    lib: &Library,
    cell: Option<CellId>,
    tech: &Technology,
    path: &Path,
) -> Result<(), String> {
    let fail = |e: Error| format!("{}: {e}", path.display());
    if PictureFormat::from_path(path).is_some() {
        let cell = cell.ok_or("a picture needs a cell")?;
        return Picture::new(lib, cell, tech, &|_| true, &|_| false)
            .ok_or("the cell is empty, so there is nothing to draw")?
            .save(path)
            .map_err(fail);
    }
    match Format::from_path(path).map_err(fail)? {
        Format::Native => native::save(lib, path),
        Format::Gds => gds::save(lib, &gds::LayerMap::from_technology(tech), path),
        Format::Oasis => oasis::save(lib, &gds::LayerMap::from_technology(tech), path),
        Format::Cif => cif::save(lib, &cif::LayerMap::from_technology(tech), path),
        Format::Legacy => {
            return Err("ICLP can read old .txt files but does not write them".into());
        }
    }
    .map_err(fail)
}
