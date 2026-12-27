// SPDX-License-Identifier: GPL-2.0-or-later
// A RISC-V processor (RV32I) that does one instruction in every clock cycle. It is made
// of the blocks from the Academy: the ALU, the registers and the program counter.
//
//     iclp-cli run examples/programs/sum.s --on examples/verilog/riscv32.v
//
// ICLP has the two memories, with the program and its data in them.
module riscv32(input CLK, input RST);
  wire [31:0] PC, NEXT, I, IMM, RS1, RS2, A, B, Y, Q, D;

  // Fetch: where the instruction is, and what it says.
  reg_bit pc[31:0](.D(NEXT), .EN(1'b1), .RST(RST), .CLK(CLK), .Q(PC));
  instruction_memory imem(.A(PC), .I(I));

  // Decode: which kind of instruction it is.
  wire [2:0] F3 = I[14:12];
  wire LOW   = I[0] & I[1];
  wire LOAD  = LOW & ~I[6] & ~I[5] & ~I[4] & ~I[3] & ~I[2];
  wire OPIMM = LOW & ~I[6] & ~I[5] &  I[4] & ~I[3] & ~I[2];
  wire AUIPC = LOW & ~I[6] & ~I[5] &  I[4] & ~I[3] &  I[2];
  wire STORE = LOW & ~I[6] &  I[5] & ~I[4] & ~I[3] & ~I[2];
  wire OP    = LOW & ~I[6] &  I[5] &  I[4] & ~I[3] & ~I[2];
  wire LUI   = LOW & ~I[6] &  I[5] &  I[4] & ~I[3] &  I[2];
  wire BRANCH = LOW & I[6] &  I[5] & ~I[4] & ~I[3] & ~I[2];
  wire JALR  = LOW &  I[6] &  I[5] & ~I[4] & ~I[3] &  I[2];
  wire JAL   = LOW &  I[6] &  I[5] & ~I[4] &  I[3] &  I[2];

  // The number in the instruction. Its bits are spread out in five ways.
  wire [31:0] IMM_I = {{21{I[31]}}, I[30:20]};
  wire [31:0] IMM_S = {{21{I[31]}}, I[30:25], I[11:7]};
  wire [31:0] IMM_B = {{20{I[31]}}, I[7], I[30:25], I[11:8], 1'b0};
  wire [31:0] IMM_U = {I[31:12], 12'b0};
  wire [31:0] IMM_J = {{12{I[31]}}, I[19:12], I[20], I[30:21], 1'b0};
  assign IMM = STORE ? IMM_S : BRANCH ? IMM_B : LUI | AUIPC ? IMM_U : JAL ? IMM_J : IMM_I;

  // The registers.
  wire WE = LUI | AUIPC | JAL | JALR | LOAD | OPIMM | OP;
  regfile32 registers(.RA(I[19:15]), .RB(I[24:20]), .RD(I[11:7]), .WE(WE), .CLK(CLK),
                      .D(D), .A(RS1), .B(RS2));

  // Execute. A branch subtracts, and lui adds its number to 0.
  assign A = AUIPC ? PC : LUI ? 32'b0 : RS1;
  assign B = OP | BRANCH ? RS2 : IMM;
  wire [2:0] F = BRANCH ? {2'b01, F3[1]} : OP | OPIMM ? F3 : 3'b000;
  wire ALT = I[30] & (OP | OPIMM & F3[2] & ~F3[1] & F3[0]);
  wire ZERO, LT;
  alu32 alu(.A(A), .B(B), .F(F), .ALT(ALT), .Y(Y), .ZERO(ZERO), .LT(LT));

  // Memory. F3 says how many bytes there are, and what comes before them.
  data_memory dmem(.A(Y), .D(RS2), .F(F3), .WE(STORE), .CLK(CLK), .Q(Q));

  // Write back, and where to go next.
  wire [31:0] PC4, FAR, C4, CF;
  full_adder plus4[31:0](.A(PC), .B(32'd4), .CIN({C4[30:0], 1'b0}), .S(PC4), .COUT(C4));
  full_adder far[31:0](.A(PC), .B(IMM), .CIN({CF[30:0], 1'b0}), .S(FAR), .COUT(CF));
  assign D = LOAD ? Q : JAL | JALR ? PC4 : Y;
  wire TAKEN = BRANCH & ((F3[2] ? LT : ZERO) ^ F3[0]);
  assign NEXT = JALR ? {Y[31:1], 1'b0} : JAL | TAKEN ? FAR : PC4;
endmodule
