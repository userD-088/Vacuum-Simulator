//! Computer designer: choose the architecture, see what it costs, then build it.
use super::*;
use egui::{pos2, vec2, Align2, Rect, Sense, Slider};
use vacsim::computer::design::{Design, MemoryTech, Stats, MAX_BITS, MIN_BITS};

#[derive(Serialize, Deserialize)]
#[serde(default)]
pub struct Designer {
    design: Design,
    saved: Vec<Design>,
}

impl Default for Designer {
    fn default() -> Self {
        Designer { design: Design::standard(), saved: Vec::new() }
    }
}

impl Designer {
    pub fn sanitize(&mut self) {
        for d in std::iter::once(&mut self.design).chain(self.saved.iter_mut()) {
            if !d.tube.is_valid() {
                d.tube = Design::standard().tube;
            }
            d.sanitize();
        }
    }

    /// Returns a design when the user presses "build".
    pub fn ui(&mut self, ui: &mut egui::Ui, custom: &[Triode]) -> Option<Design> {
        let mut build = None;
        egui::Panel::left("designer_controls").resizable(false).exact_size(390.0).frame(egui::Frame::new().inner_margin(egui::Margin { right: 12, ..Default::default() })).show(ui, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                section(ui, "Vorlagen & eigene Rechner", |ui| self.library(ui));
                ui.add_space(8.0);
                section(ui, "Bauplan", |ui| self.blueprint(ui, custom));
                ui.add_space(10.0);
                let button = egui::Button::new(RichText::new("🔨 Rechner bauen und einschalten").size(19.0).color(Color32::BLACK)).fill(AMBER).min_size(vec2(360.0, 46.0));
                if ui.add(button).clicked() {
                    build = Some(self.design.clone());
                }
            });
        });

        let stats = self.design.stats();
        egui::CentralPanel::default().frame(egui::Frame::new()).show(ui, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                ui.label(RichText::new(&self.design.name).size(28.0).strong().color(AMBER));
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    stat_card(ui, &fmt_int(stats.tubes as f64), "Röhren", AMBER);
                    stat_card(ui, &format!("{} kW", fmt_f(stats.power_kw, 1)), "Stromverbrauch", RED);
                    stat_card(ui, &fmt_int(stats.ops_per_s), "Befehle pro Sekunde", PHOSPHOR);
                    stat_card(ui, &format!("{} h", fmt_f(stats.mtbf_h, 1)), "bis zum nächsten Röhrentod", NEON);
                });
                ui.add_space(8.0);
                section(ui, "Wo stecken die Röhren?", |ui| breakdown(ui, &stats));
                ui.add_space(8.0);
                section(ui, &format!("So sieht er aus: {} Schränke", stats.cabinets), |ui| racks(ui, &stats));
                ui.add_space(8.0);
                section(ui, "Gut zu wissen", |ui| facts(ui, &self.design, &stats));
            });
        });
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(120));
        build
    }

    fn library(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            for preset in Design::presets() {
                if ui.button(&preset.name).on_hover_text("Vorlage laden").clicked() {
                    self.design = preset;
                }
            }
        });
        ui.add_space(4.0);
        let mut remove = None;
        for (i, d) in self.saved.iter().enumerate() {
            ui.horizontal(|ui| {
                if ui.selectable_label(self.design == *d, format!("💾 {}", d.name)).clicked() {
                    self.design = d.clone();
                }
                if ui.small_button("🗑").on_hover_text("Entwurf löschen").clicked() {
                    remove = Some(i);
                }
            });
        }
        if let Some(i) = remove {
            self.saved.remove(i);
        }
        if ui.button("💾 Entwurf speichern").clicked() {
            match self.saved.iter_mut().find(|d| d.name == self.design.name) {
                Some(d) => *d = self.design.clone(),
                None => self.saved.push(self.design.clone()),
            }
        }
    }

    fn blueprint(&mut self, ui: &mut egui::Ui, custom: &[Triode]) {
        let d = &mut self.design;
        ui.horizontal(|ui| {
            ui.label("Name");
            ui.text_edit_singleline(&mut d.name);
        });
        ui.add(Slider::new(&mut d.word_bits, MIN_BITS..=MAX_BITS).text("Wortbreite").suffix(" Bit"));
        d.sanitize();
        ui.horizontal(|ui| {
            ui.label("Speicher");
            egui::ComboBox::from_id_salt("mem_words").selected_text(format!("{} Wörter", fmt_int(d.memory_words as f64))).show_ui(ui, |ui| {
                let mut n = 16;
                while n <= d.max_memory_words() {
                    ui.selectable_value(&mut d.memory_words, n, format!("{} Wörter", fmt_int(n as f64)));
                    n *= 2;
                }
            });
        });
        ui.label(RichText::new(format!("{} Bit pro Befehl für die Adresse, also höchstens {} Wörter", d.word_bits - 4, fmt_int(d.max_memory_words() as f64))).small().color(DIM));
        ui.add_space(6.0);
        ui.label("Speichertechnik");
        for tech in MemoryTech::ALL {
            ui.radio_value(&mut d.memory, tech, tech.name());
        }
        ui.label(RichText::new(d.memory.description()).small().color(DIM));
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.label("Logikröhre");
            let mut name = d.tube.name.clone();
            if tube_combo(ui, "design_tube", custom, &mut name) {
                d.tube = find_tube(custom, &name);
            }
        });
        let max = d.tube.max_clock_khz().max(11.0);
        ui.label(RichText::new(format!("Die {} schafft höchstens {} kHz Takt.", d.tube.name, fmt_int(max))).small().color(DIM));
        ui.add(Slider::new(&mut d.clock_khz, 10.0..=max).logarithmic(true).text("Takt").suffix(" kHz"));
        ui.checkbox(&mut d.multiplier, "Multiplizierwerk (MUL-Befehl)");
        d.sanitize();
    }
}

fn breakdown(ui: &mut egui::Ui, s: &Stats) {
    let max = s.sections.iter().map(|x| x.1).max().unwrap_or(1) as f32;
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
        p.rect_stroke(cab, 3.0, Stroke::new(1.0, Color32::from_rgb(70, 76, 88)), egui::StrokeKind::Inside);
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

fn facts(ui: &mut egui::Ui, d: &Design, s: &Stats) {
    let bits = (d.memory_words * d.word_bits as usize) as f64;
    let phone_bytes = 8e9;
    let modern_ops = 1e10;
    for line in [
        format!("⚡ {} kW – so viel wie {} Herdplatten auf voller Stufe.", fmt_f(s.power_kw, 1), fmt_int((s.power_kw / 1.5).max(1.0))),
        format!("💾 Speicher: {} Bit = {} Byte. Ein heutiges Handy hat rund {}-mal so viel.", fmt_int(bits), fmt_int(bits / 8.0), fmt_int(phone_bytes / (bits / 8.0))),
        format!("⏱ Ein Befehl dauert {} µs (Speicherzugriff {} µs). Ein heutiger Prozessor ist etwa {}-mal schneller.", fmt_f(s.instr_us, 1), fmt_f(s.access_us, 1), fmt_int(modern_ops / s.ops_per_s)),
        format!("🔧 Mit {} Röhren brennt im Schnitt alle {} Stunden eine durch.", fmt_int(s.tubes as f64), fmt_f(s.mtbf_h, 1)),
        format!("🏭 {} Schränke, etwa {} kg schwer.", s.cabinets, fmt_int(s.cabinets as f64 * 250.0)),
    ] {
        ui.label(line);
    }
}
