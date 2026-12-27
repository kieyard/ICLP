// SPDX-License-Identifier: GPL-2.0-or-later
//! Opening, saving and exporting designs, and writing screenshots.

use iclp_db::Library;
use iclp_io::{Format, Loaded, cif, gds, legacy, native, oasis};
use iclp_tech::Technology;
use std::path::{Path, PathBuf};

/// A design read from disk.
pub struct Opened {
    pub loaded: Loaded,
    /// Where Save should write: the file itself for `.iclp`, nothing for an
    /// import (Save asks for a new `.iclp` name rather than overwriting the
    /// GDSII or legacy file).
    pub save_path: Option<PathBuf>,
}

/// Reads any design ICLP understands, choosing the reader by extension.
/// CIF and legacy files are read with `tech`'s layer table, and GDSII and OASIS with
/// that of the technology that fits best.
pub fn open(path: &Path, tech: &Technology) -> Result<Opened, iclp_io::Error> {
    match Format::from_path(path)? {
        Format::Native => Ok(Opened {
            loaded: native::load(path)?,
            save_path: Some(path.to_path_buf()),
        }),
        Format::Gds => {
            // GDSII does not record a technology.
            Ok(Opened {
                loaded: gds::load_matching(path, tech)?.0,
                save_path: None,
            })
        }
        Format::Oasis => Ok(Opened {
            loaded: oasis::load_matching(path, tech)?.0,
            save_path: None,
        }),
        Format::Cif => Ok(Opened {
            loaded: cif::load(path, &cif::LayerMap::from_technology(tech))?,
            save_path: None,
        }),
        Format::Legacy => Ok(Opened {
            loaded: legacy::load(path, tech)?,
            save_path: None,
        }),
    }
}

/// Adds `extension` if the path has none, so typing "inverter" in a save
/// dialog writes `inverter.iclp`.
pub fn with_extension(path: PathBuf, extension: &str) -> PathBuf {
    if path.extension().is_some() {
        path
    } else {
        path.with_extension(extension)
    }
}

/// Saves in the native format.
pub fn save(lib: &Library, path: &Path) -> Result<(), iclp_io::Error> {
    native::save(lib, path)
}

/// Writes a file for other programs, choosing the format by extension: GDSII,
/// OASIS or CIF, with `tech`'s names for the layers.
pub fn export(lib: &Library, tech: &Technology, path: &Path) -> Result<(), iclp_io::Error> {
    match Format::from_path(path)? {
        Format::Gds => gds::save(lib, &gds::LayerMap::from_technology(tech), path),
        Format::Oasis => oasis::save(lib, &gds::LayerMap::from_technology(tech), path),
        Format::Cif => cif::save(lib, &cif::LayerMap::from_technology(tech), path),
        Format::Native => native::save(lib, path),
        Format::Legacy => Err(iclp_io::Error::UnknownFormat(path.display().to_string())),
    }
}

/// Writes an RGBA image (rows top to bottom) as a PNG.
pub fn write_png(path: &Path, size: [usize; 2], rgba: &[u8]) -> Result<(), String> {
    let png = iclp_io::picture::png(size, rgba).map_err(|e| e.to_string())?;
    std::fs::write(path, png).map_err(|e| format!("{}: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(name: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../iclp-io/tests/fixtures/legacy")
            .join(name)
    }

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("iclp-app-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir.join(name)
    }

    #[test]
    fn opens_every_format_and_only_native_files_are_saved_in_place() {
        let tech = iclp_tech::bundled("iclp-edu").unwrap();
        let legacy = open(&fixture("NOT_GATE.txt"), &tech).unwrap();
        assert!(legacy.save_path.is_none());
        let lib = legacy.loaded.library;

        let native_path = scratch("not_gate.iclp");
        save(&lib, &native_path).unwrap();
        let native = open(&native_path, &tech).unwrap();
        assert_eq!(native.save_path.as_deref(), Some(native_path.as_path()));
        assert_eq!(
            native::to_string(&native.loaded.library),
            native::to_string(&lib)
        );

        let gds_path = scratch("not_gate.gds");
        export(&lib, &tech, &gds_path).unwrap();
        let gds = open(&gds_path, &tech).unwrap();
        assert!(gds.save_path.is_none());
        assert_eq!(gds.loaded.library.technology(), Some("iclp-edu"));
        let top = gds.loaded.library.top_cells()[0];
        assert_eq!(
            gds.loaded.library.flat_shape_count(top),
            lib.flat_shape_count(lib.top_cells()[0])
        );

        let oas_path = scratch("not_gate.oas");
        export(&lib, &tech, &oas_path).unwrap();
        let oas = open(&oas_path, &tech).unwrap();
        assert!(oas.save_path.is_none());
        assert_eq!(oas.loaded.library.technology(), Some("iclp-edu"));

        let cif_path = scratch("not_gate.cif");
        export(&lib, &tech, &cif_path).unwrap();
        let cif = open(&cif_path, &tech).unwrap();
        assert!(cif.save_path.is_none());
        assert_eq!(cif.loaded.library.technology(), Some("iclp-edu"));

        assert!(open(Path::new("picture.jpeg"), &tech).is_err());
    }

    #[test]
    fn a_gdsii_file_opens_in_the_technology_it_was_drawn_for() {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
        for (name, other) in [
            ("inverter", "sky130"),
            ("sky130_inverter", "iclp-edu"),
            ("gf180mcu_inverter", "sky130"),
        ] {
            let lib = native::load(&folder.join(format!("{name}.iclp"))).unwrap();
            let lib = lib.library;
            let tech = crate::techs::Techs::default().for_design(&lib, None).tech;
            assert_ne!(tech.name, other);
            let path = scratch(&format!("{name}.gds"));
            export(&lib, &tech, &path).unwrap();
            let opened = open(&path, &iclp_tech::bundled(other).unwrap()).unwrap();
            assert_eq!(opened.loaded.library.technology(), Some(tech.name.as_str()));
        }
    }

    #[test]
    fn save_dialog_names_get_an_extension() {
        assert_eq!(
            with_extension("inverter".into(), "iclp"),
            PathBuf::from("inverter.iclp")
        );
        assert_eq!(
            with_extension("chip.gds".into(), "iclp"),
            PathBuf::from("chip.gds")
        );
    }
}
