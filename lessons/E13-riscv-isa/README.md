# E13: Speaking RISC-V

**Part E: Computing blocks** · In ICLP: built-in RISC-V assembler + instruction simulator (no layout process needed) · ~5 hours total

> Goal: learn the language your CPU will speak. Understand RV32I instructions,
> their binary encoding, and write real assembly programs.

---

### E13.1: What is an instruction set? ✅
- **Duration:** ~20 min
- **Learning objectives:** Explain an ISA as the contract between software and
  hardware; why RISC-V is open, modular (base + extensions) and simple.
- **Concepts:** RISC vs CISC; registers vs memory; load/store architecture.
- **Check:** steps through a first program; quizzes

### E13.2: Registers and the RV32I programmer's model ✅
- **Duration:** ~15 min
- **Learning objectives:** x0–x31, x0 = 0, the PC; ABI names (zero, ra, sp, a0–a7, t0–t6, s0–s11).
- **Check:** quizzes, and a first program of the learner's own

### E13.3: Arithmetic and logic instructions ✅
- **Duration:** ~30 min
- **Hands-on:** In the built-in ISA simulator, run `add`, `sub`, `and`, `or`, `xor`,
  `sll`, `srl`, `sra`, `slt`, `sltu` and their immediate forms. Each maps to an
  ALU operation you built in E11. The UI shows the link.
- **Check:** small programs produce expected register values

### E13.4: Instruction encoding: R, I, S, B, U, J formats ✅
- **Duration:** ~40 min
- **Learning objectives:** Decode a 32-bit instruction into opcode, rd, funct3,
  rs1, rs2, funct7 and immediate; understand why fields sit in the same places across formats (simpler decoding hardware).
- **Hands-on:** Interactive encoder/decoder widget: click bits, see fields. Hand-encode
  `addi x1, x0, 5` → `0x00500093`.
- **Planned mistake:** a mis-ordered B-type immediate. The learner runs a loop with such a branch, which
  goes 2056 bytes back instead of 16, and then corrects its bits. (The scrambled immediate bits in B/J formats are a classic trap.)
- **Check:** encode 5, decode 5
- **Where this goes in the CPU:** these field positions become the wires of your instruction decoder (F14).

### E13.5: Memory: loads and stores ✅
- **Duration:** ~25 min
- **Hands-on:** `lw`, `sw`, `lb`, `lbu`, `lh`, `lhu`, `sb`, `sh`; byte addressing; little-endian.
- **Planned mistake:** a word at an address that isn't a multiple of 4.
- **Check:** programs, and what they leave in memory

### E13.6: Control flow: branches and jumps ✅
- **Duration:** ~30 min
- **Hands-on:** `beq`, `bne`, `blt`, `bge`, `bltu`, `bgeu`, `jal`, `jalr`; `lui`, `auipc`. Write a loop that sums 1..10.
- **Planned mistake:** a loop that goes on by one byte instead of one word. The learner corrects it.
- **Check:** a0 = 55; functions called with several numbers; the length of a text

### E13.7: Writing real programs ✅
- **Duration:** ~50 min
- **Hands-on:** Functions and the stack (calling convention); write: multiply by
  shift-and-add (RV32I has no multiply instruction), Fibonacci, bubble sort.
- **Planned mistake:** a function calls another one without saving `ra`, and never returns.
- **Check:** each function is called with test values

### E13.8: From C to RISC-V (taster) ✅
- **Duration:** ~20 min
- **Hands-on:** View small C functions alongside compiler-generated RV32I assembly (pre-generated examples, no toolchain needed).
- **Check:** quizzes, and a C function that the learner translates

### E13.9: Recap ✅
- **You can now:** read, encode and write RV32I assembly. Next, build the hardware that runs it.
