// SPDX-License-Identifier: GPL-2.0-or-later
//! The 32 bits of an instruction, to click and to read.

use crate::program::{Base, part_color, reads_as};
use eframe::egui::{self, Align2, Color32, FontId, RichText, Stroke};
use iclp_academy::{Player, Screen, StepKind};
use iclp_riscv::{Field, Format, Instruction, Op, Part, REGISTERS};

/// How the bits are divided. The opcode decides that.
fn fields(word: u32, target: Option<&Instruction>) -> Vec<Field> {
    if let Some(target) = target {
        return target.fields();
    }
    let kind = |op: &&Op| op.code().0 == word & 0x7f;
    let of = |op: Op| {
        let blank = Instruction {
            op,
            rd: 0,
            rs1: 0,
            rs2: 0,
            imm: 0,
        };
        blank.fields()
    };
    let whole = Instruction::decode(word).map(|i| i.fields());
    whole
        .or_else(|| Op::ALL.iter().find(kind).map(|op| of(*op)))
        .unwrap_or_else(|| of(Op::Jal).into_iter().rev().take(1).collect())
}

/// What an instruction does. A branch says how far it goes, as nobody knows where
/// it is.
fn meaning(i: &Instruction) -> String {
    let text = i.meaning(0);
    if !matches!(i.op.format(), Format::B | Format::J) {
        return text;
    }
    let far = i.imm.unsigned_abs();
    let to = match i.imm {
        0 => "nowhere, to itself,".to_owned(),
        1.. => format!("{far} bytes further on"),
        _ => format!("{far} bytes back"),
    };
    text.replace(&format!("to 0x{:X}", i.imm as u32), &to)
}

/// What a kind of instruction is for.
fn about(opcode: u32) -> &'static str {
    match opcode {
        0b0110011 => "works with two registers",
        0b0010011 => "works with a register and a number",
        0b0000011 => "reads memory",
        0b0100011 => "writes memory",
        0b1100011 => "branches",
        0b1101111 => "jal",
        0b1100111 => "jalr",
        0b0110111 => "lui",
        0b0010111 => "auipc",
        0b1110011 => "ecall and ebreak",
        _ => "fence",
    }
}

/// Draws the instruction on show. Clicking a bit flips it, if that is what the
/// step is about.
pub fn show(ui: &mut egui::Ui, player: &mut Player) {
    let Some(Screen::Bits(word)) = player.screen().cloned() else {
        return;
    };
    let kind = &player.lesson().steps[player.step()].kind;
    let fixed = matches!(
        kind,
        StepKind::Decode { .. } | StepKind::Number { .. } | StepKind::Quiz { .. }
    );
    // Reading it is what the learner is asked to do.
    let secret = fixed && !player.done();
    let fields = fields(word, player.target());
    let now = Instruction::decode(word);
    let mut new = word;
    egui::ScrollArea::vertical()
        .auto_shrink(false)
        .show(ui, |ui| {
            ui.add_space(24.0);
            ui.vertical_centered(|ui| {
                ui.set_max_width(ui.available_width().min(960.0) - 24.0);
                let (big, small) = match (&now, secret) {
                    (_, true) => ("?".to_owned(), "What does this instruction do?".to_owned()),
                    (Some(i), _) => (i.to_string(), meaning(i)),
                    (None, _) => (
                        "Not an instruction".to_owned(),
                        "No RV32I instruction has these bits.".to_owned(),
                    ),
                };
                ui.label(RichText::new(big).monospace().size(28.0).strong());
                ui.add_space(4.0);
                ui.label(RichText::new(small).size(15.0));
                ui.add_space(14.0);
                new = word_row(ui, word, &fields, fixed);
                ui.add_space(6.0);
                ui.label(
                    RichText::new(format!("0x{word:08X}"))
                        .monospace()
                        .size(18.0),
                );
                ui.add_space(14.0);
                ui.scope(|ui| {
                    ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                        if !secret {
                            values(ui, word, &fields, now.as_ref());
                            ui.add_space(10.0);
                        }
                        ui.separator();
                        ui.add_space(6.0);
                        card(ui, word, secret);
                    });
                });
                ui.add_space(24.0);
            });
        });
    if new != word {
        player.set_bits(new);
    }
}

/// The bits in a row. Returns them as they are after a click.
fn word_row(ui: &mut egui::Ui, word: u32, fields: &[Field], fixed: bool) -> u32 {
    let mut new = word;
    let size = egui::vec2(ui.available_width(), 92.0);
    let (area, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    let one = area.width() / 32.0;
    let v = ui.visuals().clone();
    let top = area.top() + 22.0;
    let part = |bit: u32| {
        let mut all = fields.iter();
        all.find(|f| (f.low..f.low + f.bits).contains(&bit))
    };
    for bit in 0..32 {
        let left = area.left() + (31 - bit) as f32 * one;
        let cell = egui::Rect::from_min_size(egui::pos2(left, top), egui::vec2(one, 40.0));
        let color = part(bit).map_or(v.widgets.inactive.bg_fill, |f| part_color(f.part));
        let id = ui.scope_id().with(("bit", bit));
        let mut hovered = false;
        if !fixed {
            let spot = ui.interact(cell, id, egui::Sense::click());
            hovered = spot.hovered();
            if spot.clicked() {
                new ^= 1 << bit;
            }
            spot.on_hover_cursor(egui::CursorIcon::PointingHand);
        }
        let painter = ui.painter();
        painter.rect_filled(cell.shrink2(egui::vec2(1.0, 0.0)), 3.0, color);
        if hovered {
            let edge = Stroke::new(2.0, v.strong_text_color());
            painter.rect_stroke(cell.shrink(1.0), 3.0, edge, egui::StrokeKind::Inside);
        }
        let digit = (word >> bit & 1).to_string();
        let font = FontId::monospace((one * 0.75).clamp(9.0, 20.0));
        painter.text(
            cell.center(),
            Align2::CENTER_CENTER,
            digit,
            font,
            Color32::WHITE,
        );
        let edge = part(bit).is_none_or(|f| bit == f.low || bit == f.low + f.bits - 1);
        if edge {
            let at = egui::pos2(cell.center().x, top - 3.0);
            let font = FontId::proportional(10.0);
            let weak = v.weak_text_color();
            painter.text(at, Align2::CENTER_BOTTOM, bit.to_string(), font, weak);
        }
    }
    for f in fields {
        let middle = area.left() + (32.0 - f.low as f32 - f.bits as f32 / 2.0) * one;
        let width = f.bits as f32 * one;
        let (font, ink) = (FontId::proportional(13.0), v.text_color());
        let name = ui.painter().layout_no_wrap(f.name.clone(), font, ink);
        // The name of a single bit goes below its neighbours' names.
        let down = if name.size().x > width { 18.0 } else { 2.0 };
        let at = egui::pos2(middle - name.size().x / 2.0, top + 42.0 + down);
        let most = area.right() - name.size().x;
        let at = egui::pos2(at.x.clamp(area.left(), most.max(area.left())), at.y);
        ui.painter().galley(at, name, ink);
    }
    new
}

/// What each part says.
fn values(ui: &mut egui::Ui, word: u32, fields: &[Field], now: Option<&Instruction>) {
    let row = |ui: &mut egui::Ui, part: Part, name: &str, bits: String, text: String| {
        ui.horizontal(|ui| {
            let (spot, _) = ui.allocate_exact_size(egui::vec2(12.0, 12.0), egui::Sense::hover());
            ui.painter().rect_filled(spot, 2.0, part_color(part));
            let mut wide = |width: f32, text: RichText| {
                ui.scope(|ui| {
                    ui.set_width(width);
                    ui.add(egui::Label::new(text).extend());
                });
            };
            wide(62.0, RichText::new(name).strong());
            wide(190.0, RichText::new(bits).monospace());
            ui.add(egui::Label::new(text).wrap());
        });
    };
    for f in fields.iter().rev().filter(|f| f.part != Part::Imm) {
        let n = f.of(word);
        let bits = format!("{n:0w$b}", w = f.bits as usize);
        let register = || format!("{n}: register x{n}, {}", REGISTERS[n as usize]);
        let text = match f.part {
            Part::Opcode => match Op::ALL.iter().any(|o| o.code().0 == n) {
                true => about(n).to_owned(),
                false => "no such kind of instruction".to_owned(),
            },
            Part::Rd => format!("{}, for the result", register()),
            Part::Rs1 | Part::Rs2 => register(),
            _ => match now {
                Some(i) => format!("which one of its kind: {}", i.op.name()),
                None => "none of its kind has this".to_owned(),
            },
        };
        row(ui, f.part, &f.name, bits, text);
    }
    if let Some(i) = now.filter(|_| fields.iter().any(|f| f.part == Part::Imm)) {
        let n = Base::Decimal.write(i.imm as u32);
        row(ui, Part::Imm, "number", String::new(), n);
    }
}

/// The codes to look up. Nobody has to know them by heart.
fn card(ui: &mut egui::Ui, word: u32, secret: bool) {
    let opcode = word & 0x7f;
    let mut kinds: Vec<u32> = Op::ALL.iter().map(|o| o.code().0).collect();
    kinds.dedup();
    let line = |ui: &mut egui::Ui, code: String, text: &str, on: bool| {
        // Finding the right one is part of reading an instruction.
        let on = on && !secret;
        let code = RichText::new(code).monospace();
        ui.label(if on { code.strong() } else { code.weak() });
        let text = RichText::new(text);
        ui.label(if on { text.strong() } else { text });
    };
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            ui.strong("Opcodes");
            egui::Grid::new("opcodes").show(ui, |ui| {
                for kind in [0b0110011, 0b0010011, 0b0000011, 0b0100011, 0b1100011] {
                    line(ui, format!("{kind:07b}"), about(kind), kind == opcode);
                    ui.end_row();
                }
                for kind in [0b1101111, 0b1100111, 0b0110111, 0b0010111, 0b1110011] {
                    line(ui, format!("{kind:07b}"), about(kind), kind == opcode);
                    ui.end_row();
                }
            });
        });
        ui.add_space(30.0);
        let has_funct3 = |o: &&Op| {
            let format = o.format();
            o.code().0 == opcode && !matches!(format, Format::U | Format::J) && !o.is_bare()
        };
        let mine: Vec<Op> = Op::ALL.iter().filter(has_funct3).copied().collect();
        if !mine.is_empty() {
            ui.vertical(|ui| {
                ui.strong("funct3 for this opcode");
                egui::Grid::new("funct3").show(ui, |ui| {
                    for op in mine {
                        let (_, f3, f7) = op.code();
                        let mut text = op.name().to_owned();
                        if f7 != 0 {
                            text += &format!(", with funct7 = {f7:07b}");
                        }
                        let on = reads_as(word) == Some(op);
                        line(ui, format!("{f3:03b}"), &text, on);
                        ui.end_row();
                    }
                });
            });
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_branch_says_how_far_it_goes() {
        let say = |text| meaning(&iclp_academy::parse_instruction(text).unwrap());
        assert_eq!(
            say("beq a0, a1, .+16"),
            "Goes 16 bytes further on if a0 and a1 are equal."
        );
        assert_eq!(say("j .-8"), "Goes 8 bytes back.");
        assert_eq!(say("jal .+0x10").matches("0x").count(), 0);
    }

    #[test]
    fn any_bits_have_fields() {
        for word in (0..32)
            .map(|n| 1 << n)
            .chain([0, u32::MAX, 0x13, 0x40b5_5533])
        {
            let fields = fields(word, None);
            assert_eq!(fields.last().unwrap().part, Part::Opcode, "{word:x}");
        }
    }

    #[test]
    fn every_instruction_in_the_lessons_can_be_drawn() {
        let ctx = egui::Context::default();
        let mut seen = 0;
        for lesson in iclp_academy::bundled() {
            for step in 0..lesson.steps.len() {
                let mut player = Player::new(lesson.clone(), step);
                if !matches!(player.screen(), Some(Screen::Bits(_))) {
                    continue;
                }
                seen += 1;
                for _ in 0..2 {
                    let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
                        show(ui, &mut player);
                    });
                    output.textures_delta.clear();
                    player.set_bits(u32::MAX);
                }
            }
        }
        assert!(seen > 5);
    }
}
