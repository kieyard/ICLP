// SPDX-License-Identifier: GPL-2.0-or-later
//! Finds Python, and runs it next to the app (ADR-019). It is a program of its
//! own, so a script that hangs or crashes doesn't take the app with it.
//!
//! The two talk in lines of JSON: see `_app.py` in the `iclp` package.

use iclp_geom::Rect;
use serde::Deserialize;
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{Receiver, SyncSender, TryRecvError, sync_channel};
use std::time::{Duration, Instant};

/// The oldest Python that the `iclp` package works with: 3.10.
const OLDEST: u32 = 10;
/// How long a program may take to say which Python it is. The first start after
/// installing it can be slow.
const PATIENCE: Duration = Duration::from_secs(20);

/// The part of the package that is written in Python.
const PACKAGE: &[(&str, &str)] = &[
    (
        "__init__.py",
        include_str!("../../iclp-python/python/iclp/__init__.py"),
    ),
    (
        "_app.py",
        include_str!("../../iclp-python/python/iclp/_app.py"),
    ),
    (
        "generators.py",
        include_str!("../../iclp-python/python/iclp/generators.py"),
    ),
];

/// The other part: what it is called next to the app, and in the package.
const NATIVE: (&str, &str) = if cfg!(windows) {
    ("iclp_python.dll", "_native.pyd")
} else if cfg!(target_os = "macos") {
    ("libiclp_python.dylib", "_native.abi3.so")
} else {
    ("libiclp_python.so", "_native.abi3.so")
};

/// Where Python usually is, for when it isn't in the `PATH`. Programs started
/// from the macOS Dock don't get the `PATH` of a terminal.
const PLACES: &[&str] = if cfg!(target_os = "macos") {
    &[
        "/opt/homebrew/bin",
        "/usr/local/bin",
        "/Library/Frameworks/Python.framework/Versions/Current/bin",
        "/opt/local/bin",
    ]
} else if cfg!(windows) {
    &[]
} else {
    &["/usr/local/bin", "/usr/bin"]
};

/// An installed Python.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Python {
    pub path: PathBuf,
}

/// A command that doesn't open a window on Windows.
fn command(program: &Path) -> Command {
    #[cfg_attr(not(windows), expect(unused_mut, reason = "it is changed on Windows"))]
    let mut command = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
}

impl Python {
    /// Looks for Python: first where the user said it is, then in the `PATH`,
    /// and then where it is usually installed.
    pub fn find(chosen: Option<&Path>) -> Option<Python> {
        if let Some(p) = chosen.and_then(|c| Python::at(c).ok()) {
            return Some(p);
        }
        let path = std::env::var_os("PATH").unwrap_or_default();
        let folders = std::env::split_paths(&path)
            .filter(|p| p.is_absolute())
            // On a Mac, that one only offers to install Apple's developer tools,
            // or it is too old.
            .filter(|p| !(cfg!(target_os = "macos") && p == Path::new("/usr/bin")))
            .chain(PLACES.iter().map(PathBuf::from));
        let folders: Vec<PathBuf> = folders.collect();
        let mut names = vec!["python3".to_owned(), "python".to_owned()];
        names.extend((OLDEST..=OLDEST + 9).rev().map(|n| format!("python3.{n}")));
        if cfg!(windows) {
            names = ["py", "python", "python3"]
                .map(|n| format!("{n}.exe"))
                .into();
        }
        let all = names
            .iter()
            .flat_map(|n| folders.iter().map(move |f| f.join(n)));
        let mut all = all.filter(|p| p.is_file());
        all.find_map(|p| Python::at(&p).ok())
    }

    /// Checks that a program is a Python that will do.
    pub fn at(path: &Path) -> Result<Python, String> {
        let not = |why: &str| format!("{} {why}", path.display());
        if !path.is_file() {
            return Err(not("isn't a program."));
        }
        // The path it gives is the real one, if this is only a launcher.
        let ask = "import sys, sysconfig; print(sys.implementation.name, \
                   sysconfig.get_config_var('Py_GIL_DISABLED') or 0, \
                   *sys.version_info[:2], sys.executable)";
        let said = answer(command(path).args(["-I", "-X", "utf8", "-c", ask]))
            .ok_or_else(|| not("isn't Python, or doesn't work."))?;
        let mut words = said.trim().splitn(5, ' ');
        let mut next = || words.next().unwrap_or_default();
        let (kind, free, major, minor, real) = (next(), next(), next(), next(), next());
        let minor: u32 = minor.parse().map_err(|_| not("isn't Python."))?;
        if major != "3" || minor < OLDEST {
            return Err(not(&format!(
                "is Python {major}.{minor}. ICLP needs 3.{OLDEST} or newer."
            )));
        }
        if kind != "cpython" || free != "0" {
            return Err(not(
                "is a special kind of Python. ICLP needs the usual one.",
            ));
        }
        let real = PathBuf::from(real);
        let path = if real.is_file() { real } else { path.into() };
        Ok(Python { path })
    }
}

/// What a program prints, unless it fails or takes too long.
fn answer(command: &mut Command) -> Option<String> {
    let command = command.stdin(Stdio::null()).stderr(Stdio::null());
    let mut child = command.stdout(Stdio::piped()).spawn().ok()?;
    let begin = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) if begin.elapsed() < PATIENCE => {
                std::thread::sleep(Duration::from_millis(5));
            }
            _ => break None,
        }
    };
    if !status.is_some_and(|s| s.success()) {
        let _ = child.kill();
        let _ = child.wait();
        return None;
    }
    let mut text = String::new();
    child.stdout.take()?.read_to_string(&mut text).ok()?;
    Some(text)
}

/// A folder of its own, which goes away afterwards.
struct Folder(PathBuf);

impl Folder {
    fn new() -> std::io::Result<Folder> {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        loop {
            let n = NEXT.fetch_add(1, Ordering::Relaxed);
            let name = format!("iclp-python-{}-{n}", std::process::id());
            let path = std::env::temp_dir().join(name);
            #[cfg_attr(not(unix), expect(unused_mut, reason = "it is changed on Unix"))]
            let mut builder = std::fs::DirBuilder::new();
            // Python runs what is in it, so nobody else may write there.
            #[cfg(unix)]
            std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
            // Never one that is there already, which could be someone else's.
            match builder.create(&path) {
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

/// The native part of the package, which comes with the app.
pub fn native() -> Result<PathBuf, String> {
    let app = std::env::current_exe().map_err(|e| e.to_string())?;
    // Tests are some folders further down.
    let folders = app.ancestors().skip(1).take(if cfg!(test) { 6 } else { 1 });
    let mut places = folders.map(|f| f.join(NATIVE.0));
    places.find(|p| p.is_file()).ok_or_else(|| {
        format!(
            "ICLP came without {}, which scripts need. It should be in the same folder as the app.",
            NATIVE.0
        )
    })
}

/// What Python has to say.
#[derive(Debug, Clone, PartialEq)]
pub enum Message {
    /// It has started. The version.
    Ready(String),
    /// Something was printed.
    Out(String),
    /// Something was printed that is about a mistake.
    Err(String),
    /// Places to mark, in database units.
    Show(Vec<Rect>),
    /// The code has ended.
    Done {
        /// The design that came out, if the code changed it.
        changed: Option<PathBuf>,
        /// It ended with a mistake.
        failed: bool,
    },
    /// The generators that there are, and the files that are no good, with why.
    Generators(Vec<Generator>, Vec<(String, String)>),
    /// What came of [`Program::make`]: a cell in a design, or why there is none.
    Made(u64, Result<(PathBuf, String), String>),
    /// Python itself has ended.
    Gone,
}

/// A function in a script that draws a cell from a few numbers.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Generator {
    /// What designs know it by.
    pub id: String,
    pub name: String,
    pub about: String,
    pub parameters: Vec<Parameter>,
}

/// Something that a generator can be asked for.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Parameter {
    pub name: String,
    pub default: Value,
    /// It is a number without a fraction.
    pub whole: bool,
    /// The first number, the last, and the step between them.
    pub range: Option<(i64, i64, i64)>,
    pub choices: Option<Vec<Value>>,
}

/// The values for a generator, by name.
pub type Values = serde_json::Map<String, Value>;

/// Code to run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Code {
    /// Typed in the console.
    Lines(String),
    /// A file.
    Script(PathBuf),
}

/// What code is run on.
pub struct Place<'a> {
    /// The design, if Python doesn't have it yet.
    pub design: Option<&'a iclp_db::Library>,
    /// It isn't another version of the last one.
    pub new: bool,
    /// Its technology: a name or a file.
    pub technology: String,
    /// The name of the open cell.
    pub cell: &'a str,
    /// Where files are looked for.
    pub folder: PathBuf,
}

/// Python, running.
pub struct Program {
    child: Child,
    orders: Option<ChildStdin>,
    messages: Receiver<Message>,
    // After the program, which uses what is in it.
    folder: Folder,
}

impl Program {
    /// Starts it. `wake` is called when there is something to `read`.
    pub fn start(
        python: &Python,
        // Where scripts can import from, besides what is installed.
        extra: Option<&Path>,
        wake: impl Fn() + Clone + Send + 'static,
    ) -> Result<Program, String> {
        let native = native()?;
        let put = || -> std::io::Result<Folder> {
            let folder = Folder::new()?;
            let package = folder.0.join("iclp");
            std::fs::create_dir(&package)?;
            for (name, text) in PACKAGE {
                std::fs::write(package.join(name), text)?;
            }
            std::fs::write(package.join(NATIVE.1), std::fs::read(native)?)?;
            Ok(folder)
        };
        let folder = put().map_err(|e| format!("Could not get ready for Python: {e}."))?;
        let mut path = vec![folder.0.clone()];
        let old = std::env::var_os("PYTHONPATH").unwrap_or_default();
        path.extend(std::env::split_paths(&old).filter(|p| !p.as_os_str().is_empty()));
        path.extend(extra.map(Path::to_path_buf));
        let path = std::env::join_paths(path).map_err(|e| e.to_string())?;
        let mut child = command(&python.path)
            .args(["-X", "utf8", "-c", "import iclp._app; iclp._app.main()"])
            .current_dir(&folder.0)
            .env("PYTHONPATH", path)
            .env("ICLP_MODULES", extra.unwrap_or(Path::new("")))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("Could not start {}: {e}.", python.path.display()))?;
        let orders = child.stdin.take();
        // A script that never stops printing has to wait for the app.
        let (send, messages) = sync_channel(256);
        let out = child.stdout.take().expect("it has a pipe");
        let err = child.stderr.take().expect("it has a pipe");
        // What the programs say that a script starts.
        let (tell, wake_up) = (send.clone(), wake.clone());
        let other = std::thread::spawn(move || {
            pass_on(err, &tell, &wake_up, |line| Some(Message::Err(line)));
        });
        std::thread::spawn(move || {
            pass_on(out, &send, &wake, |line| understood(&line));
            // The reason that it ended comes before the news that it did.
            let _ = other.join();
            let _ = send.send(Message::Gone);
            wake();
        });
        Ok(Program {
            child,
            orders,
            messages,
            folder,
        })
    }

    /// Asks for code to be run. What comes of it is to be `read`.
    pub fn run(&mut self, code: &Code, place: &Place<'_>) -> Result<(), String> {
        let file = |name: &str| self.folder.0.join(name);
        let mut order = json!({
            "new": place.new,
            "technology": place.technology,
            "cell": place.cell,
            "folder": place.folder,
            "result": file("result.iclp"),
        });
        if let Some(lib) = place.design {
            let path = file("design.iclp");
            iclp_io::native::save(lib, &path).map_err(|e| e.to_string())?;
            order["design"] = json!(path);
        }
        match code {
            Code::Lines(text) => order["code"] = json!(text),
            Code::Script(path) => order["script"] = json!(path),
        }
        self.send(&order)
    }

    /// Asks which generators are in a folder.
    pub fn list(&mut self, folder: &Path) -> Result<(), String> {
        self.send(&json!({ "list": folder }))
    }

    /// Asks a generator for a cell. The answer has the same number.
    pub fn make(
        &mut self,
        number: u64,
        generator: &str,
        values: &Values,
        technology: &str,
    ) -> Result<(), String> {
        let result = self.folder.0.join(format!("made-{number}.iclp"));
        self.send(&json!({
            "make": number,
            "generator": generator,
            "values": values,
            "technology": technology,
            "result": result,
        }))
    }

    fn send(&mut self, order: &Value) -> Result<(), String> {
        let orders = self.orders.as_mut().expect("it is there until the end");
        writeln!(orders, "{order}")
            .and_then(|()| orders.flush())
            .map_err(|e| format!("Python doesn't listen: {e}."))
    }

    /// The next thing that it said, if there is any.
    pub fn read(&self) -> Option<Message> {
        match self.messages.try_recv() {
            Ok(m) => Some(self.with_place(m)),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(Message::Gone),
        }
    }

    fn with_place(&self, message: Message) -> Message {
        match message {
            Message::Done {
                changed: Some(_),
                failed,
            } => Message::Done {
                changed: Some(self.folder.0.join("result.iclp")),
                failed,
            },
            Message::Made(n, Ok((_, cell))) => {
                let file = self.folder.0.join(format!("made-{n}.iclp"));
                Message::Made(n, Ok((file, cell)))
            }
            m => m,
        }
    }
}

impl Drop for Program {
    fn drop(&mut self) {
        // It has to be gone before its folder can go.
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Sends on what comes out of a pipe, line by line.
fn pass_on(
    pipe: impl Read,
    send: &SyncSender<Message>,
    wake: &impl Fn(),
    message: impl Fn(String) -> Option<Message>,
) {
    let mut pipe = BufReader::new(pipe);
    let mut line = Vec::new();
    while matches!(pipe.read_until(b'\n', &mut line), Ok(n) if n > 0) {
        if let Some(m) = message(String::from_utf8_lossy(&line).into_owned()) {
            if send.send(m).is_err() {
                return;
            }
            wake();
        }
        line.clear();
    }
}

/// A line of JSON from `_app.py`.
fn understood(line: &str) -> Option<Message> {
    let all: Value = serde_json::from_str(line).ok()?;
    let text = |v: &Value| v.as_str().map(str::to_owned);
    if let Some(v) = all.get("out") {
        return text(v).map(Message::Out);
    }
    if let Some(v) = all.get("err") {
        return text(v).map(Message::Err);
    }
    if let Some(v) = all.get("ready") {
        return text(v).map(Message::Ready);
    }
    if let Some(v) = all.get("show") {
        let rect = |v: &Value| {
            let n = |i: usize| v.get(i)?.as_i64();
            Some(Rect::new(n(0)?, n(1)?, n(2)?, n(3)?))
        };
        return Some(Message::Show(
            v.as_array()?.iter().filter_map(rect).collect(),
        ));
    }
    if let Some(v) = all.get("generators") {
        let found = serde_json::from_value(v.clone()).ok()?;
        let broken = serde_json::from_value(all.get("broken")?.clone()).ok()?;
        return Some(Message::Generators(found, broken));
    }
    if let Some(v) = all.get("made") {
        let made = match all.get("cell") {
            Some(cell) if all.get("why").is_none() => Ok((PathBuf::new(), text(cell)?)),
            _ => Err(text(all.get("why")?)?),
        };
        return Some(Message::Made(v.as_u64()?, made));
    }
    let is = |name: &str| all.get(name).is_some_and(|v| v == true);
    is("done").then(|| Message::Done {
        changed: is("changed").then(PathBuf::new),
        failed: is("failed"),
    })
}
