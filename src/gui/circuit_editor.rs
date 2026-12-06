//! Schaltungs-Designer: place gates, switches and lamps, wire them up and watch the signals run.
use super::*;
use egui::{pos2, vec2, Align2, Key, Painter, PointerButton, Pos2, Rect, Sense, Slider, StrokeKind, Vec2};
use vacsim::logic::{self, examples, figures, flatten, route, shape, truth_table, Circuit, Gate, Part, PartKind, PinRef, Shape, Sim, TruthTable};

const GRID: f32 = 20.0;
/// Gate delays simulated per frame at most.
const STEPS_PER_FRAME: usize = 64;
const TABLE_INPUTS: usize = 6;
const WIRE_ON: Color32 = Color32::from_rgb(255, 190, 70);
const WIRE_OFF: Color32 = Color32::from_rgb(78, 92, 118);

#[derive(Clone, PartialEq)]
enum Tool {
    Place(PartKind),
    Wire(PinRef),
}

#[derive(Clone, Copy, PartialEq)]
enum Sel {
    Part(u32),
    Wire(usize),
}

struct View {
    offset: Vec2,
    zoom: f32,
}

impl Default for View {
    fn default() -> Self {
        View { offset: vec2(20.0, 20.0), zoom: 1.0 }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(default)]
pub struct CircuitEditor {
    circuits: Vec<Circuit>,
    selected: usize,
    gate_inputs: u8,
    clock_hz: f64,
    running: bool,
    #[serde(skip)]
    view: View,
    #[serde(skip)]
    fitted: bool,
    #[serde(skip)]
    tool: Option<Tool>,
    #[serde(skip)]
    sel: Option<Sel>,
    #[serde(skip)]
    drag: Option<(u32, Vec2)>,
    #[serde(skip)]
    sim: Option<(u64, Result<Sim, String>)>,
    #[serde(skip)]
    revision: u64,
    #[serde(skip)]
    clock: bool,
    #[serde(skip)]
    phase: f64,
    #[serde(skip)]
    stable: bool,
    #[serde(skip)]
    table: Option<Result<TruthTable, String>>,
}

impl Default for CircuitEditor {
    fn default() -> Self {
        CircuitEditor {
            circuits: examples(),
            selected: 0,
            gate_inputs: 2,
            clock_hz: 2.0,
            running: true,
            view: View::default(),
            fitted: false,
            tool: None,
            sel: None,
            drag: None,
            sim: None,
            revision: 0,
            clock: false,
            phase: 0.0,
            stable: true,
            table: None,
        }
    }
}

/// A part's place on the canvas in grid units, with its pins.
struct Geo {
    id: u32,
    rect: [f32; 4],
    shape: Shape,
    pins: Vec<(PinRef, (f32, f32))>,
}

enum Action {
    Add(PartKind, i32, i32),
    Connect(PinRef, PinRef),
    Move(u32, i32, i32),
    Toggle(u32),
    Delete(Sel),
}

impl CircuitEditor {
    pub fn sanitize(&mut self) {
        if self.circuits.is_empty() {
            self.circuits = examples();
        }
        self.circuits.iter_mut().for_each(Circuit::sanitize);
        self.selected = self.selected.min(self.circuits.len() - 1);
        self.gate_inputs = self.gate_inputs.clamp(2, 4);
        self.clock_hz = self.clock_hz.clamp(0.1, 50.0);
    }

    /// Something changed that the simulation depends on.
    fn touch(&mut self) {
        self.revision += 1;
        self.table = None;
    }

    fn select_circuit(&mut self, i: usize) {
        self.selected = i;
        self.sel = None;
        self.tool = None;
        self.fitted = false;
        self.touch();
    }

    pub fn ui(&mut self, ui: &mut egui::Ui, tubes: &[Tube]) {
        self.step_sim(ui);

        egui::Panel::left("circuit_tools").resizable(false).exact_size(270.0).frame(egui::Frame::new().inner_margin(egui::Margin { right: 12, ..Default::default() })).show(ui, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| self.tools(ui, tubes));
        });
        egui::Panel::right("circuit_info").resizable(false).exact_size(300.0).frame(egui::Frame::new().inner_margin(egui::Margin { left: 12, ..Default::default() })).show(ui, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| self.info(ui, tubes));
        });
        egui::CentralPanel::default().frame(egui::Frame::new()).show(ui, |ui| {
            let hint = match &self.tool {
                Some(Tool::Place(k)) => format!("{} setzen: Klick auf eine freie Stelle · Rechtsklick oder Esc bricht ab", k.name()),
                Some(Tool::Wire(_)) => "Draht: Klick auf einen zweiten Anschluss · Rechtsklick oder Esc bricht ab".to_string(),
                _ => "Ziehen: verschieben · Anschluss klicken: Draht · Schalter klicken: an/aus · Mausrad: Zoom · Entf: löschen".to_string(),
            };
            ui.horizontal(|ui| {
                if ui.small_button("⤢ Einpassen").on_hover_text("Ganze Schaltung ins Bild holen").clicked() {
                    self.fitted = false;
                }
                ui.label(RichText::new(hint).color(DIM));
            });
            self.canvas(ui);
        });
    }

    /// Rebuilds the simulation after edits and advances it by up to one frame of gate delays.
    fn step_sim(&mut self, ui: &egui::Ui) {
        if self.sim.as_ref().is_none_or(|s| s.0 != self.revision) {
            let c = &self.circuits[self.selected];
            let switch = |id: u32| c.part(id).is_some_and(|p| p.on);
            self.sim = Some((self.revision, flatten(&self.circuits, c).map(|f| Sim::new(f, &switch, self.clock))));
        }
        if self.running {
            self.phase = (self.phase + ui.input(|i| i.stable_dt).min(0.1) as f64 * self.clock_hz * 2.0) % 2.0;
            self.clock = self.phase >= 1.0;
        }
        let c = &self.circuits[self.selected];
        if let Some((_, Ok(sim))) = &mut self.sim {
            let switch = |id: u32| c.part(id).is_some_and(|p| p.on);
            self.stable = sim.settle(&switch, self.clock, STEPS_PER_FRAME);
        }
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(33));
    }

    fn tools(&mut self, ui: &mut egui::Ui, tubes: &[Tube]) {
        section(ui, "Schaltungen", |ui| {
            let mut pick = None;
            for (i, c) in self.circuits.iter().enumerate() {
                if ui.selectable_label(i == self.selected, c.name.as_str()).clicked() {
                    pick = Some(i);
                }
            }
            if let Some(i) = pick {
                self.select_circuit(i);
            }
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                if ui.button("➕ Neu").clicked() {
                    let name = self.unique_name("Neue Schaltung");
                    self.circuits.push(Circuit { tube: self.circuits[self.selected].tube.clone(), ..Circuit::new(&name) });
                    self.select_circuit(self.circuits.len() - 1);
                }
                if ui.button("📋 Kopie").clicked() {
                    let mut c = self.circuits[self.selected].clone();
                    c.name = self.unique_name(&format!("{} Kopie", c.name));
                    self.circuits.push(c);
                    self.select_circuit(self.circuits.len() - 1);
                }
                let users = logic::users(&self.circuits, &self.circuits[self.selected].name);
                let delete = ui.add_enabled(users.is_empty() && self.circuits.len() > 1, egui::Button::new("🗑 Löschen"));
                let delete = if users.is_empty() { delete } else { delete.on_disabled_hover_text(format!("Steckt als Baustein in: {}", users.join(", "))) };
                if delete.clicked() {
                    self.circuits.remove(self.selected);
                    self.select_circuit(self.selected.saturating_sub(1));
                }
            });
            if ui.small_button("↺ fehlende Beispiele zurückholen").clicked() {
                for ex in examples() {
                    if !self.circuits.iter().any(|c| c.name == ex.name) {
                        self.circuits.push(ex);
                    }
                }
                self.touch();
            }
        });
        ui.add_space(6.0);
        section(ui, "Name & Röhre", |ui| {
            let old = self.circuits[self.selected].name.clone();
            let mut name = old.clone();
            if ui.text_edit_singleline(&mut name).changed() {
                let name = name.trim();
                if !name.is_empty() && !self.circuits.iter().any(|c| c.name == name) {
                    logic::rename(&mut self.circuits, &old, name);
                    self.touch();
                }
            }
            ui.label("Gatter gebaut aus");
            tube_combo(ui, "circuit_tube", tubes, &mut self.circuits[self.selected].tube);
        });
        ui.add_space(6.0);
        section(ui, "Bauteile", |ui| {
            let mut tool_button = |ui: &mut egui::Ui, kind: PartKind, text: String, tip: &str| {
                let active = self.tool == Some(Tool::Place(kind.clone()));
                if ui.selectable_label(active, text).on_hover_text(tip).clicked() {
                    self.tool = Some(Tool::Place(kind));
                }
            };
            ui.horizontal_wrapped(|ui| {
                tool_button(ui, PartKind::Switch, "🔘 Schalter".into(), "Eingang: per Klick an und aus");
                tool_button(ui, PartKind::Lamp, "💡 Lampe".into(), "Ausgang: leuchtet bei 1");
                tool_button(ui, PartKind::Clock, "⏱ Takt".into(), "Gibt im Takt 0 und 1 aus");
                tool_button(ui, PartKind::FlipFlop, "D-Flipflop".into(), "Merkt sich D, wenn C von 0 auf 1 springt");
            });
            ui.add_space(4.0);
            let n = self.gate_inputs;
            ui.horizontal_wrapped(|ui| {
                for g in Gate::ALL {
                    let inputs = if g == Gate::Not { 1 } else { n };
                    tool_button(ui, PartKind::Gate(g, inputs), format!("{} {}", g.symbol(), g.name()), &format!("braucht {} Triodensysteme", g.systems(inputs as u32)));
                }
            });
            ui.horizontal(|ui| {
                ui.label("Eingänge je Gatter");
                for k in 2..=4u8 {
                    ui.radio_value(&mut self.gate_inputs, k, k.to_string());
                }
            });
        });
        ui.add_space(6.0);
        section(ui, "Bausteine", |ui| {
            ui.label(RichText::new("Jede Schaltung lässt sich als Baustein einsetzen: ihre Schalter werden Eingänge, ihre Lampen Ausgänge (von oben nach unten).").small().color(DIM));
            let me = self.circuits[self.selected].name.clone();
            ui.horizontal_wrapped(|ui| {
                for c in &self.circuits {
                    if c.name == me {
                        continue;
                    }
                    let kind = PartKind::Sub(c.name.clone());
                    let active = self.tool == Some(Tool::Place(kind.clone()));
                    if ui.selectable_label(active, format!("▣ {}", c.name)).clicked() {
                        self.tool = Some(Tool::Place(kind));
                    }
                }
            });
        });
        if let Some(Sel::Part(id)) = self.sel {
            ui.add_space(6.0);
            self.properties(ui, id);
        }
    }

    fn properties(&mut self, ui: &mut egui::Ui, id: u32) {
        let c = &mut self.circuits[self.selected];
        let Some(i) = c.parts.iter().position(|p| p.id == id) else { return };
        let mut changed = false;
        let mut open = None;
        let mut delete = false;
        section(ui, &format!("Ausgewählt: {}", c.parts[i].kind.name()), |ui| {
            ui.horizontal(|ui| {
                ui.label("Beschriftung");
                changed |= ui.text_edit_singleline(&mut c.parts[i].label).changed();
            });
            if let PartKind::Gate(g, n) = c.parts[i].kind {
                if g != Gate::Not {
                    ui.horizontal(|ui| {
                        ui.label("Eingänge");
                        for k in 2..=4u8 {
                            if ui.radio(n == k, k.to_string()).clicked() && n != k {
                                c.parts[i].kind = PartKind::Gate(g, k);
                                c.wires.retain(|w| [w.a, w.b].iter().all(|p| p.part != id || p.output || p.index < k));
                                changed = true;
                            }
                        }
                    });
                }
            }
            ui.horizontal(|ui| {
                if let PartKind::Sub(name) = &c.parts[i].kind {
                    if ui.button("▣ Baustein öffnen").clicked() {
                        open = Some(name.clone());
                    }
                }
                delete = ui.button("🗑 Entfernen").clicked();
            });
        });
        if delete {
            c.remove_part(id);
            self.sel = None;
            changed = true;
        }
        if changed {
            self.touch();
        }
        if let Some(i) = open.and_then(|n| self.circuits.iter().position(|c| c.name == n)) {
            self.select_circuit(i);
        }
    }

    fn info(&mut self, ui: &mut egui::Ui, tubes: &[Tube]) {
        let c = &self.circuits[self.selected];
        let tube = find_tube(tubes, &c.tube);
        match &self.sim {
            Some((_, Ok(sim))) => {
                let s = sim.flat.stats();
                let f = figures(&s, &tube);
                section(ui, &format!("Aufwand mit {}", tube.name), |ui| {
                    ui.horizontal_wrapped(|ui| {
                        stat_card(ui, &fmt_int(f.envelopes as f64), "Röhren", AMBER);
                        stat_card(ui, &format!("{} W", fmt_f(f.watts, 0)), "Leistung", RED);
                    });
                    egui::Grid::new("circuit_stats").num_columns(2).spacing(vec2(10.0, 4.0)).show(ui, |ui| {
                        let mut row = |k: &str, v: String| {
                            ui.label(RichText::new(k).color(DIM));
                            ui.label(RichText::new(v).color(PHOSPHOR).monospace());
                            ui.end_row();
                        };
                        row("Triodensysteme", fmt_int(s.systems as f64));
                        row("Gatter / Flipflops", format!("{} / {}", s.gates, s.flipflops));
                        row("Gatterlaufzeit", format!("{} µs", fmt_f(f.gate_delay_s * 1e6, 2)));
                        row("Längster Pfad", format!("{} Gatter", s.depth));
                        row("Höchster Takt", format!("{} kHz", fmt_f(f.max_clock_hz / 1e3, 1)));
                    });
                    if s.feedback {
                        ui.label(RichText::new("Rückkopplung: Die Schaltung speichert (oder schwingt).").small().color(DIM));
                    }
                });
            }
            Some((_, Err(e))) => {
                section(ui, "Fehler", |ui| {
                    ui.label(RichText::new(e).color(RED));
                });
            }
            None => {}
        }
        ui.add_space(6.0);
        section(ui, "Simulation", |ui| {
            ui.spacing_mut().slider_width = 110.0;
            ui.checkbox(&mut self.running, "Takt läuft");
            ui.add(Slider::new(&mut self.clock_hz, 0.1..=50.0).logarithmic(true).text("Takt").suffix(" Hz"));
            ui.horizontal(|ui| {
                lamp(ui, if self.clock { 1.0 } else { 0.05 }, AMBER);
                ui.label(if self.clock { "Takt = 1" } else { "Takt = 0" });
                if !self.running && ui.button("Takt umschalten").clicked() {
                    self.clock = !self.clock;
                }
            });
            let (text, color) = if self.stable { ("stabil", PHOSPHOR) } else { ("schwingt / läuft noch", AMBER) };
            ui.horizontal(|ui| {
                lamp(ui, 1.0, color);
                ui.label(RichText::new(text).color(color));
            });
            if let Some((_, Ok(sim))) = &self.sim {
                ui.label(RichText::new(format!("{} Gatterlaufzeiten simuliert", fmt_int(sim.steps as f64))).small().color(DIM));
            }
        });
        ui.add_space(6.0);
        section(ui, "Wahrheitstabelle", |ui| {
            if ui.button("📋 Tabelle berechnen").on_hover_text("Probiert alle Schalterstellungen durch (Takt 0, Flipflops auf 0)").clicked() {
                self.table = Some(truth_table(&self.circuits, &self.circuits[self.selected], TABLE_INPUTS));
            }
            match &self.table {
                Some(Ok(t)) => table(ui, t),
                Some(Err(e)) => {
                    ui.label(RichText::new(e).color(RED));
                }
                None => {}
            }
        });
        ui.add_space(6.0);
        egui::CollapsingHeader::new(RichText::new("Was kostet ein Gatter?").color(AMBER)).show(ui, |ui| {
            ui.label(RichText::new("In Röhrenrechnern war das NOR am billigsten: mehrere Trioden an einem Anodenwiderstand. Gezählt werden Triodensysteme – eine Doppeltriode hat zwei.").small().color(DIM));
            egui::Grid::new("gate_costs").striped(true).show(ui, |ui| {
                for g in Gate::ALL {
                    ui.label(g.name());
                    let cost = if g == Gate::Not { "1".to_string() } else { format!("{} (2 Eingänge)", g.systems(2)) };
                    ui.label(RichText::new(cost).monospace());
                    ui.end_row();
                }
                for (k, v) in [("D-Flipflop", "6"), ("Takt", "2"), ("Lampentreiber", "1")] {
                    ui.label(k);
                    ui.label(RichText::new(v).monospace());
                    ui.end_row();
                }
            });
        });
    }

    fn unique_name(&self, base: &str) -> String {
        if !self.circuits.iter().any(|c| c.name == base) {
            return base.to_string();
        }
        (2..).map(|i| format!("{base} {i}")).find(|n| !self.circuits.iter().any(|c| c.name == *n)).unwrap()
    }

    fn canvas(&mut self, ui: &mut egui::Ui) {
        let rect = ui.available_rect_before_wrap();
        let resp = ui.allocate_rect(rect, Sense::click_and_drag());
        let p = ui.painter_at(rect);
        p.rect_filled(rect, 8.0, Color32::from_rgb(9, 11, 15));
        if !self.fitted {
            self.fit(rect);
        }
        let (z, off) = (self.view.zoom, self.view.offset);
        let to_screen = move |x: f32, y: f32| rect.min + off + vec2(x, y) * GRID * z;
        let to_grid = move |s: Pos2| {
            let v = (s - rect.min - off) / (GRID * z);
            (v.x, v.y)
        };

        // Grid dots.
        let step = GRID * z;
        if step >= 8.0 {
            let (gx0, gy0) = to_grid(rect.min);
            let (gx1, gy1) = to_grid(rect.max);
            for gx in gx0.floor() as i32..=gx1.ceil() as i32 {
                for gy in gy0.floor() as i32..=gy1.ceil() as i32 {
                    p.circle_filled(to_screen(gx as f32, gy as f32), 1.0, Color32::from_rgb(34, 40, 50));
                }
            }
        }

        let c = &self.circuits[self.selected];
        let geos: Vec<Geo> = c
            .parts
            .iter()
            .map(|part| {
                let s = shape(&part.kind, &self.circuits);
                let (x, y) = (part.x as f32, part.y as f32);
                let mut pins = Vec::new();
                for (output, n) in [(false, s.ins.len()), (true, s.outs.len())] {
                    for k in 0..n {
                        let (px, py) = s.pin(&part.kind, output, k);
                        pins.push((PinRef { part: part.id, output, index: k as u8 }, (x + px as f32, y + py as f32)));
                    }
                }
                Geo { id: part.id, rect: [x, y, x + s.w as f32, y + s.h as f32], shape: s, pins }
            })
            .collect();
        let pin_pos = |r: &PinRef| geos.iter().find(|g| g.id == r.part).and_then(|g| g.pins.iter().find(|p| p.0 == *r)).map(|p| p.1);
        let obstacles: Vec<[f32; 4]> = geos.iter().map(|g| g.rect).collect();
        let index = |id: u32| geos.iter().position(|g| g.id == id);
        let sim = match &self.sim {
            Some((_, Ok(sim))) => Some(sim),
            _ => None,
        };
        let value = |r: &PinRef| sim.is_some_and(|s| s.pin(r));

        // Wires, routed from the output side when there is one.
        let paths: Vec<Option<Vec<Pos2>>> = c
            .wires
            .iter()
            .map(|w| {
                let (a, b) = if w.b.output && !w.a.output { (w.b, w.a) } else { (w.a, w.b) };
                let (pa, pb) = (pin_pos(&a)?, pin_pos(&b)?);
                let path = route(pa, pb, (index(a.part), index(b.part)), &obstacles);
                Some(path.into_iter().map(|(x, y)| to_screen(x, y)).collect())
            })
            .collect();
        for (i, (w, path)) in c.wires.iter().zip(&paths).enumerate() {
            let Some(path) = path else { continue };
            let on = value(&w.a);
            let selected = self.sel == Some(Sel::Wire(i));
            if on {
                p.line(path.clone(), Stroke::new(6.0 * z, alpha(WIRE_ON, 0.18)));
            }
            if selected {
                p.line(path.clone(), Stroke::new(5.0 * z, alpha(Color32::WHITE, 0.5)));
            }
            p.line(path.clone(), Stroke::new(2.0 * z.max(0.6), if on { WIRE_ON } else { WIRE_OFF }));
        }

        let hover = resp.hover_pos().or_else(|| resp.interact_pointer_pos()).filter(|h| rect.contains(*h));
        let hover_grid = hover.map(to_grid);
        let hovered_pin = hover_grid.and_then(|(hx, hy)| {
            geos.iter().flat_map(|g| &g.pins).map(|(r, (x, y))| (*r, (x - hx).hypot(y - hy))).filter(|(_, d)| *d < 0.45).min_by(|a, b| a.1.total_cmp(&b.1)).map(|(r, _)| r)
        });
        let hovered_part = hover_grid.and_then(|(hx, hy)| geos.iter().rev().find(|g| hx >= g.rect[0] && hx <= g.rect[2] && hy >= g.rect[1] && hy <= g.rect[3]).map(|g| g.id));
        let hovered_wire = hover.and_then(|h| {
            paths.iter().enumerate().find_map(|(i, path)| {
                let path = path.as_ref()?;
                path.windows(2).any(|s| dist_to_segment(h, s[0], s[1]) < 5.0).then_some(i)
            })
        });

        // Parts and pins.
        for (part, g) in c.parts.iter().zip(&geos) {
            let r = Rect::from_min_max(to_screen(g.rect[0], g.rect[1]), to_screen(g.rect[2], g.rect[3]));
            let selected = self.sel == Some(Sel::Part(part.id));
            draw_part(&p, part, &g.shape, r, z, &value, selected);
            for (pin, (x, y)) in &g.pins {
                let at = to_screen(*x, *y);
                let on = value(pin);
                let big = hovered_pin == Some(*pin) || self.tool == Some(Tool::Wire(*pin));
                p.circle_filled(at, if big { 5.0 } else { 3.0 } * z.max(0.6), if on { WIRE_ON } else { Color32::from_rgb(150, 156, 170) });
                if big {
                    p.circle_stroke(at, 7.0 * z.max(0.6), Stroke::new(1.5, Color32::WHITE));
                }
            }
        }

        // Ghost of the part being placed, and the wire being drawn.
        let snap = |kind: &PartKind, (hx, hy): (f32, f32)| {
            let s = shape(kind, &self.circuits);
            ((hx - s.w as f32 / 2.0).round() as i32, (hy - s.h as f32 / 2.0).round() as i32, s)
        };
        if let (Some(Tool::Place(kind)), Some(h)) = (&self.tool, hover_grid) {
            let (x, y, s) = snap(kind, h);
            let r = Rect::from_min_max(to_screen(x as f32, y as f32), to_screen((x + s.w) as f32, (y + s.h) as f32));
            p.rect(r, 4.0, alpha(AMBER, 0.08), Stroke::new(1.5, alpha(AMBER, 0.7)), StrokeKind::Inside);
            p.text(r.center(), Align2::CENTER_CENTER, kind.name(), FontId::proportional(12.0 * z), alpha(AMBER, 0.8));
        }
        if let (Some(Tool::Wire(start)), Some(h)) = (&self.tool, hover) {
            if let Some((x, y)) = pin_pos(start) {
                p.extend(egui::Shape::dashed_line(&[to_screen(x, y), h], Stroke::new(2.0, AMBER), 6.0, 4.0));
            }
        }
        if c.parts.is_empty() {
            p.text(rect.center(), Align2::CENTER_CENTER, "Leere Schaltung – wähl links ein Bauteil und klick hierher.", FontId::proportional(18.0), DIM);
        }

        // Input.
        let mut actions = Vec::new();
        if resp.drag_started_by(PointerButton::Primary) && self.tool.is_none() && hovered_pin.is_none() {
            if let (Some(id), Some((hx, hy))) = (hovered_part, hover_grid) {
                let part = c.part(id).unwrap();
                self.drag = Some((id, vec2(hx - part.x as f32, hy - part.y as f32)));
            }
        }
        if resp.dragged() {
            match (self.drag, hover_grid) {
                (Some((id, grab)), Some((hx, hy))) if resp.dragged_by(PointerButton::Primary) => {
                    actions.push(Action::Move(id, (hx - grab.x).round() as i32, (hy - grab.y).round() as i32));
                }
                _ => self.view.offset += resp.drag_delta(),
            }
        }
        if resp.drag_stopped() {
            self.drag = None;
        }
        if resp.clicked() {
            match (self.tool.clone(), hover_grid) {
                (Some(Tool::Place(kind)), Some(h)) => {
                    let (x, y, _) = snap(&kind, h);
                    actions.push(Action::Add(kind, x, y));
                    if !ui.input(|i| i.modifiers.shift) {
                        self.tool = None;
                    }
                }
                (Some(Tool::Wire(start)), _) => {
                    if let Some(end) = hovered_pin.filter(|e| *e != start) {
                        actions.push(Action::Connect(start, end));
                    }
                    self.tool = None;
                }
                _ => {
                    if let Some(pin) = hovered_pin {
                        self.tool = Some(Tool::Wire(pin));
                    } else if let Some(id) = hovered_part {
                        if c.part(id).is_some_and(|p| p.kind == PartKind::Switch) {
                            actions.push(Action::Toggle(id));
                        }
                        self.sel = Some(Sel::Part(id));
                    } else {
                        self.sel = hovered_wire.map(Sel::Wire);
                    }
                }
            }
        }
        if resp.secondary_clicked() || ui.input(|i| i.key_pressed(Key::Escape)) {
            self.tool = None;
            self.sel = None;
        }
        if !ui.ctx().egui_wants_keyboard_input() && ui.input(|i| i.key_pressed(Key::Delete) || i.key_pressed(Key::Backspace)) {
            if let Some(sel) = self.sel.take() {
                actions.push(Action::Delete(sel));
            }
        }
        if resp.hovered() {
            let scroll = ui.input(|i| i.smooth_scroll_delta.y);
            if let (true, Some(h)) = (scroll != 0.0, hover) {
                let new_zoom = (z * (scroll * 0.002).exp()).clamp(0.3, 3.0);
                let anchor = h - rect.min;
                self.view.offset = anchor - (anchor - off) * (new_zoom / z);
                self.view.zoom = new_zoom;
            }
        }
        self.apply(actions);
    }

    /// Zooms and pans so the whole circuit is in view.
    fn fit(&mut self, rect: Rect) {
        self.fitted = true;
        let c = &self.circuits[self.selected];
        if c.parts.is_empty() {
            self.view = View::default();
            return;
        }
        let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        for part in &c.parts {
            let s = shape(&part.kind, &self.circuits);
            x0 = x0.min(part.x as f32);
            y0 = y0.min(part.y as f32 - 1.5);
            x1 = x1.max((part.x + s.w) as f32);
            y1 = y1.max((part.y + s.h) as f32);
        }
        let size = vec2(x1 - x0 + 3.0, y1 - y0 + 3.0) * GRID;
        let zoom = (rect.width() / size.x).min(rect.height() / size.y).clamp(0.3, 1.5);
        let center = vec2(x0 + x1, y0 + y1) / 2.0 * GRID * zoom;
        self.view = View { zoom, offset: rect.size() / 2.0 - center };
    }

    fn apply(&mut self, actions: Vec<Action>) {
        if actions.is_empty() {
            return;
        }
        let c = &mut self.circuits[self.selected];
        let mut touched = false;
        for a in actions {
            match a {
                Action::Add(kind, x, y) => {
                    let label = match kind {
                        PartKind::Switch => format!("E{}", c.parts.iter().filter(|p| p.kind == PartKind::Switch).count() + 1),
                        PartKind::Lamp => format!("A{}", c.parts.iter().filter(|p| p.kind == PartKind::Lamp).count() + 1),
                        _ => String::new(),
                    };
                    let id = c.add(kind, x, y, &label);
                    self.sel = Some(Sel::Part(id));
                    touched = true;
                }
                Action::Connect(a, b) => touched |= c.connect(a, b),
                Action::Move(id, x, y) => {
                    if let Some(p) = c.parts.iter_mut().find(|p| p.id == id) {
                        if (p.x, p.y) != (x, y) {
                            (p.x, p.y) = (x, y);
                            // Moving a switch or lamp can change the pin order of the block.
                            touched |= matches!(p.kind, PartKind::Switch | PartKind::Lamp);
                        }
                    }
                }
                Action::Toggle(id) => {
                    if let Some(p) = c.parts.iter_mut().find(|p| p.id == id) {
                        p.on = !p.on;
                    }
                }
                Action::Delete(Sel::Part(id)) => {
                    c.remove_part(id);
                    touched = true;
                }
                Action::Delete(Sel::Wire(i)) => {
                    if i < c.wires.len() {
                        c.wires.remove(i);
                        touched = true;
                    }
                }
            }
        }
        if touched {
            self.touch();
        }
    }
}

fn dist_to_segment(p: Pos2, a: Pos2, b: Pos2) -> f32 {
    let ab = b - a;
    let t = if ab.length_sq() > 0.0 { ((p - a).dot(ab) / ab.length_sq()).clamp(0.0, 1.0) } else { 0.0 };
    (a + ab * t).distance(p)
}

fn draw_part(p: &Painter, part: &Part, s: &Shape, r: Rect, z: f32, value: &impl Fn(&PinRef) -> bool, selected: bool) {
    let stroke = if selected { Stroke::new(2.5, AMBER) } else { Stroke::new(1.5, Color32::from_rgb(110, 116, 130)) };
    let font = |size: f32| FontId::proportional(size * z);
    let out_on = value(&PinRef { part: part.id, output: true, index: 0 });
    let in_on = value(&PinRef { part: part.id, output: false, index: 0 });
    let label_above = |text: &str| {
        if !text.is_empty() {
            p.text(r.center_top() - vec2(0.0, 3.0 * z), Align2::CENTER_BOTTOM, text, font(13.0), Color32::from_rgb(220, 222, 230));
        }
    };
    let body = Color32::from_rgb(26, 30, 38);
    match &part.kind {
        PartKind::Switch => {
            let track = r.shrink2(vec2(4.0 * z, 9.0 * z));
            p.rect(track, 8.0 * z, if part.on { alpha(AMBER, 0.35) } else { Color32::from_rgb(40, 44, 52) }, stroke, StrokeKind::Inside);
            let knob = if part.on { track.right_center() - vec2(track.height() / 2.0, 0.0) } else { track.left_center() + vec2(track.height() / 2.0, 0.0) };
            if part.on {
                glow(p, knob, 5.0 * z, AMBER, 0.8);
            }
            p.circle_filled(knob, track.height() / 2.0 - 1.0, if part.on { AMBER } else { Color32::from_rgb(170, 172, 180) });
            label_above(&part.label);
        }
        PartKind::Lamp => {
            let c = r.center();
            let radius = r.width() * 0.32;
            if in_on {
                glow(p, c, radius, NEON, 1.0);
            }
            p.circle_filled(c, radius, if in_on { Color32::from_rgb(255, 170, 80) } else { Color32::from_rgb(48, 34, 28) });
            p.circle_stroke(c, radius, stroke);
            label_above(&part.label);
        }
        PartKind::Clock => {
            p.rect(r.shrink(2.0 * z), 4.0 * z, body, stroke, StrokeKind::Inside);
            let (x0, x1, yl, yh) = (r.left() + 8.0 * z, r.right() - 10.0 * z, r.center().y + 6.0 * z, r.center().y - 6.0 * z);
            let w = (x1 - x0) / 4.0;
            let wave: Vec<Pos2> = [(0.0, yl), (0.0, yh), (1.0, yh), (1.0, yl), (2.0, yl), (2.0, yh), (3.0, yh), (3.0, yl), (4.0, yl)].iter().map(|(k, y)| pos2(x0 + k * w, *y)).collect();
            p.line(wave, Stroke::new(1.5 * z, if out_on { AMBER } else { DIM }));
            label_above(&part.label);
        }
        PartKind::Gate(g, _) => {
            p.rect(r.shrink2(vec2(0.0, 2.0 * z)), 3.0 * z, body, stroke, StrokeKind::Inside);
            p.text(r.center() - vec2(0.0, 4.0 * z), Align2::CENTER_CENTER, g.symbol(), font(17.0), Color32::WHITE);
            p.text(r.center_bottom() - vec2(0.0, 6.0 * z), Align2::CENTER_BOTTOM, g.name(), font(9.0), DIM);
            if g.inverted() {
                let out_y = r.top() + (s.h / 2) as f32 * GRID * z;
                p.circle(pos2(r.right() - 4.5 * z, out_y), 4.0 * z, body, Stroke::new(1.5, Color32::WHITE));
            }
            label_above(&part.label);
        }
        PartKind::FlipFlop | PartKind::Sub(_) => {
            p.rect(r.shrink2(vec2(0.0, 2.0 * z)), 3.0 * z, body, stroke, StrokeKind::Inside);
            let title = match &part.kind {
                PartKind::Sub(name) => name.clone(),
                _ => "FF".into(),
            };
            let title_color = if matches!(part.kind, PartKind::Sub(_)) { AMBER } else { DIM };
            p.text(r.center_top() + vec2(0.0, 4.0 * z), Align2::CENTER_TOP, title, font(10.0), title_color);
            for (output, names) in [(false, &s.ins), (true, &s.outs)] {
                for (k, name) in names.iter().enumerate() {
                    let (px, py) = s.pin(&part.kind, output, k);
                    let at = r.min + vec2(px as f32, py as f32) * GRID * z;
                    let (align, dx) = if output { (Align2::RIGHT_CENTER, -5.0) } else { (Align2::LEFT_CENTER, 5.0) };
                    p.text(at + vec2(dx * z, 0.0), align, name, font(11.0), Color32::from_rgb(200, 204, 214));
                }
            }
            if part.kind == PartKind::FlipFlop {
                // Clock-edge triangle at C.
                let at = r.min + vec2(0.0, 3.0 * GRID * z);
                p.line(vec![at + vec2(0.0, -4.0 * z), at + vec2(5.0 * z, 0.0), at + vec2(0.0, 4.0 * z)], Stroke::new(1.2, DIM));
            }
            label_above(&part.label);
        }
    }
}

fn table(ui: &mut egui::Ui, t: &TruthTable) {
    egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
        egui::Grid::new("truth").striped(true).spacing(vec2(10.0, 2.0)).show(ui, |ui| {
            for name in &t.inputs {
                ui.label(RichText::new(name).strong());
            }
            ui.label("│");
            for name in &t.outputs {
                ui.label(RichText::new(name).strong().color(AMBER));
            }
            ui.end_row();
            for (ins, outs) in &t.rows {
                for v in ins {
                    ui.label(RichText::new(if *v { "1" } else { "0" }).monospace());
                }
                ui.label("│");
                for v in outs {
                    ui.label(RichText::new(if *v { "1" } else { "0" }).monospace().color(if *v { AMBER } else { DIM }));
                }
                ui.end_row();
            }
        });
    });
}
