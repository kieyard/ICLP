// SPDX-License-Identifier: GPL-2.0-or-later
//! `asm` and `run`: RISC-V programs.

use crate::{Args, json_str};
use iclp_riscv::{Instruction, Machine, Program, REGISTERS, Stop, assemble};

/// A program that takes longer has most likely lost its way.
const MOST_STEPS: u64 = 100_000_000;

fn read(args: &Args) -> Result<(String, Program), String> {
    let [file] = &args.files[..] else {
        return Err(format!("{} needs one program, such as sum.s", args.command));
    };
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

/// Prints every instruction with its address and its bits.
pub fn asm(args: &Args) -> Result<(), String> {
    let (text, program) = read(args)?;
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
    let (_, program) = read(args)?;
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
    println!("{stop} {} instructions.", cpu.steps());
    if matches!(cpu.stop(), Some(Stop::Fault(_))) {
        let line = program.at(cpu.pc()).map(|p| format!(" in line {}", p.line));
        println!("That was at 0x{:X}{}.", cpu.pc(), line.unwrap_or_default());
    }
    Ok(good)
}
