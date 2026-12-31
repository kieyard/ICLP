// SPDX-License-Identifier: GPL-2.0-or-later
//! Small simulations that lessons use to teach ideas that come before
//! layout: a circuit, the resistance of a wire, and so on. This module does
//! the sums; the app draws the pictures.

pub mod cpu;
pub mod devices;
pub mod factory;
pub mod logic;
pub mod rules;

use std::f64::consts::LN_2;

/// The simulations there are.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SimKind {
    /// A battery and a bulb: Ohm's law.
    Circuit,
    /// The resistance of a flat wire, counted in squares.
    Wire,
    /// A capacitor charging through a resistor.
    Rc,
    /// The power a chip uses as it switches.
    Power,
    /// Two switches and a lamp, in series or in parallel.
    Switches,
    /// Eight binary digits.
    Binary,
    /// Pure silicon getting warmer.
    Silicon,
    /// Silicon with a few other atoms mixed in.
    Doping,
    /// Where p-type meets n-type: a diode.
    Junction,
    /// An NMOS transistor from the side, as its gate voltage rises.
    Mosfet,
    /// A transistor of either kind used as a switch.
    Device,
    /// Transistor current against voltage, and its width and length.
    Curves,
    /// What leaks as a transistor shrinks.
    Limits,
    /// Cutting a wafer into chips.
    Wafer,
    /// Printing two wires with light.
    Print,
    /// Building an inverter step by step, seen from the side.
    Process,
    /// Finding each layer in a finished inverter.
    Layers,
    /// The same transistor in the teaching process and in SKY130.
    Stacks,
    /// A logic gate and its truth table.
    Logic,
    /// Four NANDs to wire up as an XOR.
    Nands,
    /// The two halves of a CMOS gate, drawn as switches.
    Cmos,
    /// How the widths of an inverter's transistors set its speed.
    Sizing,
    /// A gate that drives many others, with one of any size before it.
    Delay,
    /// How long an adder takes, bit by bit, for two ways to build it.
    Adders,
    /// The current that an inverter draws as it switches and as it rests.
    Supply,
    /// The same rules in lambda and as SKY130 has them.
    Lambda,
    /// The same rules at two factories, for two voltages.
    Factories,
    /// Test structures with different gaps, and how many of them fail.
    Combs,
    /// What an instruction needs in a processor.
    Datapath,
    /// Two doors, of which one wire opens one: a multiplexer.
    Chooser,
    /// Adding two digits at once, with both possible carries.
    CarrySelect,
}

/// What kind of knob a control is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Knob {
    /// A slider that moves in steps of this size.
    Slider(f64),
    /// Off (0) or on (1).
    Switch,
    /// One of these, numbered from 0.
    Choice(&'static [&'static str]),
}

/// Something the learner can change.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Control {
    /// Name in lesson files.
    pub name: &'static str,
    /// Name on screen.
    pub label: &'static str,
    /// Unit, or empty.
    pub unit: &'static str,
    /// Smallest value.
    pub min: f64,
    /// Largest value.
    pub max: f64,
    /// Value at the beginning.
    pub start: f64,
    /// How it is changed.
    pub knob: Knob,
}

/// Something the simulation works out.
#[derive(Debug, Clone, PartialEq)]
pub struct Reading {
    /// Name in lesson files.
    pub name: &'static str,
    /// Name on screen.
    pub label: &'static str,
    /// The value.
    pub value: f64,
    /// The value as shown, with its unit.
    pub text: String,
}

/// The supply voltage in the [`SimKind::Rc`] simulation, in volts.
pub const RC_SUPPLY: f64 = 1.8;

const fn slider(
    name: &'static str,
    label: &'static str,
    unit: &'static str,
    (min, max, step): (f64, f64, f64),
    start: f64,
) -> Control {
    Control {
        name,
        label,
        unit,
        min,
        max,
        start,
        knob: Knob::Slider(step),
    }
}

const fn switch(name: &'static str, label: &'static str) -> Control {
    Control {
        name,
        label,
        unit: "",
        min: 0.0,
        max: 1.0,
        start: 0.0,
        knob: Knob::Switch,
    }
}

const fn choice(
    name: &'static str,
    label: &'static str,
    options: &'static [&'static str],
) -> Control {
    Control {
        name,
        label,
        unit: "",
        min: 0.0,
        max: options.len() as f64 - 1.0,
        start: 0.0,
        knob: Knob::Choice(options),
    }
}

/// Sheet resistance of each material in [`SimKind::Wire`], in ohms per
/// square. Typical round numbers, not from any particular process.
const SHEET: [f64; 2] = [0.1, 10.0];

/// The capacitance switched each cycle in [`SimKind::Power`], in nanofarads.
const SWITCHED_NF: f64 = 5.0;

impl SimKind {
    /// Every simulation with its name in lesson files.
    pub const ALL: [(&'static str, SimKind); 31] = [
        ("circuit", SimKind::Circuit),
        ("wire", SimKind::Wire),
        ("rc", SimKind::Rc),
        ("power", SimKind::Power),
        ("switches", SimKind::Switches),
        ("binary", SimKind::Binary),
        ("silicon", SimKind::Silicon),
        ("doping", SimKind::Doping),
        ("junction", SimKind::Junction),
        ("mosfet", SimKind::Mosfet),
        ("device", SimKind::Device),
        ("curves", SimKind::Curves),
        ("limits", SimKind::Limits),
        ("wafer", SimKind::Wafer),
        ("print", SimKind::Print),
        ("process", SimKind::Process),
        ("layers", SimKind::Layers),
        ("stacks", SimKind::Stacks),
        ("logic", SimKind::Logic),
        ("nands", SimKind::Nands),
        ("cmos", SimKind::Cmos),
        ("sizing", SimKind::Sizing),
        ("delay", SimKind::Delay),
        ("adders", SimKind::Adders),
        ("supply", SimKind::Supply),
        ("lambda", SimKind::Lambda),
        ("factories", SimKind::Factories),
        ("combs", SimKind::Combs),
        ("datapath", SimKind::Datapath),
        ("chooser", SimKind::Chooser),
        ("carry_select", SimKind::CarrySelect),
    ];

    /// What the learner can change.
    pub fn controls(self) -> &'static [Control] {
        match self {
            SimKind::Datapath => const { &[choice("instruction", "Instruction", &cpu::NAMES)] },
            SimKind::Chooser => {
                const {
                    &[
                        choice("a", "A", &["0", "1"]),
                        choice("b", "B", &["0", "1"]),
                        choice("sel", "SEL", &["0", "1"]),
                    ]
                }
            }
            SimKind::CarrySelect => {
                const {
                    &[
                        slider("a", "First number", "", (0.0, 99.0, 1.0), 42.0),
                        slider("b", "Second number", "", (0.0, 99.0, 1.0), 35.0),
                    ]
                }
            }
            SimKind::Circuit => {
                const {
                    &[
                        slider("voltage", "Battery voltage", "V", (0.0, 12.0, 0.5), 3.0),
                        slider("resistance", "Bulb resistance", "Ω", (1.0, 24.0, 1.0), 12.0),
                    ]
                }
            }
            SimKind::Wire => {
                const {
                    &[
                        slider("length", "Length", "λ", (10.0, 200.0, 10.0), 100.0),
                        slider("width", "Width", "λ", (5.0, 50.0, 5.0), 10.0),
                        choice("material", "Made of", &["metal1", "poly"]),
                    ]
                }
            }
            SimKind::Rc => {
                const {
                    &[
                        slider("resistance", "Resistance", "kΩ", (1.0, 10.0, 1.0), 5.0),
                        slider("capacitance", "Capacitance", "pF", (1.0, 10.0, 1.0), 5.0),
                    ]
                }
            }
            SimKind::Power => {
                const {
                    &[
                        slider("voltage", "Supply voltage", "V", (0.5, 1.8, 0.1), 1.2),
                        slider("frequency", "Clock speed", "GHz", (0.5, 4.0, 0.5), 2.0),
                    ]
                }
            }
            SimKind::Switches => {
                const {
                    &[
                        choice(
                            "arrangement",
                            "Arrangement",
                            &["One after the other", "Side by side"],
                        ),
                        switch("a", "Switch A"),
                        switch("b", "Switch B"),
                    ]
                }
            }
            SimKind::Binary => {
                const {
                    &[
                        switch("b7", "128"),
                        switch("b6", "64"),
                        switch("b5", "32"),
                        switch("b4", "16"),
                        switch("b3", "8"),
                        switch("b2", "4"),
                        switch("b1", "2"),
                        switch("b0", "1"),
                    ]
                }
            }
            SimKind::Silicon => {
                const {
                    &[slider(
                        "temperature",
                        "Temperature",
                        "°C",
                        (-50.0, 150.0, 5.0),
                        -50.0,
                    )]
                }
            }
            SimKind::Doping => {
                const {
                    &[
                        choice("dopant", "Mix in", &["Nothing", "Phosphorus", "Boron"]),
                        slider("amount", "How many", "", (1.0, 6.0, 1.0), 1.0),
                    ]
                }
            }
            SimKind::Junction => {
                const {
                    &[slider(
                        "voltage",
                        "Voltage on the p side",
                        "V",
                        (-5.0, 0.7, 0.1),
                        0.0,
                    )]
                }
            }
            SimKind::Mosfet => {
                const {
                    &[slider(
                        "gate",
                        "Gate voltage",
                        "V",
                        (0.0, devices::VDD, 0.1),
                        0.0,
                    )]
                }
            }
            SimKind::Device => {
                const {
                    &[
                        choice("device", "Transistor", &["NMOS", "PMOS"]),
                        choice("gate", "Gate", &["Low (0)", "High (1)"]),
                        choice("source", "Connected to", &["Ground (0)", "VDD (1)"]),
                    ]
                }
            }
            SimKind::Curves => {
                const {
                    &[
                        slider("width", "Width (W)", "λ", (3.0, 24.0, 1.0), 4.0),
                        slider("length", "Length (L)", "λ", (2.0, 12.0, 1.0), 4.0),
                        slider(
                            "gate",
                            "Gate voltage",
                            "V",
                            (0.0, devices::VDD, 0.1),
                            devices::VDD,
                        ),
                    ]
                }
            }
            SimKind::Limits => {
                const {
                    &[
                        slider("length", "Gate length", "nm", (20.0, 180.0, 10.0), 180.0),
                        slider("oxide", "Insulator thickness", "nm", (1.0, 4.0, 0.1), 4.0),
                        choice("insulator", "Insulator", &["Glass", "High-κ"]),
                    ]
                }
            }
            SimKind::Wafer => {
                const {
                    &[
                        choice("wafer", "Wafer", &["200 mm", "300 mm"]),
                        slider("size", "Chip size", "mm", (4.0, 30.0, 1.0), 10.0),
                    ]
                }
            }
            SimKind::Print => {
                const {
                    &[
                        slider(
                            "width",
                            "Width of each wire",
                            "nm",
                            (20.0, 300.0, 10.0),
                            300.0,
                        ),
                        slider("gap", "Gap between them", "nm", (20.0, 300.0, 10.0), 300.0),
                        choice(
                            "light",
                            "Wavelength",
                            &["365 nm", "248 nm", "193 nm", "13.5 nm"],
                        ),
                    ]
                }
            }
            SimKind::Process => {
                const {
                    &[
                        slider("stage", "Step", "", (0.0, factory::STAGES as f64, 1.0), 0.0),
                        choice("order", "Order", &["Gate first", "Doping first"]),
                    ]
                }
            }
            SimKind::Layers => {
                const {
                    &[choice(
                        "layer",
                        "Show me",
                        &[
                            "nwell", "ndiff", "pdiff", "poly", "contact", "metal1", "via1",
                            "metal2",
                        ],
                    )]
                }
            }
            SimKind::Stacks => {
                const {
                    &[choice(
                        "layer",
                        "Show me",
                        &[
                            "diff", "nsdm", "poly", "npc", "licon1", "li1", "mcon", "met1", "tap",
                        ],
                    )]
                }
            }
            SimKind::Logic => {
                const {
                    &[
                        choice("gate", "Gate", &logic::GATES),
                        choice("a", "A", &["0", "1"]),
                        choice("b", "B", &["0", "1"]),
                    ]
                }
            }
            SimKind::Nands => {
                const TWO: &[&str] = &["A", "B", "Gate 1"];
                const THREE: &[&str] = &["A", "B", "Gate 1", "Gate 2"];
                const FOUR: &[&str] = &["A", "B", "Gate 1", "Gate 2", "Gate 3"];
                const {
                    &[
                        choice("gate2a", "Gate 2, first input", TWO),
                        choice("gate2b", "Gate 2, second input", TWO),
                        choice("gate3a", "Gate 3, first input", THREE),
                        choice("gate3b", "Gate 3, second input", THREE),
                        choice("gate4a", "Gate 4, first input", FOUR),
                        choice("gate4b", "Gate 4, second input", FOUR),
                    ]
                }
            }
            SimKind::Cmos => {
                const {
                    &[
                        choice("gate", "Gate", &["Inverter", "NAND", "NOR"]),
                        choice("a", "A", &["0", "1"]),
                        choice("b", "B", &["0", "1"]),
                    ]
                }
            }
            SimKind::Delay => {
                const {
                    &[
                        slider("load", "Gates to drive", "", (1.0, 64.0, 1.0), 1.0),
                        slider(
                            "size",
                            "Size of the second gate",
                            "×",
                            (1.0, 32.0, 1.0),
                            1.0,
                        ),
                    ]
                }
            }
            SimKind::Adders => {
                const {
                    &[
                        choice("kind", "Adder", &["Ripple", "Carry-select"]),
                        slider("bits", "Bits", "", (8.0, 64.0, 8.0), 8.0),
                        choice("block", "Bits in a block", &["4", "8", "16"]),
                    ]
                }
            }
            SimKind::Supply => {
                const {
                    &[
                        slider("clock", "Switching rate", "MHz", (0.0, 500.0, 10.0), 100.0),
                        slider("leak", "Leaking current", "nA", (1.0, 1000.0, 1.0), 1.0),
                    ]
                }
            }
            SimKind::Lambda => const { &[slider("lambda", "λ", "nm", (40.0, 240.0, 5.0), 75.0)] },
            SimKind::Factories => {
                const {
                    &[
                        choice("rule", "Rule", &rules::NAMES),
                        choice("volts", "GF180MCU at", &["3.3 V", "6 V"]),
                    ]
                }
            }
            SimKind::Combs => {
                const {
                    &[
                        choice("wafers", "Wafers", &["10", "100", "1,000"]),
                        slider("gap", "Gap to look at", "λ", (1.0, 6.0, 1.0), 1.0),
                    ]
                }
            }
            SimKind::Sizing => {
                const {
                    &[
                        slider("pmos", "Width of the PMOS", "λ", (4.0, 24.0, 1.0), 4.0),
                        slider("nmos", "Width of the NMOS", "λ", (4.0, 24.0, 1.0), 4.0),
                    ]
                }
            }
        }
    }

    fn readings(self, v: &[f64]) -> Vec<Reading> {
        let reading = |name, label, value: f64, unit: &str| Reading {
            name,
            label,
            value,
            text: if value != 0.0 && value.abs() < 1e-3 {
                "almost none".into()
            } else {
                format!("{} {unit}", short(value)).trim_end().to_owned()
            },
        };
        match self {
            SimKind::Datapath => {
                let used = cpu::used(v[0] as usize);
                let has = |b: cpu::Block| used.contains(&b);
                let memory = match v[0] as usize {
                    cpu::LOAD => 1.0,
                    cpu::STORE => 2.0,
                    _ => 0.0,
                };
                vec![
                    on_off("writes", "Writes to a register", has(cpu::Block::Back)),
                    Reading {
                        name: "memory",
                        label: "Data memory",
                        value: memory,
                        text: ["not used", "is read", "is written"][memory as usize].into(),
                    },
                    on_off("jumps", "Can go somewhere else", has(cpu::Block::Target)),
                ]
            }
            SimKind::Chooser => {
                let y = if v[2] == 1.0 { v[1] } else { v[0] };
                let from = usize::from(v[2] == 1.0);
                vec![
                    Reading {
                        name: "from",
                        label: "Gets through",
                        value: from as f64,
                        text: ["A", "B"][from].into(),
                    },
                    reading("out", "Y", y, ""),
                ]
            }
            SimKind::CarrySelect => {
                let carry = v[0] % 10.0 + v[1] % 10.0 >= 10.0;
                vec![
                    reading("carry", "Carry of the ones", f64::from(carry), ""),
                    reading("sum", "Sum", v[0] + v[1], ""),
                ]
            }
            SimKind::Circuit => {
                let current = v[0] / v[1];
                vec![
                    reading("current", "Current", current, "A"),
                    reading("power", "Power", v[0] * current, "W"),
                ]
            }
            SimKind::Wire => {
                let squares = v[0] / v[1];
                let ohms = squares * SHEET[(v[2] as usize).min(1)];
                vec![
                    reading("squares", "Squares", squares, ""),
                    reading("ohms", "Resistance", ohms, "Ω"),
                ]
            }
            SimKind::Rc => {
                // Kilohms times picofarads is nanoseconds.
                let tau = v[0] * v[1];
                vec![
                    reading("tau", "R × C", tau, "ns"),
                    reading("half", "Time to get half way", tau * LN_2, "ns"),
                ]
            }
            SimKind::Power => {
                // Nanofarads times gigahertz cancel out.
                vec![reading(
                    "power",
                    "Power",
                    SWITCHED_NF * v[0] * v[0] * v[1],
                    "W",
                )]
            }
            SimKind::Switches => {
                let (a, b) = (v[1] == 1.0, v[2] == 1.0);
                let lit = if v[0] == 0.0 { a && b } else { a || b };
                vec![
                    on_off("lamp", "Lamp", lit),
                    reading(
                        "closed",
                        "Switches on",
                        f64::from(u8::from(a) + u8::from(b)),
                        "",
                    ),
                ]
            }
            SimKind::Binary => {
                let n = v.iter().fold(0u32, |n, bit| n * 2 + u32::from(*bit == 1.0));
                vec![
                    reading("value", "Decimal", f64::from(n), ""),
                    Reading {
                        name: "hex",
                        label: "Hexadecimal",
                        value: f64::from(n),
                        text: format!("0x{n:02X}"),
                    },
                ]
            }
            SimKind::Silicon => vec![reading(
                "pairs",
                "Free pairs in each cubic micron",
                devices::pairs(v[0]),
                "",
            )],
            SimKind::Doping => {
                let (n, p) = devices::carriers(v[0], v[1]);
                vec![
                    reading("electrons", "Free electrons per cubic micron", n, ""),
                    reading("holes", "Holes", p, ""),
                ]
            }
            SimKind::Junction => vec![
                reading("current", "Current", devices::diode(v[0]), "mA"),
                reading("depletion", "Empty zone", devices::depletion(v[0]), "nm"),
            ],
            SimKind::Mosfet => {
                let on = v[0] > devices::V_TH;
                vec![
                    on_off("on", "Transistor", on),
                    reading("current", "Current", devices::nmos(2.0, v[0], 0.1), "µA"),
                ]
            }
            SimKind::Device => {
                let out = devices::passes(v[0] == 1.0, v[1] == 1.0, v[2] == 1.0);
                vec![
                    on_off("on", "Transistor", out.is_some()),
                    Reading {
                        name: "out",
                        label: "Output",
                        // Below any voltage it can have.
                        value: out.unwrap_or(-1.0),
                        text: out.map_or("not connected".into(), |o| format!("{} V", short(o))),
                    },
                ]
            }
            SimKind::Curves => {
                let ratio = v[0] / v[1];
                let current = devices::nmos(ratio, v[2], devices::VDD);
                vec![
                    reading("ratio", "W ÷ L", ratio, ""),
                    reading("current", "Most current", current, "µA"),
                ]
            }
            SimKind::Limits => {
                let (channel, gate) = devices::leakage(v[0], v[1], v[2] == 1.0);
                vec![
                    reading("channel", "Under the gate", channel, "nA"),
                    reading("through", "Through the insulator", gate, "nA"),
                    reading("total", "Total leakage", channel + gate, "nA"),
                ]
            }
            SimKind::Wafer => {
                let wafer = factory::WAFERS[(v[0] as usize).min(1)];
                let chips = factory::chips(wafer, v[1]).len();
                vec![reading("chips", "Whole chips", chips as f64, "")]
            }
            SimKind::Print => {
                let wires = factory::Print::new(v[0], v[1], v[2] as usize).wires();
                let gap = match wires[..] {
                    [a, b] => b.0 - a.1,
                    _ => 0.0,
                };
                vec![
                    Reading {
                        name: "wires",
                        label: "Printed",
                        value: wires.len() as f64,
                        text: match wires.len() {
                            0 => "nothing",
                            1 => "one blob",
                            _ => "two wires",
                        }
                        .into(),
                    },
                    reading("printed_gap", "Printed gap", gap, "nm"),
                ]
            }
            SimKind::Process => {
                let works = v[0] >= 4.0 && v[1] == 0.0;
                vec![reading(
                    "working",
                    "Working transistors",
                    if works { 2.0 } else { 0.0 },
                    "",
                )]
            }
            SimKind::Layers | SimKind::Stacks => Vec::new(),
            SimKind::Logic => {
                let out = logic::gate(v[0] as usize, v[1] == 1.0, v[2] == 1.0);
                vec![reading("out", "Y", f64::from(out), "")]
            }
            SimKind::Nands => {
                let right = logic::right_rows(v);
                vec![reading("right", "Rows right, out of 4", right as f64, "")]
            }
            SimKind::Cmos => {
                let (up, down) = logic::sides(v[0] as usize, v[1] == 1.0, v[2] == 1.0);
                vec![
                    on_off("up", "PMOS team", up),
                    on_off("down", "NMOS team", down),
                    reading("out", "Y", f64::from(up), ""),
                ]
            }
            SimKind::Delay => {
                let (first, second) = (logic::delay(v[1], 1.0), logic::delay(v[0], v[1]));
                vec![
                    reading("first", "First gate", first, "ps"),
                    reading("second", "Second gate", second, "ps"),
                    reading("total", "Together", first + second, "ps"),
                ]
            }
            SimKind::Adders => {
                let adder = logic::Adder::new(v);
                let (delay, transistors) = (adder.delay() / 1000.0, adder.transistors());
                vec![
                    reading("delay", "The last carry is ready after", delay, "ns"),
                    reading("transistors", "Transistors", transistors, ""),
                    reading(
                        "cost",
                        "Time × transistors ÷ 1000",
                        delay * transistors / 1000.0,
                        "",
                    ),
                ]
            }
            SimKind::Supply => {
                let (switching, leaking) = logic::power(v[0], v[1]);
                let share = 100.0 * leaking / (switching + leaking);
                vec![
                    reading("switching", "Switching", switching, "µW"),
                    reading("leaking", "Leaking", leaking, "µW"),
                    reading("share", "Wasted by leaking", share, "%"),
                ]
            }
            SimKind::Lambda => {
                let kept = rules::SHARED
                    .iter()
                    .filter(|r| r.lambdas * v[0] >= r.sky130);
                let wire = 6.0 * v[0];
                vec![
                    counted("kept", "Rules kept", kept.count() as f64),
                    reading("wire", "Metal1, wire and gap", wire, "nm"),
                    reading("room", "Times what SKY130 needs", wire / 280.0, ""),
                ]
            }
            SimKind::Factories => {
                let r = &rules::COMPARED[(v[0] as usize).min(rules::COMPARED.len() - 1)];
                let gf = r.gf180mcu(v[1] == 1.0);
                vec![
                    reading("sky130", "SKY130", r.sky130, "nm"),
                    reading("gf180mcu", "GF180MCU", gf, "nm"),
                    reading("times", "Times as much", gf / r.sky130, ""),
                ]
            }
            SimKind::Combs => {
                let batch = rules::Batch::new(v[1], rules::WAFERS[(v[0] as usize).min(2)]);
                let yielded = 100.0 * batch.yielded();
                vec![
                    counted("tested", "Combs tested", batch.tested),
                    counted("shorts", "Shorted", batch.shorts),
                    reading("yield", "Chips that would work", yielded, "%"),
                    counted("good", "Good chips on a wafer", batch.good_chips()),
                ]
            }
            SimKind::Sizing => {
                let (rise, fall) = logic::half_times(v[0], v[1]);
                let tip = logic::tipping_point(v[0], v[1]);
                vec![
                    reading("rise", "Rises half way in", rise, "ps"),
                    reading("fall", "Falls half way in", fall, "ps"),
                    reading("ratio", "Rise ÷ fall", rise / fall, ""),
                    reading("tip", "Tips over at", tip, "V"),
                ]
            }
        }
    }
}

fn on_off(name: &'static str, label: &'static str, on: bool) -> Reading {
    Reading {
        name,
        label,
        value: f64::from(on),
        text: if on { "on" } else { "off" }.into(),
    }
}

/// A whole number, with commas.
fn counted(name: &'static str, label: &'static str, value: f64) -> Reading {
    Reading {
        name,
        label,
        value,
        text: with_commas(value as u64),
    }
}

/// `1234567` as `1,234,567`.
pub fn with_commas(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// Three significant figures, without trailing zeros.
fn short(v: f64) -> String {
    if v == 0.0 {
        return "0".into();
    }
    let digits = (2 - v.abs().log10().floor() as i32).clamp(0, 6) as usize;
    let s = format!("{v:.digits$}");
    if s.contains('.') {
        s.trim_end_matches('0').trim_end_matches('.').to_owned()
    } else {
        s
    }
}

/// A simulation and how its controls are set.
#[derive(Debug, Clone, PartialEq)]
pub struct Sim {
    kind: SimKind,
    values: Vec<f64>,
}

impl Sim {
    /// A simulation with every control where it starts.
    pub fn new(kind: SimKind) -> Self {
        Sim {
            kind,
            values: kind.controls().iter().map(|c| c.start).collect(),
        }
    }

    /// Which simulation it is.
    pub fn kind(&self) -> SimKind {
        self.kind
    }

    /// The controls' values, in the order of [`SimKind::controls`].
    pub fn values(&self) -> &[f64] {
        &self.values
    }

    /// Sets a control by its place in the list, moved to the nearest step
    /// inside its range.
    pub fn set(&mut self, index: usize, value: f64) {
        if let (Some(v), Some(c)) = (self.values.get_mut(index), self.kind.controls().get(index)) {
            let step = match c.knob {
                Knob::Slider(step) => step,
                Knob::Switch | Knob::Choice(_) => 1.0,
            };
            let snapped = c.min + ((value - c.min) / step).round() * step;
            // Rounding again gives 1.2 rather than 1.2000000000000002.
            *v = ((snapped * 1000.0).round() / 1000.0).clamp(c.min, c.max);
        }
    }

    /// Sets a control by name.
    pub fn set_named(&mut self, name: &str, value: f64) -> Result<(), String> {
        let controls = self.kind.controls();
        let i = controls
            .iter()
            .position(|c| c.name == name)
            .ok_or_else(|| format!("the simulation has no control called {name:?}"))?;
        let c = &controls[i];
        let step = match c.knob {
            Knob::Slider(step) => step,
            Knob::Switch | Knob::Choice(_) => 1.0,
        };
        let steps = (value - c.min) / step;
        if value < c.min || value > c.max || (steps - steps.round()).abs() > 1e-6 {
            return Err(format!(
                "{name} can't be {value}: it goes from {} to {} in steps of {step}",
                c.min, c.max
            ));
        }
        self.values[i] = value;
        Ok(())
    }

    /// Everything the simulation works out.
    pub fn readings(&self) -> Vec<Reading> {
        self.kind.readings(&self.values)
    }

    /// The value of a reading or a control, by name.
    pub fn value(&self, name: &str) -> Option<f64> {
        let control = self.kind.controls().iter().position(|c| c.name == name);
        match control {
            Some(i) => Some(self.values[i]),
            None => self
                .readings()
                .iter()
                .find(|r| r.name == name)
                .map(|r| r.value),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sim(kind: SimKind, set: &[(&str, f64)]) -> Sim {
        let mut s = Sim::new(kind);
        for (name, v) in set {
            s.set_named(name, *v).unwrap();
        }
        s
    }

    #[test]
    fn the_sums_are_right() {
        let near = |s: &Sim, name: &str, expected: f64| {
            let v = s.value(name).unwrap();
            assert!((v - expected).abs() < 1e-3, "{name} = {v}, not {expected}");
        };
        let s = sim(SimKind::Circuit, &[("voltage", 6.0), ("resistance", 4.0)]);
        near(&s, "current", 1.5);
        near(&s, "power", 9.0);
        // Same shape, same resistance, whatever the size.
        for (l, w) in [(100.0, 10.0), (200.0, 20.0)] {
            let s = sim(SimKind::Wire, &[("length", l), ("width", w)]);
            near(&s, "squares", 10.0);
            near(&s, "ohms", 1.0);
        }
        near(&sim(SimKind::Wire, &[("material", 1.0)]), "ohms", 100.0);
        let s = sim(SimKind::Rc, &[("resistance", 2.0), ("capacitance", 10.0)]);
        near(&s, "tau", 20.0);
        near(&s, "half", 13.863);
        // Halving the voltage quarters the power.
        let p = |v| sim(SimKind::Power, &[("voltage", v), ("frequency", 1.0)]);
        near(&p(1.6), "power", 12.8);
        near(&p(0.8), "power", 3.2);
    }

    #[test]
    fn switches_in_series_are_and_and_in_parallel_are_or() {
        for (arrangement, expected) in [(0.0, [0, 0, 0, 1]), (1.0, [0, 1, 1, 1])] {
            for (i, lit) in expected.into_iter().enumerate() {
                let s = sim(
                    SimKind::Switches,
                    &[
                        ("arrangement", arrangement),
                        ("a", (i / 2) as f64),
                        ("b", (i % 2) as f64),
                    ],
                );
                assert_eq!(s.value("lamp"), Some(f64::from(lit)));
            }
        }
    }

    #[test]
    fn binary_reads_as_decimal_and_hex() {
        let s = sim(
            SimKind::Binary,
            &[("b7", 1.0), ("b5", 1.0), ("b2", 1.0), ("b0", 1.0)],
        );
        assert_eq!(s.value("value"), Some(165.0));
        assert_eq!(s.readings()[1].text, "0xA5");
    }

    #[test]
    fn controls_stay_in_range_and_mistakes_are_explained() {
        let mut s = Sim::new(SimKind::Circuit);
        s.set(0, 99.0);
        assert_eq!(s.values()[0], 12.0);
        let mut s = Sim::new(SimKind::Power);
        s.set(0, 1.2000000000000002);
        assert_eq!(s, Sim::new(SimKind::Power));
        s.set(0, 0.84);
        assert_eq!(s.values()[0], 0.8);
        assert!(
            s.set_named("volts", 1.0)
                .unwrap_err()
                .contains("no control")
        );
        for bad in [-1.0, 13.0, 0.3] {
            assert!(s.set_named("voltage", bad).is_err());
        }
    }

    #[test]
    fn big_numbers_have_commas() {
        for (n, text) in [
            (0, "0"),
            (999, "999"),
            (1000, "1,000"),
            (1234567, "1,234,567"),
        ] {
            assert_eq!(with_commas(n), text);
        }
    }

    #[test]
    fn numbers_are_short() {
        for (v, text) in [
            (0.0, "0"),
            (1.5, "1.5"),
            (0.3333, "0.333"),
            (13.863, "13.9"),
            (100.0, "100"),
            (1234.0, "1234"),
            (0.05, "0.05"),
        ] {
            assert_eq!(short(v), text);
        }
    }
}
