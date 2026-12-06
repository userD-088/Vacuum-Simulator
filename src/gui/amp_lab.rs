//! Amplifier lab: one common-cathode stage, oscilloscope and load line.
use super::*;
use egui::{pos2, vec2, Align2, Painter, Pos2, Rect, Sense, Slider, StrokeKind};
use egui_plot::{Legend, Line, LineStyle, Plot, PlotPoints, Points};
use vacsim::analog::amp::{simulate, AmpParams, AmpResult};

#[derive(Serialize, Deserialize)]
#[serde(default)]
pub struct AmpLab {
    tube: String,
    params: AmpParams,
    #[serde(skip)]
    cache: Option<(Tube, AmpParams, Result<AmpResult, String>)>,
}

impl Default for AmpLab {
    fn default() -> Self {
        AmpLab { tube: "12AX7".into(), params: AmpParams::default(), cache: None }
    }
}

const YELLOW: Color32 = Color32::from_rgb(255, 225, 80);
const WIRE: Color32 = Color32::from_rgb(185, 190, 200);

impl AmpLab {
    pub fn ui(&mut self, ui: &mut egui::Ui, tubes: &[Tube]) {
        let tube = find_tube(tubes, &self.tube);
        let screen = tube.kind.has_screen();
        let p = &mut self.params;

        egui::Panel::left("amp_controls").resizable(false).exact_size(340.0).frame(egui::Frame::new().inner_margin(egui::Margin { right: 12, ..Default::default() })).show(ui, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                section(ui, "Schaltung: Kathodenbasis-Verstärker", |ui| {
                    let (rect, _) = ui.allocate_exact_size(vec2(310.0, 270.0), Sense::hover());
                    let dc = self.cache.as_ref().and_then(|c| c.2.as_ref().ok()).map(|r| (r.vp_dc, r.vk_dc));
                    draw_schematic(ui.painter(), rect.min, p, &self.tube, dc, screen);
                });
                ui.add_space(6.0);
                section(ui, "Regler", |ui| {
                    ui.horizontal(|ui| {
                        ui.label("Röhre");
                        tube_combo(ui, "amp_tube", tubes, &mut self.tube);
                    });
                    ui.spacing_mut().slider_width = 140.0;
                    ui.add(Slider::new(&mut p.bplus, 100.0..=400.0).text("Spannung B+").suffix(" V"));
                    let mut ra_k = p.ra / 1e3;
                    ui.add(Slider::new(&mut ra_k, 10.0..=1000.0).logarithmic(true).text("Ra Anode").suffix(" kΩ"));
                    p.ra = ra_k * 1e3;
                    ui.add(Slider::new(&mut p.rk, 100.0..=10_000.0).logarithmic(true).text("Rk Kathode").suffix(" Ω"));
                    if screen {
                        let mut rg2_k = p.rg2 / 1e3;
                        ui.add(Slider::new(&mut rg2_k, 10.0..=2000.0).logarithmic(true).text("Rg2 Schirmgitter").suffix(" kΩ"));
                        p.rg2 = rg2_k * 1e3;
                    }
                    ui.checkbox(&mut p.bypass, "Kathoden-Kondensator (mehr Verstärkung)");
                    ui.add(Slider::new(&mut p.vin, 0.01..=20.0).logarithmic(true).text("Eingang").suffix(" V"));
                    ui.add(Slider::new(&mut p.hz, 20.0..=20_000.0).logarithmic(true).text("Frequenz").suffix(" Hz"));
                });
            });
        });

        let stale = !matches!(&self.cache, Some((t, q, _)) if *t == tube && q == &self.params);
        if stale {
            let res = simulate(&tube, &self.params).map_err(|e| format!("{e:?}"));
            self.cache = Some((tube.clone(), self.params.clone(), res));
        }
        let p = &self.params;
        let res = match &self.cache.as_ref().unwrap().2 {
            Ok(r) => r,
            Err(e) => {
                ui.colored_label(RED, format!("Simulation fehlgeschlagen: {e}"));
                return;
            }
        };

        egui::CentralPanel::default().frame(egui::Frame::new()).show(ui, |ui| {
            readouts(ui, res, tube.pa_max);
            ui.add_space(8.0);
            ui.columns(2, |cols| {
                let h = (cols[0].available_height() - 60.0) / 2.0;
                section(&mut cols[0], "Oszilloskop", |ui| {
                    scope(ui, "ch1", "Kanal 1 · Eingang am Gitter", &res.t_ms, &res.vin, YELLOW, h);
                    ui.add_space(6.0);
                    scope(ui, "ch2", "Kanal 2 · Ausgang", &res.t_ms, &res.vout, PHOSPHOR, h);
                });
                section(&mut cols[1], "Kennlinien mit Arbeitsgerade", |ui| {
                    Plot::new("amp_curves")
                        .legend(Legend::default())
                        .x_axis_label("Ua [V]")
                        .y_axis_label("Ia [mA]")
                        .include_x(0.0)
                        .include_x(p.bplus * 1.05)
                        .include_y(0.0)
                        .allow_scroll(false)
                        .show(ui, |pl| {
                            let step = (res.vk_dc.max(0.2) * 0.5).max(0.1);
                            for i in 0..7 {
                                let ug = -(i as f64) * step;
                                let pts: PlotPoints = (0..=80).map(|k| {
                                    let ua = k as f64 * p.bplus / 80.0;
                                    [ua, tube.plate_current(ua, ug, res.vs_dc.map_or(0.0, |s| s - res.vk_dc)) * 1e3]
                                }).collect();
                                pl.line(Line::new(format!("Ug {} V", fmt_f(ug, 1)), pts).color(alpha(AMBER, 0.55 - 0.06 * i as f32)).width(1.5));
                            }
                            let i_max = p.bplus / (p.ra + p.rk) * 1e3;
                            pl.line(Line::new("Arbeitsgerade", vec![[p.bplus, 0.0], [0.0, i_max]]).color(Color32::WHITE).style(LineStyle::dashed_dense()).width(1.5));
                            let path: PlotPoints = res.vpk.iter().zip(&res.ia_ma).map(|(u, i)| [*u, *i]).collect();
                            pl.line(Line::new("Aussteuerung", path).color(PHOSPHOR).width(4.0));
                            pl.points(Points::new("Arbeitspunkt", vec![[res.vp_dc - res.vk_dc, res.ia_dc_ma]]).radius(6.0).color(RED));
                        });
                });
            });
        });
    }
}

fn readouts(ui: &mut egui::Ui, r: &AmpResult, pa_max: f64) {
    ui.horizontal_wrapped(|ui| {
        stat_card(ui, &format!("{} V", fmt_f(r.vp_dc, 1)), "Anodenspannung", AMBER);
        stat_card(ui, &format!("{} mA", fmt_f(r.ia_dc_ma, 2)), "Anodenstrom", AMBER);
        if let Some(vs) = r.vs_dc {
            stat_card(ui, &format!("{} V", fmt_f(vs, 1)), "Schirmgitter", AMBER);
        }
        let hot = r.pa_w > pa_max;
        let caption = if hot { format!("Anodenverlust · zu heiß! (max {} W)", fmt_f(pa_max, 2)) } else { "Anodenverlust".to_string() };
        stat_card(ui, &format!("{} W", fmt_f(r.pa_w, 2)), &caption, if hot { RED } else { AMBER });
        stat_card(ui, &format!("−{} V", fmt_f(r.vk_dc, 2)), "Gittervorspannung", AMBER);
        stat_card(ui, &format!("× {}", fmt_f(r.gain, 1)), &format!("Verstärkung ({} dB)", fmt_f(20.0 * r.gain.max(1e-9).log10(), 1)), PHOSPHOR);
        let (verdict, color) = match r.thd {
            t if t < 0.01 => ("sauber 🎵", PHOSPHOR),
            t if t < 0.05 => ("warm 🔥", AMBER),
            _ => ("übersteuert! 💥", RED),
        };
        stat_card(ui, &format!("{} %", fmt_f(r.thd * 100.0, 2)), &format!("Klirrfaktor · {verdict}"), color);
    });
}

fn scope(ui: &mut egui::Ui, id: &str, title: &str, t: &[f64], v: &[f64], color: Color32, height: f32) {
    ui.label(RichText::new(title).color(color));
    let peak = v.iter().fold(0.0f64, |m, x| m.max(x.abs())).max(1e-3) * 1.15;
    ui.scope(|ui| {
        ui.visuals_mut().extreme_bg_color = Color32::from_rgb(4, 18, 10);
        Plot::new(id)
            .height(height.max(80.0))
            .include_y(-peak)
            .include_y(peak)
            .allow_drag(false)
            .allow_zoom(false)
            .allow_scroll(false)
            .grid_color(alpha(PHOSPHOR, 0.35))
            .x_axis_label("Zeit [ms]")
            .y_axis_label("V")
            .show(ui, |pl| {
                let pts: PlotPoints = t.iter().zip(v).map(|(t, v)| [*t, *v]).collect();
                pl.line(Line::new(title, pts).color(color).width(2.5));
            });
    });
}

fn resistor(p: &Painter, c: Pos2, label: String) {
    let r = Rect::from_center_size(c, vec2(12.0, 38.0));
    p.rect_filled(r, 1.0, PANEL);
    p.rect_stroke(r, 1.0, Stroke::new(1.8, Color32::WHITE), StrokeKind::Middle);
    p.text(c + vec2(12.0, 0.0), Align2::LEFT_CENTER, label, FontId::proportional(13.0), AMBER);
}

fn ground(p: &Painter, c: Pos2) {
    for (i, w) in [14.0, 9.0, 4.0].into_iter().enumerate() {
        let y = c.y + i as f32 * 4.0;
        p.line_segment([pos2(c.x - w, y), pos2(c.x + w, y)], Stroke::new(1.8, WIRE));
    }
}

fn capacitor_h(p: &Painter, c: Pos2) {
    for dx in [-3.0, 3.0] {
        p.line_segment([pos2(c.x + dx, c.y - 10.0), pos2(c.x + dx, c.y + 10.0)], Stroke::new(2.2, Color32::WHITE));
    }
}

/// Hand-drawn schematic, 310×270, with live DC voltages.
fn draw_schematic(p: &Painter, o: Pos2, a: &AmpParams, tube: &str, dc: Option<(f64, f64)>, screen: bool) {
    let at = |x: f32, y: f32| o + vec2(x, y);
    let wire = |pts: &[(f32, f32)]| {
        p.line(pts.iter().map(|(x, y)| at(*x, *y)).collect(), Stroke::new(1.8, WIRE));
    };
    let text = |x: f32, y: f32, s: String, c: Color32| {
        p.text(at(x, y), Align2::LEFT_CENTER, s, FontId::proportional(13.0), c);
    };
    let tx = 150.0;
    // Supply rail and plate resistor.
    wire(&[(tx - 40.0, 14.0), (tx, 14.0), (tx, 28.0)]);
    text(tx - 110.0, 14.0, format!("+{} V", fmt_int(a.bplus)), RED);
    resistor(p, at(tx, 50.0), format!("Ra {} kΩ", fmt_int(a.ra / 1e3)));
    wire(&[(tx, 69.0), (tx, 118.0)]);
    // Tube symbol.
    p.circle_stroke(at(tx, 140.0), 34.0, Stroke::new(2.0, Color32::WHITE));
    p.circle_filled(at(tx, 140.0), 33.0, alpha(NEON, 0.06));
    p.line_segment([at(tx - 16.0, 118.0), at(tx + 16.0, 118.0)], Stroke::new(3.0, Color32::WHITE));
    for i in 0..5 {
        let x = tx - 20.0 + i as f32 * 9.0;
        p.line_segment([at(x, 140.0), at(x + 5.0, 140.0)], Stroke::new(2.0, Color32::WHITE));
    }
    wire(&[(tx - 16.0, 164.0), (tx - 16.0, 160.0), (tx + 16.0, 160.0)]);
    if screen {
        // Screen grid: dashed line, fed from B+ through Rg2.
        for i in 0..5 {
            let x = tx - 20.0 + i as f32 * 9.0;
            p.line_segment([at(x, 128.0), at(x + 5.0, 128.0)], Stroke::new(2.0, grid_color(1)));
        }
        wire(&[(tx + 22.0, 128.0), (tx + 60.0, 128.0), (tx + 60.0, 50.0)]);
        wire(&[(tx + 60.0, 30.0), (tx + 60.0, 14.0), (tx, 14.0)]);
        p.text(at(tx + 66.0, 40.0), Align2::LEFT_CENTER, format!("Rg2 {} kΩ", fmt_int(a.rg2 / 1e3)), FontId::proportional(13.0), AMBER);
        p.rect_stroke(Rect::from_center_size(at(tx + 60.0, 40.0), vec2(10.0, 20.0)), 1.0, Stroke::new(1.8, Color32::WHITE), StrokeKind::Middle);
    }
    p.text(at(tx + 38.0, 140.0), Align2::LEFT_CENTER, tube, FontId::proportional(13.0), DIM);
    // Input to grid.
    wire(&[(18.0, 140.0), (tx - 20.0, 140.0)]);
    p.circle_stroke(at(18.0, 140.0), 10.0, Stroke::new(1.8, YELLOW));
    p.text(at(18.0, 140.0), Align2::CENTER_CENTER, "~", FontId::proportional(16.0), YELLOW);
    text(4.0, 118.0, "Eingang".into(), YELLOW);
    // Output through the coupling capacitor.
    wire(&[(tx, 92.0), (tx + 85.0, 92.0)]);
    capacitor_h(p, at(tx + 92.0, 92.0));
    wire(&[(tx + 99.0, 92.0), (tx + 150.0, 92.0)]);
    text(tx + 108.0, 76.0, "Ausgang".into(), PHOSPHOR);
    // Cathode network.
    wire(&[(tx - 16.0, 164.0), (tx - 16.0, 200.0), (tx, 200.0), (tx, 212.0)]);
    resistor(p, at(tx, 232.0), format!("Rk {} Ω", fmt_int(a.rk)));
    wire(&[(tx, 251.0), (tx, 256.0)]);
    ground(p, at(tx, 257.0));
    if a.bypass {
        wire(&[(tx, 200.0), (tx + 110.0, 200.0), (tx + 110.0, 222.0)]);
        for dy in [-3.0, 3.0] {
            p.line_segment([at(tx + 100.0, 225.0 + dy), at(tx + 120.0, 225.0 + dy)], Stroke::new(2.2, Color32::WHITE));
        }
        wire(&[(tx + 110.0, 228.0), (tx + 110.0, 256.0)]);
        ground(p, at(tx + 110.0, 257.0));
        text(tx + 124.0, 225.0, "Ck".into(), AMBER);
    }
    if let Some((vp, vk)) = dc {
        let right = |x: f32, y: f32, s: String| p.text(at(x, y), Align2::RIGHT_CENTER, s, FontId::proportional(13.0), PHOSPHOR);
        right(tx - 6.0, 92.0, format!("Ua {} V", fmt_f(vp, 0)));
        right(tx - 22.0, 186.0, format!("Uk {} V", fmt_f(vk, 2)));
    }
}
