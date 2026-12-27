// SPDX-License-Identifier: GPL-2.0-or-later
//! Memory cells, and memories made of them.

mod common;

use common::{named, tech};
use iclp_extract::Circuit;
use iclp_sim::{Level, Pins, Ram, Simulator, Stored};

const GND: usize = 0;
const VDD: usize = 1;

/// Puts a circuit together. Each transistor has a width too.
#[derive(Default)]
struct Kit {
    fets: Vec<(char, usize, usize, usize)>,
    widths: Vec<f64>,
    names: Vec<Option<String>>,
}

impl Kit {
    fn new() -> Kit {
        Kit {
            names: vec![None, None],
            ..Kit::default()
        }
    }

    fn wire(&mut self) -> usize {
        self.names.push(None);
        self.names.len() - 1
    }

    fn pin(&mut self, name: impl Into<String>) -> usize {
        self.names.push(Some(name.into()));
        self.names.len() - 1
    }

    fn fet(&mut self, kind: char, gate: usize, a: usize, b: usize, width: f64) {
        self.fets.push((kind, gate, a, b));
        self.widths.push(width);
    }

    fn not_to(&mut self, a: usize, y: usize) {
        self.fet('n', a, GND, y, 600.0);
        self.fet('p', a, VDD, y, 600.0);
    }

    fn not(&mut self, a: usize) -> usize {
        let y = self.wire();
        self.not_to(a, y);
        y
    }

    fn nor(&mut self, inputs: &[usize]) -> usize {
        let y = self.wire();
        self.nor_to(inputs, y);
        y
    }

    fn nor_to(&mut self, inputs: &[usize], y: usize) {
        let mut last = VDD;
        for (i, &a) in inputs.iter().enumerate() {
            let next = if i + 1 == inputs.len() {
                y
            } else {
                self.wire()
            };
            self.fet('p', a, last, next, 600.0);
            self.fet('n', a, GND, y, 600.0);
            last = next;
        }
    }

    /// The width of the transistors that hold a 0, that join the cell to the bit
    /// lines, and that hold a 1.
    fn cell(&mut self, word: usize, lines: [usize; 2], [down, access, up]: [f64; 3]) -> usize {
        let inside = [self.wire(), self.wire()];
        for (one, other, line) in [(0, 1, lines[0]), (1, 0, lines[1])] {
            self.fet('n', inside[other], GND, inside[one], down);
            self.fet('p', inside[other], VDD, inside[one], up);
            self.fet('n', word, line, inside[one], access);
        }
        inside[0]
    }

    fn done(&self) -> Circuit {
        let mut out = named(self.names.len(), &self.fets, &|i| self.names[i].clone());
        for (t, width) in out.transistors.iter_mut().zip(&self.widths) {
            t.width = *width;
        }
        out
    }
}

/// What is wrong with a memory, if it takes precharge away or opens two rows.
#[derive(Default, Clone, Copy)]
struct Without {
    precharge: bool,
    decoder: bool,
}

fn memory(address_bits: usize, bits: usize, without: Without) -> Circuit {
    let mut k = Kit::new();
    let (clock, write) = (k.pin("CLK"), k.pin("WE"));
    let (still, reads) = (k.not(clock), k.not(write));
    let writes = k.nor(&[still, reads]);
    let writes_not = k.not(writes);
    let address: Vec<[usize; 2]> = (0..address_bits)
        .map(|i| {
            let a = k.pin(format!("A{i}"));
            [a, k.not(a)]
        })
        .collect();
    let words: Vec<usize> = (0..1_usize << address_bits)
        .map(|w| {
            let bits = address.iter().enumerate();
            let bits = bits.filter(|(i, _)| *i > 0 || !without.decoder);
            let mut all: Vec<usize> = bits.map(|(i, a)| a[1 - (w >> i & 1)]).collect();
            all.iter_mut().for_each(|a| {
                let is_true = address.iter().find(|p| p.contains(a)).unwrap();
                *a = is_true[usize::from(is_true[0] == *a)];
            });
            all.push(still);
            k.nor(&all)
        })
        .collect();
    for bit in 0..bits {
        let data = k.pin(format!("D{bit}"));
        let (line, opposite) = (k.wire(), k.wire());
        if !without.precharge {
            k.fet('p', clock, VDD, line, 1000.0);
            k.fet('p', clock, VDD, opposite, 1000.0);
        }
        let data_not = k.not(data);
        let (zero, one) = (k.nor(&[data, writes_not]), k.nor(&[data_not, writes_not]));
        k.fet('n', zero, GND, line, 1000.0);
        k.fet('n', one, GND, opposite, 1000.0);
        for &word in &words {
            k.cell(word, [line, opposite], [650.0, 420.0, 420.0]);
        }
        let out = k.pin(format!("Q{bit}"));
        k.not_to(opposite, out);
    }
    k.done()
}

fn test(circuit: &Circuit) -> Option<Stored> {
    let sim = Simulator::new(circuit, &tech());
    let pins = Pins::new(circuit, &sim);
    let ram = Ram::new(&pins, &sim)?;
    let out = ram.test(&sim, &pins, circuit.transistors.len());
    let right = ram.is_right(&sim, &pins, circuit.transistors.len());
    assert_eq!(right, out.wrong == 0);
    Some(out)
}

fn one_cell(widths: [f64; 3]) -> Circuit {
    let mut k = Kit::new();
    let (word, line, opposite) = (k.pin("WL"), k.pin("BL"), k.pin("BLB"));
    k.cell(word, [line, opposite], widths);
    k.done()
}

#[test]
fn a_memory_cell_holds_a_bit() {
    let stored = test(&one_cell([650.0, 420.0, 420.0])).unwrap();
    assert_eq!(stored.wrong, 0, "{:?}", stored.examples);
    assert!(stored.read > 50 && stored.written > 50);
}

#[test]
fn a_careless_cell_is_not_certain() {
    // A 0 rises too far while it is read.
    let read = test(&one_cell([420.0, 2520.0, 420.0])).unwrap();
    assert!(read.examples[0].contains("isn't certain"), "{read:?}");
    // The cell doesn't let go of a 1.
    let write = test(&one_cell([650.0, 420.0, 2520.0])).unwrap();
    assert!(write.wrong > 0);
}

#[test]
fn reading_a_cell_with_its_lines_at_1_leaves_it_alone() {
    let mut k = Kit::new();
    let (word, line, opposite) = (k.pin("WL"), k.pin("BL"), k.pin("BLB"));
    let inside = k.cell(word, [line, opposite], [650.0, 420.0, 420.0]);
    let mut sim = Simulator::new(&k.done(), &tech());
    for value in [false, true, false] {
        sim.set(line, Some(value));
        sim.set(opposite, Some(!value));
        sim.set(word, Some(true));
        sim.settle();
        assert_eq!(sim.level(inside).bit(), Some(value));
        for net in [line, opposite] {
            sim.set(net, Some(true));
        }
        sim.settle();
        assert_eq!(sim.level(inside).bit(), Some(value));
        // Whoever holds a line decides what is on it.
        assert_eq!(sim.level(line), Level::One);
    }
}

#[test]
fn a_memory_with_many_words() {
    for (address, bits) in [(1, 1), (3, 8), (4, 4)] {
        let stored = test(&memory(address, bits, Without::default())).unwrap();
        assert_eq!(stored.wrong, 0, "{:?}", stored.examples);
    }
    // Without precharge, only the timing is worse.
    let slow = Without {
        precharge: true,
        ..Without::default()
    };
    assert_eq!(test(&memory(3, 8, slow)).unwrap().wrong, 0);
}

#[test]
fn a_decoder_that_opens_two_rows_is_found() {
    let two = Without {
        decoder: true,
        ..Without::default()
    };
    let stored = test(&memory(3, 8, two)).unwrap();
    assert!(stored.wrong > 0);
    assert!(stored.examples[0].starts_with("Word 0"), "{stored:?}");
}

#[test]
fn a_short_circuit_outside_a_cell_stays_one() {
    // Two inverters that drive the same wire.
    let mut k = Kit::new();
    let (a, b, y) = (k.pin("A"), k.pin("B"), k.pin("Y"));
    k.not_to(a, y);
    k.not_to(b, y);
    let mut sim = Simulator::new(&k.done(), &tech());
    sim.set(a, Some(false));
    sim.set(b, Some(true));
    sim.settle();
    assert_eq!(sim.level(y), Level::Fight);
}

/// Registers with 2 bits, made of latches that are open while CLK is 1. `zero`
/// is whether x0 can't be written, and `shared` whether RB is ignored.
fn registers(address_bits: usize, zero: bool, shared: bool) -> Circuit {
    let mut k = Kit::new();
    let (clock, write) = (k.pin("CLK"), k.pin("WE"));
    let still = k.not(clock);
    // Everything that is written waits in a latch that is open while CLK is 0.
    let latch = |k: &mut Kit, d: usize| {
        let (dn, q) = (k.not(d), k.wire());
        let (set, reset) = (k.nor(&[dn, clock]), k.nor(&[d, clock]));
        let opposite = k.nor(&[set, q]);
        k.nor_to(&[reset, opposite], q);
        [q, opposite]
    };
    let write = latch(&mut k, write);
    let mut port = |name: &str, held: bool| -> Vec<[usize; 2]> {
        (0..address_bits)
            .map(|i| {
                let a = k.pin(format!("{name}{i}"));
                match held {
                    true => latch(&mut k, a),
                    false => [a, k.not(a)],
                }
            })
            .collect()
    };
    let (to, first, second) = (port("RD", true), port("RA", false), port("RB", false));
    let second = if shared { first.clone() } else { second };
    let choose = |k: &mut Kit, port: &[[usize; 2]], word: usize, also: &[usize]| {
        let bits = port.iter().enumerate();
        let mut all: Vec<usize> = bits.map(|(i, a)| a[word >> i & 1]).collect();
        all.extend(also);
        k.nor(&all)
    };
    let lines: Vec<[usize; 3]> = (0..1_usize << address_bits)
        .map(|w| {
            // The one that is chosen has only 0s here.
            let off = if zero && w == 0 { VDD } else { write[1] };
            [
                choose(&mut k, &to, w, &[still, off]),
                choose(&mut k, &first, w, &[]),
                choose(&mut k, &second, w, &[]),
            ]
        })
        .collect();
    for bit in 0..2 {
        let data = k.pin(format!("D{bit}"));
        let [_, opposite] = latch(&mut k, data);
        // Wide ones, to win against the cells.
        let lines_to = [opposite, k.not(opposite)].map(|from| {
            let line = k.wire();
            k.fet('n', from, GND, line, 2400.0);
            k.fet('p', from, VDD, line, 2400.0);
            line
        });
        let out = [k.pin(format!("A{bit}")), k.pin(format!("B{bit}"))];
        for (w, line) in lines.iter().enumerate() {
            let inside = if zero && w == 0 {
                GND
            } else {
                k.cell(line[0], lines_to, [650.0, 420.0, 420.0])
            };
            let opposite = k.not(inside);
            for (on, out) in line[1..].iter().zip(out) {
                let (off, level) = (k.not(*on), k.not(opposite));
                k.fet('n', *on, level, out, 600.0);
                k.fet('p', off, level, out, 600.0);
            }
        }
    }
    k.done()
}

#[test]
fn registers_are_read_twice_and_written_once() {
    let right = test(&registers(2, true, false)).unwrap();
    assert_eq!(right.wrong, 0, "{:?}", right.examples);
    // x0 remembers what is written to it.
    let stored = test(&registers(2, false, false)).unwrap();
    assert!(stored.wrong > 0);
    let all_x0 = stored.examples.iter().all(|e| e.contains("register x0"));
    assert!(all_x0, "{stored:?}");
    // B follows RA.
    let shared = test(&registers(2, true, true)).unwrap();
    assert!(shared.examples[0].starts_with("On B"), "{shared:?}");
}
