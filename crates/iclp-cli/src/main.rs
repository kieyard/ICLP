// SPDX-License-Identifier: GPL-2.0-or-later
//! `iclp-cli`: convert layout files between formats, inspect them and check
//! them against the design rules.
//!
//! ```text
//! iclp-cli convert NOT_GATE.txt not_gate.gds
//! iclp-cli info not_gate.gds --json
//! iclp-cli drc examples/inverter.iclp
//! iclp-cli nets examples/inverter.iclp
//! iclp-cli netlist examples/inverter.iclp inverter.sp
//! iclp-cli lesson lessons/A00-welcome/3-driving-iclp.toml
//! iclp-cli run examples/programs/sum.s
//! ```

mod programs;
mod simulate;

use iclp_db::Library;
use iclp_drc::Measured;
use iclp_io::Loaded;
use iclp_io::gds::LayerMap;
use iclp_io::picture::PictureFormat;
use iclp_tech::{Severity, Technology};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const USAGE: &str = "\
iclp-cli: convert, inspect and check ICLP layout files

USAGE:
    iclp-cli convert <INPUT> <OUTPUT> [--tech <TECH>] [--cell <CELL>]
    iclp-cli info <FILE> [--tech <TECH>] [--json [--geometry]]
    iclp-cli drc <FILE> [--tech <TECH>] [--json]
    iclp-cli nets <FILE> [--tech <TECH>] [--json]
    iclp-cli netlist <FILE> [OUTPUT.sp|OUTPUT.v] [--tech <TECH>] [--cell <CELL>]
    iclp-cli lvs <FILE> [--netlist <NETLIST.sp|NETLIST.v>] [--tech <TECH>] [--cell <CELL>]
    iclp-cli truth <FILE> [--expect <FORMULA>]... [--tech <TECH>] [--cell <CELL>] [--json]
    iclp-cli speed <FILE> [--tech <TECH>] [--cell <CELL>]
    iclp-cli simulate <FILE> --steps <STEPS> [--tech <TECH>] [--cell <CELL>]
    iclp-cli flow <FILE> <OUTPUT.svg> --set <A=1,B=0> [--show <WIRE>]
                  [--tech <TECH>] [--cell <CELL>]
    iclp-cli spice <FILE> [OUTPUT.cir] [--sweep <INPUT>] [--set <A=1,B=0>] [--rest]
                   [--step <NS>] [--load <FF>] [--tech <TECH>] [--cell <CELL>]
    iclp-cli lesson <LESSON.toml>...
    iclp-cli rules <TECH>...
    iclp-cli asm <PROGRAM.s> [--json | <OUTPUT.hex>]
    iclp-cli run <PROGRAM.s> [--trace] [--json] [--on <CPU> [--tech <TECH>] [--cell <CELL>]]

`drc` checks each top cell against the technology's design rules and explains
every mistake it finds. It exits with 0 if the design is clean, 1 if not, and 2
if the check could not run.

`nets` lists the wires of each top cell: which shapes are joined together, on
which layers, and what their labels call them. It also points out names that
are joined to each other and names in several separate parts, and counts the
transistors.

`netlist` writes the circuit of one cell as a SPICE netlist, for circuit
simulators. Without an output file it is printed. If the output file ends in .v,
it is structural Verilog, with a module for every cell in the schematic.

`lvs` compares a cell's circuit with a SPICE netlist or structural Verilog, or without --netlist with
the schematic of the same cell (layout versus schematic),
and exits with 1 if they differ. If the netlist has several subcircuits or
modules, the one with the cell's name is used.

`truth` tries every combination of a cell's inputs and prints its truth table.
If there are too many and it is an adder, with pins A0, B0, S0 and so on, it
tries many sums instead, and exits with 1 if one is wrong. It does the same with
a shifter or an ALU, with pins like those of the lessons E11.5 and E11.6. To a
memory, with pins like those of the lessons in E12, it writes, and reads it back.
With --expect it exits with 1 if an output is wrong anywhere. With --json it
writes the table for a program to read instead, with the names of the pins and
the level of every one of them in every row; a cell that is tested without a
table is an error there.

`speed` tries many changes of the inputs, and estimates how long the slowest
signal takes and how fast a clock can be. It doesn't need ngspice.

`simulate` changes the inputs step by step, and prints what comes out and how
long that takes. It works with whole gates, so it is quick for big circuits. The
file can be a layout, a schematic or structural Verilog with its delays. Steps
are separated by semicolons, and all inputs start at 0:
    --steps \"A=200, B=0x1F; CIN=1; tick; tick 5\"
A number goes to pins that count on, such as A0 to A7. `tick` raises the clock
and lowers it again. Z lets go of a pin that works both ways. It exits with 1 if a
signal never settles.

`flow` draws a state-flow diagram: every wire in the colour of its level, every
transistor marked ON or OFF, and how the level reaches one wire.

`spice` runs ngspice, which has to be installed, and prints how long each output
takes to follow its inputs. It tries every combination of the inputs. With
--sweep it raises one input slowly instead, and prints where the outputs switch.
With --rest it prints what leaks for every combination when nothing changes.
With an output file, it only writes the input for ngspice.

`lesson` plays Academy lessons through with their own model answers and lists
anything that would stop a learner from finishing them.

`rules` tries out the rules of a technology on the examples that come with them,
and exits with 1 if one doesn't turn out as it should.

`asm` turns a RISC-V program into instructions, and prints them with their bits.
Give it a .hex file to write one 32-bit word per line for Verilog's $readmemh.
For programs with data, use --json to get both instructions and data.

`run` runs a RISC-V program, and prints what it wrote and what is in the
registers at the end. With --trace, it prints every step. It exits with 1 if the
program does something that doesn't work. With --on, it runs on the circuit of
a processor, such as examples/verilog/riscv32.v, and every step is compared with
what should happen. The first difference ends it, with 1.

Formats are chosen by extension: .iclp (native), .gds (GDSII), .oas
(OASIS), .cif (CIF), .txt (files from the original Python ICLP; read only), and
.svg or .png (pictures; write only).

OPTIONS:
    --tech <TECH>   A bundled technology name (iclp-edu, sky130,
                    gf180mcu) or a path to a
                    technology .toml file. It supplies the names and
                    numbers other formats use for layers and, for old
                    .txt files, the size of one grid square. Default: the
                    technology the design names, which can be in a file
                    NAME.toml beside it, or, for GDSII and OASIS files, the one whose
                    layers fit best, else iclp-edu.
    --cell <CELL>   The cell to use, for a picture or a netlist. Default: the
                    top cell.
    --netlist <FILE>
                    The circuit that the cell should be.
    --expect <FORMULA>
                    What an output should be, such as \"Y = not (A and B)\".
                    Can be given once for each output.
    --set <LEVELS>  Levels for the inputs, such as A=1,B=0. The others are 0.
    --show <WIRE>   The wire to explain. Default: the first output.
    --steps <STEPS> What to change, one step after the other.
    --sweep <INPUT> The input to raise. --set says what the others are.
    --rest          Hold every combination, and see what leaks.
    --step <NS>     How long to wait after every change, in nanoseconds.
                    Default: 1.
    --load <FF>     What each output has to fill, in femtofarads. Default: 3,
                    which is about one small inverter.
    --trace         Print every instruction that a program runs.
    --on <CPU>      The circuit to run it on. It needs the inputs CLK and RST, a
                    register file, and cells called instruction_memory and
                    data_memory, which ICLP plays.
    --json          Print machine-readable output.
    --geometry      With --json, also list each top cell's flattened, merged
                    geometry per layer as rectangles (for cross-checking with
                    other tools).
    -h, --help      Show this help.
";

struct Args {
    command: String,
    files: Vec<PathBuf>,
    tech: Option<String>,
    cell: Option<String>,
    json: bool,
    trace: bool,
    on: Option<PathBuf>,
    geometry: bool,
    netlist: Option<PathBuf>,
    expect: Vec<String>,
    set: Option<String>,
    steps: Option<String>,
    show: Option<String>,
    sweep: Option<String>,
    rest: bool,
    step: f64,
    load: f64,
}

fn parse_args() -> Result<Args, String> {
    let mut args = std::env::args().skip(1);
    let mut command = None;
    let mut files = Vec::new();
    let mut tech = None;
    let mut cell = None;
    let mut json = false;
    let mut trace = false;
    let mut on = None;
    let mut geometry = false;
    let mut netlist = None;
    let mut expect = Vec::new();
    let mut set = None;
    let mut steps = None;
    let mut show = None;
    let mut sweep = None;
    let mut rest = false;
    let mut step = iclp_sim::spice::STEP_NS;
    let mut load = iclp_sim::spice::LOAD_FF;
    let number = |name: &str, text: Option<String>| {
        let value = text.and_then(|t| t.parse::<f64>().ok());
        value
            .filter(|v| (0.0..=1e6).contains(v))
            .ok_or(format!("{name} needs a number"))
    };
    while let Some(a) = args.next() {
        match a.as_str() {
            "-h" | "--help" => return Err(String::new()),
            "--json" => json = true,
            "--trace" => trace = true,
            "--on" => on = Some(args.next().ok_or("--on needs a file")?.into()),
            "--geometry" => geometry = true,
            "--netlist" => {
                netlist = Some(args.next().ok_or("--netlist needs a file")?.into());
            }
            "--expect" => expect.push(args.next().ok_or("--expect needs a formula")?),
            "--set" => set = Some(args.next().ok_or("--set needs levels")?),
            "--steps" => steps = Some(args.next().ok_or("--steps needs steps")?),
            "--show" => show = Some(args.next().ok_or("--show needs a name")?),
            "--rest" => rest = true,
            "--sweep" => sweep = Some(args.next().ok_or("--sweep needs an input")?),
            "--step" => step = number("--step", args.next())?,
            "--load" => load = number("--load", args.next())?,
            "--cell" => cell = Some(args.next().ok_or("--cell needs a value")?),
            "--tech" => tech = Some(args.next().ok_or("--tech needs a value")?),
            s if s.starts_with('-') => return Err(format!("unknown option {s}")),
            _ if command.is_none() => command = Some(a),
            _ => files.push(PathBuf::from(a)),
        }
    }
    Ok(Args {
        command: command.ok_or("no command given")?,
        files,
        tech,
        cell,
        json,
        trace,
        on,
        geometry,
        netlist,
        expect,
        set,
        steps,
        show,
        sweep,
        rest,
        step,
        load,
    })
}

/// Reads any supported file, and says what had to be skipped or changed.
fn read(path: &Path, tech: Option<&str>) -> Result<(Loaded, Technology), String> {
    let (loaded, tech) = iclp_io::open(path, tech)?;
    for w in &loaded.warnings {
        eprintln!("warning: {w}");
    }
    Ok((loaded, tech))
}

/// The cell chosen with `--cell`, or the only top cell.
fn one_cell(args: &Args, lib: &Library) -> Result<iclp_db::CellId, String> {
    match (&args.cell, &lib.top_cells()[..]) {
        (Some(name), _) => lib
            .find_cell(name)
            .ok_or_else(|| format!("there is no cell called {name:?}")),
        (None, [top]) => Ok(*top),
        (None, []) => Err("the design has no cells".into()),
        (None, tops) => {
            let names: Vec<_> = tops.iter().filter_map(|t| lib.cell(*t)).collect();
            let names: Vec<_> = names.iter().map(|c| c.name()).collect();
            Err(format!(
                "the design has several top cells; choose one with --cell: {}",
                names.join(", ")
            ))
        }
    }
}

fn convert(args: &Args) -> Result<(), String> {
    let [input, output] = &args.files[..] else {
        return Err("convert needs an input and an output file".into());
    };
    let (loaded, tech) = read(input, args.tech.as_deref())?;
    let lib = &loaded.library;
    let cell = match PictureFormat::from_path(output) {
        Some(_) => Some(one_cell(args, lib)?),
        None if args.cell.is_some() => {
            return Err("--cell only works when converting to a picture (.svg or .png)".into());
        }
        None => None,
    };
    iclp_io::save(lib, cell, &tech, output)?;
    eprintln!("wrote {}", output.display());
    Ok(())
}

/// Per-cell summary: flattened shape count and merged area for every layer.
struct LabelInfo {
    text: String,
    layer: String,
    gds: String,
    at: (i64, i64),
    pin: bool,
}

struct CellInfo {
    name: String,
    top: bool,
    bbox: Option<iclp_geom::Rect>,
    flat_shapes: u64,
    labels: Vec<LabelInfo>,
    /// (layer name, GDSII "layer/datatype", merged region, or None if the
    /// layer has diagonal edges)
    layers: Vec<(String, String, Option<iclp_geom::Region>)>,
}

fn summarise(lib: &Library, tech: &Technology) -> Vec<CellInfo> {
    let map = LayerMap::from_technology(tech);
    let shown =
        |numbers: Option<(u16, u16)>| numbers.map_or("?".to_owned(), |(a, b)| format!("{a}/{b}"));
    let gds_numbers = |name: &str| shown(map.numbers(name));
    let tops = lib.top_cells();
    lib.cells()
        .map(|(id, cell)| {
            let layers = lib
                .layer_names()
                .filter_map(|(l, name)| {
                    let region = lib.region(id, l).ok();
                    if region.as_ref().is_some_and(|r| r.area() == 0) {
                        return None;
                    }
                    Some((name.to_owned(), gds_numbers(name), region))
                })
                .collect();
            CellInfo {
                name: cell.name().to_owned(),
                top: tops.contains(&id),
                bbox: lib.bbox(id),
                flat_shapes: lib.flat_shape_count(id),
                labels: cell
                    .labels()
                    .map(|(_, l)| {
                        let name = lib.layer_name(l.layer).unwrap_or("?");
                        LabelInfo {
                            text: l.text.clone(),
                            layer: name.to_owned(),
                            gds: shown(map.label_numbers(name).or(map.numbers(name))),
                            at: (l.at.x, l.at.y),
                            pin: l.pin,
                        }
                    })
                    .collect(),
                layers,
            }
        })
        .collect()
}

fn json_str(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn info(args: &Args) -> Result<(), String> {
    let [file] = &args.files[..] else {
        return Err("info needs exactly one file".into());
    };
    let (loaded, tech) = read(file, args.tech.as_deref())?;
    let lib = &loaded.library;
    let cells = summarise(lib, &tech);
    let dbu = f64::from(lib.dbu_per_micron());

    if args.json {
        let mut s = String::new();
        let _ = write!(
            s,
            "{{\"library\": {}, \"technology\": {}, \"dbu_per_micron\": {}, \"warnings\": [{}], \"cells\": [",
            json_str(lib.name()),
            lib.technology().map_or("null".to_owned(), json_str),
            lib.dbu_per_micron(),
            loaded
                .warnings
                .iter()
                .map(|w| json_str(w))
                .collect::<Vec<_>>()
                .join(", ")
        );
        for (i, c) in cells.iter().enumerate() {
            let bbox = c.bbox.map_or("null".to_owned(), |b| {
                format!("[{}, {}, {}, {}]", b.x0, b.y0, b.x1, b.y1)
            });
            let layers: Vec<String> = c
                .layers
                .iter()
                .map(|(name, gds, region)| {
                    let rects = match region {
                        Some(r) if args.geometry && c.top => {
                            let list: Vec<String> = r
                                .rects()
                                .map(|b| format!("[{}, {}, {}, {}]", b.x0, b.y0, b.x1, b.y1))
                                .collect();
                            format!(", \"rects\": [{}]", list.join(", "))
                        }
                        _ => String::new(),
                    };
                    format!(
                        "{{\"name\": {}, \"gds\": {}, \"area_dbu2\": {}{rects}}}",
                        json_str(name),
                        json_str(gds),
                        region
                            .as_ref()
                            .map_or("null".to_owned(), |r| r.area().to_string())
                    )
                })
                .collect();
            let labels: Vec<String> = c
                .labels
                .iter()
                .map(|l| {
                    format!(
                        "{{\"text\": {}, \"layer\": {}, \"gds\": {}, \"at\": [{}, {}], \"pin\": {}}}",
                        json_str(&l.text),
                        json_str(&l.layer),
                        json_str(&l.gds),
                        l.at.0,
                        l.at.1,
                        l.pin
                    )
                })
                .collect();
            let _ = write!(
                s,
                "{}\n  {{\"name\": {}, \"top\": {}, \"bbox\": {bbox}, \"flat_shapes\": {}, \"labels\": [{}], \"layers\": [{}]}}",
                if i == 0 { "" } else { "," },
                json_str(&c.name),
                c.top,
                c.flat_shapes,
                labels.join(", "),
                layers.join(", ")
            );
        }
        s.push_str("\n]}");
        println!("{s}");
        return Ok(());
    }

    println!("library      {}", lib.name());
    println!(
        "technology   {}",
        lib.technology().unwrap_or("(not recorded)")
    );
    println!("units        {} per µm", lib.dbu_per_micron());
    for c in &cells {
        println!();
        let size = c.bbox.map_or(String::from("empty"), |b| {
            format!(
                "{:.3} × {:.3} µm",
                b.width() as f64 / dbu,
                b.height() as f64 / dbu
            )
        });
        println!(
            "cell {}{}  ({size}, {} shapes when flattened)",
            c.name,
            if c.top { " [top]" } else { "" },
            c.flat_shapes
        );
        for (name, gds, region) in &c.layers {
            let area = region.as_ref().map(|r| r.area());
            let area = area.map_or("diagonal edges: area not computed".to_owned(), |a| {
                format!("{:.4} µm²", a as f64 / (dbu * dbu))
            });
            println!("    {name:<10} {gds:<7} {area}");
        }
        for (what, pin) in [("pins", true), ("other labels", false)] {
            let names: Vec<_> = c
                .labels
                .iter()
                .filter(|l| l.pin == pin)
                .map(|l| format!("{} ({})", l.text, l.layer))
                .collect();
            if !names.is_empty() {
                println!("    {what}: {}", names.join(", "));
            }
        }
    }
    Ok(())
}

/// Checks lesson files, for people writing them.
fn lesson(args: &Args) -> Result<(), String> {
    if args.files.is_empty() {
        return Err("lesson needs at least one lesson file".into());
    }
    let mut bad = 0;
    for file in &args.files {
        let shown = file.display();
        let result = std::fs::read_to_string(file)
            .map_err(|e| e.to_string())
            .and_then(|text| iclp_academy::Lesson::read(&text).map_err(|e| e.to_string()))
            .map(|(l, tech)| (iclp_academy::rehearse(&l, &tech), l));
        match result {
            Ok((problems, l)) if problems.is_empty() => {
                println!("{shown}: OK, {} steps", l.steps.len());
            }
            Ok((problems, _)) => {
                bad += 1;
                println!("{shown}: can't be finished as it is");
                for p in problems {
                    println!("  - {p}");
                }
            }
            Err(e) => {
                bad += 1;
                println!("{shown}: {e}");
            }
        }
    }
    match bad {
        0 => Ok(()),
        n => Err(format!("{n} of {} lessons need fixing", args.files.len())),
    }
}

/// Tries rules on their own examples. Returns true if all turn out right.
fn rules(args: &Args) -> Result<bool, String> {
    if args.files.is_empty() {
        return Err("rules needs at least one technology".into());
    }
    let mut good = true;
    for file in &args.files {
        let tech = iclp_io::technology(&file.to_string_lossy())?;
        for w in &tech.warnings {
            eprintln!("warning: {w}");
        }
        let wrong = iclp_drc::wrong_examples(&tech).map_err(|e| e.to_string())?;
        let all: usize = tech.rules.iter().map(|r| r.examples.len()).sum();
        println!(
            "{}: {} rules, {all} examples, {} wrong",
            tech.name,
            tech.rules.len(),
            wrong.len()
        );
        good &= wrong.is_empty();
        for (rule, example) in wrong {
            let rule = &tech.rules[rule];
            let what = match rule.examples[example].keeps {
                true => "should be fine, but the rule finds a problem in it",
                false => "should be caught, but the rule finds nothing",
            };
            println!("  {}: example {} {what}", rule.id, example + 1);
        }
    }
    Ok(good)
}

/// Checks every top cell. Returns true if they are all clean.
fn drc(args: &Args) -> Result<bool, String> {
    let [file] = &args.files[..] else {
        return Err("drc needs exactly one file".into());
    };
    let (loaded, tech) = read(file, args.tech.as_deref())?;
    let lib = &loaded.library;
    let mut reports = Vec::new();
    for id in lib.top_cells() {
        let name = lib.cell(id).map_or("", |c| c.name()).to_owned();
        let report = iclp_drc::check(lib, id, &tech).map_err(|e| e.to_string())?;
        reports.push((name, report));
    }
    let clean = reports.iter().all(|(_, r)| r.is_clean(&tech));
    if args.json {
        println!("{}", drc_json(&reports, &tech, clean));
        return Ok(clean);
    }

    if reports.is_empty() {
        println!("The design has no cells, so there is nothing to check.");
    }
    let mut explained = std::collections::HashSet::new();
    for (name, report) in &reports {
        for l in &report.unchecked {
            println!(
                "{name}: layer {} has diagonal edges, which can't be checked yet, so its rules were skipped",
                tech.layer_name(*l)
            );
        }
        match report.violations.len() {
            0 if report.unchecked.is_empty() => {
                println!(
                    "{name}: no problems found ({} rules checked)",
                    tech.rules.iter().filter(|r| r.checked).count()
                );
            }
            0 => println!("{name}: no problems found in the rules that could be checked"),
            1 => println!("{name}: 1 problem"),
            n => println!("{name}: {n} problems"),
        }
        for v in &report.violations {
            let rule = &tech.rules[v.rule];
            let kind = match rule.severity {
                Severity::Error => "",
                Severity::Warning => " (warning)",
                Severity::Info => " (advice)",
            };
            let b = v.bbox();
            println!("\n  {}{kind}: {}", rule.id, iclp_drc::describe(v, &tech));
            println!(
                "    where  x {} to {}, y {} to {} µm",
                tech.to_microns(b.x0),
                tech.to_microns(b.x1),
                tech.to_microns(b.y0),
                tech.to_microns(b.y1)
            );
            if explained.insert(v.rule) {
                println!("    rule   {}", rule.summary);
                println!("    why    {}", rule.why.replace('\n', " "));
                println!("    fix    {}", rule.fix);
            }
        }
    }
    Ok(clean)
}

/// Lists the wires of every top cell.
fn nets(args: &Args) -> Result<(), String> {
    let [file] = &args.files[..] else {
        return Err("nets needs exactly one file".into());
    };
    let (loaded, tech) = read(file, args.tech.as_deref())?;
    let lib = &loaded.library;
    let mut cells = Vec::new();
    for id in lib.top_cells() {
        let name = lib.cell(id).map_or("", |c| c.name());
        cells.push((name, iclp_schematic::laid_out(lib, id, &tech)));
    }
    if args.json {
        let cells: Vec<String> = cells
            .iter()
            .map(|(name, circuit)| {
                let nets = &circuit.nets;
                let list: Vec<String> =
                    nets.iter().enumerate().map(net_json(nets, &tech)).collect();
                let problems = nets.problems();
                let problems: Vec<String> =
                    problems.iter().map(|p| json_str(&p.title(nets))).collect();
                format!(
                    "\n  {{\"name\": {}, \"nets\": [{}], \"transistors\": [{}], \
                     \"bad_gates\": {}, \"problems\": [{}]}}",
                    json_str(name),
                    list.join(", "),
                    transistors_json(circuit, &tech),
                    circuit.bad_gates.len(),
                    problems.join(", ")
                )
            })
            .collect();
        println!("{{\"cells\": [{}\n]}}", cells.join(","));
        return Ok(());
    }

    for (name, circuit) in &cells {
        let nets = &circuit.nets;
        for l in &nets.unchecked {
            println!(
                "{name}: layer {} has diagonal edges, which can't be followed yet, so some wires \
                 may be in several parts",
                tech.layer_name(*l)
            );
        }
        let mut named: Vec<_> = nets
            .iter()
            .enumerate()
            .filter(|(_, n)| !n.names.is_empty())
            .collect();
        named.sort_by_key(|(_, n)| &n.names);
        println!("{name}: {} wires, {} with a name", nets.len(), named.len());
        for (i, net) in named {
            let regions = nets.regions(i);
            let layers: Vec<_> = regions.keys().map(|l| tech.layer_name(*l)).collect();
            println!("  {:<10} {}", net.names.join(" = "), layers.join(", "));
        }
        let counts = circuit.counts(&tech);
        let counts: Vec<String> = counts.iter().map(|(d, n)| format!("{n} {d}")).collect();
        println!("  transistors: {}", counts.join(", "));
        for b in &circuit.bad_gates {
            if let Some(r) = b.channel.bbox() {
                println!(
                    "\n  The gate at x {}, y {} µm doesn't make a transistor",
                    tech.to_microns(r.x0),
                    tech.to_microns(r.y0)
                );
                println!("    {}", b.explain());
            }
        }
        for p in nets.problems() {
            println!("\n  {}", p.title(nets));
            println!("    {}", p.explain());
        }
    }
    Ok(())
}

/// The transistors, with their nets as places in the list of nets.
fn transistors_json(circuit: &iclp_extract::Circuit, tech: &Technology) -> String {
    let list = circuit.transistors.iter().map(|t| {
        format!(
            "{{\"kind\": {}, \"width_dbu\": {}, \"length_dbu\": {}, \"gate\": {}, \
             \"source\": {}, \"drain\": {}}}",
            json_str(&tech.devices[t.device].name),
            t.width,
            t.length,
            t.gate,
            t.source,
            t.drain
        )
    });
    list.collect::<Vec<_>>().join(", ")
}

/// Writes one cell as a SPICE netlist.
fn netlist(args: &Args) -> Result<(), String> {
    let (input, output) = match &args.files[..] {
        [input] => (input, None),
        [input, output] => (input, Some(output)),
        _ => return Err("netlist needs an input file, and can have an output file".into()),
    };
    let (loaded, tech) = read(input, args.tech.as_deref())?;
    let lib = &loaded.library;
    let cell = one_cell(args, lib)?;
    let text = if output.is_some_and(|o| iclp_verilog::is_verilog(o)) {
        iclp_verilog::write(lib, cell, &tech)?
    } else {
        let circuit = iclp_schematic::laid_out(lib, cell, &tech);
        iclp_extract::spice(&circuit, lib, cell, &tech)
    };
    // Warnings are in the file too, but nobody would see them there.
    for line in text.lines().filter_map(|l| l.strip_prefix("* WARNING: ")) {
        eprintln!("warning: {line}");
    }
    match output {
        None => print!("{text}"),
        Some(path) => {
            std::fs::write(path, text).map_err(|e| format!("{}: {e}", path.display()))?;
            eprintln!("wrote {}", path.display());
        }
    }
    Ok(())
}

/// Compares a cell with a netlist. Returns true if they are the same circuit.
fn lvs(args: &Args) -> Result<bool, String> {
    let [file] = &args.files[..] else {
        return Err("lvs needs one file".into());
    };
    let (loaded, tech) = read(file, args.tech.as_deref())?;
    let lib = &loaded.library;
    let id = one_cell(args, lib)?;
    let cell = lib.cell(id).ok_or("the cell is gone")?;
    let name = cell.name();
    let wanted = match (&args.netlist, cell.schematic()) {
        (Some(netlist), _) => {
            let at = |e: String| format!("{}: {e}", netlist.display());
            let bytes = std::fs::read(netlist).map_err(|e| at(e.to_string()))?;
            let text = String::from_utf8_lossy(&bytes);
            iclp_verilog::wanted(&text, name, lib, &tech).map_err(at)?
        }
        (None, Some(_)) => {
            let drawn = iclp_schematic::circuit(lib, id, &tech);
            drawn
                .map_err(|e| format!("the schematic of {name}: {e}"))?
                .netlist
        }
        (None, None) => {
            return Err(format!(
                "{name} has no schematic, so lvs needs --netlist with the circuit it should be"
            ));
        }
    };
    let other = if wanted.drawn { "schematic" } else { "netlist" };
    let circuit = iclp_schematic::laid_out(lib, id, &tech);
    let result = iclp_extract::compare(&circuit, &wanted, &tech);
    for (kind, mine, theirs) in &result.counts {
        println!("{kind}: {mine} in the layout, {theirs} in the {other}");
    }
    for d in &result.differences {
        println!("\n{}\n    {}", d.title, d.advice);
        for t in &d.transistors {
            if let Some(b) = circuit.transistors[*t].channel.bbox() {
                let um = |v: i64| v as f64 / f64::from(tech.dbu_per_micron);
                let number = circuit.transistors[*t].number;
                println!("    M{number} is at x {} y {} \u{b5}m", um(b.x0), um(b.y0));
            }
        }
    }
    for note in &result.notes {
        println!("\nnote: {note}");
    }
    let same = result.differences.is_empty();
    let verdict = match result.differences.len() {
        0 => format!("the same circuit as {}", wanted.name),
        1 => "1 difference".into(),
        n => format!("{n} differences"),
    };
    println!("\n{verdict}");
    Ok(same)
}

/// Prints how quick a cell is.
fn speed(args: &Args) -> Result<(), String> {
    let [file] = &args.files[..] else {
        return Err("speed needs exactly one file".into());
    };
    let (loaded, tech) = read(file, args.tech.as_deref())?;
    let lib = &loaded.library;
    let circuit = iclp_schematic::laid_out(lib, one_cell(args, lib)?, &tech);
    let speed = iclp_sim::Speed::new(&circuit, &tech)?;
    for line in speed.describe(&circuit) {
        println!("{line}");
    }
    println!("{} changes tried", speed.tried);
    Ok(())
}

/// What `truth --json` says for a cell that has no table to write.
const NO_TABLE_JSON: &str = "truth --json writes a table of named inputs and outputs, and this cell \
     is tested in another way. Run truth without --json to see it.";

/// A truth table as JSON: the names of the pins, and the level of every one of
/// them in every row. Returns the number of outputs that are not what `--expect`
/// wanted, counted as [`truth`] counts them.
fn table_json(
    name: &str,
    table: &iclp_sim::TruthTable,
    wanted: &[Option<Vec<bool>>],
) -> (String, usize) {
    let names = |pins: &[iclp_sim::Pin]| -> String {
        let names: Vec<String> = pins.iter().map(|p| json_str(&p.name)).collect();
        format!("[{}]", names.join(", "))
    };
    // One object with a level for every pin, by name.
    let levels = |pins: &[iclp_sim::Pin], values: Vec<String>| -> String {
        let cells: Vec<String> = pins
            .iter()
            .zip(values)
            .map(|(p, value)| format!("{}: {value}", json_str(&p.name)))
            .collect();
        format!("{{{}}}", cells.join(", "))
    };
    let outputs = &table.pins.outputs;
    let mut wrong = 0;
    let mut rows = Vec::new();
    for (r, row) in table.rows.iter().enumerate() {
        let inputs = row.inputs.iter().map(|b| u8::from(*b).to_string());
        let levels_out = row.outputs.iter().map(|l| json_str(l.symbol()));
        let mut text = format!(
            "
    {{\"inputs\": {}, \"outputs\": {}",
            levels(&table.pins.inputs, inputs.collect()),
            levels(outputs, levels_out.collect())
        );
        let mut expected = Vec::new();
        for (i, want) in wanted.iter().enumerate() {
            let Some(want) = want else { continue };
            if row.outputs[i].bit() != Some(want[r]) {
                wrong += 1;
            }
            let bit = u8::from(want[r]);
            expected.push(format!("{}: {bit}", json_str(&outputs[i].name)));
        }
        if !expected.is_empty() {
            let _ = write!(text, ", \"expected\": {{{}}}", expected.join(", "));
        }
        text.push('}');
        rows.push(text);
    }
    let gates: Vec<String> = outputs
        .iter()
        .enumerate()
        .filter_map(|(i, p)| {
            let gate = table.gate(i)?;
            Some(format!("{}: {}", json_str(&p.name), json_str(gate)))
        })
        .collect();
    let mut s = String::new();
    let _ = write!(
        s,
        "{{\"cell\": {}, \"inputs\": {}, \"outputs\": {}, \"gates\": {{{}}}, \"rows\": [{}]",
        json_str(name),
        names(&table.pins.inputs),
        names(outputs),
        gates.join(", "),
        rows.join(",")
    );
    if wanted.iter().any(|w| w.is_some()) {
        let _ = write!(s, ", \"as_expected\": {}", wrong == 0);
    }
    s.push('}');
    (s, wrong)
}

/// Prints a cell's truth table. Returns true if it is as expected.
fn truth(args: &Args) -> Result<bool, String> {
    let [file] = &args.files[..] else {
        return Err("truth needs exactly one file".into());
    };
    let (loaded, tech) = read(file, args.tech.as_deref())?;
    let lib = &loaded.library;
    let id = one_cell(args, lib)?;
    let name = lib.cell(id).map_or("", |c| c.name()).to_owned();
    let circuit = iclp_schematic::laid_out(lib, id, &tech);
    let start = iclp_sim::Simulator::new(&circuit, &tech);
    let pins = iclp_sim::Pins::new(&circuit, &start);
    let transistors = circuit.transistors.len();
    if let Some(ram) = iclp_sim::Ram::new(&pins, &start).filter(|_| args.expect.is_empty()) {
        if args.json {
            return Err(NO_TABLE_JSON.into());
        }
        let stored = ram.test(&start, &pins, transistors);
        println!(
            "memory with {} x {} bits: written {} times, read {} times, {} wrong",
            ram.words(),
            ram.bits(),
            stored.written,
            stored.read,
            stored.wrong
        );
        for text in &stored.examples {
            println!("{text}");
        }
        return Ok(stored.wrong == 0);
    }
    let table = match iclp_sim::TruthTable::new(&circuit, &tech) {
        Ok(table) => table,
        Err(problem) => {
            if let Some(alu) = iclp_sim::Alu::new(&pins).filter(|_| args.expect.is_empty()) {
                if args.json {
                    return Err(NO_TABLE_JSON.into());
                }
                let tested = alu.test(&start, &pins, transistors);
                println!(
                    "{} calculations tried, {} wrong",
                    tested.tried, tested.wrong
                );
                for m in &tested.examples {
                    println!("{}", m.text);
                }
                return Ok(tested.wrong == 0);
            }
            return match iclp_sim::Adder::new(&pins) {
                Some(_) if args.json => Err(NO_TABLE_JSON.into()),
                Some(adder) if args.expect.is_empty() => {
                    let tested = adder.test(&start, &pins, transistors);
                    println!("{} sums tried, {} wrong", tested.tried, tested.wrong);
                    for s in &tested.examples {
                        println!("{}", adder.describe(s));
                    }
                    Ok(tested.wrong == 0)
                }
                _ => Err(problem),
            };
        }
    };
    let outputs = &table.pins.outputs;
    let mut wanted = vec![None; outputs.len()];
    for text in &args.expect {
        let (name, formula) = iclp_sim::Formula::parse_assignment(text)
            .map_err(|e| format!("--expect {text:?}: {e}"))?;
        let same = |p: &iclp_sim::Pin| p.name.eq_ignore_ascii_case(&name);
        let i = outputs
            .iter()
            .position(same)
            .ok_or_else(|| format!("there is no output called {name}"))?;
        wanted[i] = Some(table.expected(&formula)?);
    }
    if args.json {
        let (json, wrong) = table_json(&name, &table, &wanted);
        println!("{json}");
        return Ok(wrong == 0);
    }

    let header = table.header();
    println!("{header}");
    let rule = |c| if c == '|' { '+' } else { '-' };
    println!("{}", header.chars().map(rule).collect::<String>());
    let mut wrong = 0;
    for (r, row) in table.rows.iter().enumerate() {
        let mut line = table.line(r);
        for (i, want) in wanted.iter().enumerate() {
            if let Some(want) = want
                && row.outputs[i].bit() != Some(want[r])
            {
                wrong += 1;
                line += &format!("  <- {} should be {}", outputs[i].name, u8::from(want[r]));
            }
        }
        println!("{}", line.trim_end());
    }
    for (i, pin) in outputs.iter().enumerate() {
        if let Some(gate) = table.gate(i) {
            println!("{} is the {gate} of the inputs", pin.name);
        }
    }
    if !args.expect.is_empty() {
        println!(
            "{}",
            if wrong == 0 {
                "as expected"
            } else {
                "not as expected"
            }
        );
    }
    Ok(wrong == 0)
}

/// Draws a state-flow diagram.
fn flow(args: &Args) -> Result<(), String> {
    let [input, output] = &args.files[..] else {
        return Err("flow needs an input and an output file".into());
    };
    if output.extension().is_none_or(|e| e != "svg") {
        return Err("flow can only write .svg files".into());
    }
    let (loaded, tech) = read(input, args.tech.as_deref())?;
    let lib = &loaded.library;
    let id = one_cell(args, lib)?;
    let circuit = iclp_schematic::laid_out(lib, id, &tech);
    let name = lib.cell(id).map_or("", |c| c.name());
    let svg = iclp_sim::flow_diagram(
        name,
        &circuit,
        &tech,
        args.set.as_deref().unwrap_or(""),
        args.show.as_deref(),
    )?;
    std::fs::write(output, svg).map_err(|e| format!("{}: {e}", output.display()))?;
    eprintln!("wrote {}", output.display());
    Ok(())
}

/// Real delays and voltages, from ngspice.
fn spice(args: &Args) -> Result<(), String> {
    use iclp_sim::spice::{Bench, Drive, Kind, Ngspice, changes, every_combination, thresholds};
    let (input, output) = match &args.files[..] {
        [input] => (input, None),
        [input, output] => (input, Some(output)),
        _ => return Err("spice needs one file, and maybe an output file".into()),
    };
    if args.step < 0.05 {
        return Err("--step can't be shorter than 0.05".into());
    }
    let (loaded, tech) = read(input, args.tech.as_deref())?;
    let lib = &loaded.library;
    let circuit = iclp_schematic::laid_out(lib, one_cell(args, lib)?, &tech);
    let pins = iclp_sim::Pins::new(&circuit, &iclp_sim::Simulator::new(&circuit, &tech));
    let outputs: Vec<usize> = pins.outputs.iter().flat_map(|p| p.nets.clone()).collect();
    let (drives, kind) = match &args.sweep {
        None if pins.inputs.len() > 6 => {
            return Err("there are more than 6 inputs, which is too many to try them all".into());
        }
        None if args.rest => (Bench::at_rest(&pins).drives, Kind::Rest),
        None => (every_combination(&pins), Kind::Steps(args.step * 1e-9)),
        Some(name) => {
            let mut high = Vec::new();
            for part in args.set.iter().flat_map(|s| s.split(',')) {
                match part.split_once('=').map(|(n, l)| (n.trim(), l.trim())) {
                    Some((n, l @ ("0" | "1"))) if pins.inputs.iter().any(|p| p.name == n) => {
                        high.extend((l == "1").then_some(n));
                    }
                    _ => return Err(format!("{part:?} should look like A=1, with an input")),
                }
            }
            let drives = pins.inputs.iter().map(|p| Drive {
                name: p.name.clone(),
                nets: p.nets.clone(),
                levels: vec![high.contains(&p.name.as_str())],
                lets_go: Vec::new(),
            });
            let mut names = pins.inputs.iter();
            let at = names.position(|p| p.name == *name);
            let at = at.ok_or(format!("there is no input called {name}"))?;
            (drives.collect(), Kind::Sweep(at))
        }
    };
    let bench = Bench {
        drives,
        outputs: outputs.clone(),
        load: args.load * 1e-15,
        kind,
    };
    let deck = bench.deck(&circuit, &tech)?;
    if let Some(output) = output {
        std::fs::write(output, deck).map_err(|e| format!("{}: {e}", output.display()))?;
        eprintln!("wrote {}", output.display());
        return Ok(());
    }
    let program = Ngspice::find(None)
        .ok_or("ngspice isn't installed. It is free: see https://ngspice.sourceforge.io")?;
    let limit = std::time::Duration::from_secs(600);
    let curves = program
        .run(&deck, limit, &|| false)
        .map_err(|e| e.to_string())?;
    let supply = tech.supply.unwrap_or(0.0);
    let direction = |rises| if rises { "rises" } else { "falls" };
    if kind == Kind::Rest {
        for (step, current) in curves.supply.iter().enumerate() {
            let level = |d: &Drive| format!("{}={}", d.name, u8::from(d.levels[step]));
            let row: Vec<String> = bench.drives.iter().map(level).collect();
            println!(
                "{}: {:.4} pA from the supply",
                row.join(", "),
                current * 1e12
            );
        }
        return Ok(());
    }
    if let Some(name) = &args.sweep {
        for t in thresholds(&curves, &outputs, supply) {
            let wire = circuit.nets.name(t.net);
            println!(
                "{wire} {} when {name} passes {:.3} V",
                direction(t.rises),
                t.at
            );
        }
        return Ok(());
    }
    for c in changes(&curves, &bench, &outputs, supply) {
        let cause = |i: &usize| {
            let drive = &bench.drives[*i];
            format!("{} {}", drive.name, direction(drive.levels[c.step]))
        };
        let causes: Vec<String> = c.causes.iter().map(cause).collect();
        let slope = c
            .slope
            .map_or(String::new(), |s| format!(" (takes {:.1} ps)", s * 1e12));
        println!(
            "{} {} {:.1} ps after {}{slope}",
            circuit.nets.name(c.net),
            direction(c.rises),
            c.delay() * 1e12,
            causes.join(" and "),
        );
    }
    if iclp_sim::spice::unsettled(&curves, &bench, &outputs, supply) {
        println!("An output was still changing when the next step began. Try a longer --step.");
    }
    Ok(())
}

/// One net: its names, and its area on each layer.
fn net_json(
    nets: &iclp_extract::Nets,
    tech: &Technology,
) -> impl Fn((usize, &iclp_extract::Net)) -> String {
    move |(i, net)| {
        let names: Vec<String> = net.names.iter().map(|n| json_str(n)).collect();
        let areas: Vec<String> = nets
            .regions(i)
            .iter()
            .map(|(l, r)| format!("{}: {}", json_str(tech.layer_name(*l)), r.area()))
            .collect();
        format!(
            "{{\"names\": [{}], \"area_dbu2\": {{{}}}}}",
            names.join(", "),
            areas.join(", ")
        )
    }
}

fn drc_json(reports: &[(String, iclp_drc::Report)], tech: &Technology, clean: bool) -> String {
    let cells: Vec<String> = reports
        .iter()
        .map(|(name, report)| {
            let violations: Vec<String> = report
                .violations
                .iter()
                .map(|v| {
                    let measured = match v.measured {
                        Some(Measured::Length(d)) => d.to_string(),
                        Some(Measured::Area(a)) => a.to_string(),
                        Some(Measured::Size(w, h)) => format!("[{w}, {h}]"),
                        None => "null".to_owned(),
                    };
                    let markers: Vec<String> = v
                        .markers
                        .iter()
                        .map(|b| format!("[{}, {}, {}, {}]", b.x0, b.y0, b.x1, b.y1))
                        .collect();
                    format!(
                        "\n    {{\"rule\": {}, \"measured\": {measured}, \"markers\": [{}], \"message\": {}}}",
                        json_str(&tech.rules[v.rule].id),
                        markers.join(", "),
                        json_str(&iclp_drc::describe(v, tech))
                    )
                })
                .collect();
            let unchecked: Vec<String> = report
                .unchecked
                .iter()
                .map(|l| json_str(tech.layer_name(*l)))
                .collect();
            format!(
                "\n  {{\"name\": {}, \"clean\": {}, \"unchecked_layers\": [{}], \"violations\": [{}]}}",
                json_str(name),
                report.is_clean(tech),
                unchecked.join(", "),
                violations.join(",")
            )
        })
        .collect();
    format!(
        "{{\"technology\": {}, \"clean\": {clean}, \"cells\": [{}\n]}}",
        json_str(&tech.name),
        cells.join(",")
    )
}

fn main() -> ExitCode {
    let args = match parse_args() {
        Ok(a) => a,
        Err(msg) => {
            if msg.is_empty() {
                print!("{USAGE}");
                return ExitCode::SUCCESS;
            }
            eprintln!("error: {msg}\n\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    // These can also say that a design is wrong.
    let verdict = match args.command.as_str() {
        "drc" => Some(drc(&args)),
        "lvs" => Some(lvs(&args)),
        "truth" => Some(truth(&args)),
        "simulate" => Some(simulate::simulate(&args)),
        "speed" => Some(speed(&args).map(|()| true)),
        "rules" => Some(rules(&args)),
        "run" => Some(programs::run(&args)),
        _ => None,
    };
    if let Some(verdict) = verdict {
        return match verdict {
            Ok(true) => ExitCode::SUCCESS,
            Ok(false) => ExitCode::FAILURE,
            Err(msg) => {
                eprintln!("error: {msg}");
                ExitCode::from(2)
            }
        };
    }
    let result = match args.command.as_str() {
        "convert" => convert(&args),
        "info" => info(&args),
        "nets" => nets(&args),
        "netlist" => netlist(&args),
        "flow" => flow(&args),
        "spice" => spice(&args),
        "lesson" => lesson(&args),
        "asm" => programs::asm(&args),
        other => Err(format!("unknown command {other:?}\n\n{USAGE}")),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(msg) => {
            eprintln!("error: {msg}");
            ExitCode::FAILURE
        }
    }
}
