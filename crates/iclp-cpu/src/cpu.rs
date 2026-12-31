// SPDX-License-Identifier: GPL-2.0-or-later
use crate::Circuit;
use crate::expect::{Mistake, Reference, Write, difference, writes};
use crate::ports::{Ports, Seen, drive, see};
use iclp_riscv::{Instruction, MEMORY, Machine, Program, REGISTERS, Stop};
use iclp_sim::GateSim;

/// `addi x0, x0, 0`, which does nothing.
const NOTHING: u32 = 0x13;
/// The most clock cycles from an instruction to what it writes.
const DEEPEST: usize = 12;
/// How long a processor can do nothing before something must be wrong.
const PATIENCE: u64 = 40;
/// How often the memories can answer in one half of a cycle. Only a circuit whose
/// address depends on the data at that address needs more.
const ROUNDS: usize = 100;

const CIRCLE: &str = "A signal goes round in a circle and never settles.";

/// A processor's circuit that runs a program.
#[derive(Debug, Clone)]
pub struct Cpu {
    sim: GateSim,
    ports: Ports,
    memory: Vec<u8>,
    /// What was written to the registers, as far as it is known.
    registers: [Option<u32>; 32],
    /// How many bytes the program takes.
    size: u32,
    /// An instruction from ICLP instead of from the program.
    given: Option<u32>,
    reference: Reference,
    depth: usize,
    cycles: u64,
    /// The last cycle in which something was written.
    busy: u64,
    over: Option<Outcome>,
}

/// What happened in a clock cycle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cycle {
    /// Its number, from 1.
    pub number: u64,
    /// The address that the program counter had, if it was clear.
    pub pc: Option<u32>,
    /// The instruction that was read from there.
    pub instruction: Option<Instruction>,
    /// The register that was written, and its new value.
    pub register: Option<(u8, u32)>,
    /// Where something was written to memory, how many bytes, and their value.
    pub stored: Option<(u32, u32, u32)>,
}

/// How a program ended on a circuit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// The circuit did all that it should.
    Done(Stop),
    /// It did something else.
    Wrong(Mistake),
    /// The program itself doesn't work, on any processor.
    Fault(String),
}

/// Something that the circuit does while a cycle ends.
struct Now {
    pc: Seen,
    word: u32,
    /// To a register, and to memory.
    writes: [Option<Write>; 2],
}

impl Now {
    /// As others see it.
    fn cycle(&self, number: u64) -> Cycle {
        let written = |w: &Option<Write>| {
            let w = w.as_ref()?;
            Some((w.place.known()?, w.bytes, w.value.known()?))
        };
        Cycle {
            number,
            pc: self.pc.known(),
            instruction: Instruction::decode(self.word),
            register: written(&self.writes[0]).map(|(r, _, v)| (r as u8, v)),
            stored: written(&self.writes[1]).and_then(|(at, bytes, v)| Some((at, bytes?, v))),
        }
    }
}

/// `addi` from x0, for numbers below 2048.
fn load(register: u8, value: u32) -> u32 {
    value << 20 | u32::from(register) << 7 | 0x13
}

/// `lui`, for numbers whose last 12 bits are 0.
fn load_upper(register: u8, value: u32) -> u32 {
    value | u32::from(register) << 7 | 0x37
}

/// `addi` with the same register twice.
fn add(register: u8, value: u32) -> u32 {
    let r = u32::from(register);
    (value & 0xFFF) << 20 | r << 15 | r << 7 | 0x13
}

impl Cpu {
    /// Gets a circuit ready to run a program: turns it on, gives the registers the
    /// values that they start with, and resets it.
    pub fn new(circuit: Circuit, program: &Program) -> Result<Cpu, String> {
        let Circuit { sim, pins, parts } = circuit;
        let ports = Ports::new(&pins, &parts)?;
        let machine = Machine::new(program);
        let mut out = Cpu {
            sim,
            ports,
            memory: Vec::new(),
            registers: [None; 32],
            size: 4 * program.code.len() as u32,
            given: Some(NOTHING),
            reference: Reference::new(machine.clone()),
            depth: 0,
            cycles: 0,
            busy: 0,
            over: None,
        };
        out.memory = (0..MEMORY)
            .map(|at| machine.read(at, 1).unwrap_or(0) as u8)
            .collect();
        for pin in pins.inputs.iter().flat_map(|p| &p.nets) {
            out.sim.set(*pin, Some(false));
        }
        out.reset(true);
        out.settle()?;
        // Whatever is in the registers when the power comes on.
        let mut random = 0x2545_F491_4F6C_DD1D_u64;
        let on = out.sim.power_on(|| {
            random ^= random << 13;
            random ^= random >> 7;
            random ^= random << 17;
            random >> 32 & 1 == 1
        });
        if !on {
            return Err(CIRCLE.into());
        }
        out.settle()?;
        for _ in 0..2 {
            out.tick()?;
        }
        out.reset(false);
        out.settle()?;
        out.prepare(&machine, program)?;

        out.given = Some(NOTHING);
        out.reset(true);
        out.settle()?;
        for _ in 0..=out.depth {
            out.tick()?;
        }
        out.given = None;
        out.reset(false);
        for at in 0..MEMORY {
            out.memory[at as usize] = machine.read(at, 1).unwrap_or(0) as u8;
        }
        out.settle()?;
        let start = see(&out.sim, &out.ports.fetch[0]);
        if start.known() != Some(0) {
            let at = start
                .known()
                .map_or("isn't clear".into(), |a| format!("is 0x{a:X}"));
            return Err(format!(
                "After a reset, the address of the instruction memory should be 0, but it {at}."
            ));
        }
        out.end();
        Ok(out)
    }

    /// Fills the registers that the program reads, and measures how many cycles an
    /// instruction takes.
    fn prepare(&mut self, machine: &Machine, program: &Program) -> Result<(), String> {
        let mut read: Vec<u8> = Vec::new();
        for i in program
            .code
            .iter()
            .filter_map(|p| Instruction::decode(p.word))
        {
            read.extend([i.rs1, i.rs2]);
        }
        read.sort_unstable();
        read.dedup();
        read.retain(|r| *r > 0);
        if read.is_empty() {
            read.push(1);
        }
        for r in read {
            let value = machine.register(r);
            if value < 2048 {
                self.give(load(r, value), r, value)?;
                continue;
            }
            // addi can also subtract, so the upper part may need one more.
            let up = value.wrapping_add(0x800) & 0xFFFF_F000;
            self.give(load_upper(r, up), r, up)?;
            if up != value {
                self.give(add(r, value & 0xFFF), r, value)?;
            }
        }
        Ok(())
    }

    /// Hands the circuit one instruction, and waits until it writes to a register.
    fn give(&mut self, word: u32, register: u8, value: u32) -> Result<(), String> {
        self.given = Some(word);
        self.settle()?;
        let shown = Instruction::decode(word).map_or(String::new(), |i| i.to_string());
        let before = format!(
            "Before the program starts, ICLP gives the circuit the instruction {shown}, as the \
             program needs a value in {}.",
            REGISTERS[usize::from(register)]
        );
        for depth in 0..DEEPEST {
            let now = self.now();
            self.tick()?;
            self.given = Some(NOTHING);
            self.settle()?;
            let Some(got) = &now.writes[0] else { continue };
            let want = Write {
                place: Seen {
                    value: register.into(),
                    unclear: 0,
                },
                bytes: None,
                value: Seen { value, unclear: 0 },
            };
            if let Some(what) = difference(Some(&want), Some(got)) {
                return Err(format!("{before} {what}"));
            }
            self.depth = depth;
            self.registers[usize::from(register)] = Some(value);
            // The rest of the instruction may still be on its way.
            for _ in 0..depth {
                self.tick()?;
            }
            return Ok(());
        }
        Err(format!(
            "{before} But nothing was written to a register. Is WE of the registers 1?"
        ))
    }

    fn reset(&mut self, on: bool) {
        for net in &self.ports.reset {
            self.sim.set(*net, Some(on));
        }
    }

    /// Up to four bytes of the memory. There is nothing but zeros behind its end.
    fn look_up(&self, address: u32) -> u32 {
        let byte = |i: u32| {
            let at = address.wrapping_add(i) as usize;
            self.memory.get(at).copied().unwrap_or(0)
        };
        u32::from_le_bytes([0, 1, 2, 3].map(byte))
    }

    /// Lets the circuit and the memories answer each other until nothing changes.
    fn settle(&mut self) -> Result<(), String> {
        let mut last = None;
        for _ in 0..ROUNDS {
            if !self.sim.settle() {
                return Err(CIRCLE.into());
            }
            let address = see(&self.sim, &self.ports.fetch[0]);
            let word = self.given.unwrap_or_else(|| match address.known() {
                Some(at) if at < self.size => self.look_up(at & !3),
                _ => 0,
            });
            let at = see(&self.sim, &self.ports.data.address);
            let size = see(&self.sim, &self.ports.data.size);
            let all = self.look_up(at.value);
            let read = match size.value {
                0 => all as u8 as i8 as u32,
                1 => all as u16 as i16 as u32,
                4 => all & 0xFF,
                5 => all & 0xFFFF,
                _ => all,
            };
            let answers = (word, read);
            if last == Some(answers) {
                return Ok(());
            }
            last = Some(answers);
            drive(&mut self.sim, &self.ports.fetch[1], word);
            drive(&mut self.sim, &self.ports.data.read, read);
        }
        Err(CIRCLE.into())
    }

    /// What will be written when the clock rises.
    fn now(&self) -> Now {
        let see = |bus: &[usize]| see(&self.sim, bus);
        let (r, d) = (&self.ports.registers, &self.ports.data);
        // If it isn't clear whether something is written, it may be.
        let on = |net: usize| {
            see(&[net])
                != Seen {
                    value: 0,
                    unclear: 0,
                }
        };
        let number = see(&r.number);
        let register = (on(r.enable) && number.known() != Some(0)).then(|| Write {
            place: number,
            bytes: None,
            value: see(&r.value),
        });
        let bytes = match see(&d.size).value & 3 {
            0 => 1,
            1 => 2,
            _ => 4,
        };
        let memory = on(d.enable).then(|| Write {
            place: see(&d.address),
            bytes: Some(bytes),
            value: see(&d.write).low(8 * bytes),
        });
        Now {
            pc: see(&self.ports.fetch[0]),
            word: see(&self.ports.fetch[1]).value,
            writes: [register, memory],
        }
    }

    /// One clock cycle: up, and down again.
    fn tick(&mut self) -> Result<(), String> {
        let store = self.now().writes[1];
        for level in [true, false] {
            for net in &self.ports.clock {
                self.sim.set(*net, Some(level));
            }
            self.sim.settle();
            if let Some(w) = store.filter(|_| level) {
                let bytes = w.value.value.to_le_bytes();
                for i in 0..w.bytes.unwrap_or(0) {
                    let at = w.place.value.wrapping_add(i) as usize;
                    if let Some(byte) = self.memory.get_mut(at) {
                        *byte = bytes[i as usize];
                    }
                }
            }
            self.settle()?;
        }
        Ok(())
    }

    /// Runs one clock cycle. `None` if the program is over.
    pub fn step(&mut self) -> Option<Cycle> {
        if self.over.is_some() {
            return None;
        }
        let now = self.now();
        self.cycles += 1;
        let mistake = match self.depth {
            0 => self.at_once(&now),
            _ => self.in_order(&now),
        };
        let out = now.cycle(self.cycles);
        if let Some(m) = mistake {
            self.over = Some(Outcome::Wrong(m));
        } else if let Err(why) = self.tick() {
            self.over = Some(Outcome::Wrong(self.mistake(
                now.pc.value,
                String::new(),
                why,
            )));
        } else {
            if let Some((r, value)) = out.register {
                self.registers[usize::from(r)] = Some(value);
            }
            self.end();
        }
        Some(out)
    }

    /// Sees whether the program is over.
    fn end(&mut self) {
        if self.over.is_some() || !self.reference.is_finished() {
            return;
        }
        self.over = Some(match self.reference.fault() {
            Some(why) => Outcome::Fault(why.to_owned()),
            None => Outcome::Done(self.reference.machine.stop().cloned().unwrap_or(Stop::End)),
        });
    }

    fn mistake(&self, pc: u32, instruction: String, what: String) -> Mistake {
        Mistake {
            cycle: self.cycles,
            pc,
            instruction,
            what,
        }
    }

    /// Compares a cycle in which a whole instruction is done.
    fn at_once(&mut self, now: &Now) -> Option<Mistake> {
        let pc = self.reference.machine.pc();
        let shown = self.reference.machine.next();
        let shown = shown.map_or(String::new(), |i| i.to_string());
        if now.pc.known() != Some(pc) {
            let at = now.pc.known();
            let at = at.map_or("isn't clear".into(), |a| format!("is 0x{a:X}"));
            let before = self.reference.machine.last().map(|e| e.instruction);
            let before = before.map_or(String::new(), |i| format!(" after {i}"));
            let what = format!(
                "The address of the next instruction should be 0x{pc:X}{before}, but it {at}."
            );
            return Some(self.mistake(pc, shown, what));
        }
        let e = self.reference.step()?;
        let want = writes(&self.reference.machine, &e);
        for (want, got) in want.iter().zip(&now.writes) {
            if let Some(what) = difference(want.as_ref(), got.as_ref()) {
                return Some(self.mistake(pc, shown, what));
            }
        }
        None
    }

    /// Compares only what is written, in a processor that works on several
    /// instructions at the same time.
    fn in_order(&mut self, now: &Now) -> Option<Mistake> {
        // Reading ahead also finds out whether the program is over.
        for (to, got) in now.writes.iter().enumerate() {
            let due = self.reference.next(to).cloned();
            let Some(got) = got else { continue };
            let Some(due) = due else {
                let what = difference(None, Some(got)).unwrap_or_default();
                let what = format!("The program writes nothing more there. {what}");
                return Some(self.mistake(now.pc.value, String::new(), what));
            };
            if let Some(what) = difference(Some(&due.write), Some(got)) {
                return Some(self.mistake(due.pc, due.instruction, what));
            }
            self.reference.done(to);
            self.busy = self.cycles;
        }
        if self.cycles - self.busy <= PATIENCE {
            return None;
        }
        let mut late = [0, 1].into_iter();
        let due = late.find_map(|to| self.reference.next(to).cloned())?;
        let what = format!(
            "{} It has been waiting for {PATIENCE} cycles.",
            difference(Some(&due.write), None).unwrap_or_default()
        );
        Some(self.mistake(due.pc, due.instruction, what))
    }

    /// Runs up to `most` clock cycles. Returns how it ended, if it did.
    pub fn run(&mut self, most: u64) -> Option<&Outcome> {
        for _ in 0..most {
            if self.step().is_none() {
                break;
            }
        }
        self.over.as_ref()
    }

    /// The clock cycle that the circuit is in: the instruction that it works on, and
    /// what will be written when the clock rises. `None` if the program is over. If
    /// something went wrong, it is the cycle in which it did.
    pub fn present(&self) -> Option<Cycle> {
        match self.over {
            None => Some(self.now().cycle(self.cycles + 1)),
            Some(Outcome::Wrong(_)) => Some(self.now().cycle(self.cycles)),
            Some(_) => None,
        }
    }

    /// What the circuit has written to a register. `None` if it is one that the
    /// program hasn't used yet.
    pub fn register(&self, number: u8) -> Option<u32> {
        match number {
            0 => Some(0),
            n => *self.registers.get(usize::from(n))?,
        }
    }

    /// A byte of the memory for data, which the circuit has written to.
    pub fn read(&self, address: u32) -> Option<u8> {
        self.memory.get(address as usize).copied()
    }

    /// How it ended, if it did.
    pub fn outcome(&self) -> Option<&Outcome> {
        self.over.as_ref()
    }

    /// How many clock cycles the program has taken so far.
    pub fn cycles(&self) -> u64 {
        self.cycles
    }

    /// How many cycles later an instruction writes to a register: 0 if everything
    /// is done in one cycle.
    pub fn depth(&self) -> usize {
        self.depth
    }

    /// The reference processor, which has done the same so far. If the circuit
    /// works on several instructions at once, it can be a little ahead.
    pub fn reference(&self) -> &Machine {
        &self.reference.machine
    }

    /// The circuit.
    pub fn circuit(&self) -> &GateSim {
        &self.sim
    }
}
