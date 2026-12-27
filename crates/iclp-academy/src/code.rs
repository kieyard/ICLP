// SPDX-License-Identifier: GPL-2.0-or-later
//! Steps about RISC-V programs and instructions, and how they are marked.

use crate::Goal;
use iclp_riscv::{Instruction, Machine, Op, Part, Program, REGISTERS, Stop, assemble};

/// What is on show in place of the canvas.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Screen {
    /// A program, with the processor that runs it.
    Program(String),
    /// The 32 bits of an instruction.
    Bits(u32),
}

/// What a program has to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProgramTask {
    /// What has to be in some registers at the end.
    pub gives: Vec<(u8, u32)>,
    /// Words that have to be in memory at the end, from a label on.
    pub leaves: Vec<(String, Vec<i32>)>,
    /// What it has to print.
    pub prints: Option<String>,
    /// Instructions that have to be in it.
    pub uses: Vec<Op>,
    /// Functions that are called to see if they work.
    pub tries: Vec<Try>,
    /// A program that does it.
    pub solution: String,
}

/// A function to call, and what it should do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Try {
    /// Its label.
    pub call: String,
    /// What it gets in a0, a1 and so on. If there is a list, its address and its
    /// length come first.
    pub with: Vec<i32>,
    /// Numbers that are put in memory for it.
    pub list: Vec<i32>,
    /// What it gives back in a0.
    pub gives: Option<i32>,
    /// What the list should be afterwards. Empty if that doesn't matter.
    pub leaves: Vec<i32>,
}

/// Where the list for a function goes: far from the data and from the stack.
const LIST: u32 = 0x8000;

/// A function that takes longer has most likely lost its way.
const MOST_STEPS: u64 = 1_000_000;

fn numbers(list: &[i32]) -> String {
    let list: Vec<String> = list.iter().map(|n| minus(*n)).collect();
    list.join(", ")
}

/// With a proper minus sign.
fn minus(n: i32) -> String {
    n.to_string().replace('-', "\u{2212}")
}

/// Words in memory, from an address on.
fn words(cpu: &Machine, from: u32, count: usize) -> Vec<i32> {
    let places = (from..).step_by(4).take(count);
    places.map(|a| cpu.read(a, 4).unwrap_or(0) as i32).collect()
}

impl Try {
    /// What it asks for, in words.
    fn text(&self) -> String {
        let mut with = Vec::new();
        if !self.list.is_empty() {
            with.push(format!("the list {}", numbers(&self.list)));
        }
        if !self.with.is_empty() {
            with.push(
                self.with
                    .iter()
                    .map(|n| minus(*n))
                    .collect::<Vec<_>>()
                    .join(" and "),
            );
        }
        let name = &self.call;
        let with = match with.is_empty() {
            true => String::new(),
            false => format!(" for {}", with.join(" and ")),
        };
        match self.gives {
            Some(n) => format!("{name} gives {}{with}", minus(n)),
            None => format!("{name} makes {}{with}", numbers(&self.leaves)),
        }
    }

    /// Calls the function. If it doesn't do what it should, says why.
    fn run(&self, program: &Program) -> Result<(), String> {
        let name = &self.call;
        let Some(address) = program.labels.get(name) else {
            return Err(format!("There is no label {name}."));
        };
        let mut cpu = Machine::new(program);
        let list = (!self.list.is_empty()).then_some([LIST as i32, self.list.len() as i32]);
        let with = list.iter().flatten().chain(&self.with);
        for (register, value) in (10..18).zip(with) {
            cpu.set_register(register, *value as u32);
        }
        for (at, n) in (LIST..).step_by(4).zip(&self.list) {
            cpu.set_memory(at, 4, *n as u32);
        }
        // Something to recognise in the registers that it has to leave alone.
        let saved = || [8, 9].into_iter().chain(18..28);
        for r in saved() {
            cpu.set_register(r, 0x5a00 + u32::from(r));
        }
        let before = cpu.clone();
        cpu.go_to(*address);
        if !cpu.run(MOST_STEPS) {
            return Err("It didn't come to an end.".into());
        }
        match cpu.stop() {
            Some(Stop::End) => {}
            Some(Stop::Fault(why)) => return Err(why.clone()),
            Some(Stop::Forever) => return Err("It didn't come to an end.".into()),
            _ => return Err("It didn't return. A function ends with ret.".into()),
        }
        if let Some(want) = self.gives {
            let got = cpu.register(10) as i32;
            if got != want {
                return Err(format!("It gave {}.", minus(got)));
            }
        }
        if !self.leaves.is_empty() {
            let got = words(&cpu, LIST, self.leaves.len());
            if got != self.leaves {
                return Err(format!("It left {}.", numbers(&got)));
            }
        }
        let same = |r: u8| cpu.register(r) == before.register(r);
        if !same(2) {
            return Err("sp isn't back where it was. Add to it what you subtracted.".into());
        }
        match saved().find(|r| !same(*r)) {
            Some(r) => Err(format!(
                "It changed {} and didn't put the old number back.",
                REGISTERS[usize::from(r)]
            )),
            None => Ok(()),
        }
    }
}

impl ProgramTask {
    /// What there is to do, and how a program did that was run to its end.
    pub fn goals(&self, ran: Option<(&Program, &Machine)>) -> Vec<Goal> {
        let ended = ran.filter(|(_, cpu)| {
            matches!(cpu.stop(), Some(Stop::End | Stop::Exit(_) | Stop::Forever))
        });
        let mut out = Vec::new();
        let mut goal = |text: String, result: Option<Result<(), String>>| {
            let mut goal = Goal::new(text, matches!(result, Some(Ok(()))));
            goal.trouble = result.and_then(Result::err);
            out.push(goal);
        };
        for (register, want) in &self.gives {
            let name = REGISTERS[usize::from(*register)];
            let result = ended.map(|(_, cpu)| match cpu.register(*register) {
                got if got == *want => Ok(()),
                got => Err(format!("It was {}.", minus(got as i32))),
            });
            let want = minus(*want as i32);
            goal(format!("At the end, {name} is {want}"), result);
        }
        for (label, want) in &self.leaves {
            let result = ended.map(|(p, cpu)| {
                let Some(at) = p.labels.get(label) else {
                    return Err(format!("There is no label {label}."));
                };
                match words(cpu, *at, want.len()) {
                    got if got == *want => Ok(()),
                    got => Err(format!("It was {}.", numbers(&got))),
                }
            });
            let want = numbers(want);
            goal(format!("At the end, {label} in memory is {want}"), result);
        }
        if let Some(want) = &self.prints {
            let result = ended.map(|(_, cpu)| match cpu.output().trim() {
                got if got == want.trim() => Ok(()),
                "" => Err("It printed nothing.".into()),
                got => Err(format!("It printed {got}")),
            });
            goal(format!("It prints {}", want.trim()), result);
        }
        for op in &self.uses {
            let has = |p: &Program| {
                let mut all = p.code.iter().filter_map(|c| Instruction::decode(c.word));
                all.any(|i| i.op == *op)
            };
            let result = ended.map(|(p, _)| match has(p) {
                true => Ok(()),
                false => Err("It isn't in your program.".into()),
            });
            goal(format!("Use {}", op.name()), result);
        }
        for t in &self.tries {
            // Whatever happened to the program around it, or if there is none.
            goal(t.text(), ran.map(|(p, _)| t.run(p)));
        }
        if self.gives.is_empty()
            && self.leaves.is_empty()
            && self.prints.is_none()
            && self.tries.is_empty()
        {
            goal("Run it to the end".into(), ended.map(|_| Ok(())));
        }
        out
    }
}

/// Reads one instruction, as it is written in a program. Branches say how far
/// they go: `beq a0, a1, .+8`.
pub fn parse_instruction(text: &str) -> Result<Instruction, String> {
    let program = assemble(text).map_err(|p| p[0].text.clone())?;
    match &program.code[..] {
        [one] => Instruction::decode(one.word).ok_or_else(|| "That isn't an instruction.".into()),
        [] => Err("Type an instruction, such as add a0, a1, a2.".into()),
        _ => Err("That is more than one instruction.".into()),
    }
}

/// What is right about 32 bits that should become an instruction.
pub(crate) fn encoding_goals(target: &Instruction, word: u32) -> Vec<Goal> {
    let name = |r: u8| format!("x{r}, which is {}", REGISTERS[usize::from(r)]);
    let (op, want) = (target.op.name(), target.encode());
    let fields = target.fields();
    let parts = [
        (Part::Opcode, "opcode: the kind of instruction".to_owned()),
        (Part::Funct3, format!("funct3: the one for {op}")),
        (Part::Funct7, format!("funct7: the one for {op}")),
        (Part::Rd, format!("rd: {}", name(target.rd))),
        (Part::Rs1, format!("rs1: {}", name(target.rs1))),
        (Part::Rs2, format!("rs2: {}", name(target.rs2))),
        (Part::Imm, format!("The number is {}", minus(target.imm))),
    ];
    parts
        .into_iter()
        .filter_map(|(part, text)| {
            let mut mine = fields.iter().filter(|f| f.part == part).peekable();
            mine.peek()?;
            Some(Goal::new(text, mine.all(|f| f.of(word) == f.of(want))))
        })
        .collect()
}
