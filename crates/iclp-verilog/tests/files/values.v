// SPDX-License-Identifier: GPL-2.0-or-later
// Values whose width depends on what is around them. See values_mean_what_verilog_says.
module m(input [3:0] a, b, input s, output [6:0] w0, w1, w2, w3, w4, w5);
  assign w0 = ~a & b | {s, 2'b01} ^ a[3:1];
  assign w1 = {a == b, a != 4'd3, &a, ~|b, ^{a, s}, !b, a && b};
  assign w2 = s ? {3{a[1:0]}} : ~b[2:1];
  assign w3 = a ~^ b, w4 = (a & 5) == b & s | 7'h50;
  wire [0:3] turned = a;
  assign {w5[0], w5[6:1]} = {turned[0:1], turned[3], s || ~&b, 3'o5};
endmodule
