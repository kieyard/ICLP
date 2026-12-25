// SPDX-License-Identifier: GPL-2.0-or-later
//! Finds the technology of a design: one that comes with ICLP, or one that
//! someone made. Those are `.toml` files in a folder of their own, or beside
//! the design, so that the two can be shared together.

use crate::academy;
use iclp_db::Library;
use iclp_tech::Technology;
use iclp_tech::own::{OwnTech, find_file, find_source, is_file_name};
use std::path::{Path, PathBuf};

/// Where to look.
#[derive(Debug, Clone, Default)]
pub struct Techs {
    /// Where new ones are kept. `None` means that none can be made.
    pub folder: Option<PathBuf>,
}

/// The technology for a design.
pub struct Found {
    pub tech: Technology,
    /// Its file, if it doesn't come with ICLP.
    pub file: Option<PathBuf>,
    /// Why it isn't the one that the design names.
    pub warning: Option<String>,
}

/// The folder for technologies, next to the learner's progress.
pub fn folder() -> Option<PathBuf> {
    academy::data_folder().map(|f| f.join("my-technologies"))
}

/// Reads the technology in a file. The ones that it builds on can be beside it.
pub fn read(text: &str, file: &Path) -> Result<Technology, String> {
    let beside = file.parent().unwrap_or(Path::new(""));
    let source = |name: &str| find_source(name, &[beside]);
    let mut tech = Technology::from_toml_with(text, &source).map_err(|e| e.to_string())?;
    // Designs find it by the name of its file.
    if let Some(name) = file.file_stem() {
        tech.name = name.to_string_lossy().into_owned();
    }
    Ok(tech)
}

impl Techs {
    /// The names of the technologies in the folder.
    pub fn own(&self) -> Vec<String> {
        let entries = self.folder.as_ref().and_then(|f| std::fs::read_dir(f).ok());
        let paths = entries
            .into_iter()
            .flatten()
            .filter_map(|e| Some(e.ok()?.path()));
        let mut names: Vec<String> = paths
            .filter(|p| p.extension().is_some_and(|e| e == "toml"))
            .filter_map(|p| Some(p.file_stem()?.to_str()?.to_owned()))
            .filter(|n| is_file_name(n))
            .collect();
        names.sort();
        names
    }

    /// Finds a technology by name. `beside` is the folder of the design.
    pub fn find(
        &self,
        name: &str,
        beside: Option<&Path>,
    ) -> Option<Result<(Technology, Option<PathBuf>), String>> {
        if let Some(tech) = iclp_tech::bundled(name) {
            return Some(Ok((tech, None)));
        }
        let folders: Vec<&Path> = beside.into_iter().chain(self.folder.as_deref()).collect();
        let file = find_file(name, &folders)?;
        let text = std::fs::read_to_string(&file).map_err(|e| e.to_string());
        let tech = text.and_then(|text| read(&text, &file));
        Some(
            tech.map(|t| (t, Some(file.clone())))
                .map_err(|e| format!("{}: {e}", file.display())),
        )
    }

    /// The technology that a design was drawn for or, if it can't be had, the one
    /// that comes with ICLP and fits best.
    pub fn for_design(&self, lib: &Library, beside: Option<&Path>) -> Found {
        let name = lib.technology().unwrap_or(crate::app::TEACHING);
        let why = match self.find(name, beside) {
            Some(Ok((tech, file))) => {
                return Found {
                    tech,
                    file,
                    warning: None,
                };
            }
            Some(Err(e)) => e,
            None if is_file_name(name) => format!(
                "ICLP doesn't have it. If someone sent you this design, ask for {name}.toml too, \
                 and put it in the same folder."
            ),
            None => "ICLP doesn't have it.".into(),
        };
        let known = |t: &Technology| {
            let names = lib.layer_names();
            names.filter(|(_, n)| t.layer(n).is_some()).count()
        };
        let all = iclp_tech::BUNDLED.iter().rev();
        let best = all.filter_map(|n| iclp_tech::bundled(n)).max_by_key(known);
        let tech = best.expect("some technologies are bundled");
        Found {
            warning: Some(format!(
                "This design was made for the technology {name:?}. {why}\n\nIt is checked with \
                 the rules of {} instead.",
                tech.name
            )),
            tech,
            file: None,
        }
    }

    /// Whether a design in the folder `beside` would find a technology of this
    /// name.
    pub fn is_taken(&self, name: &str, beside: Option<&Path>) -> bool {
        let folders: Vec<&Path> = beside.into_iter().collect();
        self.own().iter().any(|n| n.eq_ignore_ascii_case(name))
            || iclp_tech::BUNDLED.contains(&name)
            || find_file(name, &folders).is_some()
    }

    /// Makes a new technology that builds on `base`, the technology in use.
    /// `base_file` is its file, if it has one, and `beside` the folder of the
    /// design.
    pub fn create(
        &self,
        name: &str,
        base: &str,
        base_file: Option<&Path>,
        beside: Option<&Path>,
    ) -> Result<PathBuf, String> {
        let folder = self.folder.as_ref().ok_or("There is nowhere to keep it.")?;
        if !is_file_name(name) {
            return Err("Use only letters without accents, digits, - and _.".into());
        }
        if self.is_taken(name, beside) {
            return Err(format!("There is already a technology called {name}."));
        }
        if base_file.is_some_and(|f| f.parent() != Some(folder)) {
            return Err(format!(
                "{base} is beside this design. Move its file to {} first.",
                folder.display()
            ));
        }
        let file = folder.join(format!("{name}.toml"));
        std::fs::create_dir_all(folder)
            .map_err(iclp_io::Error::from)
            .and_then(|()| iclp_io::replace_file(&file, OwnTech::new(name, base).text().as_bytes()))
            .map_err(|e| format!("{}: {e}", file.display()))?;
        Ok(file)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("iclp-techs-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn a_technology_is_found_in_the_folder_or_beside_the_design() {
        let techs = Techs {
            folder: Some(scratch("folder").join("made later")),
        };
        assert!(techs.own().is_empty());
        let file = techs.create("mine", "sky130", None, None).unwrap();
        assert_eq!(techs.own(), ["mine"]);
        let lib = Library::new("x", 1000).with_technology("mine");
        let found = techs.for_design(&lib, None);
        assert_eq!(
            (found.tech.name.as_str(), found.file.as_ref()),
            ("mine", Some(&file))
        );
        assert_eq!(found.tech.root, "sky130");
        // One can build on another in the same folder.
        techs.create("next", "mine", Some(&file), None).unwrap();
        let (next, _) = techs.find("next", None).unwrap().unwrap();
        assert_eq!(
            (next.extends.as_deref(), next.root.as_str()),
            (Some("mine"), "sky130")
        );
        // Names are for one technology only.
        for name in ["mine", "MINE", "sky130", "", "a/b", "../mine"] {
            assert!(techs.create(name, "sky130", None, None).is_err(), "{name}");
        }
        let nowhere = Techs::default();
        assert!(nowhere.for_design(&lib, None).warning.is_some());
        let beside = nowhere.for_design(&lib, file.parent());
        assert_eq!(
            (beside.tech.name.as_str(), beside.file),
            ("mine", Some(file.clone()))
        );
        // The one beside a design comes first, so its name is taken as well.
        let other = Techs {
            folder: Some(scratch("other")),
        };
        assert!(other.create("mine", "sky130", None, file.parent()).is_err());
        assert!(other.create("mine", "sky130", None, None).is_ok());
    }

    #[test]
    fn a_missing_or_broken_technology_is_explained_and_the_best_one_used() {
        let dir = scratch("broken");
        let techs = Techs {
            folder: Some(dir.clone()),
        };
        let mut lib = Library::new("x", 1000).with_technology("acme90");
        let found = techs.for_design(&lib, None);
        assert_eq!(found.tech.name, "iclp-edu");
        assert!(found.warning.unwrap().contains("acme90.toml"));
        lib.layer("li1");
        assert_eq!(techs.for_design(&lib, None).tech.name, "sky130");
        std::fs::write(dir.join("acme90.toml"), "[technology").unwrap();
        let why = techs.for_design(&lib, None).warning.unwrap();
        assert!(!why.contains("ask for"), "{why}");
        let none = techs.for_design(&Library::new("y", 1000), None);
        assert!(none.warning.is_none());
    }
}
