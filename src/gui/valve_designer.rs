//! Röhren-Designer: cathode, grids, plate, envelope and socket of your own tube.
use super::*;
use egui::{pos2, vec2, Align2, Painter, Rect, Sense, Slider, StrokeKind};
use egui_plot::{Legend, Line, LineStyle, Plot, PlotPoints, Points};
use std::f32::consts::TAU;
use vacsim::analog::tubes::Kind;
use vacsim::analog::valve::{presets, AnodeMaterial, CathodeType, Envelope, GridMaterial, GridRole, Pin, Report, Socket, ValveDesign};

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
enum Page {
    Build,
    Pins,
    Curves,
}

#[derive(Serialize, Deserialize)]
#[serde(default)]
pub struct ValveDesigner {
    selected: String,
    page: Page,
    ua: f64,
    ug: f64,
    ug2: f64,
}

impl Default for ValveDesigner {
    fn default() -> Self {
        ValveDesigner { selected: presets()[0].name.clone(), page: Page::Build, ua: 250.0, ug: -1.5, ug2: 150.0 }
    }
}

/// Grid-voltage step that spreads the curves of a tube cutting off at `cutoff` volts.
fn grid_step(cutoff: f64) -> f64 {
    [0.25, 0.5, 1.0, 2.0, 5.0, 10.0, 20.0].into_iter().find(|s| *s >= cutoff / 8.0).unwrap_or(20.0)
}

fn cutoff_v(t: &Tube, ug2: f64) -> f64 {
    match t.kind {
        Kind::Diode => 1.0,
        Kind::Triode => 320.0 / t.mu,
        _ => ug2 / t.mu,
    }
}

/// Models, templates and own designs share one name space.
fn name_taken(valves: &[ValveDesign], name: &str) -> bool {
    catalog().iter().any(|t| t.name == name) || presets().iter().any(|d| d.name == name) || valves.iter().any(|d| d.name == name)
}

fn unique_name(valves: &[ValveDesign], base: &str) -> String {
    (1..).map(|i| format!("{base} {i}")).find(|n| !name_taken(valves, n)).unwrap()
}

fn look(d: &ValveDesign) -> TubeLook {
    TubeLook { grids: d.grids.len(), systems: d.systems, beam: d.beam_plates, metal: d.envelope == Envelope::Metal, pins: d.socket.pins() }
}

fn kind_look(t: &Tube) -> TubeLook {
    let grids = match t.kind {
        Kind::Diode => 0,
        Kind::Triode => 1,
        Kind::Tetrode => 2,
        Kind::Pentode => 3,
    };
    TubeLook { grids, systems: t.systems, ..Default::default() }
}

fn small(ui: &mut egui::Ui, text: impl Into<String>) {
    ui.label(RichText::new(text.into()).small().color(DIM));
}

impl ValveDesigner {
    pub fn ui(&mut self, ui: &mut egui::Ui, valves: &mut Vec<ValveDesign>) {
        egui::Panel::left("valve_list").resizable(false).exact_size(240.0).frame(egui::Frame::new().inner_margin(egui::Margin { right: 12, ..Default::default() })).show(ui, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| self.list(ui, valves));
        });

        let own = valves.iter().position(|d| d.name == self.selected);
        let design = own.map(|i| valves[i].clone()).or_else(|| presets().into_iter().find(|d| d.name == self.selected));
        let report = design.as_ref().map(ValveDesign::report);
        let tube = match &report {
            Some(r) => r.tube.clone(),
            None => {
                let t = catalog().into_iter().find(|t| t.name == self.selected).unwrap_or_else(|| catalog()[0].clone());
                self.selected = t.name.clone();
                t
            }
        };

        egui::Panel::right("valve_info").resizable(false).exact_size(370.0).frame(egui::Frame::new().inner_margin(egui::Margin { left: 12, ..Default::default() })).show(ui, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| self.info(ui, &tube, design.as_ref(), report.as_ref()));
        });

        egui::CentralPanel::default().frame(egui::Frame::new()).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(&self.selected).size(24.0).strong().color(AMBER));
                ui.add_space(16.0);
                for (page, label) in [(Page::Build, "🔧 Aufbau"), (Page::Pins, "🔌 Anschlüsse"), (Page::Curves, "📈 Kennlinien")] {
                    if ui.selectable_label(self.page == page, RichText::new(label).size(16.0)).clicked() {
                        self.page = page;
                    }
                }
            });
            ui.add_space(6.0);

            if self.page == Page::Curves {
                self.curves_page(ui, &tube);
                return;
            }
            let Some(mut d) = design else {
                section(ui, "Messmodell", |ui| {
                    ui.label("Diese Röhre ist ein fertiges Messmodell (Koren-Gleichungen, an echte Datenblätter angepasst). Ihr innerer Aufbau ist nicht hinterlegt.");
                    ui.label("Schau dir die Kennlinien an – oder nimm einen Nachbau als Vorlage und bau deine eigene Röhre.");
                });
                return;
            };
            match own {
                Some(i) => {
                    ui.horizontal(|ui| {
                        ui.label("Name");
                        let mut name = valves[i].name.clone();
                        if ui.text_edit_singleline(&mut name).changed() {
                            let name = name.trim();
                            if !name.is_empty() && !name_taken(valves, name) {
                                valves[i].name = name.to_string();
                                self.selected = name.to_string();
                            }
                        }
                    });
                    let d = &mut valves[i];
                    if self.page == Page::Build { build_page(ui, d) } else { pins_page(ui, d) }
                    d.sanitize();
                }
                None => {
                    egui::Frame::new().fill(Color32::from_rgb(40, 34, 20)).corner_radius(6).inner_margin(8).show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Das ist eine Vorlage. Zum Verändern machst du dir eine Kopie:").color(AMBER));
                            if ui.add(egui::Button::new(RichText::new("📋 Als eigene Röhre kopieren").color(Color32::BLACK)).fill(AMBER)).clicked() {
                                self.copy_design(valves, d.clone());
                            }
                        });
                    });
                    ui.add_space(4.0);
                    ui.add_enabled_ui(false, |ui| if self.page == Page::Build { build_page(ui, &mut d) } else { pins_page(ui, &mut d) });
                }
            }
        });
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(33));
    }

    fn copy_design(&mut self, valves: &mut Vec<ValveDesign>, mut d: ValveDesign) {
        d.name = unique_name(valves, "Meine Röhre");
        self.selected = d.name.clone();
        valves.push(d);
    }

    fn list(&mut self, ui: &mut egui::Ui, valves: &mut Vec<ValveDesign>) {
        section(ui, "Röhren", |ui| {
            let mut item = |ui: &mut egui::Ui, name: &str, ok: bool| {
                let text = if ok { RichText::new(name) } else { RichText::new(format!("⚠ {name}")).color(RED) };
                if ui.selectable_label(self.selected == name, text).on_hover_text(if ok { "" } else { "Nicht baubar – siehe Prüfung rechts" }).clicked() {
                    self.selected = name.to_string();
                }
            };
            small(ui, "Eigene Entwürfe");
            if valves.is_empty() {
                ui.label(RichText::new("Noch keine – kopier eine Vorlage!").color(DIM).italics());
            }
            for d in valves.iter() {
                item(ui, &d.name, d.report().errors.is_empty());
            }
            ui.add_space(8.0);
            small(ui, "Vorlagen (Nachbauten berühmter Röhren)");
            for d in presets() {
                item(ui, &d.name, true);
            }
            ui.add_space(8.0);
            small(ui, "Messmodelle (nur Kennlinien)");
            for t in catalog() {
                item(ui, &t.name, true);
            }
        });
        ui.add_space(8.0);
        let new = ui.add(egui::Button::new(RichText::new("➕ Neue Röhre bauen").color(Color32::BLACK)).fill(AMBER));
        if new.on_hover_text("Kopiert den ausgewählten Bauplan – die Kopie kannst du frei verändern.").clicked() {
            let base = valves.iter().find(|d| d.name == self.selected).cloned().or_else(|| presets().into_iter().find(|d| d.name == self.selected)).unwrap_or_else(|| presets().remove(0));
            self.copy_design(valves, base);
            self.page = Page::Build;
        }
        if let Some(i) = valves.iter().position(|d| d.name == self.selected) {
            if ui.button("🗑 Röhre löschen").clicked() {
                valves.remove(i);
                self.selected = presets()[0].name.clone();
            }
        }
    }

    fn curves_page(&mut self, ui: &mut egui::Ui, t: &Tube) {
        let screen = t.kind.has_screen();
        let step = grid_step(cutoff_v(t, self.ug2));
        let ug_min = -8.0 * step;
        self.ug = self.ug.clamp(ug_min, 0.0);
        let vs = if screen { self.ug2 } else { 0.0 };
        ui.horizontal_wrapped(|ui| {
            ui.add(Slider::new(&mut self.ua, 0.0..=400.0).text("Anode").suffix(" V"));
            if t.kind != Kind::Diode {
                ui.add(Slider::new(&mut self.ug, ug_min..=0.0).text("Steuergitter").suffix(" V"));
            }
            if screen {
                ui.add(Slider::new(&mut self.ug2, 50.0..=300.0).text("Schirmgitter").suffix(" V"));
            }
        });
        let ia = t.plate_current(self.ua, self.ug, vs);
        let i_top = t.plate_current(400.0, 0.0, vs) * 1e3 * 1.1;
        section(ui, "Kennlinienfeld", |ui| {
            Plot::new("valve_curves")
                .legend(Legend::default())
                .x_axis_label("Anodenspannung Ua [V]")
                .y_axis_label("Strom [mA]")
                .include_x(0.0)
                .include_y(0.0)
                .allow_scroll(false)
                .show(ui, |p| {
                    let lines = if t.kind == Kind::Diode { 1 } else { 9 };
                    for i in 0..lines {
                        let ug = -(i as f64) * step;
                        let pts: PlotPoints = (0..=100).map(|k| {
                            let ua = k as f64 * 4.0;
                            [ua, t.plate_current(ua, ug, vs) * 1e3]
                        }).collect();
                        let name = if t.kind == Kind::Diode { "Anodenstrom".to_string() } else { format!("Ug1 = {} V", fmt_f(ug, 2)) };
                        p.line(Line::new(name, pts).color(lerp(AMBER, Color32::from_rgb(150, 50, 40), i as f32 / 8.0)).width(2.0));
                    }
                    if screen {
                        let pts: PlotPoints = (0..=100).map(|k| {
                            let ua = k as f64 * 4.0;
                            [ua, t.currents(ua, self.ug, vs).1 * 1e3]
                        }).collect();
                        p.line(Line::new("Schirmgitterstrom", pts).color(grid_color(1)).style(LineStyle::dashed_dense()).width(1.5));
                    }
                    if t.pa_max > 0.0 {
                        let pts: PlotPoints = (1..=100).map(|k| k as f64 * 4.0).map(|ua| [ua, t.pa_max / ua * 1e3]).filter(|p| p[1] <= i_top).collect();
                        p.line(Line::new("Grenze Anodenverlust", pts).color(RED).style(LineStyle::dashed_dense()).width(1.5));
                    }
                    p.points(Points::new("Arbeitspunkt", vec![[self.ua, ia * 1e3]]).radius(6.0).color(PHOSPHOR));
                });
        });
    }

    fn info(&self, ui: &mut egui::Ui, t: &Tube, d: Option<&ValveDesign>, r: Option<&Report>) {
        let time = ui.input(|i| i.time);
        let vs = if t.kind.has_screen() { self.ug2 } else { 0.0 };
        let ia = t.plate_current(self.ua, self.ug, vs);
        let ia_ref = t.plate_current(300.0, 0.0, vs.max(150.0)).max(1e-9);
        let current = ((ia / ia_ref) as f32).sqrt();
        section(ui, "Ansicht", |ui| {
            ui.horizontal(|ui| {
                let (rect, _) = ui.allocate_exact_size(vec2(130.0, 250.0), Sense::hover());
                draw_tube(ui.painter(), rect, time, current, d.map_or_else(|| kind_look(t), look));
                if let Some(d) = d {
                    let (rect, _) = ui.allocate_exact_size(vec2(180.0, 250.0), Sense::hover());
                    draw_cut(ui.painter(), rect, d, time, current);
                }
            });
            if d.is_some() {
                small(ui, "Rechts: Schnitt durchs System, maßstabsgetreu – Kathode in der Mitte, Gitterdrähte als Punkte.");
            }
        });
        if let Some(r) = r {
            ui.add_space(6.0);
            section(ui, "Prüfung", |ui| {
                for e in &r.errors {
                    ui.label(RichText::new(format!("✖ {e}")).color(RED));
                }
                for w in &r.warnings {
                    ui.label(RichText::new(format!("⚠ {w}")).color(AMBER));
                }
                if r.errors.is_empty() {
                    ui.label(RichText::new("✔ Baubar – die Röhre steht jetzt im Verstärker, in den Schaltungen und im Befehlssatz-Designer zur Wahl.").color(PHOSPHOR));
                }
            });
        }
        ui.add_space(6.0);
        section(ui, "Kennwerte", |ui| {
            let (gm, ri) = t.small_signal(self.ua, self.ug, vs);
            egui::Grid::new("valve_facts").num_columns(2).spacing(vec2(12.0, 4.0)).show(ui, |ui| {
                let mut row = |k: &str, v: String| {
                    ui.label(RichText::new(k).color(DIM));
                    ui.label(RichText::new(v).color(PHOSPHOR).monospace());
                    ui.end_row();
                };
                let double = if t.systems > 1 { "Doppel-" } else { "" };
                row("Bauart", format!("{double}{}", t.kind.name()));
                if t.kind != Kind::Diode {
                    row("Verstärkungsfaktor μ", fmt_f(t.mu, 1));
                }
                row("Strom im Arbeitspunkt", format!("{} mA", fmt_f(ia * 1e3, 2)));
                if t.kind != Kind::Diode {
                    row("Steilheit S", format!("{} mA/V", fmt_f(gm * 1e3, 2)));
                    row("Innenwiderstand Ri", if ri.is_finite() { format!("{} kΩ", fmt_f(ri / 1e3, 1)) } else { "∞".into() });
                }
                row("Heizleistung", format!("{} W", fmt_f(t.heater_w, 2)));
                if let (Some(d), Some(r)) = (d, r) {
                    row("Heizstrom", format!("{} A bei {} V", fmt_f(r.heater_a, 2), fmt_f(d.heater_v, 1)));
                }
                if t.i_sat > 0.0 {
                    row("Emission höchstens", format!("{} mA", fmt_f(t.i_sat * 1e3, 1)));
                }
                row("Anodenverlust max.", format!("{} W", fmt_f(t.pa_max, 2)));
                row("Kapazität e/a/ga", format!("{}/{}/{} pF", fmt_f(t.c_in, 1), fmt_f(t.c_out, 1), fmt_f(t.c_ga, 2)));
                if t.kind != Kind::Diode {
                    row("Schaltzeit", format!("{} µs", fmt_f(t.switch_time_s() * 1e6, 2)));
                    row("Rechnertakt bis", format!("{} kHz", fmt_int(t.max_clock_khz())));
                }
                row("Lebensdauer", format!("{} h", fmt_int(t.life_h)));
                if let Some(r) = r {
                    row("Kathodenfläche", format!("{} cm²", fmt_f(r.cathode_area_cm2, 2)));
                    row("Laufzeitgrenze", format!("{} MHz", fmt_int(r.transit_mhz)));
                    row("Gittertemperatur", format!("{} K", fmt_int(r.grid_temp_k)));
                }
            });
        });

    }
}

fn build_page(ui: &mut egui::Ui, d: &mut ValveDesign) {
    egui::ScrollArea::vertical().show(ui, |ui| {
        ui.spacing_mut().slider_width = 150.0;
        ui.columns(2, |cols| {
            let ui = &mut cols[0];
            section(ui, "Bauart", |ui| {
                ui.horizontal(|ui| {
                    ui.label("Systeme");
                    let before = d.systems;
                    ui.radio_value(&mut d.systems, 1, "eins");
                    ui.radio_value(&mut d.systems, 2, "zwei (Doppelröhre)");
                    if d.systems != before {
                        d.auto_pins();
                    }
                });
                let what = match d.kind() {
                    Kind::Diode => "Diode: nur Kathode und Anode – ein Gleichrichter.",
                    Kind::Triode => "Triode: ein Steuergitter – der Klassiker für Verstärker und Rechner.",
                    Kind::Tetrode => "Tetrode: das Schirmgitter macht sie schneller, aber es gibt den Tetrodenknick.",
                    Kind::Pentode => "Pentode: Bremsgitter (oder Strahlbleche) fangen die Sekundärelektronen ab.",
                };
                small(ui, what);
                ui.checkbox(&mut d.special_quality, "Sonderqualität (Rechnerröhre)");
                small(ui, "Reinere Kathode, geprüfte Teile: hält fünfmal so lange.");
            });
            ui.add_space(6.0);
            section(ui, "Kathode & Heizung", |ui| {
                ui.horizontal(|ui| {
                    ui.label("Art");
                    let before = d.cathode;
                    egui::ComboBox::from_id_salt("cathode").selected_text(d.cathode.name()).show_ui(ui, |ui| {
                        for c in CathodeType::ALL {
                            ui.selectable_value(&mut d.cathode, c, c.name());
                        }
                    });
                    if d.cathode != before {
                        d.cathode_temp_k = d.cathode.temp_range().2;
                    }
                });
                small(ui, d.cathode.description());
                let (lo, hi, _) = d.cathode.temp_range();
                ui.add(Slider::new(&mut d.cathode_temp_k, lo..=hi).fixed_decimals(0).suffix(" K").text("Temperatur"));
                ui.add(Slider::new(&mut d.cathode_d_mm, 0.3..=6.0).logarithmic(true).fixed_decimals(2).suffix(" mm").text("Durchmesser"));
                ui.add(Slider::new(&mut d.length_mm, 3.0..=60.0).logarithmic(true).fixed_decimals(1).suffix(" mm").text("Länge"));
                ui.horizontal(|ui| {
                    ui.label("Heizspannung");
                    egui::ComboBox::from_id_salt("heater_v").selected_text(format!("{} V", fmt_f(d.heater_v, 1))).show_ui(ui, |ui| {
                        for v in [1.4, 2.5, 4.0, 5.0, 6.3, 12.6, 25.0, 50.0] {
                            ui.selectable_value(&mut d.heater_v, v, format!("{} V", fmt_f(v, 1)));
                        }
                    });
                });
                small(ui, "Heißer = mehr Strom, aber kürzeres Leben. Größer = mehr Strom, aber mehr Heizleistung.");
            });

            let ui = &mut cols[1];
            section(ui, "Gitter (von innen nach außen)", |ui| {
                if d.grids.is_empty() {
                    small(ui, "Keine Gitter: das ist eine Diode.");
                }
                let len = d.length_mm;
                for (i, g) in d.grids.iter_mut().enumerate() {
                    ui.label(RichText::new(g.role.name()).color(grid_color(i)).strong());
                    ui.add(Slider::new(&mut g.dist_mm, 0.05..=12.0).logarithmic(true).fixed_decimals(2).suffix(" mm").text("Abstand"));
                    ui.add(Slider::new(&mut g.wire_um, 10.0..=300.0).logarithmic(true).fixed_decimals(0).suffix(" µm").text("Draht"));
                    ui.add(Slider::new(&mut g.pitch_mm, 0.05..=5.0).logarithmic(true).fixed_decimals(2).suffix(" mm").text("Steigung"));
                    ui.horizontal(|ui| {
                        ui.label("Material");
                        egui::ComboBox::from_id_salt(("grid_mat", i)).selected_text(g.material.name()).show_ui(ui, |ui| {
                            for m in GridMaterial::ALL {
                                ui.selectable_value(&mut g.material, m, m.name());
                            }
                        });
                        small(ui, format!("{} Windungen", fmt_int(len / g.pitch_mm)));
                    });
                    if g.role == GridRole::Suppressor {
                        ui.checkbox(&mut g.to_cathode, "innen an die Kathode (spart einen Stift)");
                    }
                    ui.separator();
                }
                ui.horizontal_wrapped(|ui| {
                    if let Some(role) = d.next_grid_role() {
                        if ui.button(format!("➕ {}", role.name())).clicked() {
                            d.add_grid();
                        }
                    }
                    if !d.grids.is_empty() && ui.button("➖ äußerstes Gitter weg").clicked() {
                        d.remove_last_grid();
                    }
                });
                small(ui, "Enges Gitter nah an der Kathode = hohe Verstärkung. Weites Gitter = viel Strom.");
            });
            ui.add_space(6.0);
            section(ui, "Anode & Kolben", |ui| {
                ui.add(Slider::new(&mut d.anode_dist_mm, 0.2..=15.0).logarithmic(true).fixed_decimals(2).suffix(" mm").text("Abstand"));
                ui.horizontal(|ui| {
                    ui.label("Anode aus");
                    egui::ComboBox::from_id_salt("anode").selected_text(d.anode.name()).show_ui(ui, |ui| {
                        for m in AnodeMaterial::ALL {
                            ui.selectable_value(&mut d.anode, m, m.name());
                        }
                    });
                });
                ui.checkbox(&mut d.fins, "Kühlfahnen (+60 % Anodenverlust)");
                if d.grids.len() == 3 {
                    ui.checkbox(&mut d.beam_plates, "Strahlbleche statt Bremsgitter");
                }
                ui.horizontal(|ui| {
                    ui.label("Kolben");
                    egui::ComboBox::from_id_salt("envelope").selected_text(d.envelope.name()).show_ui(ui, |ui| {
                        for e in Envelope::ALL {
                            ui.selectable_value(&mut d.envelope, e, e.name());
                        }
                    });
                });
                small(ui, "Graphit und geschwärztes Nickel strahlen Wärme gut ab. Keramik kühlt am besten und hält am längsten.");
            });
        });
    });
}

fn pins_page(ui: &mut egui::Ui, d: &mut ValveDesign) {
    ui.horizontal(|ui| {
        ui.label("Sockel");
        let before = d.socket;
        egui::ComboBox::from_id_salt("socket").selected_text(d.socket.name()).show_ui(ui, |ui| {
            for s in Socket::ALL {
                ui.selectable_value(&mut d.socket, s, s.name());
            }
        });
        if d.socket != before {
            d.auto_pins();
        }
        if ui.button("🔌 Automatisch belegen").clicked() {
            d.auto_pins();
        }
    });
    ui.add_space(6.0);
    ui.columns(2, |cols| {
        section(&mut cols[0], "Sockel von unten gesehen", |ui| {
            let (rect, _) = ui.allocate_exact_size(vec2(340.0, 340.0), Sense::hover());
            draw_socket(ui.painter(), rect, d);
        });
        section(&mut cols[1], "Belegung", |ui| {
            let choices = d.pin_choices();
            let systems = d.systems;
            egui::Grid::new("pins").num_columns(2).spacing(vec2(12.0, 6.0)).show(ui, |ui| {
                for (k, pin) in d.pins.iter_mut().enumerate() {
                    ui.label(RichText::new(format!("Stift {}", k + 1)).color(pin_color(*pin)));
                    egui::ComboBox::from_id_salt(("pin", k)).width(190.0).selected_text(pin.long_name(systems)).show_ui(ui, |ui| {
                        for c in &choices {
                            ui.selectable_value(pin, *c, c.long_name(systems));
                        }
                    });
                    ui.end_row();
                }
            });
            ui.add_space(4.0);
            small(ui, "Die Heizung braucht zwei Stifte, jede Kathode, jedes Gitter und jede Anode einen. Freie Stifte darfst du als Abschirmung nutzen.");
        });
    });
}

fn pin_color(p: Pin) -> Color32 {
    match p {
        Pin::Free => DIM,
        Pin::Heater => RED,
        Pin::Cathode(_) => NEON,
        Pin::Grid(_, g) => grid_color(g.saturating_sub(1) as usize),
        Pin::Anode(_) => Color32::from_rgb(140, 170, 255),
        Pin::Shield => Color32::from_rgb(170, 170, 176),
    }
}

/// The socket seen from below: pins numbered clockwise, starting after the gap.
fn draw_socket(p: &Painter, rect: Rect, d: &ValveDesign) {
    let c = rect.center();
    let r = rect.width().min(rect.height()) * 0.5 - 52.0;
    p.circle_filled(c, r + 18.0, Color32::from_rgb(30, 26, 24));
    p.circle_stroke(c, r + 18.0, Stroke::new(1.5, Color32::from_rgb(70, 62, 56)));
    match d.socket {
        Socket::Octal8 => {
            p.circle_filled(c, r * 0.32, Color32::from_rgb(20, 18, 16));
            p.rect_filled(Rect::from_center_size(c + vec2(0.0, -r * 0.32), vec2(8.0, 10.0)), 1.0, Color32::from_rgb(30, 26, 24));
        }
        Socket::Loktal8 => {
            p.circle_filled(c, r * 0.2, Color32::from_rgb(150, 150, 156));
        }
        _ => {}
    }
    let (slots, n) = (d.socket.slots(), d.socket.pins());
    let gap = (slots - n) as f32;
    for k in 0..n {
        let angle = -TAU / 4.0 + (k as f32 + (gap + 1.0) / 2.0) * TAU / slots as f32;
        let dir = vec2(angle.cos(), angle.sin());
        let pos = c + dir * r;
        let pin = d.pins.get(k).copied().unwrap_or(Pin::Free);
        let color = pin_color(pin);
        p.circle_filled(pos, 11.0, Color32::from_rgb(175, 175, 182));
        p.circle_stroke(pos, 11.0, Stroke::new(2.0, color));
        p.text(pos, Align2::CENTER_CENTER, (k + 1).to_string(), FontId::monospace(12.0), Color32::BLACK);
        let align = if dir.x > 0.3 { Align2::LEFT_CENTER } else if dir.x < -0.3 { Align2::RIGHT_CENTER } else { Align2::CENTER_CENTER };
        p.text(c + dir * (r + 30.0), align, pin.label(), FontId::proportional(16.0), color);
    }
}

/// Side cut through one system, to scale: cathode in the middle, grid wires as dots, plates outside.
fn draw_cut(p: &Painter, rect: Rect, d: &ValveDesign, time: f64, current: f32) {
    p.rect_filled(rect, 6.0, Color32::from_rgb(8, 10, 14));
    let rk = d.cathode_d_mm / 2.0;
    let ra = rk + d.anode_dist_mm;
    let scale = (rect.width() / 2.0 - 10.0) / ra as f32;
    let cx = rect.center().x;
    let (top, bottom) = (rect.top() + 10.0, rect.bottom() - 24.0);
    let x_of = |mm: f64| mm as f32 * scale;

    // Electrons from the cathode surface to the plate.
    let n = (current.clamp(0.0, 1.0) * 50.0) as usize;
    for i in 0..n {
        let phase = ((time * 0.7 + i as f64 * 0.618_034) % 1.0) as f32;
        let y = top + ((i as f32 * 0.381_966 + 0.21) % 1.0) * (bottom - top);
        let dir = if i % 2 == 0 { 1.0 } else { -1.0 };
        let x = cx + dir * (x_of(rk) + phase * x_of(d.anode_dist_mm));
        p.circle_filled(pos2(x, y), 1.5, Color32::from_rgba_unmultiplied(130, 150, 255, (220.0 * (1.0 - 0.5 * phase)) as u8));
    }

    let label = |x: f32, text: &str, color: Color32| p.text(pos2(x, bottom + 12.0), Align2::CENTER_CENTER, text, FontId::proportional(11.0), color);
    p.rect_filled(Rect::from_min_max(pos2(cx - x_of(rk), top), pos2(cx + x_of(rk), bottom)), 1.0, Color32::from_rgb(200, 110, 50));
    label(cx, "k", NEON);
    for (i, g) in d.grids.iter().enumerate() {
        let color = grid_color(i);
        let tag = format!("g{}", i + 1);
        for dir in [-1.0f32, 1.0] {
            let x = cx + dir * x_of(rk + g.dist_mm);
            if i == 2 && d.beam_plates {
                p.line_segment([pos2(x, top), pos2(x, bottom)], Stroke::new(1.0, alpha(color, 0.5)));
            } else {
                let step = (g.pitch_mm as f32 * scale).max(0.5);
                let radius = (g.wire_um as f32 / 2000.0 * scale).max(0.7);
                let mut y = top + step / 2.0;
                while y < bottom {
                    p.circle_filled(pos2(x, y), radius, color);
                    y += step;
                }
            }
            if dir > 0.0 {
                label(x, &tag, color);
            }
        }
    }
    for dir in [-1.0f32, 1.0] {
        let x = cx + dir * x_of(ra);
        p.line_segment([pos2(x, top), pos2(x, bottom)], Stroke::new(3.0, Color32::from_rgb(150, 152, 165)));
    }
    label(cx + x_of(ra) - 4.0, "a", Color32::from_rgb(140, 170, 255));
    // Scale bar.
    let mm = [0.1, 0.2, 0.5, 1.0, 2.0, 5.0].into_iter().find(|m| m * scale as f64 >= 25.0).unwrap_or(10.0);
    let y = rect.bottom() - 6.0;
    let x0 = rect.left() + 6.0;
    p.line_segment([pos2(x0, y), pos2(x0 + mm as f32 * scale, y)], Stroke::new(2.0, Color32::WHITE));
    p.text(pos2(x0 + mm as f32 * scale + 4.0, y), Align2::LEFT_CENTER, format!("{} mm", fmt_f(mm, 1)), FontId::proportional(10.0), DIM);
    p.rect_stroke(rect, 6.0, Stroke::new(1.0, Color32::from_rgb(48, 54, 66)), StrokeKind::Inside);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grid_steps_and_names() {
        assert_eq!(grid_step(320.0 / 100.0), 0.5);
        assert_eq!(grid_step(320.0 / 21.5), 2.0);
        let valves = vec![ValveDesign { name: "Meine Röhre 1".into(), ..presets().remove(0) }];
        assert_eq!(unique_name(&valves, "Meine Röhre"), "Meine Röhre 2");
        assert!(name_taken(&valves, "12AX7"));
    }
}
