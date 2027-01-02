// SPDX-License-Identifier: GPL-2.0-or-later
//! Programs, from their text to their results. That every bit is the same as GNU's,
//! and every result the same as QEMU's, is checked by `check_riscv_with_gnu.py`.

use iclp_riscv::{DATA, Instruction, MEMORY, Machine, Op, Part, Stop, assemble, register};
use proptest::prelude::*;

const EXAMPLES: [(&str, &str, &str); 6] = [
    ("sum", include_str!("../../../examples/programs/sum.s"), ""),
    (
        "hello",
        include_str!("../../../examples/programs/hello.s"),
        "Hello from RISC-V!\n",
    ),
    (
        "multiply",
        include_str!("../../../examples/programs/multiply.s"),
        "5535",
    ),
    (
        "fibonacci",
        include_str!("../../../examples/programs/fibonacci.s"),
        "0 1 1 2 3 5 8 13 21 34 55 89 144 233 377 610 987 1597 2584 4181 ",
    ),
    (
        "sort",
        include_str!("../../../examples/programs/sort.s"),
        "-3 0 5 7 19 23 42 88 ",
    ),
    (
        "gcd",
        include_str!("../../../examples/programs/gcd.s"),
        "21",
    ),
];

fn load(text: &str) -> Machine {
    Machine::new(&assemble(text).unwrap_or_else(|p| panic!("{p:?}")))
}

fn ran(text: &str) -> Machine {
    let mut cpu = load(text);
    assert!(cpu.run(10_000), "it doesn't end");
    cpu
}

/// What is wrong with a program of one line.
fn wrong(text: &str) -> String {
    let problems = assemble(text).unwrap_err();
    assert_eq!(problems.len(), 1, "{problems:?}");
    problems[0].text.clone()
}

fn word(text: &str) -> u32 {
    assemble(text).unwrap().code[0].word
}

#[test]
fn the_examples_work() {
    for (name, text, output) in EXAMPLES {
        let cpu = ran(text);
        assert!(
            matches!(cpu.stop(), Some(Stop::End | Stop::Exit(0))),
            "{name}: {:?}",
            cpu.stop()
        );
        assert_eq!(cpu.output(), output, "{name}");
    }
    assert_eq!(ran(EXAMPLES[0].1).register(10), 55);
}

#[test]
fn instructions_have_the_bits_of_the_risc_v_manual() {
    assert_eq!(word("addi x1, x0, 5"), 0x0050_0093);
    assert_eq!(word("add x5, x6, x7"), 0x0073_02b3);
    assert_eq!(word("sub a0, a1, a2"), 0x40c5_8533);
    assert_eq!(word("lw t0, -4(sp)"), 0xffc1_2283);
    assert_eq!(word("sw ra, 12(sp)"), 0x0011_2623);
    assert_eq!(word("beq x0, x0, .-4\n"), 0xfe00_0ee3);
    assert_eq!(word("jal x0, .+2048"), 0x0010_006f);
    assert_eq!(word("lui a0, 0xfffff"), 0xffff_f537);
    assert_eq!(word("srai a0, a0, 31"), 0x41f5_5513);
    assert_eq!(word("ebreak"), 0x0010_0073);
}

#[test]
fn what_is_not_an_instruction_is_refused() {
    // Nothing, all ones, and a multiplication, which RV32I doesn't have.
    for word in [0, u32::MAX, 0x02b5_0533, 0x4000_1013] {
        assert_eq!(Instruction::decode(word), None, "{word:08x}");
    }
}

#[test]
fn the_fields_cover_every_bit_once() {
    for op in Op::ALL {
        let mut i = Instruction::decode(word("nop")).unwrap();
        i.op = *op;
        let fields = i.fields();
        let mut next = 32;
        for f in &fields {
            assert_eq!(f.low + f.bits, next, "{}: {fields:?}", op.name());
            next = f.low;
        }
        assert_eq!(next, 0);
    }
    let i = Instruction::decode(word("beq a0, a1, .+8")).unwrap();
    let names: Vec<String> = i.fields().into_iter().map(|f| f.name).collect();
    let all = "imm[12] imm[10:5] rs2 rs1 funct3 imm[4:1] imm[11] opcode";
    assert_eq!(names.join(" "), all);
    let rs1 = i.fields().into_iter().find(|f| f.part == Part::Rs1);
    assert_eq!(rs1.unwrap().of(i.encode()), 10);
}

#[test]
fn registers_have_two_names() {
    assert_eq!(register("a0"), Some(10));
    assert_eq!(register("x10"), Some(10));
    assert_eq!((register("fp"), register("s0")), (Some(8), Some(8)));
    for bad in ["x32", "x01", "x+1", "x", "a8", "A0", ""] {
        assert_eq!(register(bad), None, "{bad}");
    }
}

#[test]
fn mistakes_are_explained() {
    for (text, part) in [
        ("add a0, a1, 5", "use addi"),
        ("sub a0, a1, 5", "Use addi with"),
        ("addi a0, a1, a2", "use add"),
        ("sltiu a0, a1, a2", "use sltu"),
        ("addi a0, a0, 2048", "12 bits"),
        ("lw a0, a1", "Write 0(a1)"),
        ("lw a0, 2048(sp)", "12 bits"),
        ("sw a0, here\n.data\nhere:", "sw a0, here, t0"),
        ("sw t1, here, t1\n.data\nhere:", "another register"),
        ("mul a0, a1, a2", "isn't part of RV32I"),
        ("ld a0, 0(a1)", "64 bits"),
        ("adi a0, a0, 1", "Did you mean add"),
        ("loop:\nj lop", "Did you mean loop?"),
        ("li a0, there", "use la"),
        ("li a0", "Write it like this: li a0, 5"),
        ("add a0, a1", "Write it like this: add a0, a1, a2"),
        ("li b0, 1", "not a register"),
        ("li A0, 1", "small letters"),
        ("a:\na:", "two labels"),
        ("slli a0, a0, 32", "0 to 31"),
        ("lui a0, 0x100000", "20 bits"),
        ("li a0, 0x1ffffffff", "32 bits"),
        ("j 1f", "no label 1: after"),
        (".string \"a\"", "Put .data before"),
        (".data\nnop", "Put .text before"),
        (".data\n.string hello", "in quotes"),
        (".wrd 5", "doesn't know .wrd"),
        ("li a0, 'ab'", "one character"),
        ("li a0, 5 6", "comma"),
        ("beq a0, a1, 3", "odd address"),
        ("beq a0, a1, far\n.space", "far"),
    ] {
        let problems = assemble(text).unwrap_err();
        assert!(problems[0].text.contains(part), "{text}: {problems:?}");
    }
    // The lines are counted right, whatever is on them.
    let text = "/* one\ntwo */ nop\n\n# three\nnop; oops\n";
    let problems = assemble(text).unwrap_err();
    assert_eq!((problems.len(), problems[0].line), (1, 5));
    assert!(wrong("nop\nmv a0").contains("mv a0, a1"));
    assert!(assemble("").unwrap().code.is_empty());
}

#[test]
fn far_branches_are_refused() {
    let nops = "nop\n".repeat(1022);
    assert!(assemble(&format!("beqz a0, end\n{nops}end:")).is_ok());
    let text = format!("beqz a0, end\n{nops}nop\nend:");
    assert!(wrong(&text).contains("Branch around a j"));
    assert!(wrong(&"nop\n".repeat(2049)).contains("too long"));
}

#[test]
fn data_is_put_in_place() {
    let text = ".data\na: .byte 1, -1, 'A'\nb: .word 0x12345678, b\nc: .half 7\n.text\nlw a0, b\n\
                la a1, c\nlhu a2, 0(a1)\nlb a3, a+1\nlbu a4, a+1\nlw a5, b+4";
    let program = assemble(text).unwrap();
    // A word begins at a multiple of 4, and so does its label.
    assert_eq!(program.labels["b"], DATA + 4);
    let cpu = ran(text);
    let got = [10, 12, 13, 14, 15].map(|r| cpu.register(r));
    assert_eq!(got, [0x1234_5678, 7, u32::MAX, 255, DATA + 4]);
    // The lowest byte comes first.
    assert_eq!(cpu.read(DATA + 4, 1), Some(0x78));
    assert_eq!(cpu.read(MEMORY - 2, 4), None);
}

#[test]
fn programs_end_in_different_ways() {
    let stop = |text: &str| ran(text).stop().cloned().unwrap();
    assert_eq!(stop("nop"), Stop::End);
    assert_eq!(stop(""), Stop::End);
    assert_eq!(stop("li a0, 3\nli a7, 93\necall\nnop"), Stop::Exit(3));
    assert_eq!(stop("end: j end"), Stop::Forever);
    assert_eq!(stop("end: beqz x0, end"), Stop::Forever);
    // The last `ret` of a program goes to its end.
    assert_eq!(stop("li a0, 1\nret\nnop"), Stop::End);
    for (text, part) in [
        ("lw a0, 2(x0)", "multiple of 4"),
        ("lw a0, 0(sp)", "no memory there"),
        ("sw x0, 0(x0)", "the program itself"),
        ("li t0, 0x3000\njr t0", "no instruction"),
        (".word 0", "is not an instruction"),
        ("li a7, 99\necall", "a7 is 99"),
        ("li a7, 34\na: ecall\nj a", "printed too much"),
    ] {
        let mut cpu = load(text);
        cpu.run(1_000_000);
        let Some(Stop::Fault(why)) = cpu.stop() else {
            panic!("{text}: {:?}", cpu.stop());
        };
        assert!(why.contains(part), "{text}: {why}");
    }
}

#[test]
fn a_pause_can_be_left() {
    let mut cpu = load("li a0, 1\nebreak\nli a0, 2");
    assert!(cpu.run(100));
    assert_eq!((cpu.stop(), cpu.register(10)), (Some(&Stop::Break), 1));
    assert!(cpu.run(100));
    assert_eq!((cpu.stop(), cpu.register(10)), (Some(&Stop::End), 2));
}

#[test]
fn x0_stays_0() {
    let cpu = ran("li x0, 5\naddi x0, x0, 1\nmv a0, x0");
    assert_eq!((cpu.register(0), cpu.register(10)), (0, 0));
}

#[test]
fn everything_can_be_taken_back() {
    for (name, text, _) in EXAMPLES {
        let start = load(text);
        let mut cpu = start.clone();
        let mut states = Vec::new();
        let state = |c: &Machine| {
            let memory: Vec<_> = (0..MEMORY / 4).map(|a| c.read(4 * a, 4)).collect();
            let registers: Vec<u32> = (0..32).map(|r| c.register(r)).collect();
            (memory, registers, c.pc(), c.output().to_owned(), c.steps())
        };
        for _ in 0..60 {
            states.push(state(&cpu));
            cpu.step();
        }
        states.truncate(cpu.steps() as usize);
        while let Some(before) = states.pop() {
            assert!(cpu.step_back());
            assert_eq!(state(&cpu), before, "{name}");
        }
        assert!(!cpu.step_back());
        assert_eq!(state(&cpu), state(&start));
    }
}

#[test]
fn every_instruction_says_what_it_does() {
    let says = |text: &str| {
        let i = Instruction::decode(word(text)).unwrap();
        i.meaning(0x100)
    };
    assert_eq!(
        says("add x5, x6, x7"),
        "Adds t1 and t2, and puts the sum in t0."
    );
    assert_eq!(
        says("addi sp, sp, -16"),
        "Subtracts 16 from sp, and puts the result in sp."
    );
    assert_eq!(
        says("beq a0, a1, .+8"),
        "Goes to 0x108 if a0 and a1 are equal."
    );
    assert_eq!(
        says("lw a0, 0(a1)"),
        "Reads the word at the address in a1, into a0."
    );
    assert!(says("add x0, a0, a1").ends_with("so this has no effect."));
}

fn any_instruction() -> impl Strategy<Value = Instruction> {
    let op = proptest::sample::select(Op::ALL);
    (op, 0..32_u8, 0..32_u8, 0..32_u8, any::<i32>()).prop_map(|(op, rd, rs1, rs2, imm)| {
        let made = Instruction {
            op,
            rd,
            rs1,
            rs2,
            imm,
        };
        // Leaves out what its format has no room for.
        Instruction::decode(made.encode()).expect("every instruction can be read")
    })
}

proptest! {
    #[test]
    fn instructions_survive_being_written_and_read(i in any_instruction()) {
        prop_assert_eq!(Instruction::decode(i.encode()), Some(i));
        // Its text gives the same bits. In front of it is room to jump back to.
        let far = matches!(i.op, Op::Beq | Op::Bne | Op::Blt | Op::Bge | Op::Bltu | Op::Bgeu | Op::Jal);
        prop_assume!(i.op != Op::Fence && (!far || i.imm > 0));
        let text = i.to_string();
        prop_assert_eq!(assemble(&text).map(|p| p.code[0].word), Ok(i.encode()), "{}", text);
        prop_assert!(!i.meaning(0).is_empty());
    }

    #[test]
    fn no_word_or_text_is_a_crash(word in any::<u32>(), text in "[a-z0-9 ,.:()'\"%\\\\#/*\n+-]{0,60}") {
        if let Some(i) = Instruction::decode(word) {
            prop_assert_eq!(i.encode() & 0x7f, word & 0x7f);
            i.fields();
            i.meaning(word);
        }
        if let Ok(p) = assemble(&text) {
            Machine::new(&p).run(100);
        }
        if let Ok(p) = assemble(&format!(".data\n{text}\n.text\nli a0, {text}")) {
            Machine::new(&p).run(100);
        }
    }
}

#[test]
fn the_alu_does_what_funct3_says() {
    let alu = |name| Op::named(name).unwrap().alu();
    assert_eq!(alu("add"), Some(("ADD", 0, false)));
    assert_eq!(alu("sub"), Some(("SUB", 0, true)));
    assert_eq!(alu("srai"), Some(("SRA", 5, true)));
    assert_eq!(alu("sltiu"), Some(("SLTU", 3, false)));
    assert_eq!(alu("bge"), Some(("SLT", 2, false)));
    // Addresses are added, whatever is at them.
    assert_eq!(alu("sh"), Some(("ADD", 0, false)));
    assert_eq!(alu("lui"), None);
}

#[test]
fn a_function_can_be_called_from_outside() {
    let p = assemble("li a0, 9\ntwice: lw a0, 0(a0)\nadd a0, a0, a0\nret").unwrap();
    let mut m = Machine::new(&p);
    assert!(m.set_memory(0x8000, 4, 21));
    assert!(!m.set_memory(0, 4, 0), "the program is there");
    assert!(!m.set_memory(0xfffe, 4, 0), "it ends there");
    m.set_register(10, 0x8000);
    m.go_to(p.labels["twice"]);
    assert!(m.run(100));
    assert_eq!((m.register(10), m.stop()), (42, Some(&Stop::End)));
}
