// SPDX-License-Identifier: GPL-2.0-or-later
use crate::{Design, Fault, Layout, Lesson, Player, Screen, Setup, StepKind, Update, Voltages};
use iclp_extract::{Cut, Material, Section};
use iclp_sim::spice::{Bench, changes, thresholds};
use iclp_sim::{Pins, Ram, Simulator};
use iclp_tech::Technology;

/// The names of the layers in a picture of a cut.
pub fn cut_layers(section: &Section, tech: &Technology) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for b in &section.blocks {
        if let Material::Layer(l) = b.material {
            out.push(tech.layer_name(l).to_owned());
        }
    }
    out.sort();
    out.dedup();
    out
}

/// What ngspice is given for a circuit in a lesson, if the learner changes
/// nothing else.
pub fn spice_deck(
    canvas: &Layout,
    setup: &Setup,
    tech: &Technology,
) -> Result<(Bench, String), String> {
    let (lib, cell) = canvas.to_library(tech);
    let circuit = iclp_extract::circuit(&lib, cell, tech);
    let sim = Simulator::new(&circuit, tech);
    let pins = Pins::new(&circuit, &sim);
    let mut bench = match &setup.what {
        Voltages::All => Bench::usual(&pins, None),
        Voltages::Raise(input) => Bench::usual(&pins, Some(input)),
        Voltages::Rest => Some(Bench::at_rest(&pins)),
        Voltages::Memory => Ram::new(&pins, &sim).and_then(|r| Bench::write_and_read(&pins, &r)),
    }
    .ok_or("there is no input with that name, or it isn't a memory cell")?;
    if let Some(load) = setup.load {
        bench.load = load * 1e-15;
    }
    let deck = bench.deck(&circuit, tech)?;
    Ok((bench, deck))
}

/// Tries every row of a probe step on the canvas. Returns what doesn't work.
fn try_rows(player: &mut Player, canvas: &Layout, tech: &Technology) -> Vec<String> {
    let mut problems = Vec::new();
    let StepKind::Probe {
        rows, wire, gives, ..
    } = player.lesson().steps[player.step()].kind.clone()
    else {
        return problems;
    };
    let (lib, cell) = canvas.to_library(tech);
    let circuit = iclp_extract::circuit(&lib, cell, tech);
    let mut sim = Simulator::new(&circuit, tech);
    let pins = Pins::new(&circuit, &sim);
    let inputs: Vec<_> = pins.from_outside(&sim).into_iter().cloned().collect();
    let mut asked = None;
    if let Some(w) = &wire {
        let mut nets = circuit.nets.iter();
        asked = nets.position(|n| n.names.contains(w));
        if asked.is_none_or(|net| sim.is_input(net)) {
            problems.push(format!("{w} isn't a wire whose level can be explained"));
        }
    }
    for (i, row) in rows.iter().enumerate() {
        if row.len() != inputs.len() || !inputs.iter().all(|p| row.iter().any(|r| r.0 == p.name)) {
            let names: Vec<&str> = inputs.iter().map(|p| p.name.as_str()).collect();
            problems.push(format!(
                "row {} should have a level for every input: {}",
                i + 1,
                names.join(", ")
            ));
            continue;
        }
        for (name, level) in row {
            for pin in inputs.iter().filter(|p| p.name == *name) {
                pin.nets.iter().for_each(|n| sim.set(*n, *level));
            }
        }
        sim.settle();
        let level = asked.map(|net| sim.level(net).symbol());
        if let (Some(level), Some(want), Some(w)) = (level, gives.get(i), &wire)
            && want != "?"
            && level != want
        {
            problems.push(format!("{w} is {level} in row {}, not {want}", i + 1));
        }
        let names = asked.and_then(|net| circuit.nets.net(net));
        player.probed(row, names.map(|n| &n.names[..]).zip(level));
    }
    problems
}

/// Takes the processor on the canvas through a program. Returns how many clock cycles
/// it was.
fn try_program(
    player: &mut Player,
    canvas: &Layout,
    program: &str,
    tech: &Technology,
) -> Result<u64, String> {
    let (lib, cell) = canvas.to_library(tech);
    let circuit = iclp_schematic::circuit(&lib, cell, tech)?;
    let circuit = iclp_cpu::Circuit::from_netlist(&circuit.netlist, tech);
    let program = iclp_riscv::assemble(program).map_err(|_| "the program has mistakes")?;
    let mut cpu = iclp_cpu::Cpu::new(circuit, &program)?;
    player.debugged(1, None);
    if player.done() {
        return Err("is already complete before anything is run".into());
    }
    while cpu.outcome().is_none() && cpu.cycles() < 2_000 {
        cpu.step();
        player.debugged(cpu.cycles() + 1, cpu.outcome());
    }
    Ok(cpu.cycles())
}

/// Plays a lesson from start to finish with its own model answers. Returns
/// everything that would confuse or block a learner.
pub fn rehearse(lesson: &Lesson, tech: &Technology) -> Vec<String> {
    let mut problems = Vec::new();
    let mut player = Player::new(lesson.clone(), 0);
    let mut canvas = lesson.layout_at(0);
    loop {
        let at = format!("{} step {}", lesson.id, player.step() + 1);
        let mut problem = |text: String| problems.push(format!("{at}: {text}"));
        let show = |player: &mut Player, layout: &Layout| {
            let (lib, cell) = layout.to_library(tech);
            let report = iclp_drc::check(&lib, cell, tech).expect("the units match");
            let broken: Vec<String> = report
                .violations
                .iter()
                .map(|v| tech.rules[v.rule].id.clone())
                .collect();
            let update = player.update(&Design::new(&lib, cell, tech, &report));
            (update, broken)
        };
        match &lesson.steps[player.step()].kind {
            StepKind::Read => {}
            StepKind::Quiz { choices } => {
                for (i, c) in choices.iter().enumerate() {
                    if player.choose(i) != c.right || player.done() != c.right {
                        problem(format!("answer {} is marked wrongly", i + 1));
                    }
                }
                if let Some(i) = choices.iter().position(|c| c.right) {
                    player.choose(i);
                }
            }
            StepKind::Experiment { .. } => {
                if player.done() {
                    problem("is already complete before anything is changed".into());
                }
                player.solve_sim();
                for g in player.goals().iter().filter(|g| !g.met) {
                    problem(format!("the solution doesn't reach {:?}", g.text));
                }
            }
            StepKind::Program { task, .. } => {
                let Some(Screen::Program(begins)) = player.screen().cloned() else {
                    problem("there is no program on show".into());
                    return problems;
                };
                let run = |player: &mut Player, text: &str| {
                    let program = iclp_riscv::assemble(text).map_err(|e| {
                        let e: Vec<String> = e.iter().map(ToString::to_string).collect();
                        e.join(" ")
                    })?;
                    let mut cpu = iclp_riscv::Machine::new(&program);
                    if !cpu.run(1_000_000) {
                        return Err("it doesn't end".to_owned());
                    }
                    player.ran(&program, &cpu);
                    Ok(())
                };
                // A program that isn't finished yet may have gaps in it.
                if begins != task.solution && run(&mut player, &begins).is_ok() && player.done() {
                    problem("is already complete before anything is written".into());
                }
                if let Err(e) = run(&mut player, &task.solution) {
                    problem(format!("the solution can't be run: {e}"));
                }
                for g in player.goals().iter().filter(|g| !g.met) {
                    let why = g.trouble.as_deref().unwrap_or_default();
                    problem(format!("the solution doesn't meet {:?}: {why}", g.text));
                }
            }
            StepKind::Debug { program, until, .. } => {
                match try_program(&mut player, &canvas, program, tech) {
                    Ok(cycles) if !player.done() => problem(format!(
                        "the program never gets that far: {until:?} in {cycles} clock cycles"
                    )),
                    Ok(_) => {}
                    Err(e) => problem(e),
                }
            }
            StepKind::Encode { target, .. } => {
                if player.done() {
                    problem("is already complete before anything is changed".into());
                }
                player.set_bits(target.encode());
            }
            StepKind::Decode { answer, .. } => {
                if player.enter_instruction("fence") != Ok(false) {
                    problem("accepts a wrong answer".into());
                }
                if player.enter_instruction(&answer.to_string()) != Ok(true) {
                    problem("doesn't accept its own answer".into());
                }
            }
            StepKind::Number { answer, base, .. } => {
                let write = |v: f64| match base {
                    2 => format!("{:b}", v as u32),
                    16 => format!("{:x}", v as u32),
                    _ => v.to_string(),
                };
                if player.enter_number(&write(answer * 2.0 + 1.0)) != Some(false) {
                    problem("accepts a wrong answer".into());
                }
                if player.enter_number(&write(*answer)) != Some(true) {
                    problem("doesn't accept its own answer".into());
                }
            }
            StepKind::Probe { .. } => {
                for p in try_rows(&mut player, &canvas, tech) {
                    problem(p);
                }
            }
            StepKind::Spice { setup, .. } => {
                match spice_deck(&canvas, setup, tech) {
                    Ok((bench, deck)) => match crate::saved_curves(&deck) {
                        Some(curves) => {
                            let supply = tech.supply.unwrap_or(0.0);
                            let nets = &bench.outputs;
                            let rest = setup.what == Voltages::Rest;
                            let seen = changes(&curves, &bench, nets, supply).len()
                                + thresholds(&curves, nets, supply).len();
                            if seen == 0 && !rest {
                                problem("no output changes".into());
                            }
                        }
                        None => problem("there is no saved result for this circuit".into()),
                    },
                    Err(e) => problem(e),
                }
                player.simulated(setup);
            }
            StepKind::Compare { circuit, same, .. } => {
                let (lib, cell) = canvas.to_library(tech);
                let mine = iclp_extract::circuit(&lib, cell, tech);
                match circuit.netlist(tech) {
                    Ok(n) => {
                        let found = iclp_extract::compare(&mine, &n, tech).differences.len();
                        if (found == 0) != *same {
                            problem(format!("there are {found} differences"));
                        }
                        player.compared(circuit.name, found);
                    }
                    Err(e) => problem(e),
                }
            }
            StepKind::Slice { line, .. } => {
                let layers = Cut::between(line.0, line.1).map(|cut| {
                    let (lib, cell) = canvas.to_library(tech);
                    cut_layers(&iclp_extract::section(&lib, cell, tech, cut), tech)
                });
                player.sliced(&layers.unwrap_or_default());
                if !player.done() {
                    problem("the cut doesn't go through all of its layers".into());
                }
            }
            StepKind::WriteRule { task, .. } => {
                player.test_rule(&task.given, tech);
                if player.done() {
                    problem("is already complete before anything is written".into());
                }
                player.test_rule(&task.solution, tech);
                if let Some(Err(e)) = player.tested() {
                    problem(format!("the solution can't be used: {e}"));
                }
                if let Some(Ok(tested)) = player.tested() {
                    for (t, right) in task.trials.iter().zip(&tested.trials) {
                        if !right {
                            problem(format!("the solution is wrong about {:?}", t.about));
                        }
                    }
                }
                for g in player.goals().iter().filter(|g| !g.met) {
                    problem(format!("the solution doesn't meet the goal {:?}", g.text));
                }
            }
            StepKind::Draw { solution, .. } => {
                show(&mut player, &canvas);
                if player.done() {
                    problem("is already complete before anything is drawn".into());
                }
                show(&mut player, solution);
                for g in player.goals().iter().filter(|g| !g.met) {
                    problem(format!("the solution doesn't meet the goal {:?}", g.text));
                }
                canvas.clone_from(solution);
            }
            StepKind::Mistake {
                fault,
                broken,
                fixed,
                ..
            } => {
                // What a design rule is called, or what else is wrong.
                let (id, what) = match fault {
                    Fault::Rule(rule) => {
                        let id = &tech.rules[*rule].id;
                        (Some(id), format!("break {id}"))
                    }
                    Fault::Check(c) => (None, format!("lead to {:?}", c.goal(tech))),
                };
                show(&mut player, &canvas);
                if player.mistake_made() {
                    problem("the mistake is already there when the step begins".into());
                }
                let (update, others) = show(&mut player, broken);
                if !matches!(update, Update::MistakeMade(_)) && !player.mistake_made() {
                    problem(format!("the mistake doesn't {what}"));
                }
                let others: Vec<&String> = others.iter().filter(|o| Some(*o) != id).collect();
                if !others.is_empty() {
                    problem(format!("the mistake also breaks {others:?}"));
                }
                if player.done() {
                    problem("the mistake counts as its own fix".into());
                }
                let (_, left) = show(&mut player, fixed);
                if !left.is_empty() {
                    problem(format!("the fix still breaks {left:?}"));
                }
                for g in player.goals().iter().filter(|g| !g.met) {
                    problem(format!("the fix doesn't meet the goal {:?}", g.text));
                }
                canvas.clone_from(fixed);
            }
        }
        if !player.done() {
            return problems;
        }
        if player.is_last() {
            return problems;
        }
        if let Some(start) = player.next_step() {
            canvas = start;
        }
        if canvas != lesson.layout_at(player.step()) {
            problems.push(format!(
                "{at}: picking the lesson up here shows the wrong design"
            ));
        }
    }
}
