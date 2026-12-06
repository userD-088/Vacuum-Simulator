//! Tube lab: browse, build and inspect triodes.
use super::*;
use egui::{vec2, Sense, Slider};
use egui_plot::{Legend, Line, Plot, PlotPoints, Points};

#[derive(Serialize, Deserialize)]
#[serde(default)]
pub struct TubeLab {
    selected: String,
    ua: f64,
    ug: f64,
}

impl Default for TubeLab {
    fn default() -> Self {
        TubeLab { selected: "12AX7".into(), ua: 250.0, ug: -1.5 }
    }
}

/// Grid-voltage step that spreads the curves nicely for a given mu.
fn grid_step(mu: f64) -> f64 {
    [0.25, 0.5, 1.0, 2.0, 5.0, 10.0, 20.0].into_iter().find(|s| *s >= 40.0 / mu).unwrap_or(20.0)
}

fn unique_name(custom: &[Triode], base: &str) -> String {
    let taken = |n: &str| all_tubes(custom).iter().any(|t| t.name == n);
    (1..).map(|i| format!("{base} {i}")).find(|n| !taken(n)).unwrap()
}

impl TubeLab {
    pub fn ui(&mut self, ui: &mut egui::Ui, custom: &mut Vec<Triode>) {
        egui::Panel::left("tube_list").resizable(false).exact_size(220.0).frame(egui::Frame::new().inner_margin(egui::Margin { right: 12, ..Default::default() })).show(ui, |ui| {
            section(ui, "Röhren", |ui| {
                ui.label(RichText::new("Eingebaut").color(DIM).small());
                for t in catalog() {
                    if ui.selectable_label(self.selected == t.name, t.name.as_str()).clicked() {
                        self.selected = t.name;
                    }
                }
                ui.add_space(8.0);
                ui.label(RichText::new("Eigene").color(DIM).small());
                if custom.is_empty() {
                    ui.label(RichText::new("Noch keine – bau dir eine!").color(DIM).italics());
                }
                for t in custom.iter() {
                    if ui.selectable_label(self.selected == t.name, t.name.as_str()).clicked() {
                        self.selected = t.name.clone();
                    }
                }
                ui.add_space(10.0);
                let new = ui.add(egui::Button::new(RichText::new("➕ Neue Röhre bauen").color(Color32::BLACK)).fill(AMBER));
                if new.on_hover_text("Kopiert die ausgewählte Röhre – die Kopie kannst du frei verändern.").clicked() {
                    let mut t = find_tube(custom, &self.selected);
                    t.name = unique_name(custom, "Meine Röhre");
                    self.selected = t.name.clone();
                    custom.push(t);
                }
            });
        });

        egui::CentralPanel::default().frame(egui::Frame::new()).show(ui, |ui| {
            let tube = find_tube(custom, &self.selected);
            let step = grid_step(tube.mu);
            let ug_min = -8.0 * step;
            self.ug = self.ug.clamp(ug_min, 0.0);
            let ia = tube.plate_current(self.ua, self.ug);
            let ia_ref = tube.plate_current(300.0, 0.0).max(1e-9);
            let time = ui.input(|i| i.time);

            ui.horizontal_top(|ui| {
                section(ui, &tube.name, |ui| {
                    let (rect, _) = ui.allocate_exact_size(vec2(190.0, 300.0), Sense::hover());
                    draw_tube(ui.painter(), rect, time, ((ia / ia_ref) as f32).sqrt());
                });
                section(ui, "Bauplan (Koren-Modell)", |ui| {
                    ui.set_width(330.0);
                    self.blueprint(ui, custom);
                });
                section(ui, "Arbeitspunkt", |ui| {
                    ui.set_width(300.0);
                    ui.add(Slider::new(&mut self.ua, 0.0..=400.0).text("Anodenspannung").suffix(" V"));
                    ui.add(Slider::new(&mut self.ug, ug_min..=0.0).text("Gitterspannung").suffix(" V"));
                    ui.separator();
                    let (gm, ri) = tube.small_signal(self.ua, self.ug);
                    egui::Grid::new("op").num_columns(2).spacing(vec2(12.0, 6.0)).show(ui, |ui| {
                        let row = |ui: &mut egui::Ui, k: &str, v: String| {
                            ui.label(RichText::new(k).color(DIM));
                            ui.label(RichText::new(v).color(PHOSPHOR).monospace());
                            ui.end_row();
                        };
                        row(ui, "Anodenstrom Ia", format!("{} mA", fmt_f(ia * 1e3, 2)));
                        row(ui, "Steilheit S", format!("{} mA/V", fmt_f(gm * 1e3, 2)));
                        row(ui, "Innenwiderstand Ri", if ri.is_finite() { format!("{} kΩ", fmt_f(ri / 1e3, 1)) } else { "∞".into() });
                        row(ui, "Verstärkung S·Ri", if ri.is_finite() { fmt_f(gm * ri, 1) } else { "–".into() });
                        row(ui, "Anodenverlust", format!("{} W", fmt_f(self.ua * ia, 2)));
                        row(ui, "Schaltzeit", format!("{} µs", fmt_f(tube.switch_time_s() * 1e6, 2)));
                        row(ui, "Rechnertakt bis", format!("{} kHz", fmt_int(tube.max_clock_khz())));
                    });
                    ui.add_space(4.0);
                    ui.label(RichText::new("Viel Strom = schnelles Umschalten. Darum baute man Rechner mit Röhren wie der 12AU7.").small().color(DIM));
                });
            });
            ui.add_space(8.0);
            section(ui, "Kennlinienfeld", |ui| {
                Plot::new("kennlinien")
                    .legend(Legend::default())
                    .x_axis_label("Anodenspannung Ua [V]")
                    .y_axis_label("Anodenstrom Ia [mA]")
                    .include_x(0.0)
                    .include_y(0.0)
                    .allow_scroll(false)
                    .show(ui, |p| {
                        for i in 0..=8 {
                            let ug = -(i as f64) * step;
                            let pts: PlotPoints = (0..=100).map(|k| {
                                let ua = k as f64 * 4.0;
                                [ua, tube.plate_current(ua, ug) * 1e3]
                            }).collect();
                            let color = lerp(AMBER, Color32::from_rgb(150, 50, 40), i as f32 / 8.0);
                            p.line(Line::new(format!("Ug = {} V", fmt_f(ug, 2)), pts).color(color).width(2.0));
                        }
                        p.points(Points::new("Arbeitspunkt", vec![[self.ua, ia * 1e3]]).radius(6.0).color(PHOSPHOR));
                    });
            });
        });
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(33));
    }

    fn blueprint(&mut self, ui: &mut egui::Ui, custom: &mut Vec<Triode>) {
        let Some(i) = custom.iter().position(|t| t.name == self.selected) else {
            let t = find_tube(custom, &self.selected);
            egui::Grid::new("bp").num_columns(2).show(ui, |ui| {
                for (k, v) in [("μ", t.mu), ("Ex", t.ex), ("Kg1", t.kg1), ("Kp", t.kp), ("Kvb", t.kvb), ("Heizung W", t.heater_w)] {
                    ui.label(RichText::new(k).color(DIM));
                    ui.label(RichText::new(fmt_f(v, 2)).monospace());
                    ui.end_row();
                }
            });
            ui.add_space(6.0);
            ui.label(RichText::new("Eingebaute Röhren sind fest. Mit „Neue Röhre bauen“ bekommst du eine Kopie zum Verändern.").color(DIM).small());
            return;
        };

        let mut name = custom[i].name.clone();
        ui.horizontal(|ui| {
            ui.label("Name");
            if ui.text_edit_singleline(&mut name).changed() {
                let name = name.trim().to_string();
                if !name.is_empty() && !all_tubes(custom).iter().any(|t| t.name == name) {
                    custom[i].name = name.clone();
                    self.selected = name;
                }
            }
        });
        let t = &mut custom[i];
        ui.add(Slider::new(&mut t.mu, 2.0..=200.0).logarithmic(true).text("μ Verstärkung"));
        ui.add(Slider::new(&mut t.ex, 1.0..=2.0).text("Ex Krümmung"));
        ui.add(Slider::new(&mut t.kg1, 50.0..=5000.0).logarithmic(true).text("Kg1 (klein = viel Strom)"));
        ui.add(Slider::new(&mut t.kp, 10.0..=1500.0).logarithmic(true).text("Kp Abschnür-Knick"));
        ui.add(Slider::new(&mut t.kvb, 1.0..=3000.0).logarithmic(true).text("Kvb Knie"));
        ui.add(Slider::new(&mut t.heater_w, 0.3..=15.0).text("Heizung").suffix(" W"));
        ui.add_space(6.0);
        if ui.button("🗑 Röhre löschen").clicked() {
            custom.remove(i);
            self.selected = catalog()[0].name.clone();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grid_steps_and_names() {
        assert_eq!(grid_step(100.0), 0.5);
        assert_eq!(grid_step(21.5), 2.0);
        let custom = vec![Triode { name: "Meine Röhre 1".into(), ..catalog()[0].clone() }];
        assert_eq!(unique_name(&custom, "Meine Röhre"), "Meine Röhre 2");
    }
}
