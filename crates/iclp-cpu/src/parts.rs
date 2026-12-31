// SPDX-License-Identifier: GPL-2.0-or-later
//! Tests for the parts of a processor, before there is a whole one. The errors say
//! what went wrong for which instruction.

use crate::Circuit;
use crate::ports::{drive, see};
use crate::{Cpu, Outcome};
use iclp_extract::CpuPartKind;
use iclp_riscv::{Format, Instruction, Op, assemble};
use iclp_sim::Level;

const CIRCLE: &str = "A signal goes round in a circle and never settles.";

/// Numbers that look random, but are always the same ones.
struct Random(u64);

impl Random {
    fn next(&mut self) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 16) as u32
    }
}

fn hex(n: u32) -> String {
    match n {
        0..10 => n.to_string(),
        _ => format!("0x{n:X}"),
    }
}

/// The wires of a pin, if there is one. Upper and lower case are the same.
fn find(c: &Circuit, name: &str) -> Option<Vec<usize>> {
    let mut all = c.pins.inputs.iter().chain(&c.pins.outputs);
    all.find(|p| p.name.eq_ignore_ascii_case(name))
        .map(|p| p.nets.clone())
}

fn pin(c: &Circuit, name: &str) -> Result<Vec<usize>, String> {
    find(c, name).ok_or_else(|| format!("There is no pin {name}."))
}

/// A pin that the circuit has to drive.
fn output(c: &Circuit, name: &str) -> Result<usize, String> {
    let nets = pin(c, name)?;
    match c.pins.inputs.iter().any(|p| p.nets == nets) {
        true => Err(format!("Nothing is joined to {name} yet.")),
        false => Ok(nets[0]),
    }
}

/// Sets every input to 0 and turns the circuit on.
fn begin(c: &mut Circuit) -> Result<(), String> {
    for net in c.pins.inputs.iter().flat_map(|p| &p.nets) {
        c.sim.set(*net, Some(false));
    }
    let mut random = Random(0x2545_F491_4F6C_DD1D);
    let on = c.sim.settle() && c.sim.power_on(|| random.next() & 1 == 1) && c.sim.settle();
    if on { Ok(()) } else { Err(CIRCLE.into()) }
}

/// Whether a circuit reads one instruction after the other from its instruction
/// memory, beginning at 0 after a reset.
pub fn fetches(circuit: &Circuit) -> Result<(), String> {
    let mut c = circuit.clone();
    let mut memories = c.parts.iter().filter(|p| p.kind == CpuPartKind::Program);
    let memory = memories
        .next()
        .ok_or("There is no instruction memory yet.")?;
    let bus = |name: &str| {
        memory
            .bus(name, 32)
            .ok_or_else(|| format!("The instruction memory needs all 32 wires {name}[31:0]."))
    };
    let (address, word) = (bus("A")?, bus("I")?);
    let [clock, reset] = [pin(&c, "CLK")?, pin(&c, "RST")?];
    begin(&mut c)?;
    let mut random = Random(7);
    // A second reset has to work as well, wherever the program is.
    for (part, count) in [40_u32, 5, 3].into_iter().enumerate() {
        let mut tick = |c: &mut Circuit| {
            // What was changed before has to arrive before the clock rises.
            let mut settled = c.sim.settle();
            for level in [true, false] {
                clock.iter().for_each(|n| c.sim.set(*n, Some(level)));
                settled &= c.sim.settle();
            }
            if !settled {
                return Err(CIRCLE.to_owned());
            }
            // The instructions shouldn't make any difference to this circuit.
            drive(&mut c.sim, &word, random.next());
            Ok(())
        };
        reset.iter().for_each(|n| c.sim.set(*n, Some(true)));
        tick(&mut c)?;
        reset.iter().for_each(|n| c.sim.set(*n, Some(false)));
        for i in 0..count {
            if !c.sim.settle() {
                return Err(CIRCLE.into());
            }
            let got = see(&c.sim, &address);
            if got.known() != Some(4 * i) {
                let when = match (i, part) {
                    (0, _) => "After a reset".to_owned(),
                    _ => format!("After address {}", hex(4 * i - 4)),
                };
                let got = got
                    .known()
                    .map_or("isn't clear".into(), |g| format!("is {}", hex(g)));
                return Err(format!(
                    "{when}, the address should be {}, but it {got}.",
                    hex(4 * i)
                ));
            }
            tick(&mut c)?;
        }
    }
    Ok(())
}

/// The pin that says that an instruction has its number in this format. The
/// others are 0, and all are for I.
fn chosen(format: Format) -> Option<&'static str> {
    match format {
        Format::S => Some("STORE"),
        Format::B => Some("BRANCH"),
        Format::J => Some("JAL"),
        Format::U => Some("UPPER"),
        _ => None,
    }
}

/// Whether a circuit puts the bits of the number in an instruction together. Its
/// pins are I31 to I7, STORE, BRANCH, JAL and UPPER for the format, and IMM31 to
/// IMM0. A pin for a format isn't needed if that one isn't asked for.
pub fn immediate(circuit: &Circuit, formats: &[Format]) -> Result<(), String> {
    let mut c = circuit.clone();
    let word: Vec<(u32, usize)> = (7..32)
        .map(|i| Ok((i, pin(&c, &format!("I{i}"))?[0])))
        .collect::<Result<_, String>>()?;
    let result: Vec<usize> = (0..32)
        .map(|i| output(&c, &format!("IMM{i}")))
        .collect::<Result<_, String>>()?;
    begin(&mut c)?;
    let mut random = Random(11);
    for format in formats {
        let (op, numbers): (Op, &[i32]) = match format {
            Format::S => (Op::Sw, &[-1, 1, 20, -2048, 2047]),
            Format::B => (Op::Beq, &[-2, 2, 8, 2048, -4096, 4094]),
            Format::J => (Op::Jal, &[-2, 2, 8, 2048, 4096, -1_048_576, 1_048_574]),
            Format::U => (Op::Lui, &[0x1000, -4096, i32::MIN, 0x1234_5000]),
            _ => (Op::Addi, &[-1, 1, 20, -2048, 2047]),
        };
        let own = chosen(*format);
        if let Some(name) = own {
            pin(&c, name)?;
        }
        let some = (0..20).map(|_| {
            let n = random.next() as i32;
            match format {
                Format::B => n >> 19 & !1,
                Format::J => n >> 11 & !1,
                Format::U => n & !0xFFF,
                _ => n >> 20,
            }
        });
        let some: Vec<i32> = some.collect();
        for imm in numbers.iter().copied().chain(some) {
            // The other fields shouldn't end up in the number.
            let other = random.next();
            let field = |at: u32| (other >> at & 31) as u8;
            let i = Instruction {
                op,
                rd: field(0),
                rs1: field(5),
                rs2: field(10),
                imm,
            };
            let bits = i.encode();
            for (bit, net) in &word {
                c.sim.set(*net, Some(bits >> bit & 1 == 1));
            }
            for f in [Format::S, Format::B, Format::J, Format::U] {
                let name = chosen(f).unwrap_or_default();
                for net in find(&c, name).unwrap_or_default() {
                    c.sim.set(net, Some(own == Some(name)));
                }
            }
            if !c.sim.settle() {
                return Err(CIRCLE.into());
            }
            let got = see(&c.sim, &result);
            if got.known() != Some(imm as u32) {
                let clear = got.known().map_or("isn't clear".into(), |g| {
                    format!("is 0x{g:08X}, which is {}", g as i32)
                });
                return Err(format!(
                    "For {i}, IMM should be 0x{:08X}, which is {imm}, but it {clear}.",
                    imm as u32
                ));
            }
        }
    }
    Ok(())
}

/// The signals that a control unit can have, in the order of [`signals`].
pub const SIGNALS: [&str; 15] = [
    "LOAD", "STORE", "BRANCH", "JAL", "JALR", "AUIPC", "LUI", "UPPER", "WE", "USE_RS2", "MATHS",
    "F2", "F1", "F0", "ALT",
];

/// What the [`SIGNALS`] should be for an instruction. `None` if it doesn't matter.
pub fn signals(op: Op) -> [Option<bool>; 15] {
    use Format::{B, I, J, R, S, U};
    let format = op.format();
    let (load, jalr) = (op.is_load(), op == Op::Jalr);
    // These two do nothing in this processor.
    let system = matches!(op, Op::Fence | Op::Ecall | Op::Ebreak);
    let maths = format == R || (format == I && !load && !jalr && !system);
    let funct3 = op.code().1;
    let alt = matches!(op, Op::Sub | Op::Sra | Op::Srai);
    let adds = load || jalr || matches!(format, S | U);
    // What the ALU does, if anyone looks at it. A branch compares.
    let f = |bit: u32| match () {
        () if maths => Some(funct3 >> bit & 1 == 1),
        () if adds => Some(false),
        // For beq and bne, either comparison will do.
        () if format == B && bit == 0 => (funct3 >= 4).then_some(funct3 >= 6),
        () if format == B => Some(bit == 1),
        () => None,
    };
    let second = match () {
        () if matches!(format, R | B) => Some(true),
        () if adds || maths => Some(false),
        () => None,
    };
    [
        Some(load),
        Some(format == S),
        Some(format == B),
        Some(format == J),
        Some(jalr),
        Some(op == Op::Auipc),
        Some(op == Op::Lui),
        Some(format == U),
        Some(!system && !matches!(format, S | B)),
        second,
        Some(maths),
        f(2),
        f(1),
        f(0),
        match () {
            () if maths => Some(alt),
            () if adds => Some(false),
            () => None,
        },
    ]
}

/// Whether a circuit gets some of the [`SIGNALS`] right for every instruction. Its
/// inputs are the bits of the instruction that it has pins for, such as I6 to I0
/// for the opcode.
pub fn controls(circuit: &Circuit, wanted: &[&str]) -> Result<(), String> {
    let mut c = circuit.clone();
    let mut outputs = Vec::new();
    for name in wanted {
        let place = SIGNALS.iter().position(|s| s == name);
        let place = place.ok_or_else(|| format!("There is no signal called {name}."))?;
        outputs.push((place, output(&c, name)?));
    }
    let word: Vec<(u32, usize)> = (0..32)
        .filter_map(|i| Some((i, find(&c, &format!("I{i}"))?[0])))
        .collect();
    begin(&mut c)?;
    let mut random = Random(13);
    for op in Op::ALL {
        for round in 0..4 {
            let r = match round {
                0 => 0,
                // Every bit of the number is 1 once.
                1 => u32::MAX,
                _ => random.next(),
            };
            let field = |at: u32| (r >> at & 31) as u8;
            let imm = match op.format() {
                _ if op.is_bare() => 0,
                _ if op.is_shift() => r as i32 & 31,
                Format::R => 0,
                Format::B => r as i32 >> 19 & !1,
                Format::J => r as i32 >> 11 & !1,
                Format::U => r as i32 & !0xFFF,
                _ => r as i32 >> 20,
            };
            let i = Instruction {
                op: *op,
                rd: field(0),
                rs1: field(5),
                rs2: field(10),
                imm,
            };
            let bits = i.encode();
            for (bit, net) in &word {
                c.sim.set(*net, Some(bits >> bit & 1 == 1));
            }
            if !c.sim.settle() {
                return Err(CIRCLE.into());
            }
            let want = signals(*op);
            for (place, net) in &outputs {
                let Some(want) = want[*place] else { continue };
                let got = c.sim.level(*net);
                if got.and_then(Level::bit) != Some(want) {
                    let got = got
                        .and_then(Level::bit)
                        .map_or("isn't clear".into(), |g| format!("is {}", u8::from(g)));
                    let text = match op.is_bare() {
                        true => op.name().to_owned(),
                        false => i.to_string(),
                    };
                    return Err(format!(
                        "For {text}, {} should be {}, but it {got}.",
                        SIGNALS[*place],
                        u8::from(want)
                    ));
                }
            }
        }
    }
    Ok(())
}

/// Instructions that a processor can be tested with while it is being built. Each
/// needs `addi`, and otherwise only what it is about.
pub const PROGRAMS: [(&str, &str); 6] = [
    ("numbers", include_str!("programs/numbers.s")),
    ("registers", include_str!("programs/registers.s")),
    ("memory", include_str!("programs/memory.s")),
    ("branches", include_str!("programs/branches.s")),
    ("jumps", include_str!("programs/jumps.s")),
    ("upper", include_str!("programs/upper.s")),
];

/// Whether a processor does one of the [`PROGRAMS`] right.
pub fn runs(circuit: &Circuit, program: &str) -> Result<(), String> {
    let mut all = PROGRAMS.iter();
    let (_, text) = all
        .find(|p| p.0 == program)
        .ok_or_else(|| format!("There is no program called {program}."))?;
    let program = assemble(text).map_err(|p| {
        let p: Vec<String> = p.iter().map(ToString::to_string).collect();
        p.join(" ")
    })?;
    let mut cpu = Cpu::new(circuit.clone(), &program)?;
    match cpu.run(2_000) {
        Some(Outcome::Done(_)) => Ok(()),
        Some(Outcome::Wrong(m)) if m.instruction.is_empty() => Err(m.what.clone()),
        Some(Outcome::Wrong(m)) => Err(format!("{}: {}", m.instruction, m.what)),
        Some(Outcome::Fault(why)) => Err(why.clone()),
        None => Err("The program never ends.".into()),
    }
}
