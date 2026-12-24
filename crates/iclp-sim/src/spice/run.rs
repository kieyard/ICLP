// SPDX-License-Identifier: GPL-2.0-or-later
use super::Curves;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

/// An installed ngspice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ngspice {
    /// The program.
    pub path: PathBuf,
    /// Its version, as it says itself.
    pub version: String,
}

/// Why there is no result.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum RunError {
    /// It was told to stop.
    #[error("the simulation was stopped")]
    Stopped,
    /// It took too long.
    #[error("ngspice took more than {0} seconds, so it was stopped")]
    TooLong(u64),
    /// The program could not be started, or found something wrong.
    #[error("{0}")]
    Failed(String),
}

/// What the program is called. On Windows, `ngspice.exe` opens a window, and the
/// other one doesn't.
const NAMES: &[&str] = if cfg!(windows) {
    &["ngspice_con.exe"]
} else {
    &["ngspice"]
};

/// Where it usually is, for when it isn't in the `PATH`. Programs started from
/// the macOS Dock don't get the `PATH` of a terminal.
const PLACES: &[&str] = if cfg!(windows) {
    &[
        r"C:\Spice64\bin",
        r"C:\Program Files\Spice64\bin",
        r"C:\Program Files\ngspice\bin",
        r"C:\ngspice\bin",
    ]
} else {
    &[
        "/opt/homebrew/bin",
        "/usr/local/bin",
        "/opt/local/bin",
        "/usr/bin",
    ]
};

/// Runs a program without a window or any input. `log` gets what it says.
fn start(program: &Path, args: &[&str], folder: &Path, log: &Path) -> std::io::Result<Child> {
    let log = File::create(log)?;
    let mut command = Command::new(program);
    command
        .args(args)
        .current_dir(folder)
        .stdin(Stdio::null())
        .stdout(log.try_clone()?)
        .stderr(log);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command.spawn()
}

/// Waits for a program to end, and ends it if it takes too long or `stop` says
/// so.
fn wait(child: &mut Child, limit: Duration, stop: &dyn Fn() -> bool) -> Result<bool, RunError> {
    let begin = Instant::now();
    let mut pause = Duration::from_millis(1);
    let error = loop {
        match child.try_wait() {
            Ok(Some(status)) => return Ok(status.success()),
            Ok(None) if stop() => break RunError::Stopped,
            Ok(None) if begin.elapsed() > limit => break RunError::TooLong(limit.as_secs()),
            Ok(None) => std::thread::sleep(pause),
            Err(e) => break RunError::Failed(e.to_string()),
        }
        pause = (pause * 2).min(Duration::from_millis(20));
    };
    let _ = child.kill();
    let _ = child.wait();
    Err(error)
}

/// A folder of its own for one run, which goes away afterwards.
struct Folder(PathBuf);

impl Folder {
    fn new() -> std::io::Result<Folder> {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        loop {
            let name = format!(
                "iclp-spice-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            );
            let path = std::env::temp_dir().join(name);
            // Never one that is there already, which could be someone else's.
            match std::fs::create_dir(&path) {
                Ok(()) => return Ok(Folder(path)),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(e),
            }
        }
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn failed(e: std::io::Error) -> RunError {
    RunError::Failed(e.to_string())
}

impl Ngspice {
    /// Looks for ngspice: first where the user said it is, then in the `PATH`,
    /// and then where it is usually installed.
    pub fn find(chosen: Option<&Path>) -> Option<Ngspice> {
        let path = std::env::var_os("PATH").unwrap_or_default();
        let folders = std::env::split_paths(&path)
            .filter(|p| p.is_absolute())
            .chain(PLACES.iter().map(PathBuf::from));
        let usual = folders.flat_map(|f| NAMES.iter().map(move |n| f.join(n)));
        let mut all = chosen.map(Path::to_path_buf).into_iter().chain(usual);
        all.find_map(|p| Ngspice::at(&p).ok())
    }

    /// Checks that a program is ngspice.
    pub fn at(path: &Path) -> Result<Ngspice, String> {
        let not = |why: &str| format!("{} {why}", path.display());
        if !path.is_file() {
            return Err(not("isn't a program."));
        }
        let mut path = path.to_path_buf();
        // The one that people are likely to pick opens a window.
        if cfg!(windows)
            && path
                .file_name()
                .is_some_and(|n| n.eq_ignore_ascii_case("ngspice.exe"))
        {
            let other = path.with_file_name("ngspice_con.exe");
            if other.is_file() {
                path = other;
            }
        }
        let ask = || -> Result<String, RunError> {
            let folder = Folder::new().map_err(failed)?;
            let log = folder.0.join("log.txt");
            let mut child = start(&path, &["--version"], &folder.0, &log).map_err(failed)?;
            wait(&mut child, Duration::from_secs(10), &|| false)?;
            let text = std::fs::read(&log).map_err(failed)?;
            Ok(String::from_utf8_lossy(&text).into_owned())
        };
        let said = ask().map_err(|e| not(&format!("could not be started: {e}")))?;
        let version = said
            .split_whitespace()
            .find_map(|w| w.strip_prefix("ngspice-"))
            .ok_or_else(|| format!("{} isn't ngspice.", path.display()))?;
        Ok(Ngspice {
            version: version.to_owned(),
            path,
        })
    }

    /// Runs a simulation. `stop` is asked now and then whether to give up.
    pub fn run(
        &self,
        deck: &str,
        limit: Duration,
        stop: &dyn Fn() -> bool,
    ) -> Result<Curves, RunError> {
        Curves::from_raw(&self.raw(deck, limit, stop)?).map_err(RunError::Failed)
    }

    /// Runs a simulation, and returns the file that ngspice wrote.
    pub fn raw(
        &self,
        deck: &str,
        limit: Duration,
        stop: &dyn Fn() -> bool,
    ) -> Result<Vec<u8>, RunError> {
        let folder = Folder::new().map_err(failed)?;
        let log = folder.0.join("log.txt");
        std::fs::write(folder.0.join("deck.cir"), deck).map_err(failed)?;
        // -n leaves out the user's own settings, which could change the result.
        let args = ["-n", "-b", "-r", "out.raw", "deck.cir"];
        let mut child = start(&self.path, &args, &folder.0, &log).map_err(failed)?;
        let ended_well = wait(&mut child, limit, stop)?;
        let raw = std::fs::read(folder.0.join("out.raw"));
        match raw {
            Ok(raw) if ended_well => Ok(raw),
            _ => {
                let said = std::fs::read(&log).unwrap_or_default();
                let said = String::from_utf8_lossy(&said);
                let wrong = |l: &&str| {
                    let l = l.to_lowercase();
                    l.contains("error") || l.contains("singular") || l.contains("aborted")
                };
                let line = said.lines().find(wrong).unwrap_or("It didn't say why.");
                Err(RunError::Failed(format!(
                    "ngspice could not simulate this. {}",
                    line.trim()
                )))
            }
        }
    }
}
