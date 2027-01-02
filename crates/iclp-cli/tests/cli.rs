// SPDX-License-Identifier: GPL-2.0-or-later
#![allow(missing_docs)]

use std::path::{Path, PathBuf};
use std::process::Command;

fn cli() -> Command {
    Command::new(env!("CARGO_BIN_EXE_iclp-cli"))
}

fn repo(path: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(path)
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("iclp-cli-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir.join(name)
}

#[test]
fn not_gate_converts_to_gds_and_back() {
    let gds = scratch("not_gate.gds");
    let iclp = scratch("not_gate.iclp");
    let legacy = repo("crates/iclp-io/tests/fixtures/legacy/NOT_GATE.txt");
    assert!(
        cli()
            .arg("convert")
            .arg(&legacy)
            .arg(&gds)
            .status()
            .unwrap()
            .success()
    );
    assert!(
        cli()
            .arg("convert")
            .arg(&gds)
            .arg(&iclp)
            .status()
            .unwrap()
            .success()
    );

    let out = cli().arg("info").arg(&iclp).arg("--json").output().unwrap();
    assert!(out.status.success());
    let json = String::from_utf8(out.stdout).unwrap();
    assert!(json.contains("\"library\": \"NOT_GATE\""), "{json}");
    assert!(json.contains("\"technology\": \"iclp-edu\""), "{json}");
    // Two poly rectangles, 8×2 λ and 2×14 λ, overlapping by 2×2 λ: 40 λ² once merged.
    assert!(
        json.contains("{\"name\": \"poly\", \"gds\": \"4/0\", \"area_dbu2\": 400000}"),
        "{json}"
    );
}

#[test]
fn geometry_lists_merged_rectangles() {
    let out = cli()
        .args(["info", "--json", "--geometry"])
        .arg(repo("crates/iclp-io/tests/fixtures/legacy/test.txt"))
        .output()
        .unwrap();
    let json = String::from_utf8(out.stdout).unwrap();
    assert!(
        json.contains("\"rects\": [[100, -400, 1000, -100]]"),
        "{json}"
    );
}

#[test]
fn text_output_is_friendly() {
    let out = cli()
        .arg("info")
        .arg(repo("crates/iclp-io/tests/fixtures/orientations.iclp"))
        .output()
        .unwrap();
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(text.contains("cell top [top]"), "{text}");
    assert!(text.contains("81 shapes when flattened"), "{text}");
}

#[test]
fn mistakes_give_clear_errors() {
    let out = cli().arg("frobnicate").output().unwrap();
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("unknown command"));

    let out = cli()
        .arg("convert")
        .arg(repo("crates/iclp-io/tests/fixtures/orientations.iclp"))
        .arg(scratch("back.txt"))
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("does not write them"));

    let out = cli()
        .args(["info", "--tech", "no-such-tech"])
        .arg(repo("crates/iclp-io/tests/fixtures/orientations.iclp"))
        .output()
        .unwrap();
    assert!(String::from_utf8_lossy(&out.stderr).contains("neither a bundled technology"));

    let out = cli().arg("--help").output().unwrap();
    assert!(out.status.success());
    assert!(String::from_utf8_lossy(&out.stdout).contains("USAGE"));
}

#[test]
fn drc_explains_mistakes_and_sets_the_exit_code() {
    let clean = cli()
        .arg("drc")
        .arg(repo("examples/xor2.iclp"))
        .output()
        .unwrap();
    assert_eq!(clean.status.code(), Some(0));
    assert!(String::from_utf8_lossy(&clean.stdout).contains("xor2: no problems found"));

    // A 1λ poly wire.
    let bad = scratch("thin.iclp");
    std::fs::write(
        &bad,
        r#"(format: "iclp-layout", format_version: 1, name: "thin", technology: Some("iclp-edu"),
        dbu_per_micron: 1000, layers: ["poly"], cells: [(name: "thin", shapes: [
        Rect(layer: "poly", rect: (0, 0, 100, 1000))], instances: [])])"#,
    )
    .unwrap();
    let out = cli().arg("drc").arg(&bad).output().unwrap();
    assert_eq!(out.status.code(), Some(1));
    let text = String::from_utf8(out.stdout).unwrap();
    for part in ["thin: 1 problem", "0.1 µm (1λ) wide", "why", "fix    Widen"] {
        assert!(text.contains(part), "{text}");
    }
    let out = cli().args(["drc", "--json"]).arg(&bad).output().unwrap();
    let json = String::from_utf8(out.stdout).unwrap();
    assert!(
        json.contains("\"rule\": \"poly.width\", \"measured\": 100"),
        "{json}"
    );

    let out = cli().arg("drc").arg("missing.iclp").output().unwrap();
    assert_eq!(out.status.code(), Some(2));
}

#[test]
fn lesson_files_can_be_checked() {
    let good = repo("lessons/A00-welcome/3-driving-iclp.toml");
    let out = cli().arg("lesson").arg(&good).output().unwrap();
    assert!(out.status.success());
    assert!(String::from_utf8_lossy(&out.stdout).contains("OK, 6 steps"));

    let bad = scratch("lesson.toml");
    let text = std::fs::read_to_string(&good).unwrap();
    std::fs::write(&bad, text.replacen("matches_ghost()", "simulate()", 1)).unwrap();
    let out = cli().arg("lesson").args([&good, &bad]).output().unwrap();
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stdout).contains("unknown check \"simulate\""));
}

#[test]
fn truth_tables_and_flow_diagrams() {
    let nand = repo("examples/nand2.iclp");
    let truth = |expect: &str| {
        let out = cli()
            .arg("truth")
            .arg(&nand)
            .args(["--expect", expect])
            .output()
            .unwrap();
        (out.status.code(), String::from_utf8(out.stdout).unwrap())
    };
    let (code, text) = truth("Y = not (A and B)");
    assert_eq!(code, Some(0), "{text}");
    for part in [
        "A B | Y",
        "1 1 | 0",
        "the NAND of the inputs",
        "as expected",
    ] {
        assert!(text.contains(part), "{text}");
    }
    let (code, text) = truth("Y = not (A or B)");
    assert_eq!(code, Some(1));
    assert!(text.contains("0 1 | 1  <- Y should be 0"), "{text}");
    assert_eq!(truth("Z = A").0, Some(2));
    assert_eq!(truth("Y = A and").0, Some(2));

    let svg = scratch("flow.svg");
    let out = cli()
        .arg("flow")
        .args([&nand, &svg])
        .args(["--set", "A=1,B=1"])
        .output()
        .unwrap();
    assert!(out.status.success());
    assert!(
        std::fs::read_to_string(&svg)
            .unwrap()
            .contains("So Y is 0.")
    );
}

#[test]
fn truth_json_has_the_same_levels_as_the_table() {
    let json = |file: &str, more: &[&str]| {
        let out = cli()
            .arg("truth")
            .arg(repo(file))
            .arg("--json")
            .args(more)
            .output()
            .unwrap();
        let text = String::from_utf8(out.stdout).unwrap();
        let errors = String::from_utf8(out.stderr).unwrap();
        (out.status.code(), text, errors)
    };
    let (code, text, _) = json("examples/nand2.iclp", &[]);
    assert_eq!(code, Some(0), "{text}");
    for part in [
        "\"cell\": \"nand2\"",
        "\"inputs\": [\"A\", \"B\"]",
        "\"outputs\": [\"Y\"]",
        "\"gates\": {\"Y\": \"NAND\"}",
        // The four rows of the table, in its order.
        "{\"inputs\": {\"A\": 0, \"B\": 0}, \"outputs\": {\"Y\": \"1\"}}",
        "{\"inputs\": {\"A\": 0, \"B\": 1}, \"outputs\": {\"Y\": \"1\"}}",
        "{\"inputs\": {\"A\": 1, \"B\": 0}, \"outputs\": {\"Y\": \"1\"}}",
        "{\"inputs\": {\"A\": 1, \"B\": 1}, \"outputs\": {\"Y\": \"0\"}}",
    ] {
        assert!(text.contains(part), "{text}");
    }

    // A level that is neither 0 nor 1 keeps the letter that the table prints.
    let (code, text, _) = json("examples/nmos.iclp", &[]);
    assert_eq!(code, Some(0), "{text}");
    assert!(
        text.contains("{\"inputs\": {\"G\": 1}, \"outputs\": {\"D\": \"Z\", \"S\": \"Z\"}}"),
        "{text}"
    );
    let (code, text, _) = json("examples/counter4.iclp", &[]);
    assert_eq!(code, Some(0), "{text}");
    assert!(
        text.contains("{\"inputs\": {\"CLK\": 1, \"RST\": 0}, \"outputs\": {\"Q0\": \"X\""),
        "{text}"
    );

    // --expect says which outputs are wrong, and the exit code says so too.
    let (code, text, _) = json("examples/nand2.iclp", &["--expect", "Y = not (A or B)"]);
    assert_eq!(code, Some(1), "{text}");
    assert!(text.contains("\"as_expected\": false"), "{text}");
    assert!(
        text.contains(
            "{\"inputs\": {\"A\": 0, \"B\": 1}, \"outputs\": {\"Y\": \"1\"}, \"expected\": {\"Y\": 0}}"
        ),
        "{text}"
    );
    let (code, text, _) = json("examples/nand2.iclp", &["--expect", "Y = not (A and B)"]);
    assert_eq!(code, Some(0), "{text}");
    assert!(text.contains("\"as_expected\": true"), "{text}");

    // A cell that is tested without a table can't be written as one.
    let (code, text, errors) = json("examples/adder8.iclp", &[]);
    assert_eq!(code, Some(2), "{text}");
    assert!(text.is_empty(), "{text}");
    assert!(errors.contains("truth --json"), "{errors}");
}

#[test]
fn a_circuit_can_be_written_for_ngspice() {
    let deck = scratch("inverter.cir");
    let spice = |file: &str, more: &[&str]| {
        let mut run = cli();
        run.arg("spice").args([&repo(file), &deck]).args(more);
        let out = run.output().unwrap();
        let said = String::from_utf8(out.stderr).unwrap();
        (out.status.success(), said)
    };
    let (ok, said) = spice("examples/inverter.iclp", &["--sweep", "A"]);
    assert!(ok, "{said}");
    let text = std::fs::read_to_string(&deck).unwrap();
    assert!(text.contains(".dc ") && text.contains("nmos_model"));
    assert!(spice("examples/inverter.iclp", &["--set", "A=1"]).0);
    assert!(!spice("examples/inverter.iclp", &["--sweep", "Q"]).0);
    let (ok, said) = spice("examples/nmos.iclp", &[]);
    assert!(!ok && said.contains("GND"), "{said}");
}

#[test]
fn a_layout_can_be_compared_with_a_netlist() {
    let lvs = |netlist: &str| {
        let mut run = cli();
        run.arg("lvs").arg(repo("examples/nand2.iclp"));
        let out = run.arg("--netlist").arg(repo(netlist)).output().unwrap();
        (out.status.code(), String::from_utf8(out.stdout).unwrap())
    };
    let (code, text) = lvs("examples/netlists/nand2.sp");
    assert_eq!(code, Some(0), "{text}");
    assert!(text.contains("the same circuit as nand2"), "{text}");
    let (code, text) = lvs("examples/netlists/nor2.sp");
    assert_eq!(code, Some(1), "{text}");
    assert!(text.contains("difference"), "{text}");
    assert_eq!(lvs("README.md").0, Some(2));

    // With its own schematic, if it has one.
    let own = |file: &str| {
        let mut run = cli();
        let out = run.arg("lvs").arg(repo(file)).output().unwrap();
        let text = [out.stdout, out.stderr].concat();
        (out.status.code(), String::from_utf8(text).unwrap())
    };
    for file in ["nand2", "inverter", "and2", "full_adder", "sky130_pc32"]
        .map(|n| format!("examples/{n}.iclp"))
    {
        let (code, text) = own(&file);
        assert_eq!(code, Some(0), "{text}");
        assert!(text.contains("in the schematic"), "{text}");
    }
    let (code, text) = own("examples/nor2.iclp");
    assert!(code == Some(2) && text.contains("no schematic"), "{text}");
}

#[test]
fn rules_are_tried_on_their_examples() {
    let tech = repo("examples/my-tech.toml");
    let out = cli().arg("rules").arg(&tech).output().unwrap();
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(
        out.status.success() && text.contains("2 examples, 0 wrong"),
        "{text}"
    );
    // A rule that lets its mistake through is reported.
    let weak = std::fs::read_to_string(&tech).unwrap();
    let weak = weak.replace("min = \"3 lambda\"", "min = \"1 lambda\"");
    let file = scratch("weak.toml");
    std::fs::write(&file, weak).unwrap();
    let out = cli().arg("rules").arg(&file).output().unwrap();
    let text = String::from_utf8(out.stdout).unwrap();
    assert_eq!(out.status.code(), Some(1));
    assert!(
        text.contains("contact.spacing.gate: example 2 should be caught"),
        "{text}"
    );
}

#[test]
fn a_technology_beside_the_design_is_used() {
    let folder = scratch("beside");
    std::fs::create_dir_all(&folder).unwrap();
    let design = std::fs::read_to_string(repo("examples/inverter.iclp")).unwrap();
    let file = folder.join("inverter.iclp");
    std::fs::write(
        &file,
        design.replace("Some(\"iclp-edu\")", "Some(\"strict\")"),
    )
    .unwrap();
    let drc = || cli().arg("drc").arg(&file).output().unwrap();
    let out = drc();
    assert!(String::from_utf8(out.stderr).unwrap().contains("strict"));
    assert!(out.status.success());
    let tech = "[technology]\nname = \"strict\"\nextends = \"iclp-edu\"\n\
                [[rule]]\nid = \"metal1.width\"\nmin = \"40 lambda\"\nsummary = \"Wide.\"\n";
    std::fs::write(folder.join("strict.toml"), tech).unwrap();
    assert_eq!(drc().status.code(), Some(1));
}

#[test]
fn circuits_are_simulated_step_by_step() {
    let run = |file: PathBuf, steps: &str| {
        let mut cli = cli();
        let out = cli.arg("simulate").arg(file).args(["--steps", steps]);
        let out = out.output().unwrap();
        let [text, errors] = [out.stdout, out.stderr].map(|t| String::from_utf8(t).unwrap());
        (out.status.code(), text, errors)
    };
    let (code, text, _) = run(
        repo("examples/adder8.iclp"),
        "A=200, B=0x37; CIN=1; A=-1; B0=0",
    );
    assert_eq!(code, Some(0), "{text}");
    let rows: Vec<Vec<&str>> = text
        .lines()
        .map(|l| l.split('|').map(str::trim).collect())
        .collect();
    assert_eq!(rows[0][1], "A    B   CIN");
    let sums = rows[2..]
        .iter()
        .map(|r| r[2].split_whitespace().take(2).collect::<Vec<_>>());
    let sums: Vec<Vec<&str>> = sums.collect();
    assert_eq!(sums, [["0", "255"], ["1", "0"], ["1", "55"], ["1", "54"]]);
    assert!(rows[3][2].ends_with(" ns"), "{text}");

    let latch = scratch("latch.v");
    let text = "module latch(input S, R, output Q, N); nor (Q, R, N), (N, S, Q); endmodule";
    std::fs::write(&latch, text).unwrap();
    let (_, text, _) = run(latch.clone(), "S=1; S=0; R=1; R=0");
    let out: Vec<&str> = text
        .lines()
        .skip(1)
        .map(|l| l.rsplit('|').next().unwrap().trim())
        .collect();
    assert_eq!(out, ["X  X", "0  1", "0  1", "1  0", "1  0"]);
    for (steps, about) in [
        ("A=1", "there is no pin called A"),
        ("S=2", "S: 2 doesn't fit on 1 wire"),
        ("S", "should be like A=1"),
        ("S=q", "isn't a number"),
        ("tick", "needs an input called CLK"),
    ] {
        let (code, _, errors) = run(latch.clone(), steps);
        assert_eq!(code, Some(2), "{steps}");
        assert!(errors.contains(about), "{steps}: {errors}");
    }
    let ring = scratch("ring.v");
    std::fs::write(
        &ring,
        "module ring(input E, output Y); nand #1 (Y, E, Y); endmodule",
    )
    .unwrap();
    let (code, text, _) = run(ring, "E=1; E=0");
    assert_eq!(code, Some(1));
    assert!(text.contains("never settles"), "{text}");
}

#[test]
fn asm_writes_the_same_words_as_json() {
    let program = repo("examples/programs/fibonacci.s");
    let hex = scratch("fibonacci.hex");
    std::fs::write(&hex, "previous\n".repeat(100)).unwrap();
    let out = cli().arg("asm").arg(&program).arg(&hex).output().unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(out.stdout.is_empty());

    let text = std::fs::read_to_string(hex).unwrap();
    assert!(text.starts_with("00000413\n"));
    assert!(text.ends_with('\n'));
    let words: Vec<_> = text
        .lines()
        .map(|line| {
            assert_eq!(line.len(), 8);
            u32::from_str_radix(line, 16).unwrap().to_string()
        })
        .collect();
    let json = cli().args(["asm", "--json"]).arg(program).output().unwrap();
    assert!(json.status.success());
    assert_eq!(
        String::from_utf8(json.stdout).unwrap().trim(),
        format!(r#"{{"code":[{}],"data":[]}}"#, words.join(","))
    );
}

#[test]
fn asm_rejects_data_and_conflicting_output_before_writing() {
    let hex = scratch("existing.hex");
    std::fs::write(&hex, "previous\n").unwrap();
    for (file, flags, reason) in [
        ("hello.s", &[][..], "data"),
        ("fibonacci.s", &["--json"][..], "--json"),
    ] {
        let out = cli()
            .arg("asm")
            .arg(repo(&format!("examples/programs/{file}")))
            .arg(&hex)
            .args(flags)
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(1));
        let errors = String::from_utf8(out.stderr).unwrap();
        assert!(errors.contains(reason), "{errors}");
        assert_eq!(std::fs::read_to_string(&hex).unwrap(), "previous\n");
    }
}

#[test]
fn asm_rejects_the_source_and_non_hex_destinations() {
    let source = "addi a0, zero, 0\n";
    let input = scratch("input.hex");
    let other = scratch("other.s");
    std::fs::write(&input, source).unwrap();
    std::fs::write(&other, "previous\n").unwrap();
    for (output, reason) in [(&input, "different"), (&other, "only write .hex")] {
        let out = cli().arg("asm").arg(&input).arg(output).output().unwrap();
        assert_eq!(out.status.code(), Some(1));
        let errors = String::from_utf8(out.stderr).unwrap();
        assert!(errors.contains(reason), "{errors}");
    }
    assert_eq!(std::fs::read_to_string(input).unwrap(), source);
    assert_eq!(std::fs::read_to_string(other).unwrap(), "previous\n");
}

#[test]
fn asm_preserves_a_source_hard_linked_to_the_output() {
    let source = "addi a0, zero, 0\n";
    let input = scratch("linked.s");
    let hex = scratch("linked.hex");
    std::fs::write(&input, source).unwrap();
    std::fs::hard_link(&input, &hex).unwrap();
    let out = cli().arg("asm").arg(&input).arg(&hex).output().unwrap();
    let linked = std::fs::read_to_string(&hex).unwrap();
    std::fs::remove_file(hex).unwrap();
    assert_eq!(std::fs::read_to_string(&input).unwrap(), source);
    assert_eq!(linked, source);
    assert_eq!(out.status.code(), Some(1));
    let errors = String::from_utf8(out.stderr).unwrap();
    assert!(errors.contains("different"), "{errors}");
}

#[test]
fn programs_run_on_a_circuit() {
    let program = repo("examples/programs/sum.s");
    let run = |on: &Path, more: &[&str]| {
        let mut c = cli();
        c.arg("run").arg(&program).arg("--on").arg(on).args(more);
        let out = c.output().unwrap();
        let text = |b: &[u8]| String::from_utf8_lossy(b).into_owned();
        (out.status.code(), text(&out.stdout), text(&out.stderr))
    };
    for file in ["examples/riscv32.iclp", "examples/verilog/riscv32.v"] {
        let (code, text, errors) = run(&repo(file), &["--trace"]);
        assert_eq!(code, Some(0), "{errors}");
        assert!(
            text.contains("33 instructions in 33 clock cycles"),
            "{text}"
        );
        assert!(text.contains("a0 = 55"), "{text}");
    }
    let (_, text, _) = run(&repo("examples/riscv32.iclp"), &["--json"]);
    assert!(text.contains(r#""cycles":33"#) && text.contains(r#""good":true"#));
    // One that never adds a register to another.
    let good = std::fs::read_to_string(repo("examples/verilog/riscv32.v")).unwrap();
    let bad = scratch("bad_cpu.v");
    std::fs::write(&bad, good.replace("OP | BRANCH ? RS2", "BRANCH ? RS2")).unwrap();
    let (code, text, _) = run(&bad, &[]);
    assert_eq!(code, Some(1));
    assert!(text.contains("at 0xC: add a0, a0, t0"), "{text}");
    assert!(text.contains("That is in line 8."), "{text}");
    let (code, _, errors) = run(&repo("examples/counter4.iclp"), &[]);
    assert_eq!(code, Some(2));
    assert!(errors.contains("error"), "{errors}");
}
