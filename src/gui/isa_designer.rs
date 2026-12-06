//! Befehlssatz-Designer: word size, memory, registers, flags and instructions of your own computer.
use super::*;
use egui::{pos2, vec2, Align2, Rect, Sense, Slider, StrokeKind};
use vacsim::isa::{mask, presets::presets, sem, Flag, Format, Instruction, Isa, MemoryTech, Register, Stats, MAX_CYCLES, MAX_MEMORY, MAX_WORD, MIN_MEMORY, MIN_WORD};

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
enum Page {
    Machine,
    Registers,
    Instructions,
    Overview,
}

#[derive(Serialize, Deserialize)]
#[serde(default)]
pub struct IsaDesigner {
    isas: Vec<Isa>,
    selected: usize,
    page: Page,
    instr: usize,
    /// Why the last name change was refused.
    #[serde(skip)]
    note: String,
}

impl Default for IsaDesigner {
    fn default() -> Self {
        IsaDesigner { isas: presets(), selected: 0, page: Page::Machine, instr: 0, note: String::new() }
    }
}

const CODE: Color32 = Color32::from_rgb(150, 190, 255);

fn small(ui: &mut egui::Ui, text: impl Into<String>) {
    ui.label(RichText::new(text.into()).small().color(DIM));
}

/// Single-line field that hands its text back only when editing ends (Enter or click elsewhere).
fn commit_field(ui: &mut egui::Ui, id: egui::Id, current: &str, width: f32) -> Option<String> {
    let mut text = ui.data(|d| d.get_temp::<String>(id)).unwrap_or_else(|| current.to_string());
    let resp = ui.add_sized(vec2(width, 22.0), egui::TextEdit::singleline(&mut text).id(id).font(egui::TextStyle::Monospace));
    if resp.has_focus() {
        ui.data_mut(|d| d.insert_temp(id, text));
        return None;
    }
    ui.data_mut(|d| d.remove::<String>(id));
    let text = text.trim();
    (resp.lost_focus() && text != current).then(|| text.to_string())
}

impl IsaDesigner {
    pub fn sanitize(&mut self) {
        if self.isas.is_empty() {
            self.isas = presets();
        }
        self.isas.iter_mut().for_each(Isa::sanitize);
        self.selected = self.selected.min(self.isas.len() - 1);
    }

    fn unique_name(&self, base: &str) -> String {
        (1..).map(|i| if i == 1 { base.to_string() } else { format!("{base} {i}") }).find(|n| !self.isas.iter().any(|i| &i.name == n)).unwrap()
    }

    fn select(&mut self, i: usize) {
        self.selected = i;
        self.instr = 0;
    }

    /// Returns the instruction set when the user presses "build".
    pub fn ui(&mut self, ui: &mut egui::Ui, tubes: &[Tube]) -> Option<Isa> {
        let mut build = None;
        let (errors, warnings) = self.isas[self.selected].check();
        egui::Panel::left("isa_list").resizable(false).exact_size(270.0).frame(egui::Frame::new().inner_margin(egui::Margin { right: 12, ..Default::default() })).show(ui, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                self.library(ui);
                ui.add_space(8.0);
                section(ui, "Prüfung", |ui| {
                    ui.set_min_width(ui.available_width());
                    if errors.is_empty() && warnings.is_empty() {
                        ui.colored_label(PHOSPHOR, "✔ Alles baubar.");
                    }
                    for e in &errors {
                        ui.colored_label(RED, format!("✖ {e}"));
                    }
                    for w in &warnings {
                        ui.colored_label(AMBER, format!("⚠ {w}"));
                    }
                });
                ui.add_space(10.0);
                let button = egui::Button::new(RichText::new("🔨 Rechner bauen\nund einschalten").size(18.0).color(Color32::BLACK)).fill(AMBER).min_size(vec2(250.0, 54.0));
                if ui.add_enabled(errors.is_empty(), button).on_disabled_hover_text("Erst die Fehler beheben").clicked() {
                    build = Some(self.isas[self.selected].clone());
                }
            });
        });

        let IsaDesigner { isas, selected, page, instr, note } = self;
        let isa = &mut isas[*selected];
        let tube = find_tube(tubes, &isa.tube);
        let stats = isa.stats(&tube);
        egui::CentralPanel::default().frame(egui::Frame::new()).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(&isa.name).size(24.0).strong().color(AMBER));
                ui.add_space(16.0);
                for (p, label) in [(Page::Machine, "⚙ Maschine"), (Page::Registers, "▣ Register & Flags"), (Page::Instructions, "📜 Befehle"), (Page::Overview, "📊 Übersicht")] {
                    if ui.selectable_label(*page == p, RichText::new(label).size(16.0)).clicked() {
                        *page = p;
                    }
                }
            });
            ui.label(RichText::new(format!(
                "{} Bit · {} Wörter {} · {} Register · {} Flags · {} Befehle  ·  {} Röhren · {} kW · {} Befehle/s",
                isa.word_bits,
                fmt_int(isa.memory_words as f64),
                isa.memory.name(),
                isa.registers.len(),
                isa.flags.len(),
                isa.instructions.len(),
                fmt_int(stats.tubes as f64),
                fmt_f(stats.power_kw, 1),
                fmt_int(stats.ops_per_s)
            ))
            .color(DIM));
            ui.add_space(6.0);
            egui::ScrollArea::vertical().show(ui, |ui| match *page {
                Page::Machine => machine_page(ui, isa, tubes, &tube),
                Page::Registers => registers_page(ui, isa, note),
                Page::Instructions => instructions_page(ui, isa, instr),
                Page::Overview => overview_page(ui, isa, &stats),
            });
        });
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(120));
        build
    }

    fn library(&mut self, ui: &mut egui::Ui) {
        section(ui, "Befehlssätze", |ui| {
            ui.set_min_width(ui.available_width());
            let mut pick = None;
            for (i, isa) in self.isas.iter().enumerate() {
                let text = if isa.check().0.is_empty() { RichText::new(&isa.name) } else { RichText::new(format!("⚠ {}", isa.name)).color(RED) };
                if ui.selectable_label(i == self.selected, text).clicked() {
                    pick = Some(i);
                }
            }
            if let Some(i) = pick {
                self.select(i);
            }
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                if ui.button("➕ Neu").on_hover_text("Kleine Akkumulator-Maschine als Startpunkt").clicked() {
                    let isa = Isa::minimal(&self.unique_name("Mein Rechner"));
                    self.isas.push(isa);
                    self.select(self.isas.len() - 1);
                }
                if ui.button("📋 Kopie").clicked() {
                    let mut isa = self.isas[self.selected].clone();
                    isa.name = self.unique_name(&format!("{} Kopie", isa.name));
                    self.isas.push(isa);
                    self.select(self.isas.len() - 1);
                }
                if ui.add_enabled(self.isas.len() > 1, egui::Button::new("🗑 Löschen")).clicked() {
                    self.isas.remove(self.selected);
                    self.select(self.selected.saturating_sub(1));
                }
            });
            if ui.small_button("↺ fehlende Vorlagen zurückholen").clicked() {
                for p in presets() {
                    if !self.isas.iter().any(|i| i.name == p.name) {
                        self.isas.push(p);
                    }
                }
            }
        });
    }
}

fn machine_page(ui: &mut egui::Ui, isa: &mut Isa, tubes: &[Tube], tube: &Tube) {
    section(ui, "Wort & Speicher", |ui| {
        ui.horizontal(|ui| {
            ui.label("Name");
            ui.text_edit_singleline(&mut isa.name);
        });
        let old = isa.word_bits;
        ui.add(Slider::new(&mut isa.word_bits, MIN_WORD..=MAX_WORD).text("Wortbreite").suffix(" Bit"));
        if isa.word_bits != old {
            // Registers as wide as the word grow and shrink with it.
            for r in isa.registers.iter_mut().filter(|r| r.bits == old) {
                r.bits = isa.word_bits;
            }
        }
        ui.horizontal(|ui| {
            ui.label("Ein Befehl belegt");
            ui.radio_value(&mut isa.instr_words, 1, "1 Wort");
            ui.radio_value(&mut isa.instr_words, 2, "2 Wörter");
        });
        small(ui, format!("Ein Befehlswort hat damit {} Bit. Zwei Wörter je Befehl: mehr Platz für Adressen, aber jeder Befehl braucht zwei Speicherzugriffe.", isa.word_bits * isa.instr_words));
        ui.horizontal(|ui| {
            ui.label("Speicher");
            egui::ComboBox::from_id_salt("isa_mem").selected_text(format!("{} Wörter", fmt_int(isa.memory_words as f64))).show_ui(ui, |ui| {
                let mut n = MIN_MEMORY;
                while n <= MAX_MEMORY {
                    ui.selectable_value(&mut isa.memory_words, n, format!("{} Wörter", fmt_int(n as f64)));
                    n *= 2;
                }
            });
        });
        let bits = (isa.memory_words * isa.word_bits as usize) as f64;
        small(ui, format!("{} Bit = {} Byte. Eine Adresse braucht {} Bit.", fmt_int(bits), fmt_int(bits / 8.0), isa.addr_bits()));
    });
    ui.add_space(8.0);
    section(ui, "Speichertechnik", |ui| {
        for tech in MemoryTech::ALL {
            ui.radio_value(&mut isa.memory, tech, tech.name());
            if isa.memory == tech {
                ui.indent(tech.name(), |ui| small(ui, tech.description()));
            }
        }
    });
    ui.add_space(8.0);
    section(ui, "Logik & Takt", |ui| {
        ui.horizontal(|ui| {
            ui.label("Logikröhre");
            tube_combo(ui, "isa_tube", tubes, &mut isa.tube);
        });
        let max = tube.max_clock_khz().max(2.0);
        small(ui, format!("Die {} schaltet schnell genug für höchstens {} kHz Takt (eigene Röhren baust du im Röhren-Designer).", tube.name, fmt_int(max)));
        ui.add(Slider::new(&mut isa.clock_khz, 1.0..=max).logarithmic(true).text("Takt").suffix(" kHz"));
    });
    ui.add_space(8.0);
    section(ui, "So sind die Befehle aufgebaut", |ui| {
        let l = isa.layout();
        small(ui, format!(
            "Vorne steht der Befehlscode: {} Bit für {} Befehle. Jedes Registerfeld braucht {} Bit für {} Register. Der Rest ist für Adresse oder Zahl.",
            l.opcode,
            isa.instructions.len(),
            l.reg,
            isa.registers.len()
        ));
        let mut shown = Vec::new();
        for (i, ins) in isa.instructions.iter().enumerate() {
            if !shown.contains(&ins.format) {
                shown.push(ins.format);
                ui.label(RichText::new(format!("{} – z. B. {}", ins.format.name(), ins.mnemonic)).color(DIM));
                draw_layout(ui, isa, i);
            }
        }
    });
}

fn registers_page(ui: &mut egui::Ui, isa: &mut Isa, note: &mut String) {
    let mut rename = None;
    // Field ids include the machine, so a half-typed name never lands in another instruction set.
    let key = isa.name.clone();
    section(ui, "Register", |ui| {
        small(ui, "Register sind die schnellen Speicherplätze im Rechenwerk, jedes Bit ein Röhren-Flipflop. In der Befehlssprache schreibst du ihren Namen; R[r] meint das Register mit der Nummer aus dem Befehlsfeld r.");
        let mut remove = None;
        egui::Grid::new("isa_regs").striped(true).num_columns(5).show(ui, |ui| {
            for h in ["Nr.", "Name", "Bit", "Wofür", ""] {
                ui.label(RichText::new(h).color(DIM));
            }
            ui.end_row();
            for (i, r) in isa.registers.iter_mut().enumerate() {
                ui.label(RichText::new(i.to_string()).monospace().color(DIM));
                if let Some(new) = commit_field(ui, egui::Id::unique(("isa_reg", &key, i)), &r.name, 70.0) {
                    rename = Some((r.name.clone(), new));
                }
                ui.add(egui::DragValue::new(&mut r.bits).range(1..=MAX_WORD).suffix(" Bit"));
                ui.add_sized(vec2(360.0, 22.0), egui::TextEdit::singleline(&mut r.description));
                if ui.small_button("🗑").on_hover_text("Register entfernen").clicked() {
                    remove = Some(i);
                }
                ui.end_row();
            }
        });
        if let Some(i) = remove {
            isa.registers.remove(i);
        }
        if ui.button("➕ Register").clicked() {
            let name = (0..).map(|k| format!("R{k}")).find(|n| isa.name_problem(n, "").is_none()).unwrap();
            isa.registers.push(Register { name, bits: isa.word_bits, description: String::new() });
        }
    });
    ui.add_space(8.0);
    section(ui, "Flags", |ui| {
        small(ui, "Flags sind einzelne Bits, die sich ein Befehl merkt – etwa „Ergebnis war null“ – damit ein Sprungbefehl danach entscheiden kann. Jeder Wert ungleich 0 setzt ein Flag.");
        let mut remove = None;
        egui::Grid::new("isa_flags").striped(true).num_columns(3).show(ui, |ui| {
            for (i, f) in isa.flags.iter_mut().enumerate() {
                if let Some(new) = commit_field(ui, egui::Id::unique(("isa_flag", &key, i)), &f.name, 70.0) {
                    rename = Some((f.name.clone(), new));
                }
                ui.add_sized(vec2(440.0, 22.0), egui::TextEdit::singleline(&mut f.description));
                if ui.small_button("🗑").on_hover_text("Flag entfernen").clicked() {
                    remove = Some(i);
                }
                ui.end_row();
            }
        });
        if let Some(i) = remove {
            isa.flags.remove(i);
        }
        if ui.button("➕ Flag").clicked() {
            let name = ["Z", "C", "N", "V", "P", "I"].into_iter().map(String::from).chain((0..).map(|k| format!("F{k}"))).find(|n| isa.name_problem(n, "").is_none()).unwrap();
            isa.flags.push(Flag { name, description: String::new() });
        }
    });
    if let Some((old, new)) = rename {
        match isa.name_problem(&new, &old) {
            Some(why) => *note = format!("„{new}“ geht nicht: {why}."),
            None => {
                isa.rename(&old, &new);
                *note = format!("{old} heißt jetzt {new} – auch in allen Befehlen und Beispielprogrammen.");
            }
        }
    }
    if !note.is_empty() {
        ui.colored_label(AMBER, note.as_str());
    }
    ui.add_space(8.0);
    section(ui, "Immer eingebaut", |ui| {
        egui::Grid::new("isa_builtin").num_columns(2).show(ui, |ui| {
            for (name, what) in [
                ("PC", format!("Befehlszähler, {} Bit: zeigt auf den nächsten Befehl. „PC = a“ ist ein Sprung.", isa.addr_bits())),
                ("M[x]", format!("Speicherwort an Adresse x ({} Wörter)", fmt_int(isa.memory_words as f64))),
                ("IN", format!("die {} Eingabeschalter am Bedienfeld", isa.word_bits)),
                ("carry", "das Bit, das bei der letzten Zuweisung an ein Register oder Speicherwort oben herausgefallen ist".into()),
            ] {
                ui.label(RichText::new(name).monospace().color(CODE));
                ui.label(what);
                ui.end_row();
            }
        });
    });
}

fn instructions_page(ui: &mut egui::Ui, isa: &mut Isa, sel: &mut usize) {
    *sel = (*sel).min(isa.instructions.len().saturating_sub(1));
    let opcode_bits = isa.layout().opcode as usize;
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            ui.set_width(240.0);
            section(ui, "Befehle", |ui| {
                small(ui, "Code (binär) und Kürzel. Die Position in der Liste ist der Befehlscode.");
                egui::ScrollArea::vertical().id_salt("isa_instr_list").max_height(430.0).show(ui, |ui| {
                    for i in 0..isa.instructions.len() {
                        let ok = isa.parse(i).is_ok();
                        let ins = &isa.instructions[i];
                        let text = RichText::new(format!("{i:0opcode_bits$b}  {} {}", ins.mnemonic, ins.format.example())).monospace();
                        if ui.selectable_label(i == *sel, if ok { text } else { text.color(RED) }).clicked() {
                            *sel = i;
                        }
                    }
                });
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    if ui.button("➕").on_hover_text("Neuer Befehl").clicked() {
                        let name = (1..).map(|k| format!("NEU{k}")).find(|m| !isa.instructions.iter().any(|i| &i.mnemonic == m)).unwrap();
                        isa.instructions.push(Instruction { mnemonic: name, format: Format::None, semantics: String::new(), cycles: 1, description: String::new() });
                        *sel = isa.instructions.len() - 1;
                    }
                    if !isa.instructions.is_empty() {
                        if ui.button("📋").on_hover_text("Befehl kopieren").clicked() {
                            let mut copy = isa.instructions[*sel].clone();
                            copy.mnemonic.push('2');
                            isa.instructions.insert(*sel + 1, copy);
                            *sel += 1;
                        }
                        if ui.add_enabled(*sel > 0, egui::Button::new("⬆")).on_hover_text("Nach oben (Code wird kleiner)").clicked() {
                            isa.instructions.swap(*sel, *sel - 1);
                            *sel -= 1;
                        }
                        if ui.add_enabled(*sel + 1 < isa.instructions.len(), egui::Button::new("⬇")).on_hover_text("Nach unten").clicked() {
                            isa.instructions.swap(*sel, *sel + 1);
                            *sel += 1;
                        }
                        if ui.button("🗑").on_hover_text("Befehl löschen").clicked() {
                            isa.instructions.remove(*sel);
                            *sel = sel.saturating_sub(1);
                        }
                    }
                });
            });
        });
        ui.vertical(|ui| {
            if isa.instructions.is_empty() {
                section(ui, "Noch keine Befehle", |ui| ui.label("Leg mit ➕ den ersten Befehl an."));
                return;
            }
            section(ui, "Befehl bearbeiten", |ui| instruction_editor(ui, isa, *sel));
            ui.add_space(8.0);
            section(ui, "Bitaufbau", |ui| draw_layout(ui, isa, *sel));
            ui.add_space(8.0);
            section(ui, "Die Befehlssprache", dsl_help);
        });
    });
}

fn instruction_editor(ui: &mut egui::Ui, isa: &mut Isa, i: usize) {
    let example = {
        let regs: Vec<&str> = isa.registers.iter().map(|r| r.name.as_str()).collect();
        let ins = &isa.instructions[i];
        let ops = match ins.format {
            Format::None => String::new(),
            Format::Addr => " 42".into(),
            Format::Imm => " #5".into(),
            Format::Reg => format!(" {}", regs.first().unwrap_or(&"?")),
            Format::RegAddr => format!(" {}, 42", regs.first().unwrap_or(&"?")),
            Format::RegImm => format!(" {}, #5", regs.first().unwrap_or(&"?")),
            Format::RegReg => format!(" {}, {}", regs.first().unwrap_or(&"?"), regs.get(1).or(regs.first()).unwrap_or(&"?")),
        };
        format!("{}{ops}", ins.mnemonic)
    };
    let ins = &mut isa.instructions[i];
    egui::Grid::new("isa_instr_edit").num_columns(2).show(ui, |ui| {
        ui.label("Kürzel");
        ui.add(egui::TextEdit::singleline(&mut ins.mnemonic).desired_width(100.0).font(egui::TextStyle::Monospace));
        ui.end_row();
        ui.label("Operanden");
        egui::ComboBox::from_id_salt("isa_format").selected_text(ins.format.name()).width(240.0).show_ui(ui, |ui| {
            for f in Format::ALL {
                ui.selectable_value(&mut ins.format, f, f.name());
            }
        });
        ui.end_row();
        ui.label("Takte");
        ui.horizontal(|ui| {
            ui.add(egui::DragValue::new(&mut ins.cycles).range(1..=MAX_CYCLES));
            small(ui, "im Rechen- und Steuerwerk, Speicherzugriffe kommen dazu");
        });
        ui.end_row();
        ui.label("Beschreibung");
        ui.add(egui::TextEdit::singleline(&mut ins.description).desired_width(420.0));
        ui.end_row();
        ui.label("Im Assembler");
        ui.label(RichText::new(example).monospace().color(CODE));
        ui.end_row();
    });
    ui.add_space(4.0);
    ui.label("Was der Befehl tut:");
    ui.add(egui::TextEdit::multiline(&mut ins.semantics).code_editor().desired_rows(4).desired_width(f32::INFINITY));
    match isa.parse(i) {
        Ok(code) => {
            let u = sem::uses(&code);
            let mut parts = Vec::new();
            for (on, what) in [(u.adder, "Addierer"), (u.logic != 0, "Logikgatter"), (u.shift, "Schieberegister"), (u.mul, "Multiplizierwerk"), (u.div, "Dividierwerk"), (u.compare, "Vergleicher")] {
                if on {
                    parts.push(what);
                }
            }
            let hw = if parts.is_empty() { "nur Leitungen und Register".to_string() } else { parts.join(", ") };
            let plural = |n: u32, one: &str, many: &str| format!("{n} {}", if n == 1 { one } else { many });
            ui.colored_label(PHOSPHOR, format!("✔ verstanden: {}, {} · braucht {hw}", plural(u.statements, "Anweisung", "Anweisungen"), plural(u.mem_accesses, "Speicherzugriff", "Speicherzugriffe")));
        }
        Err(e) => {
            ui.colored_label(RED, format!("✖ {e}"));
        }
    }
}

fn dsl_help(ui: &mut egui::Ui) {
    egui::Grid::new("isa_help").num_columns(2).striped(true).show(ui, |ui| {
        for (code, what) in [
            ("A = A + M[a]", "Zuweisung: rechts rechnen, links speichern"),
            ("A = A - M[a]; C = carry", "mehrere Anweisungen mit ; oder neuer Zeile"),
            ("if A == 0 then PC = a", "Bedingung; „PC = …“ ist ein Sprung"),
            ("if Z { … } else { … }", "Bedingung mit mehreren Anweisungen"),
            ("R[r] = R[r] + R[s]", "Register über die Nummern aus den Feldern r und s"),
            ("a  n  r  s", "Operanden: Adresse, Zahl, Register-Nummern – je nach Format"),
            ("M[x]  IN  PC  carry", "Speicher, Eingabeschalter, Befehlszähler, Übertragsbit"),
            ("msb(x)  signed(x)", "oberstes Bit · Wert mit Vorzeichen"),
            ("out x   outc x   halt", "Zahl drucken · Buchstaben drucken · anhalten"),
            ("+ - * / % & | ^ ~ << >>", "rechnen und Bits verknüpfen"),
            ("== != < <= > >= && || !", "vergleichen (1 = wahr, 0 = falsch)"),
            ("// …", "Kommentar"),
        ] {
            ui.label(RichText::new(code).monospace().color(CODE));
            ui.label(what);
            ui.end_row();
        }
    });
}

/// Boxes for opcode, register fields and address/number field of instruction `i`.
fn draw_layout(ui: &mut egui::Ui, isa: &Isa, i: usize) {
    let l = isa.layout();
    let f = isa.instructions[i].format;
    let mut parts = vec![("Befehlscode", l.opcode, AMBER, format!("{i:0w$b}", w = l.opcode as usize))];
    for name in ["r", "s"].into_iter().take(f.regs() as usize) {
        parts.push((name, l.reg, Color32::from_rgb(120, 200, 140), format!("Reg. {name}")));
    }
    let used: u32 = parts.iter().map(|p| p.1).sum();
    if used > l.total || (f.has_field() && used == l.total) {
        ui.colored_label(RED, format!("Passt nicht: {used} Bit Code und Register, aber nur {} Bit im Befehl.", l.total));
        return;
    }
    let rest = l.total - used;
    if f.has_field() {
        let what = if f.field_is_addr() { "Adresse a" } else { "Zahl n" };
        parts.push((what, rest, CODE, format!("0 … {}", fmt_int(mask(rest) as f64))));
    } else if rest > 0 {
        parts.push(("frei", rest, Color32::from_rgb(90, 94, 104), String::new()));
    }
    let width = ui.available_width().min(760.0);
    let (rect, _) = ui.allocate_exact_size(vec2(width, 58.0), Sense::hover());
    let p = ui.painter();
    let per_bit = width / l.total as f32;
    let mut x = rect.left();
    let mut bit = l.total;
    for (name, bits, color, detail) in parts {
        let r = Rect::from_min_size(pos2(x, rect.top() + 14.0), vec2(bits as f32 * per_bit, 30.0));
        p.rect(r.shrink(1.0), 3.0, alpha(color, 0.22), Stroke::new(1.0, color), StrokeKind::Inside);
        // Longest label that fits the box, at roughly 7 px per character.
        let short = if name == "Befehlscode" { "Code" } else { "" };
        let label = [format!("{name} · {bits} Bit"), name.to_string(), short.to_string()].into_iter().find(|t| t.chars().count() as f32 * 7.0 < r.width() - 4.0).unwrap_or_default();
        p.text(r.center(), Align2::CENTER_CENTER, label, FontId::proportional(13.0), color);
        p.text(pos2(r.left() + 2.0, rect.top()), Align2::LEFT_TOP, (bit - 1).to_string(), FontId::monospace(10.0), DIM);
        if detail.chars().count() as f32 * 6.6 < r.width() {
            p.text(pos2(r.center().x, r.bottom() + 2.0), Align2::CENTER_TOP, detail, FontId::monospace(11.0), DIM);
        }
        x = r.right();
        bit -= bits;
    }
    p.text(pos2(rect.right() - 2.0, rect.top()), Align2::RIGHT_TOP, "0", FontId::monospace(10.0), DIM);
    if isa.instr_words == 2 {
        let mx = rect.left() + isa.word_bits as f32 * per_bit;
        p.add(egui::Shape::dashed_line(&[pos2(mx, rect.top() + 10.0), pos2(mx, rect.top() + 48.0)], Stroke::new(2.0, RED), 4.0, 3.0));
    }
}

fn overview_page(ui: &mut egui::Ui, isa: &Isa, stats: &Stats) {
    ui.horizontal_wrapped(|ui| {
        stat_card(ui, &fmt_int(stats.tubes as f64), "Röhren", AMBER);
        stat_card(ui, &format!("{} kW", fmt_f(stats.power_kw, 1)), "Stromverbrauch", RED);
        stat_card(ui, &fmt_int(stats.ops_per_s), "Befehle pro Sekunde", PHOSPHOR);
        stat_card(ui, &format!("{} h", fmt_f(stats.mtbf_h, 1)), "bis zum nächsten Röhrentod", NEON);
    });
    ui.add_space(8.0);
    section(ui, "Wo stecken die Röhren?", |ui| breakdown(ui, stats));
    ui.add_space(8.0);
    section(ui, &format!("So sieht er aus: {} Schränke", stats.cabinets), |ui| racks(ui, stats));
    ui.add_space(8.0);
    section(ui, "Gut zu wissen", |ui| facts(ui, isa, stats));
    ui.add_space(8.0);
    section(ui, "Befehlsübersicht", |ui| {
        let clock = isa.clock_khz.min(stats.max_clock_khz);
        egui::Grid::new("isa_ref").striped(true).num_columns(4).show(ui, |ui| {
            for h in ["Code", "Befehl", "Dauer", "Was er tut"] {
                ui.label(RichText::new(h).color(DIM));
            }
            ui.end_row();
            let bits = isa.layout().opcode as usize;
            for (i, ins) in isa.instructions.iter().enumerate() {
                let accesses = isa.parse(i).map(|c| sem::uses(&c).mem_accesses).unwrap_or(0) + isa.instr_words;
                let us = ins.cycles as f64 / clock * 1e3 + accesses as f64 * stats.access_us;
                ui.label(RichText::new(format!("{i:0bits$b}")).monospace().color(DIM));
                ui.label(RichText::new(format!("{} {}", ins.mnemonic, ins.format.example())).monospace().color(AMBER)).on_hover_text(&ins.description);
                ui.label(format!("{} µs", fmt_f(us, 1)));
                ui.label(RichText::new(ins.semantics.replace('\n', "; ")).monospace().color(CODE));
                ui.end_row();
            }
        });
    });
}

fn breakdown(ui: &mut egui::Ui, s: &Stats) {
    let max = s.sections.iter().map(|x| x.1).max().unwrap_or(1).max(1) as f32;
    let width = ui.available_width().min(700.0);
    for (name, n) in &s.sections {
        let (rect, _) = ui.allocate_exact_size(vec2(width, 22.0), Sense::hover());
        let p = ui.painter();
        p.text(rect.left_center(), Align2::LEFT_CENTER, *name, FontId::proportional(14.0), DIM);
        let bar = Rect::from_min_size(rect.min + vec2(150.0, 3.0), vec2((width - 220.0) * *n as f32 / max, 16.0));
        p.rect_filled(bar, 3.0, alpha(AMBER, 0.85));
        p.text(bar.right_center() + vec2(8.0, 0.0), Align2::LEFT_CENTER, fmt_int(*n as f64), FontId::monospace(14.0), AMBER);
    }
}

/// Cabinets full of tiny glowing tubes, flickering.
fn racks(ui: &mut egui::Ui, s: &Stats) {
    const SHOWN: u32 = 18;
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width().min(760.0), 170.0), Sense::hover());
    let p = ui.painter();
    let t = ui.input(|i| i.time);
    let mut left = s.tubes;
    for c in 0..s.cabinets.min(SHOWN) {
        let cab = Rect::from_min_size(rect.min + vec2(c as f32 * 41.0, 0.0), vec2(37.0, 160.0));
        p.rect_filled(cab, 3.0, METAL);
        p.rect_stroke(cab, 3.0, Stroke::new(1.0, Color32::from_rgb(70, 76, 88)), StrokeKind::Inside);
        let here = left.min(400);
        left -= here;
        for k in 0..here {
            let (col, row) = (k % 8, k / 8);
            let pos = pos2(cab.left() + 4.0 + col as f32 * 4.1, cab.top() + 6.0 + row as f32 * 3.0);
            let flick = ((k as f64 * 12.9898 + c as f64 * 78.233 + (t * 2.0).floor()).sin() * 43758.5453).fract().abs() as f32;
            p.circle_filled(pos, 1.1, lerp(Color32::from_rgb(120, 50, 20), NEON, 0.6 + 0.4 * flick));
        }
    }
    if s.cabinets > SHOWN {
        p.text(rect.min + vec2(SHOWN as f32 * 41.0 + 6.0, 80.0), Align2::LEFT_CENTER, format!("+ {} weitere", s.cabinets - SHOWN), FontId::proportional(16.0), DIM);
    }
}

fn facts(ui: &mut egui::Ui, isa: &Isa, s: &Stats) {
    let bits = (isa.memory_words * isa.word_bits as usize) as f64;
    let phone_bytes = 8e9;
    let modern_ops = 1e10;
    for line in [
        format!("⚡ {} kW – so viel wie {} Herdplatten auf voller Stufe.", fmt_f(s.power_kw, 1), fmt_int((s.power_kw / 1.5).max(1.0))),
        format!("💾 Speicher: {} Bit = {} Byte. Ein heutiges Handy hat rund {}-mal so viel.", fmt_int(bits), fmt_int(bits / 8.0), fmt_int(phone_bytes / (bits / 8.0))),
        format!("⏱ Ein Befehl dauert im Schnitt {} µs (Speicherzugriff {} µs). Ein heutiger Prozessor ist etwa {}-mal schneller.", fmt_f(s.instr_us, 1), fmt_f(s.access_us, 1), fmt_int(modern_ops / s.ops_per_s)),
        format!("🔧 Mit {} Röhren brennt im Schnitt alle {} Stunden eine durch.", fmt_int(s.tubes as f64), fmt_f(s.mtbf_h, 1)),
        format!("🏭 {} Schränke, etwa {} kg schwer.", s.cabinets, fmt_int(s.cabinets as f64 * 250.0)),
    ] {
        ui.label(line);
    }
}
