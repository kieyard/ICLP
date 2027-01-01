// SPDX-License-Identifier: GPL-2.0-or-later
//! `asm` and `run`: RISC-V programs.

use crate::{Args, json_str, simulate};
use iclp_cpu::{Cpu, Outcome};
use iclp_riscv::{Instruction, Machine, Program, REGISTERS, Stop, assemble};
use same_file::Handle;
use std::io::{self, Write};
use std::path::Path;

/// The same for a circuit, which is much slower.
const MOST_CYCLES: u64 = 1_000_000;
/// A program that takes longer has most likely lost its way.
const MOST_STEPS: u64 = 100_000_000;

fn read(file: &Path) -> Result<(String, Program), String> {
    let shown = file.display();
    let text = std::fs::read_to_string(file).map_err(|e| format!("{shown}: {e}"))?;
    match assemble(&text) {
        Ok(program) => Ok((text, program)),
        Err(problems) => {
            let all: Vec<String> = problems.iter().map(|p| format!("  {p}")).collect();
            Err(format!("{shown}\n{}", all.join("\n")))
        }
    }
}

fn write_hex(input: &Path, path: &Path, hex: &str) -> io::Result<()> {
    // Two paths can be hard links to one file. Check the open file before truncating it.
    let source = Handle::from_path(input)?;
    let file = std::fs::File::options()
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)?;
    let mut output = Handle::from_file(file)?;
    if source == output {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "choose a .hex file different from the program",
        ));
    }
    output.as_file().set_len(0)?;
    output.as_file_mut().write_all(hex.as_bytes())
}

/// Prints the instructions or writes their words for Verilog's `$readmemh`.
pub fn asm(args: &Args) -> Result<(), String> {
    let (input, output) = match &args.files[..] {
        [input] => (input, None),
        [_, _] if args.json => return Err("choose either --json or a .hex file".into()),
        [input, output] => (input, Some(output)),
        _ => return Err("asm needs one program and can take a .hex output file".into()),
    };
    let (text, program) = read(input)?;
    if let Some(path) = output {
        if path
            .extension()
            .is_none_or(|e| !e.eq_ignore_ascii_case("hex"))
        {
            return Err("asm can only write .hex files".into());
        }
        if !program.data.is_empty() {
            return Err(".hex holds only instructions. Use --json to include the data".into());
        }
        let hex: String = program
            .code
            .iter()
            .map(|p| format!("{:08x}\n", p.word))
            .collect();
        write_hex(input, path, &hex).map_err(|e| format!("{}: {e}", path.display()))?;
        eprintln!("wrote {}", path.display());
        return Ok(());
    }
    if args.json {
        let words: Vec<String> = program.code.iter().map(|p| p.word.to_string()).collect();
        let data: Vec<String> = program.data.iter().map(u8::to_string).collect();
        println!(
            r#"{{"code":[{}],"data":[{}]}}"#,
            words.join(","),
            data.join(",")
        );
        return Ok(());
    }
    let lines: Vec<&str> = text.lines().collect();
    for p in &program.code {
        for label in program.labels_at(p.address) {
            println!("{label}:");
        }
        let made = Instruction::decode(p.word);
        let made = made.map_or("not an instruction".into(), |i| i.to_string());
        let line = lines.get(p.line - 1).map_or("", |l| l.trim());
        println!(
            "  {:04X}  {:08X}  {made:<24} {:>4}: {line}",
            p.address, p.word, p.line
        );
    }
    println!(
        "{} instructions, {} bytes of data",
        program.code.len(),
        program.data.len()
    );
    Ok(())
}

/// Runs a program to its end. Returns false if it doesn't get there.
pub fn run(args: &Args) -> Result<bool, String> {
    let [file] = &args.files[..] else {
        return Err("run needs one program, such as sum.s".into());
    };
    let (_, program) = read(file)?;
    if let Some(file) = &args.on {
        return run_on(args, file, &program);
    }
    let mut cpu = Machine::new(&program);
    if args.trace {
        while cpu.steps() < MOST_STEPS {
            let goes_on = cpu.step();
            // A step that went wrong isn't one.
            if let Some(e) = cpu
                .last()
                .filter(|_| !matches!(cpu.stop(), Some(Stop::Fault(_))))
            {
                let r = e.register.map(|(r, _)| {
                    format!("{} = {}", REGISTERS[usize::from(r)], cpu.register(r) as i32)
                });
                let line = format!("{:04X}  {}", e.pc, e.instruction);
                println!("{line:<32}{}", r.unwrap_or_default());
            }
            if !goes_on {
                break;
            }
        }
    } else {
        cpu.run(MOST_STEPS);
    }
    let good = matches!(cpu.stop(), Some(s) if !matches!(s, Stop::Fault(_)));
    let stop = cpu
        .stop()
        .map_or("It is still running.".into(), Stop::to_string);
    if args.json {
        let all: Vec<String> = (0..32).map(|r| cpu.register(r).to_string()).collect();
        println!(
            r#"{{"registers":[{}],"output":{},"steps":{},"stop":{},"good":{good}}}"#,
            all.join(","),
            json_str(cpu.output()),
            cpu.steps(),
            json_str(&stop)
        );
        return Ok(good);
    }
    show(&cpu);
    println!("{stop} {} instructions.", cpu.steps());
    if matches!(cpu.stop(), Some(Stop::Fault(_))) {
        let line = program.at(cpu.pc()).map(|p| format!(" in line {}", p.line));
        println!("That was at 0x{:X}{}.", cpu.pc(), line.unwrap_or_default());
    }
    Ok(good)
}

/// Prints what a program printed, and the registers that aren't 0.
fn show(cpu: &Machine) {
    if !cpu.output().is_empty() {
        println!("{}", cpu.output().trim_end_matches('\n'));
        println!();
    }
    for r in (1..32).filter(|r| cpu.register(*r) != 0) {
        let n = cpu.register(r);
        println!(
            "{:<5} {:>11}  0x{n:08X}",
            REGISTERS[usize::from(r)],
            n as i32
        );
    }
}

/// Runs a program on the circuit of a processor. Returns false if that does
/// something else than it should.
fn run_on(args: &Args, file: &Path, program: &Program) -> Result<bool, String> {
    let model = simulate::processor(file, args)?;
    let mut cpu = Cpu::new(model, program)?;
    while cpu.cycles() < MOST_CYCLES {
        let Some(c) = cpu.step() else { break };
        if args.trace {
            let mut line = match (c.pc, c.instruction) {
                (Some(pc), Some(i)) => format!("{:>5}  {pc:04X}  {i}", c.number),
                (Some(pc), None) => format!("{:>5}  {pc:04X}", c.number),
                (None, _) => format!("{:>5}  ?", c.number),
            };
            if let Some((r, n)) = c.register {
                line = format!("{line:<39}{} = {}", REGISTERS[usize::from(r)], n as i32);
            }
            if let Some((at, _, n)) = c.stored {
                line = format!("{line:<39}{n} to 0x{at:X}");
            }
            println!("{line}");
        }
    }
    let (good, text) = match cpu.outcome() {
        None => (false, "It is still running.".into()),
        Some(Outcome::Done(stop)) => (true, stop.to_string()),
        Some(Outcome::Fault(why)) => (false, why.clone()),
        Some(Outcome::Wrong(m)) => (false, m.to_string()),
    };
    let done = cpu.reference();
    if args.json {
        let all: Vec<String> = (0..32).map(|r| done.register(r).to_string()).collect();
        println!(
            r#"{{"registers":[{}],"output":{},"steps":{},"cycles":{},"stop":{},"good":{good}}}"#,
            all.join(","),
            json_str(done.output()),
            done.steps(),
            cpu.cycles(),
            json_str(&text)
        );
        return Ok(good);
    }
    show(done);
    println!("{text}");
    if let Some(Outcome::Wrong(m)) = cpu.outcome() {
        if let Some(p) = program.at(m.pc) {
            println!("That is in line {}.", p.line);
        }
        return Ok(false);
    }
    println!(
        "{} instructions in {} clock cycles.",
        done.steps(),
        cpu.cycles()
    );
    Ok(good)
}
