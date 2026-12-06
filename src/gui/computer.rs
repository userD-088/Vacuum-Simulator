//! The tube computer: front panel, Williams-tube memory, program editor and teletype.
use super::*;
use egui::{pos2, vec2, Align2, Rect, Sense, Slider, StrokeKind};
use vacsim::computer::asm::assemble;
use vacsim::computer::design::{Design, Stats};
use vacsim::computer::machine::{Machine, Status, DESCRIPTIONS, MNEMONICS};
use vacsim::computer::programs::DEMOS;

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
enum Failures {
    Off,
    Realistic,
    Often,
}

/// Instructions simulated per frame at most, so the window stays responsive.
const MAX_PER_FRAME: u64 = 400_000;

#[derive(Serialize, Deserialize)]
#[serde(default)]
pub struct ComputerPanel {
    design: Design,
    source: String,
    speed: f64,
    failures: Failures,
    #[serde(skip)]
    machine: Option<Machine>,
    #[serde(skip)]
    running: bool,
    #[serde(skip)]
    budget: f64,
    #[serde(skip)]
    message: (String, bool),
    #[serde(skip)]
    lamps: [Vec<f32>; 3],
}

impl Default for ComputerPanel {
    fn default() -> Self {
        ComputerPanel {
            design: Design::standard(),
            source: DEMOS[0].1.to_string(),
            speed: 12.0,
            failures: Failures::Off,
            machine: None,
            running: false,
            budget: 0.0,
            message: (String::new(), false),
            lamps: Default::default(),
        }
    }
}

impl ComputerPanel {
    pub fn sanitize(&mut self) {
        self.design.sanitize();
        if !self.design.tube.is_valid() {
            self.design.tube = Design::standard().tube;
        }
        self.speed = self.speed.clamp(1.0, 1e6);
    }

    pub fn build(&mut self, design: Design) {
        self.design = design;
        self.machine = None;
        self.reload();
        self.running = !self.message.1;
    }

    /// Fresh machine for the current design with the assembled source loaded.
    fn reload(&mut self) {
        let d = &self.design;
        let mut m = Machine::new(d.word_bits, d.memory_words, d.multiplier);
        if let Some(old) = &self.machine {
            if old.word_bits == m.word_bits {
                m.switches = old.switches;
            }
            m.faults = old.faults.clone();
            m.faults.retain(|f| !matches!(f.loc, vacsim::computer::machine::Loc::Mem(i) if i >= m.mem.len()));
        }
        self.message = match assemble(&self.source, d.word_bits, d.memory_words) {
            Ok(prog) => match m.load(&prog) {
                Ok(()) => (format!("Programm geladen: {} Wörter", prog.len()), false),
                Err(e) => (e, true),
            },
            Err(e) => (format!("Zeile {}: {}", e.line, e.msg), true),
        };
        self.running = false;
        self.budget = 0.0;
        self.machine = Some(m);
    }

    pub fn ui(&mut self, ui: &mut egui::Ui) {
        if self.machine.is_none() {
            self.reload();
            self.running = !self.message.1;
        }
        let stats = self.design.stats();
        let executed = self.run_frame(ui, &stats);
        self.update_lamps(executed);

        egui::Panel::right("crt_panel").resizable(false).exact_size(430.0).frame(egui::Frame::new().inner_margin(egui::Margin { left: 12, ..Default::default() })).show(ui, |ui| {
            let m = self.machine.as_mut().unwrap();
            section(ui, "Williams-Röhre · Arbeitsspeicher", |ui| {
                crt(ui, m, 400.0);
                ui.label(RichText::new("Jeder Strich ist eine 1, jeder Punkt eine 0. Klick schaltet ein Bit um.").small().color(DIM));
            });
            ui.add_space(8.0);
            section(ui, "Fernschreiber", |ui| teletype(ui, m));
        });

        egui::CentralPanel::default().frame(egui::Frame::new()).show(ui, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                let d = &self.design;
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(&d.name).size(26.0).strong().color(AMBER));
                    ui.label(RichText::new(format!(
                        "{} Bit · {} Wörter {} · {} Röhren ({}) · {} kW · {} kHz Takt{}",
                        d.word_bits,
                        fmt_int(d.memory_words as f64),
                        d.memory.name(),
                        fmt_int(stats.tubes as f64),
                        d.tube.name,
                        fmt_f(stats.power_kw, 1),
                        fmt_int(d.clock_khz),
                        if d.multiplier { " · Multiplizierwerk" } else { "" }
                    )).color(DIM));
                });
                ui.add_space(6.0);
                section(ui, "Bedienfeld", |ui| self.front_panel(ui, &stats));
                ui.add_space(8.0);
                section(ui, "Programm", |ui| self.program_editor(ui));
            });
        });
    }

    /// Runs the machine for this frame; returns per-bit "on" counts and the step count.
    fn run_frame(&mut self, ui: &egui::Ui, stats: &Stats) -> Option<([Vec<u32>; 3], u32)> {
        if !self.running {
            return None;
        }
        ui.ctx().request_repaint();
        let m = self.machine.as_mut().unwrap();
        let dt = ui.input(|i| i.stable_dt).min(0.1) as f64;
        self.budget = (self.budget + self.speed * dt).min(MAX_PER_FRAME as f64);
        let n = self.budget.floor() as u64;
        self.budget -= n as f64;
        let w = m.word_bits as usize;
        let mut counts = [vec![0u32; w], vec![0u32; pc_bits(m)], vec![0u32; w]];
        let mut done = 0;
        for _ in 0..n {
            m.step();
            done += 1;
            for (slot, value) in [(0, m.acc), (1, m.pc as u64), (2, m.ir)] {
                for (b, c) in counts[slot].iter_mut().enumerate() {
                    *c += (value >> b & 1) as u32;
                }
            }
            if m.status != Status::Ready {
                self.running = false;
                break;
            }
        }
        let p_fail = match self.failures {
            Failures::Off => 0.0,
            Failures::Realistic => stats.instr_us * 1e-6 / (stats.mtbf_h * 3600.0),
            Failures::Often => 1.0 / (25.0 * self.speed),
        };
        if done > 0 && m.chance(1.0 - (-(done as f64) * p_fail).exp()) {
            self.message = (m.break_random_tube(), true);
        }
        (done > 0).then_some((counts, done))
    }

    /// Lamp brightness: share of time a bit was on during the frame, with a little afterglow.
    fn update_lamps(&mut self, executed: Option<([Vec<u32>; 3], u32)>) {
        let m = self.machine.as_ref().unwrap();
        let bits = |v: u64, n: usize| (0..n).map(|b| (v >> b & 1) as f32).collect::<Vec<f32>>();
        let w = m.word_bits as usize;
        let now = match executed {
            Some((counts, n)) => counts.map(|c| c.iter().map(|x| *x as f32 / n as f32).collect()),
            None => [bits(m.acc, w), bits(m.pc as u64, pc_bits(m)), bits(m.ir, w)],
        };
        for (lamp, new) in self.lamps.iter_mut().zip(now) {
            if lamp.len() == new.len() {
                for (l, n) in lamp.iter_mut().zip(&new) {
                    *l = 0.45 * *l + 0.55 * n;
                }
            } else {
                *lamp = new;
            }
        }
    }

    fn front_panel(&mut self, ui: &mut egui::Ui, stats: &Stats) {
        let m = self.machine.as_mut().unwrap();
        let w = m.word_bits;
        let label = |ui: &mut egui::Ui, s: &str| {
            ui.add_sized([120.0, 30.0], egui::Label::new(RichText::new(s).color(DIM)));
        };
        let digits = |bits: u32| ((bits as f64) * 0.30103).ceil() as usize + 1;

        ui.horizontal(|ui| {
            label(ui, "Befehlszähler");
            lamp_row(ui, &self.lamps[1], AMBER);
            ui.add_space(10.0);
            nixie(ui, &m.pc.to_string(), digits(pc_bits(m) as u32));
        });
        ui.horizontal(|ui| {
            label(ui, "Befehl");
            lamp_row(ui, &self.lamps[2], AMBER);
            ui.add_space(10.0);
            ui.label(RichText::new(m.disassemble(m.ir)).monospace().size(20.0).color(AMBER));
        });
        ui.horizontal(|ui| {
            label(ui, "Akkumulator");
            lamp_row(ui, &self.lamps[0], NEON);
            ui.add_space(10.0);
            nixie(ui, &m.signed(m.acc).to_string(), digits(w));
        });
        ui.horizontal(|ui| {
            label(ui, "Eingabeschalter");
            for b in (0..w).rev() {
                let mut on = m.switches >> b & 1 == 1;
                if toggle_switch(ui, &mut on) {
                    m.switches ^= 1 << b;
                }
                if b % 4 == 0 && b > 0 {
                    ui.add_space(6.0);
                }
            }
            ui.add_space(10.0);
            nixie(ui, &(m.switches & m.mask()).to_string(), digits(w));
        });
        ui.add_space(8.0);
        ui.separator();

        let big = |text: &str, fill: Color32| egui::Button::new(RichText::new(text).size(17.0).color(Color32::BLACK)).fill(fill).min_size(vec2(110.0, 34.0));
        let ready = m.status == Status::Ready;
        let mut pressed = "";
        ui.horizontal(|ui| {
            for (text, color) in [("▶ Start", PHOSPHOR), ("⏸ Stopp", AMBER), ("⏭ Schritt", Color32::from_rgb(150, 190, 255)), ("⟲ Neu laden", Color32::from_rgb(200, 200, 210))] {
                if ui.add(big(text, color)).clicked() {
                    pressed = text;
                }
            }
        });
        match pressed {
            "▶ Start" => {
                if !ready {
                    self.reload();
                }
                self.running = true;
            }
            "⏸ Stopp" => self.running = false,
            "⏭ Schritt" => {
                self.running = false;
                self.machine.as_mut().unwrap().step();
            }
            "⟲ Neu laden" => self.reload(),
            _ => {}
        }
        ui.horizontal(|ui| {
            ui.add(Slider::new(&mut self.speed, 1.0..=1_000_000.0).logarithmic(true).fixed_decimals(0).text("Befehle pro Sekunde"));
            if ui.button(format!("Originaltempo ({}/s)", fmt_int(stats.ops_per_s))).on_hover_text("So schnell wäre die echte Maschine mit diesem Bauplan").clicked() {
                self.speed = stats.ops_per_s.clamp(1.0, 1e6);
            }
        });

        let m = self.machine.as_mut().unwrap();
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            let blink = (ui.input(|i| i.time) * 3.0).sin() > 0.0;
            let status_lamp = |ui: &mut egui::Ui, on: bool, color: Color32, text: &str| {
                lamp(ui, if on { 1.0 } else { 0.05 }, color);
                ui.label(RichText::new(text).color(if on { color } else { DIM }).strong());
                ui.add_space(8.0);
            };
            status_lamp(ui, self.running, PHOSPHOR, "LÄUFT");
            status_lamp(ui, m.status == Status::Halted, AMBER, "HALT");
            status_lamp(ui, matches!(m.status, Status::Error(_)), RED, "FEHLER");
            status_lamp(ui, !m.faults.is_empty() && blink, RED, "RÖHRE DEFEKT");
        });
        let real_s = m.steps as f64 * stats.instr_us * 1e-6;
        ui.label(RichText::new(format!("{} Befehle ausgeführt · die echte Maschine hätte dafür {} s gebraucht", fmt_int(m.steps as f64), fmt_f(real_s, 2))).color(DIM).small());
        if let Status::Error(e) = &m.status {
            ui.colored_label(RED, e);
        }
        if !self.message.0.is_empty() {
            ui.colored_label(if self.message.1 { RED } else { PHOSPHOR }, &self.message.0);
        }
        ui.horizontal(|ui| {
            ui.label("Röhrenausfälle:");
            egui::ComboBox::from_id_salt("failures")
                .selected_text(match self.failures {
                    Failures::Off => "aus",
                    Failures::Realistic => "realistisch",
                    Failures::Often => "oft (alle ~25 s)",
                })
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.failures, Failures::Off, "aus");
                    ui.selectable_value(&mut self.failures, Failures::Realistic, "realistisch");
                    ui.selectable_value(&mut self.failures, Failures::Often, "oft (alle ~25 s)");
                });
            if !m.faults.is_empty() && ui.button(format!("🔧 Röhre tauschen ({})", m.faults.len())).clicked() {
                m.repair();
                self.message = ("Röhren getauscht – alles wieder heil.".into(), false);
            }
        });
    }

    fn program_editor(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label("Beispiel laden:");
            egui::ComboBox::from_id_salt("demos").selected_text("auswählen …").show_ui(ui, |ui| {
                for (name, src) in DEMOS {
                    if ui.selectable_label(false, name).clicked() {
                        self.source = src.to_string();
                        self.reload();
                        self.running = !self.message.1;
                    }
                }
            });
            if ui.add(egui::Button::new(RichText::new("⚙ Assemblieren & laden").color(Color32::BLACK)).fill(AMBER)).clicked() {
                self.reload();
            }
        });
        ui.add(egui::TextEdit::multiline(&mut self.source).code_editor().desired_rows(16).desired_width(f32::INFINITY));
        egui::CollapsingHeader::new(RichText::new("Befehlsliste").color(AMBER)).show(ui, |ui| {
            egui::Grid::new("isa").striped(true).num_columns(3).show(ui, |ui| {
                for (i, (m, d)) in MNEMONICS.iter().zip(DESCRIPTIONS).enumerate() {
                    ui.label(RichText::new(format!("{i:X}")).monospace().color(DIM));
                    ui.label(RichText::new(*m).monospace().color(AMBER));
                    ui.label(d);
                    ui.end_row();
                }
            });
            ui.label(RichText::new("Marken: „name:“ vor dem Befehl · Daten: „DAT 42“ · Kommentare nach „;“ · Zahlen auch als 0x1F oder 0b101").small().color(DIM));
        });
    }
}

fn pc_bits(m: &Machine) -> usize {
    (m.mem.len() as f64).log2().ceil().max(1.0) as usize
}

fn lamp_row(ui: &mut egui::Ui, levels: &[f32], color: Color32) {
    for b in (0..levels.len()).rev() {
        lamp(ui, levels[b], color);
        if b % 4 == 0 && b > 0 {
            ui.add_space(6.0);
        }
    }
}

/// Memory as glowing dots and dashes on a cathode-ray tube.
fn crt(ui: &mut egui::Ui, m: &mut Machine, size: f32) {
    let n = m.mem.len();
    let w = m.word_bits as usize;
    let per_row = ((((n * w) as f64).sqrt() / w as f64).round() as usize).max(1);
    let rows = n.div_ceil(per_row);
    let (area, resp) = ui.allocate_exact_size(vec2(size, size + 22.0), Sense::click());
    let rect = Rect::from_min_size(area.min, vec2(size, size));
    let p = ui.painter();
    p.rect_filled(rect.expand(6.0), 22.0, METAL);
    p.rect_filled(rect, 18.0, Color32::from_rgb(3, 12, 6));
    glow(p, rect.center(), size * 0.3, PHOSPHOR, 0.25);

    let inner = rect.shrink(20.0);
    let gap_ratio = 0.6;
    let cell = (inner.width() / (per_row * w) as f32 / (1.0 + gap_ratio / w as f32)).min(inner.height() / rows as f32);
    let gap = cell * gap_ratio;
    let total = vec2(per_row as f32 * (w as f32 * cell + gap) - gap, rows as f32 * cell);
    let origin = inner.center() - total / 2.0;
    let locate = |word: usize, bit: usize| {
        let (r, c) = (word / per_row, word % per_row);
        origin + vec2(c as f32 * (w as f32 * cell + gap) + (w - 1 - bit) as f32 * cell + cell / 2.0, r as f32 * cell + cell / 2.0)
    };
    let tiny = cell < 3.0;
    for (word, val) in m.mem.iter().enumerate() {
        for bit in 0..w {
            let c = locate(word, bit);
            if val >> bit & 1 == 1 {
                if !tiny {
                    p.rect_filled(Rect::from_center_size(c, vec2(cell * 0.95, cell * 0.55)), 1.0, alpha(PHOSPHOR, 0.18));
                }
                p.rect_filled(Rect::from_center_size(c, vec2(cell * 0.7, (cell * 0.25).max(1.0))), 0.0, PHOSPHOR);
            } else if !tiny {
                p.circle_filled(c, cell * 0.11, alpha(PHOSPHOR, 0.35));
            }
        }
    }
    // Program counter frame.
    let a = locate(m.pc, w - 1) - vec2(cell / 2.0, cell / 2.0);
    let b = locate(m.pc, 0) + vec2(cell / 2.0, cell / 2.0);
    p.rect_stroke(Rect::from_min_max(a, b).expand(1.5), 2.0, Stroke::new(1.5, AMBER), StrokeKind::Outside);
    // Scanlines.
    let mut y = rect.top() + 4.0;
    while y < rect.bottom() - 4.0 {
        p.line_segment([pos2(rect.left() + 6.0, y), pos2(rect.right() - 6.0, y)], Stroke::new(1.0, Color32::from_rgba_unmultiplied(0, 0, 0, 40)));
        y += 3.0;
    }

    let Some(pos) = resp.hover_pos() else { return };
    let rel = pos - origin;
    let (c, r) = ((rel.x / (w as f32 * cell + gap)).floor(), (rel.y / cell).floor());
    if c < 0.0 || r < 0.0 || c >= per_row as f32 || r >= rows as f32 {
        return;
    }
    let word = r as usize * per_row + c as usize;
    let col = ((rel.x - c * (w as f32 * cell + gap)) / cell).floor() as isize;
    if word >= n || col < 0 || col >= w as isize {
        return;
    }
    let bit = w - 1 - col as usize;
    let val = m.mem[word];
    p.text(area.left_bottom(), Align2::LEFT_BOTTOM, format!("Adresse {word}: {}  ({})", m.disassemble(val), m.signed(val)), FontId::monospace(13.0), AMBER);
    if resp.clicked() {
        m.mem[word] ^= 1 << bit;
    }
}

fn teletype(ui: &mut egui::Ui, m: &mut Machine) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(format!("{} Zeilen", m.output.len())).color(DIM).small());
        if ui.small_button("✂ Papier abreißen").clicked() {
            m.output.clear();
        }
    });
    egui::Frame::new().fill(Color32::from_rgb(236, 226, 198)).corner_radius(4).inner_margin(10).show(ui, |ui| {
        ui.set_min_height(ui.available_height().max(120.0));
        egui::ScrollArea::vertical().stick_to_bottom(true).auto_shrink([false, false]).show(ui, |ui| {
            let start = m.output.len().saturating_sub(500);
            for v in &m.output[start..] {
                ui.label(RichText::new(v.to_string()).monospace().size(16.0).color(Color32::from_rgb(40, 30, 24)));
            }
            if m.output.is_empty() {
                ui.label(RichText::new("(noch nichts gedruckt)").monospace().color(Color32::from_rgb(140, 128, 110)));
            }
        });
    });
}
