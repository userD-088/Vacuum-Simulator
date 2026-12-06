//! The tube computer: front panel, memory tube, program editor and teletype for any instruction set.
use super::*;
use egui::{pos2, vec2, Align2, Rect, Sense, Slider, StrokeKind};
use vacsim::isa::asm::assemble;
use vacsim::isa::cpu::{Cpu, Status};
use vacsim::isa::{presets::presets, Isa, Stats};

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
enum Failures {
    Off,
    Realistic,
    Often,
}

/// Instructions simulated per frame at most, so the window stays responsive.
const MAX_PER_FRAME: u64 = 400_000;
/// Steps per frame that feed the lamp brightness.
const LAMP_SAMPLES: u64 = 2_000;
/// Bits shown on the memory tube at once.
const BITS_PER_PAGE: usize = 4096;
const LABEL_W: f32 = 120.0;

#[derive(Serialize, Deserialize)]
#[serde(default)]
pub struct ComputerPanel {
    isa: Isa,
    source: String,
    speed: f64,
    failures: Failures,
    #[serde(skip)]
    cpu: Option<Cpu>,
    #[serde(skip)]
    running: bool,
    #[serde(skip)]
    budget: f64,
    #[serde(skip)]
    message: (String, bool),
    /// Brightness per bit: PC, instruction, each register, the flags.
    #[serde(skip)]
    lamps: Vec<Vec<f32>>,
    /// Memory page on the tube; None follows the program counter.
    #[serde(skip)]
    page: Option<usize>,
}

impl Default for ComputerPanel {
    fn default() -> Self {
        let isa = presets().remove(0);
        ComputerPanel {
            source: isa.programs[0].source.clone(),
            isa,
            speed: 12.0,
            failures: Failures::Off,
            cpu: None,
            running: false,
            budget: 0.0,
            message: (String::new(), false),
            lamps: Vec::new(),
            page: None,
        }
    }
}

/// Values and widths of the lamp rows.
fn lamp_values(c: &Cpu) -> Vec<(u64, usize)> {
    let mut v = vec![(c.pc as u64, c.isa.addr_bits() as usize), (c.ir, c.layout.total as usize)];
    v.extend(c.regs.iter().zip(&c.isa.registers).map(|(x, r)| (*x, r.bits as usize)));
    v.push((c.flags.iter().enumerate().fold(0, |acc, (i, f)| acc | (*f as u64) << i), c.flags.len()));
    v
}

fn digits(bits: usize) -> usize {
    ((bits as f64) * std::f64::consts::LOG10_2).ceil().max(1.0) as usize
}

impl ComputerPanel {
    pub fn sanitize(&mut self) {
        self.isa.sanitize();
        if !self.isa.check().0.is_empty() {
            self.isa = presets().remove(0);
        }
        self.speed = self.speed.clamp(1.0, 1e6);
    }

    pub fn build(&mut self, isa: Isa) {
        if assemble(&self.source, &isa).is_err() {
            if let Some(p) = isa.programs.first() {
                self.source = p.source.clone();
            }
        }
        self.isa = isa;
        self.page = None;
        self.reload();
        self.running = !self.message.1;
    }

    /// Fresh machine for the current instruction set with the assembled source loaded.
    fn reload(&mut self) {
        let mut cpu = Cpu::new(&self.isa).unwrap_or_else(|_| {
            self.isa = presets().remove(0);
            Cpu::new(&self.isa).expect("presets are valid")
        });
        if let Some(old) = &self.cpu {
            if old.isa.word_bits == cpu.isa.word_bits {
                cpu.switches = old.switches;
            }
            // Burnt-out tubes stay burnt out until someone swaps them.
            if old.isa == cpu.isa {
                cpu.faults = old.faults.clone();
            }
        }
        self.message = match assemble(&self.source, &self.isa) {
            Ok(prog) => match cpu.load(&prog) {
                Ok(()) => (format!("Programm geladen: {} Wörter", prog.len()), false),
                Err(e) => (e, true),
            },
            Err(e) if e.line == 0 => (e.msg, true),
            Err(e) => (format!("Zeile {}: {}", e.line, e.msg), true),
        };
        self.running = false;
        self.budget = 0.0;
        self.cpu = Some(cpu);
    }

    pub fn ui(&mut self, ui: &mut egui::Ui, tubes: &[Tube]) {
        if self.cpu.is_none() {
            self.reload();
            self.running = !self.message.1;
        }
        let tube = find_tube(tubes, &self.isa.tube);
        let stats = self.isa.stats(&tube);
        let executed = self.run_frame(ui, &stats);
        self.update_lamps(executed);

        egui::Panel::right("crt_panel").resizable(false).exact_size(430.0).frame(egui::Frame::new().inner_margin(egui::Margin { left: 12, ..Default::default() })).show(ui, |ui| {
            let title = format!("{} · Arbeitsspeicher", self.isa.memory.name());
            let cpu = self.cpu.as_mut().unwrap();
            section(ui, &title, |ui| memory_view(ui, cpu, &mut self.page));
            ui.add_space(8.0);
            section(ui, "Fernschreiber", |ui| teletype(ui, cpu));
        });

        egui::CentralPanel::default().frame(egui::Frame::new()).show(ui, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                let isa = &self.isa;
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(&isa.name).size(26.0).strong().color(AMBER));
                    ui.label(
                        RichText::new(format!(
                            "{} Bit · {} Wörter {} · {} Befehle · {} Röhren ({}) · {} kW · {} kHz Takt",
                            isa.word_bits,
                            fmt_int(isa.memory_words as f64),
                            isa.memory.name(),
                            isa.instructions.len(),
                            fmt_int(stats.tubes as f64),
                            tube.name,
                            fmt_f(stats.power_kw, 1),
                            fmt_int(isa.clock_khz.min(stats.max_clock_khz))
                        ))
                        .color(DIM),
                    );
                });
                ui.add_space(6.0);
                section(ui, "Bedienfeld", |ui| self.front_panel(ui, &stats));
                ui.add_space(8.0);
                section(ui, "Programm", |ui| self.program_editor(ui));
            });
        });
    }

    /// Runs the machine for this frame; returns sampled per-bit "on" counts and the sample count.
    fn run_frame(&mut self, ui: &egui::Ui, stats: &Stats) -> Option<(Vec<Vec<u32>>, u32)> {
        if !self.running {
            return None;
        }
        ui.ctx().request_repaint();
        let cpu = self.cpu.as_mut().unwrap();
        let dt = ui.input(|i| i.stable_dt).min(0.1) as f64;
        self.budget = (self.budget + self.speed * dt).min(MAX_PER_FRAME as f64);
        let n = self.budget.floor() as u64;
        self.budget -= n as f64;
        let every = (n / LAMP_SAMPLES).max(1);
        let mut counts: Vec<Vec<u32>> = lamp_values(cpu).iter().map(|(_, bits)| vec![0; *bits]).collect();
        let (mut done, mut sampled) = (0, 0);
        for k in 0..n {
            cpu.step();
            done += 1;
            if k % every == 0 {
                sampled += 1;
                for (c, (v, _)) in counts.iter_mut().zip(lamp_values(cpu)) {
                    for (b, x) in c.iter_mut().enumerate() {
                        *x += (v >> b & 1) as u32;
                    }
                }
            }
            if cpu.status != Status::Ready {
                self.running = false;
                break;
            }
        }
        let p_fail = match self.failures {
            Failures::Off => 0.0,
            Failures::Realistic => stats.instr_us * 1e-6 / (stats.mtbf_h * 3600.0),
            Failures::Often => 1.0 / (25.0 * self.speed),
        };
        if done > 0 && cpu.chance(1.0 - (-(done as f64) * p_fail).exp()) {
            self.message = (cpu.break_random_tube(), true);
        }
        (sampled > 0).then_some((counts, sampled))
    }

    /// Lamp brightness: share of time a bit was on during the frame, with a little afterglow.
    fn update_lamps(&mut self, executed: Option<(Vec<Vec<u32>>, u32)>) {
        let cpu = self.cpu.as_ref().unwrap();
        let now: Vec<Vec<f32>> = match executed {
            Some((counts, n)) => counts.iter().map(|c| c.iter().map(|x| *x as f32 / n as f32).collect()).collect(),
            None => lamp_values(cpu).iter().map(|(v, bits)| (0..*bits).map(|b| (v >> b & 1) as f32).collect()).collect(),
        };
        if self.lamps.len() != now.len() || self.lamps.iter().zip(&now).any(|(a, b)| a.len() != b.len()) {
            self.lamps = now;
            return;
        }
        for (lamp, new) in self.lamps.iter_mut().zip(now) {
            for (l, n) in lamp.iter_mut().zip(new) {
                *l = 0.45 * *l + 0.55 * n;
            }
        }
    }

    fn front_panel(&mut self, ui: &mut egui::Ui, stats: &Stats) {
        let cpu = self.cpu.as_mut().unwrap();
        let w = cpu.isa.word_bits as usize;
        let label = |ui: &mut egui::Ui, s: &str, tip: &str| {
            let resp = ui.add_sized([LABEL_W, 30.0], egui::Label::new(RichText::new(s).color(DIM)));
            if !tip.is_empty() {
                resp.on_hover_text(tip);
            }
        };
        // Room for the lamps next to the label and the number display.
        let strip = |ui: &egui::Ui, bits: usize| (ui.available_width() - LABEL_W - 19.0 * digits(bits) as f32 - 40.0).max(120.0);

        let addr = cpu.isa.addr_bits() as usize;
        ui.horizontal(|ui| {
            label(ui, "Befehlszähler", "PC: Adresse des nächsten Befehls");
            lamp_strip(ui, &self.lamps[0], AMBER, strip(ui, addr));
            nixie(ui, &cpu.pc.to_string(), digits(addr));
        });
        ui.horizontal(|ui| {
            label(ui, "Befehl", "Der zuletzt geholte Befehl, Bit für Bit");
            lamp_strip(ui, &self.lamps[1], AMBER, strip(ui, 6));
            ui.label(RichText::new(cpu.disassemble(cpu.ir)).monospace().size(18.0).color(AMBER));
        });
        for (i, r) in cpu.isa.registers.iter().enumerate() {
            let bits = r.bits as usize;
            let v = cpu.regs[i];
            ui.horizontal(|ui| {
                label(ui, &r.name, &r.description);
                lamp_strip(ui, &self.lamps[2 + i], NEON, strip(ui, bits));
                nixie(ui, &v.to_string(), digits(bits));
            })
            .response
            .on_hover_text(format!("{v} · 0x{v:X} · mit Vorzeichen {}", if bits == w { cpu.signed(v) } else { v as i64 }));
        }
        if !cpu.isa.flags.is_empty() {
            let levels = self.lamps.last().unwrap();
            ui.horizontal(|ui| {
                label(ui, "Flags", "Einzelne Merk-Bits für Sprünge");
                for (i, f) in cpu.isa.flags.iter().enumerate() {
                    lamp(ui, levels[i], PHOSPHOR).on_hover_text(&f.description);
                    ui.label(RichText::new(&f.name).monospace().color(if cpu.flags[i] { PHOSPHOR } else { DIM }));
                    ui.add_space(10.0);
                }
            });
        }
        // Wide words get their switches in two rows.
        let row_w = |bits: usize| bits as f32 * 21.0 + (bits / 4) as f32 * 5.0 + 19.0 * digits(w) as f32 + 30.0;
        let split = if row_w(w) < ui.available_width() - LABEL_W { 0 } else { w / 2 };
        let rows: Vec<_> = [split..w, 0..split].into_iter().filter(|r| !r.is_empty()).collect();
        for (k, bits) in rows.iter().enumerate() {
            ui.horizontal(|ui| {
                label(ui, if k == 0 { "Eingabeschalter" } else { "" }, "IN liest diese Schalter");
                ui.spacing_mut().item_spacing.x = 3.0;
                for b in bits.clone().rev() {
                    let mut on = cpu.switches >> b & 1 == 1;
                    if toggle_switch(ui, &mut on) {
                        cpu.switches ^= 1 << b;
                    }
                    if b % 4 == 0 && b > bits.start {
                        ui.add_space(5.0);
                    }
                }
                if k + 1 == rows.len() {
                    ui.add_space(10.0);
                    nixie(ui, &(cpu.switches & cpu.word_mask()).to_string(), digits(w));
                }
            });
        }
        ui.add_space(8.0);
        ui.separator();

        let big = |text: &str, fill: Color32| egui::Button::new(RichText::new(text).size(17.0).color(Color32::BLACK)).fill(fill).min_size(vec2(110.0, 34.0));
        let ready = cpu.status == Status::Ready;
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
                self.cpu.as_mut().unwrap().step();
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

        let cpu = self.cpu.as_mut().unwrap();
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            let blink = (ui.input(|i| i.time) * 3.0).sin() > 0.0;
            let status_lamp = |ui: &mut egui::Ui, on: bool, color: Color32, text: &str| {
                lamp(ui, if on { 1.0 } else { 0.05 }, color);
                ui.label(RichText::new(text).color(if on { color } else { DIM }).strong());
                ui.add_space(8.0);
            };
            status_lamp(ui, self.running, PHOSPHOR, "LÄUFT");
            status_lamp(ui, cpu.status == Status::Halted, AMBER, "HALT");
            status_lamp(ui, matches!(cpu.status, Status::Error(_)), RED, "FEHLER");
            status_lamp(ui, !cpu.faults.is_empty() && blink, RED, "RÖHRE DEFEKT");
        });
        let clock_hz = self.isa.clock_khz.min(stats.max_clock_khz) * 1e3;
        let real_s = cpu.cycles as f64 / clock_hz + cpu.accesses as f64 * stats.access_us * 1e-6;
        let real = if real_s < 1.0 { format!("{} ms", fmt_f(real_s * 1e3, 1)) } else { format!("{} s", fmt_f(real_s, 2)) };
        ui.label(RichText::new(format!("{} Befehle ausgeführt · die echte Maschine hätte dafür {real} gebraucht", fmt_int(cpu.steps as f64))).color(DIM).small());
        if let Status::Error(e) = &cpu.status {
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
            if !cpu.faults.is_empty() && ui.button(format!("🔧 Röhre tauschen ({})", cpu.faults.len())).clicked() {
                cpu.repair();
                self.message = ("Röhren getauscht – alles wieder heil.".into(), false);
            }
        });
    }

    fn program_editor(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label("Beispiel laden:");
            let mut chosen = None;
            egui::ComboBox::from_id_salt("demos").selected_text("auswählen …").show_ui(ui, |ui| {
                for p in &self.isa.programs {
                    if ui.selectable_label(false, &p.name).clicked() {
                        chosen = Some(p.source.clone());
                    }
                }
                if self.isa.programs.is_empty() {
                    ui.label(RichText::new("(keine für diesen Befehlssatz)").color(DIM));
                }
            });
            if let Some(src) = chosen {
                self.source = src;
                self.reload();
                self.running = !self.message.1;
            }
            if ui.add(egui::Button::new(RichText::new("⚙ Assemblieren & laden").color(Color32::BLACK)).fill(AMBER)).clicked() {
                self.reload();
            }
        });
        ui.add(egui::TextEdit::multiline(&mut self.source).code_editor().desired_rows(16).desired_width(f32::INFINITY));
        egui::CollapsingHeader::new(RichText::new(format!("Befehlsliste {}", self.isa.name)).color(AMBER)).show(ui, |ui| {
            let bits = self.isa.layout().opcode as usize;
            egui::Grid::new("isa").striped(true).num_columns(3).show(ui, |ui| {
                for (i, ins) in self.isa.instructions.iter().enumerate() {
                    ui.label(RichText::new(format!("{i:0bits$b}")).monospace().color(DIM));
                    ui.label(RichText::new(format!("{} {}", ins.mnemonic, ins.format.example())).monospace().color(AMBER)).on_hover_text(&ins.semantics);
                    ui.label(&ins.description);
                    ui.end_row();
                }
            });
            ui.label(RichText::new("Marken: „name:“ vor dem Befehl · Daten: „DAT 42, 'x', \"Text\"“ · Kommentare nach „;“ · Zahlen auch als 0x1F oder 0b101 · Befehle änderst du im Befehlssatz-Designer").small().color(DIM));
        });
    }
}

/// A row of panel lamps scaled to `width`, grouped by four bits.
fn lamp_strip(ui: &mut egui::Ui, levels: &[f32], color: Color32, width: f32) {
    let n = levels.len();
    let groups = n.saturating_sub(1) / 4;
    let gap = 0.4;
    let pitch = (width / (n as f32 + groups as f32 * gap)).clamp(5.0, 26.0);
    let (rect, _) = ui.allocate_exact_size(vec2(pitch * (n as f32 + groups as f32 * gap), 30.0), Sense::hover());
    let p = ui.painter();
    let r = pitch * 0.3;
    for (b, level) in levels.iter().enumerate() {
        let slot = (n - 1 - b) as f32 + gap * (groups - b / 4) as f32;
        let c = pos2(rect.left() + pitch * (slot + 0.5), rect.center().y);
        p.circle_filled(c, r * 1.45, Color32::from_rgb(8, 8, 10));
        glow(p, c, r * 0.9, color, *level);
        p.circle_filled(c, r, lerp(lerp(Color32::from_rgb(40, 30, 26), color, 0.15), color, *level));
        if *level > 0.3 && r > 3.0 {
            p.circle_filled(c + vec2(-r * 0.27, -r * 0.27), r * 0.33, alpha(Color32::WHITE, 0.6 * level));
        }
        p.circle_stroke(c, r * 1.45, Stroke::new(1.0, Color32::from_rgb(70, 74, 84)));
    }
}

/// Memory page selector and the memory tube.
fn memory_view(ui: &mut egui::Ui, cpu: &mut Cpu, page: &mut Option<usize>) {
    let n = cpu.mem.len();
    let per_page = (BITS_PER_PAGE / cpu.isa.word_bits as usize).max(16);
    let per_page = (1usize << per_page.ilog2()).min(n);
    let pages = n / per_page;
    let current = page.unwrap_or(cpu.pc / per_page).min(pages - 1);
    if pages > 1 {
        ui.horizontal(|ui| {
            if ui.add_enabled(current > 0, egui::Button::new("◀")).clicked() {
                *page = Some(current - 1);
            }
            ui.label(RichText::new(format!("Seite {}/{} · Adressen {}–{}", current + 1, pages, current * per_page, (current + 1) * per_page - 1)).monospace());
            if ui.add_enabled(current + 1 < pages, egui::Button::new("▶")).clicked() {
                *page = Some(current + 1);
            }
            let mut follow = page.is_none();
            if ui.checkbox(&mut follow, "folgt PC").changed() {
                *page = if follow { None } else { Some(current) };
            }
        });
    }
    crt(ui, cpu, current * per_page, per_page, 400.0);
    ui.label(RichText::new("Jeder Strich ist eine 1, jeder Punkt eine 0. Klick schaltet ein Bit um.").small().color(DIM));
}

/// Words `start..start + count` as glowing dots and dashes on a cathode-ray tube.
fn crt(ui: &mut egui::Ui, cpu: &mut Cpu, start: usize, count: usize, size: f32) {
    let w = cpu.isa.word_bits as usize;
    let per_row = ((((count * w) as f64).sqrt() / w as f64).round() as usize).max(1);
    let rows = count.div_ceil(per_row);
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
    let locate = |k: usize, bit: usize| {
        let (r, c) = (k / per_row, k % per_row);
        origin + vec2(c as f32 * (w as f32 * cell + gap) + (w - 1 - bit) as f32 * cell + cell / 2.0, r as f32 * cell + cell / 2.0)
    };
    let tiny = cell < 3.0;
    for (k, val) in cpu.mem[start..start + count].iter().enumerate() {
        for bit in 0..w {
            let c = locate(k, bit);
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
    // Frame around the words of the next instruction.
    for k in 0..cpu.isa.instr_words as usize {
        let at = (cpu.pc + k) % cpu.mem.len();
        if (start..start + count).contains(&at) {
            let a = locate(at - start, w - 1) - vec2(cell / 2.0, cell / 2.0);
            let b = locate(at - start, 0) + vec2(cell / 2.0, cell / 2.0);
            p.rect_stroke(Rect::from_min_max(a, b).expand(1.5), 2.0, Stroke::new(1.5, AMBER), StrokeKind::Outside);
        }
    }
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
    let k = r as usize * per_row + c as usize;
    let col = ((rel.x - c * (w as f32 * cell + gap)) / cell).floor() as isize;
    if k >= count || col < 0 || col >= w as isize {
        return;
    }
    let word = start + k;
    let bit = w - 1 - col as usize;
    let val = cpu.mem[word];
    let text = format!("Adresse {word}: {val} · als Befehl {}", cpu.disassemble(cpu.instruction_at(word)));
    p.text(area.left_bottom(), Align2::LEFT_BOTTOM, text, FontId::monospace(13.0), AMBER);
    if resp.clicked() {
        cpu.mem[word] ^= 1 << bit;
    }
}

fn teletype(ui: &mut egui::Ui, cpu: &mut Cpu) {
    ui.horizontal(|ui| {
        let n = cpu.output.len();
        ui.label(RichText::new(format!("{n} {}", if n == 1 { "Zeile" } else { "Zeilen" })).color(DIM).small());
        if ui.small_button("✂ Papier abreißen").clicked() {
            cpu.output.clear();
        }
    });
    egui::Frame::new().fill(Color32::from_rgb(236, 226, 198)).corner_radius(4).inner_margin(10).show(ui, |ui| {
        ui.set_min_height(ui.available_height().max(120.0));
        egui::ScrollArea::vertical().stick_to_bottom(true).auto_shrink([false, false]).show(ui, |ui| {
            let start = cpu.output.len().saturating_sub(500);
            for line in &cpu.output[start..] {
                ui.label(RichText::new(line).monospace().size(16.0).color(Color32::from_rgb(40, 30, 24)));
            }
            if cpu.output.is_empty() {
                ui.label(RichText::new("(noch nichts gedruckt)").monospace().color(Color32::from_rgb(140, 128, 110)));
            }
        });
    });
}
