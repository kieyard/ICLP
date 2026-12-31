// SPDX-License-Identifier: GPL-2.0-or-later
//! Simulates the circuit in a layout, treating each transistor as a switch.
//!
//! An NMOS is on when its gate is 1 and a PMOS when its gate is 0. A wire takes
//! the level of whatever it is joined to through switches that are on. That is
//! enough to tell what a circuit computes, but not how fast it is or how much
//! power it needs.
//!
//! For those, [`spice`] hands the circuit to ngspice. [`Speed`] and [`Timed`] make
//! a rougher estimate of delays by themselves, also for circuits that are too
//! big for ngspice.
//!
//! What it leaves out: every switch is perfect, whatever its size, so an NMOS
//! passes a 1 as well as a PMOS does. Only in a memory cell, the stronger one of
//! two that pull a wire both ways wins. A wire that nothing drives is floating,
//! although a real one would hold its charge for a while. All transistors are
//! taken to be equally quick, where that matters.

mod adder;
mod alu;
mod diagram;
mod explain;
mod flow;
mod gates;
mod load;
mod logic;
mod memory;
mod ram;
mod simulator;
mod speed;
pub mod spice;
mod table;

pub use adder::{Adder, Sum, Tested};
pub use alu::{Alu, Calculated, Mistake, Op};
pub use diagram::{diagram, flow_diagram};
pub use explain::explain;
pub use flow::{Part, Route, crosses, routes};
pub use gates::{Function, GateSim, Network, Transistor};
pub use logic::Formula;
pub use memory::{Memory, Next, When};
pub use ram::{Ram, Stored};
pub use simulator::{Level, Path, Simulator, Step, Switch, Timed};
pub use speed::{Clocked, Speed, Stop};
pub use table::{Bus, MOST_INPUTS, Pin, Pins, Row, Settles, TruthTable, join_levels};
