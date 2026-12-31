// SPDX-License-Identifier: GPL-2.0-or-later
//! ICLP, the integrated circuit layout program: the desktop application.
//!
//! ```text
//! iclp [FILE | --lesson ID] [--screenshot OUT.png] [--size WIDTHxHEIGHT]
//! ```
//!
//! `ID` is an Academy lesson such as `A00.3`, or `A00.3:2` for its second step.
//! `FILE` may be a native `.iclp` design, a GDSII `.gds` file or a legacy
//! Python ICLP `.txt` file. `--screenshot` opens the window, zooms to fit,
//! saves a PNG of the whole window and quits; it is used for the
//! documentation and as a smoke test in CI.

// No console window behind the app in Windows release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod academy;
mod app;
mod bar;
mod bits;
mod boxes;
mod canvas;
mod checker;
mod compare;
mod console;
mod cross;
mod debug;
mod files;
mod finder;
mod generate;
mod inside;
mod labels;
mod nets;
mod own;
mod palette;
mod probe;
mod problems;
mod program;
mod python;
mod record;
mod recorder;
mod rules;
mod schematic;
mod scope;
mod shelf;
mod sims;
mod slice;
mod speed;
mod techs;
mod truth;
mod volts;
mod waves;
mod what_happens;

use std::path::PathBuf;
use std::process::ExitCode;

/// What the command line asked for.
#[derive(Debug, Default)]
struct Args {
    file: Option<PathBuf>,
    /// An Academy lesson to start with, e.g. `A00.3` or `A00.3:2`.
    lesson: Option<String>,
    screenshot: Option<PathBuf>,
    size: Option<[f32; 2]>,
}

const USAGE: &str = "usage: iclp [FILE | --lesson ID] [--screenshot OUT.png] [--size WIDTHxHEIGHT]";

fn parse_args(mut args: impl Iterator<Item = String>) -> Result<Args, String> {
    let mut out = Args::default();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" => return Err(USAGE.into()),
            "-V" | "--version" => {
                return Err(format!("iclp {}", env!("CARGO_PKG_VERSION")));
            }
            "--lesson" => {
                out.lesson = Some(args.next().ok_or("--lesson needs a lesson, e.g. A00.3")?);
            }
            "--screenshot" => {
                let path = args.next().ok_or("--screenshot needs a file name")?;
                out.screenshot = Some(path.into());
            }
            "--size" => {
                let size = args.next().ok_or("--size needs WIDTHxHEIGHT")?;
                let (w, h) = size
                    .split_once('x')
                    .ok_or("--size needs WIDTHxHEIGHT, e.g. 1280x800")?;
                let w: f32 = w.parse().map_err(|_| format!("bad width {w:?}"))?;
                let h: f32 = h.parse().map_err(|_| format!("bad height {h:?}"))?;
                if !(w >= 320.0 && h >= 240.0) {
                    return Err("--size must be at least 320x240".into());
                }
                out.size = Some([w, h]);
            }
            other if other.starts_with('-') => {
                return Err(format!("unknown option {other}\n{USAGE}"));
            }
            _ if out.file.is_some() => return Err(format!("only one file can be opened\n{USAGE}")),
            _ => out.file = Some(arg.into()),
        }
    }
    if out.file.is_some() && out.lesson.is_some() {
        return Err("open either a file or a lesson, not both".into());
    }
    Ok(out)
}

fn main() -> ExitCode {
    let args = match parse_args(std::env::args().skip(1)) {
        Ok(args) => args,
        Err(message) => {
            eprintln!("{message}");
            return if message.starts_with("usage") || message.starts_with("iclp ") {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            };
        }
    };
    let screenshot = args.screenshot.is_some();
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title("ICLP")
            .with_app_id("iclp")
            .with_inner_size(args.size.unwrap_or([1280.0, 800.0]))
            .with_min_inner_size([640.0, 400.0]),
        // Screenshots must not depend on a window size saved last time.
        persist_window: !screenshot,
        ..Default::default()
    };
    let outcome = app::Outcome::default();
    let result = eframe::run_native(
        "ICLP",
        options,
        Box::new({
            let outcome = outcome.clone();
            move |cc| Ok(Box::new(app::IclpApp::new(cc, args, outcome)?))
        }),
    );
    if let Err(e) = result {
        eprintln!("iclp: could not open the window: {e}");
        return ExitCode::FAILURE;
    }
    match outcome.error() {
        Some(message) => {
            eprintln!("iclp: {message}");
            ExitCode::FAILURE
        }
        None => ExitCode::SUCCESS,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Result<Args, String> {
        parse_args(args.iter().map(|s| s.to_string()))
    }

    #[test]
    fn parses_a_file_and_screenshot_options() {
        let a = parse(&[
            "design.iclp",
            "--screenshot",
            "out.png",
            "--size",
            "800x600",
        ])
        .unwrap();
        assert_eq!(a.file, Some(PathBuf::from("design.iclp")));
        assert_eq!(a.screenshot, Some(PathBuf::from("out.png")));
        assert_eq!(a.size, Some([800.0, 600.0]));
    }

    #[test]
    fn rejects_bad_arguments() {
        assert!(parse(&["a.iclp", "b.iclp"]).is_err());
        assert!(parse(&["--size", "big"]).is_err());
        assert!(parse(&["--size", "10x10"]).is_err());
        assert!(parse(&["--screenshot"]).is_err());
        assert!(parse(&["--lesson"]).is_err());
        assert!(parse(&["a.iclp", "--lesson", "A00.1"]).is_err());
        assert!(parse(&["--frobnicate"]).is_err());
    }
}
