// SPDX-License-Identifier: GPL-2.0-or-later
//! The instructions, and how they are written as 32 bits.

use std::fmt;

/// How the bits of an instruction are divided.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Format {
    /// Two registers go in, and one comes out.
    R,
    /// A register and a number of 12 bits go in.
    I,
    /// Stores a register.
    S,
    /// Compares two registers, and may go somewhere else.
    B,
    /// A number of 20 bits, for the upper end.
    U,
    /// Goes somewhere far.
    J,
}

impl Format {
    /// Its letter.
    pub fn letter(self) -> &'static str {
        match self {
            Format::R => "R",
            Format::I => "I",
            Format::S => "S",
            Format::B => "B",
            Format::U => "U",
            Format::J => "J",
        }
    }
}

macro_rules! ops {
    ($($op:ident $name:literal $format:ident $opcode:literal $f3:literal $f7:literal $about:literal;)*) => {
        /// What an instruction does.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum Op {
            $(#[doc = $about] $op,)*
        }

        impl Op {
            /// All of them.
            pub const ALL: &[Op] = &[$(Op::$op,)*];

            /// Its name in a program.
            pub fn name(self) -> &'static str {
                match self { $(Op::$op => $name,)* }
            }

            /// How its bits are divided.
            pub fn format(self) -> Format {
                match self { $(Op::$op => Format::$format,)* }
            }

            /// The bits that say which one it is: opcode, funct3 and funct7.
            /// Those that a format doesn't have are 0.
            pub fn code(self) -> (u32, u32, u32) {
                match self { $(Op::$op => ($opcode, $f3, $f7),)* }
            }
        }
    };
}

ops! {
    Lui "lui" U 0b0110111 0 0 "Loads a number into the upper 20 bits.";
    Auipc "auipc" U 0b0010111 0 0 "Adds a number to the upper 20 bits of the PC.";
    Jal "jal" J 0b1101111 0 0 "Jumps, and remembers where it came from.";
    Jalr "jalr" I 0b1100111 0b000 0 "Jumps to the address in a register.";
    Beq "beq" B 0b1100011 0b000 0 "Branches if two registers are equal.";
    Bne "bne" B 0b1100011 0b001 0 "Branches if they aren't equal.";
    Blt "blt" B 0b1100011 0b100 0 "Branches if the first is less.";
    Bge "bge" B 0b1100011 0b101 0 "Branches if the first is greater or equal.";
    Bltu "bltu" B 0b1100011 0b110 0 "Branches if the first is less, without signs.";
    Bgeu "bgeu" B 0b1100011 0b111 0 "Branches if it is greater or equal, without signs.";
    Lb "lb" I 0b0000011 0b000 0 "Loads a byte with a sign.";
    Lh "lh" I 0b0000011 0b001 0 "Loads two bytes with a sign.";
    Lw "lw" I 0b0000011 0b010 0 "Loads a word.";
    Lbu "lbu" I 0b0000011 0b100 0 "Loads a byte without a sign.";
    Lhu "lhu" I 0b0000011 0b101 0 "Loads two bytes without a sign.";
    Sb "sb" S 0b0100011 0b000 0 "Stores a byte.";
    Sh "sh" S 0b0100011 0b001 0 "Stores two bytes.";
    Sw "sw" S 0b0100011 0b010 0 "Stores a word.";
    Addi "addi" I 0b0010011 0b000 0 "Adds a number.";
    Slti "slti" I 0b0010011 0b010 0 "1 if the register is less than a number.";
    Sltiu "sltiu" I 0b0010011 0b011 0 "The same without signs.";
    Xori "xori" I 0b0010011 0b100 0 "XOR with a number.";
    Ori "ori" I 0b0010011 0b110 0 "OR with a number.";
    Andi "andi" I 0b0010011 0b111 0 "AND with a number.";
    Slli "slli" I 0b0010011 0b001 0 "Shifts left by a number.";
    Srli "srli" I 0b0010011 0b101 0 "Shifts right by a number.";
    Srai "srai" I 0b0010011 0b101 0b0100000 "Shifts right by a number, and keeps the sign.";
    Add "add" R 0b0110011 0b000 0 "Adds.";
    Sub "sub" R 0b0110011 0b000 0b0100000 "Subtracts.";
    Sll "sll" R 0b0110011 0b001 0 "Shifts left.";
    Slt "slt" R 0b0110011 0b010 0 "1 if the first is less.";
    Sltu "sltu" R 0b0110011 0b011 0 "The same without signs.";
    Xor "xor" R 0b0110011 0b100 0 "XOR.";
    Srl "srl" R 0b0110011 0b101 0 "Shifts right.";
    Sra "sra" R 0b0110011 0b101 0b0100000 "Shifts right, and keeps the sign.";
    Or "or" R 0b0110011 0b110 0 "OR.";
    And "and" R 0b0110011 0b111 0 "AND.";
    Fence "fence" I 0b0001111 0b000 0 "Waits for memory. With one processor, it does nothing.";
    Ecall "ecall" I 0b1110011 0b000 0 "Asks the system for something.";
    Ebreak "ebreak" I 0b1110011 0b000 0 "Pauses the program.";
}

impl Op {
    /// The one with this name.
    pub fn named(name: &str) -> Option<Op> {
        Op::ALL.iter().copied().find(|o| o.name() == name)
    }

    /// Whether it reads memory.
    pub fn is_load(self) -> bool {
        matches!(self, Op::Lb | Op::Lh | Op::Lw | Op::Lbu | Op::Lhu)
    }

    /// Whether it shifts by a number, which has only 5 bits.
    pub fn is_shift(self) -> bool {
        matches!(self, Op::Slli | Op::Srli | Op::Srai)
    }

    /// The operation of the ALU that it needs: its name, the three bits that
    /// choose it, and one more bit that turns ADD into SUB and SRL into SRA. None
    /// if it needs no ALU.
    pub fn alu(self) -> Option<(&'static str, u32, bool)> {
        let (_, f3, f7) = self.code();
        Some(match self {
            Op::Lui | Op::Fence | Op::Ecall | Op::Ebreak => return None,
            Op::Beq | Op::Bne => ("SUB", 0b000, true),
            Op::Blt | Op::Bge => ("SLT", 0b010, false),
            Op::Bltu | Op::Bgeu => ("SLTU", 0b011, false),
            // The first number is an address, or the PC.
            Op::Auipc | Op::Jal | Op::Jalr => ("ADD", 0b000, false),
            _ if self.is_load() || self.format() == Format::S => ("ADD", 0b000, false),
            _ => {
                let name = match (f3, f7) {
                    (0b000, 0) => "ADD",
                    (0b000, _) => "SUB",
                    (0b001, _) => "SLL",
                    (0b010, _) => "SLT",
                    (0b011, _) => "SLTU",
                    (0b100, _) => "XOR",
                    (0b101, 0) => "SRL",
                    (0b101, _) => "SRA",
                    (0b110, _) => "OR",
                    _ => "AND",
                };
                (name, f3, f7 != 0)
            }
        })
    }

    /// Whether it has neither registers nor numbers.
    pub fn is_bare(self) -> bool {
        matches!(self, Op::Fence | Op::Ecall | Op::Ebreak)
    }
}

/// The names of the registers from x0 to x31, as programs use them.
pub const REGISTERS: [&str; 32] = [
    "zero", "ra", "sp", "gp", "tp", "t0", "t1", "t2", "s0", "s1", "a0", "a1", "a2", "a3", "a4",
    "a5", "a6", "a7", "s2", "s3", "s4", "s5", "s6", "s7", "s8", "s9", "s10", "s11", "t3", "t4",
    "t5", "t6",
];

/// The number of a register, by either of its names: `a0` is `x10`.
pub fn register(name: &str) -> Option<u8> {
    if name == "fp" {
        return Some(8);
    }
    if let Some(at) = REGISTERS.iter().position(|r| *r == name) {
        return Some(at as u8);
    }
    let digits = name.strip_prefix('x')?;
    let plain = digits == "0" || !digits.starts_with(['0', '+']);
    digits.parse().ok().filter(|n| *n < 32 && plain)
}

/// One instruction. What its format doesn't have is 0.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Instruction {
    /// What it does.
    pub op: Op,
    /// The register that the result goes to.
    pub rd: u8,
    /// The first register that is read.
    pub rs1: u8,
    /// The second one.
    pub rs2: u8,
    /// The number in it. For `lui` and `auipc`, it is what is loaded or added, so
    /// the lowest 12 bits are 0. For branches, it is how far to go.
    pub imm: i32,
}

/// What some bits of an instruction are.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Part {
    /// The kind of instruction.
    Opcode,
    /// Where the result goes.
    Rd,
    /// Which one of its kind.
    Funct3,
    /// The first register.
    Rs1,
    /// The second register.
    Rs2,
    /// Which one of its kind, continued.
    Funct7,
    /// A piece of the number.
    Imm,
}

/// Neighbouring bits of an instruction that belong together.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Field {
    /// What they are.
    pub part: Part,
    /// The first bit, counted from the right.
    pub low: u32,
    /// How many there are.
    pub bits: u32,
    /// What they are called, such as `rs1` or `imm[4:1]`.
    pub name: String,
}

impl Field {
    /// What these bits are in an instruction.
    pub fn of(&self, word: u32) -> u32 {
        word >> self.low & ((1 << self.bits) - 1)
    }
}

/// Bits of the number: (where they are in the word, how many, where they
/// belong in the number).
fn pieces(format: Format) -> &'static [(u32, u32, u32)] {
    match format {
        Format::R => &[],
        Format::I => &[(20, 12, 0)],
        Format::S => &[(25, 7, 5), (7, 5, 0)],
        Format::B => &[(31, 1, 12), (25, 6, 5), (8, 4, 1), (7, 1, 11)],
        Format::U => &[(12, 20, 12)],
        Format::J => &[(31, 1, 20), (21, 10, 1), (20, 1, 11), (12, 8, 12)],
    }
}

/// How many bits the number has, with its sign.
fn width(format: Format) -> u32 {
    match format {
        Format::R => 0,
        Format::I | Format::S => 12,
        Format::B => 13,
        Format::U => 32,
        Format::J => 21,
    }
}

impl Instruction {
    /// Its 32 bits.
    pub fn encode(&self) -> u32 {
        let (opcode, f3, f7) = self.op.code();
        match self.op {
            Op::Ebreak => return opcode | 1 << 20,
            Op::Ecall => return opcode,
            _ => {}
        }
        let format = self.op.format();
        let mut imm = self.imm as u32;
        if self.op.is_shift() {
            imm = imm & 31 | f7 << 5;
        }
        let mut word = opcode;
        for (at, bits, from) in pieces(format) {
            word |= (imm >> from & ((1 << bits) - 1)) << at;
        }
        let (rd, rs1, rs2) = (self.rd.into(), self.rs1.into(), self.rs2.into());
        let [rd, rs1, rs2]: [u32; 3] = [rd, rs1, rs2];
        if !matches!(format, Format::S | Format::B) {
            word |= rd << 7;
        }
        if !matches!(format, Format::U | Format::J) {
            word |= rs1 << 15 | f3 << 12;
        }
        if matches!(format, Format::R | Format::S | Format::B) {
            word |= rs2 << 20;
        }
        if format == Format::R {
            word |= f7 << 25;
        }
        word
    }

    /// Reads 32 bits. None if RV32I has no such instruction.
    pub fn decode(word: u32) -> Option<Instruction> {
        let (opcode, f3, f7) = (word & 0x7f, word >> 12 & 7, word >> 25);
        let op = match word {
            0x0000_0073 => Op::Ecall,
            0x0010_0073 => Op::Ebreak,
            _ => Op::ALL.iter().copied().find(|op| {
                let (o, a, b) = op.code();
                let is_right = match op.format() {
                    Format::R => (f3, f7) == (a, b),
                    Format::I if op.is_shift() => (f3, f7) == (a, b),
                    Format::I | Format::S | Format::B => f3 == a,
                    Format::U | Format::J => true,
                };
                o == opcode && is_right && !matches!(op, Op::Ecall | Op::Ebreak)
            })?,
        };
        let format = op.format();
        let mut imm = 0;
        for (at, bits, to) in pieces(format) {
            imm |= (word >> at & ((1 << bits) - 1)) << to;
        }
        let unused = 32 - width(format).max(1);
        let mut out = Instruction {
            op,
            rd: (word >> 7 & 31) as u8,
            rs1: (word >> 15 & 31) as u8,
            rs2: (word >> 20 & 31) as u8,
            imm: ((imm << unused) as i32) >> unused,
        };
        if op.is_shift() {
            out.imm &= 31;
        }
        if matches!(op, Op::Ecall | Op::Ebreak) {
            out.imm = 0;
        }
        if matches!(format, Format::S | Format::B) {
            out.rd = 0;
        }
        if matches!(format, Format::U | Format::J) {
            out.rs1 = 0;
        }
        if !matches!(format, Format::R | Format::S | Format::B) {
            out.rs2 = 0;
        }
        Some(out)
    }

    /// What each of its bits is for, from the left.
    pub fn fields(&self) -> Vec<Field> {
        let format = self.op.format();
        let mut out = vec![(Part::Opcode, 0, 7, "opcode".to_owned())];
        for (at, bits, from) in pieces(format) {
            let name = match bits {
                _ if self.op.is_shift() => continue,
                1 => format!("imm[{from}]"),
                _ => format!("imm[{}:{from}]", from + bits - 1),
            };
            out.push((Part::Imm, *at, *bits, name));
        }
        if self.op.is_shift() {
            out.push((Part::Imm, 20, 5, "shamt".into()));
        }
        if !matches!(format, Format::S | Format::B) {
            out.push((Part::Rd, 7, 5, "rd".into()));
        }
        if !matches!(format, Format::U | Format::J) {
            out.push((Part::Funct3, 12, 3, "funct3".into()));
            out.push((Part::Rs1, 15, 5, "rs1".into()));
        }
        if matches!(format, Format::R | Format::S | Format::B) {
            out.push((Part::Rs2, 20, 5, "rs2".into()));
        }
        if format == Format::R || self.op.is_shift() {
            out.push((Part::Funct7, 25, 7, "funct7".into()));
        }
        out.sort_by_key(|f| std::cmp::Reverse(f.1));
        let field = |(part, low, bits, name)| Field {
            part,
            low,
            bits,
            name,
        };
        out.into_iter().map(field).collect()
    }

    /// What it does, in plain words. `pc` is its address.
    pub fn meaning(&self, pc: u32) -> String {
        let name = |r: u8| REGISTERS[usize::from(r)];
        let (rd, a, b) = (name(self.rd), name(self.rs1), name(self.rs2));
        let imm = self.imm;
        let to = || format!("0x{:X}", pc.wrapping_add(imm as u32));
        let place = match imm {
            0 => format!("the address in {a}"),
            n if n < 0 => format!("the address in {a}, minus {}", n.unsigned_abs()),
            n => format!("the address in {a}, plus {n}"),
        };
        let no_sign = "without looking at signs";
        let text = match self.op {
            Op::Lui => format!("Puts 0x{imm:X} in {rd}."),
            Op::Auipc => format!("Adds 0x{imm:X} to the PC, and puts the sum in {rd}."),
            Op::Jal if self.rd == 0 => return format!("Goes to {}.", to()),
            Op::Jal => {
                return format!(
                    "Goes to {}, and puts the address to return to in {rd}.",
                    to()
                );
            }
            Op::Jalr if self.rd == 0 && self.rs1 == 1 && imm == 0 => {
                return "Returns: goes to the address in ra.".into();
            }
            Op::Jalr if self.rd == 0 => return format!("Goes to {place}."),
            Op::Jalr => {
                return format!("Goes to {place}, and puts the address to return to in {rd}.");
            }
            Op::Beq => format!("Goes to {} if {a} and {b} are equal.", to()),
            Op::Bne => format!("Goes to {} if {a} and {b} are not equal.", to()),
            Op::Blt => format!("Goes to {} if {a} is less than {b}.", to()),
            Op::Bge => format!("Goes to {} if {a} is at least {b}.", to()),
            Op::Bltu => format!("Goes to {} if {a} is less than {b}, {no_sign}.", to()),
            Op::Bgeu => format!("Goes to {} if {a} is at least {b}, {no_sign}.", to()),
            Op::Lw => format!("Reads the word at {place}, into {rd}."),
            Op::Lh => format!("Reads two bytes with a sign at {place}, into {rd}."),
            Op::Lhu => format!("Reads two bytes at {place}, into {rd}."),
            Op::Lb => format!("Reads the byte with a sign at {place}, into {rd}."),
            Op::Lbu => format!("Reads the byte at {place}, into {rd}."),
            Op::Sw => format!("Writes {b} to {place}."),
            Op::Sh => format!("Writes the lower two bytes of {b} to {place}."),
            Op::Sb => format!("Writes the lowest byte of {b} to {place}."),
            Op::Addi if self.rd == 0 && self.rs1 == 0 && imm == 0 => {
                return "Does nothing.".into();
            }
            Op::Addi if self.rs1 == 0 => format!("Puts {imm} in {rd}."),
            Op::Addi if imm == 0 => format!("Copies {a} to {rd}."),
            Op::Addi if imm < 0 => {
                let less = imm.unsigned_abs();
                format!("Subtracts {less} from {a}, and puts the result in {rd}.")
            }
            Op::Addi => format!("Adds {imm} to {a}, and puts the sum in {rd}."),
            Op::Slti => format!("Puts 1 in {rd} if {a} is less than {imm}, and 0 if not."),
            Op::Sltiu => format!(
                "Puts 1 in {rd} if {a} is less than {}, {no_sign}, and 0 if not.",
                imm as u32
            ),
            Op::Xori if imm == -1 => format!("Flips every bit of {a}, into {rd}."),
            Op::Xori => format!("Puts {a} XOR {imm} in {rd}."),
            Op::Ori => format!("Puts {a} OR {imm} in {rd}."),
            Op::Andi => format!("Puts {a} AND {imm} in {rd}."),
            Op::Slli => format!("Shifts {a} left by {imm}, into {rd}."),
            Op::Srli => format!("Shifts {a} right by {imm}, into {rd}."),
            Op::Srai => format!("Shifts {a} right by {imm} and keeps the sign, into {rd}."),
            Op::Add => format!("Adds {a} and {b}, and puts the sum in {rd}."),
            Op::Sub => format!("Subtracts {b} from {a}, and puts the result in {rd}."),
            Op::Sll => format!("Shifts {a} left by {b}, into {rd}."),
            Op::Srl => format!("Shifts {a} right by {b}, into {rd}."),
            Op::Sra => format!("Shifts {a} right by {b} and keeps the sign, into {rd}."),
            Op::Slt => format!("Puts 1 in {rd} if {a} is less than {b}, and 0 if not."),
            Op::Sltu => {
                format!("Puts 1 in {rd} if {a} is less than {b}, {no_sign}, and 0 if not.")
            }
            Op::Xor => format!("Puts {a} XOR {b} in {rd}."),
            Op::Or => format!("Puts {a} OR {b} in {rd}."),
            Op::And => format!("Puts {a} AND {b} in {rd}."),
            Op::Fence => return "Waits for memory. With one processor, it does nothing.".into(),
            Op::Ecall => return "Asks the system for what a7 says.".into(),
            Op::Ebreak => return "Pauses the program.".into(),
        };
        let format = self.op.format();
        let throws_away = self.rd == 0 && !matches!(format, Format::B | Format::S);
        match throws_away {
            true => format!("{text} x0 stays 0, so this has no effect."),
            false => text,
        }
    }
}

impl fmt::Display for Instruction {
    /// The way it is written in a program.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = |r: u8| REGISTERS[usize::from(r)];
        let (rd, a, b) = (name(self.rd), name(self.rs1), name(self.rs2));
        let (op, imm) = (self.op.name(), self.imm);
        if self.op.is_bare() {
            return f.write_str(op);
        }
        match self.op.format() {
            Format::R => write!(f, "{op} {rd}, {a}, {b}"),
            Format::I if self.op.is_load() || self.op == Op::Jalr => {
                write!(f, "{op} {rd}, {imm}({a})")
            }
            Format::I => write!(f, "{op} {rd}, {a}, {imm}"),
            Format::S => write!(f, "{op} {b}, {imm}({a})"),
            Format::B => write!(f, "{op} {a}, {b}, .{imm:+}"),
            Format::U => write!(f, "{op} {rd}, 0x{:x}", imm as u32 >> 12),
            Format::J => write!(f, "{op} {rd}, .{imm:+}"),
        }
    }
}
