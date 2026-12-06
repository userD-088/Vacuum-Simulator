mod amp_lab;
mod circuit_editor;
mod computer;
mod isa_designer;
mod valve_designer;
mod widgets;

use eframe::egui::{self, Color32, FontId, RichText, Stroke, TextStyle};
use serde::{Deserialize, Serialize};
use vacsim::analog::tubes::{catalog, Kind, Tube};
use vacsim::analog::valve::{presets, ValveDesign};
use widgets::*;

/// Variant names are stored in save files: `Tubes` is the tube designer, `Designer` the instruction-set designer.
#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
enum Tab {
    Tubes,
    Amp,
    Circuits,
    Designer,
    Computer,
}

#[derive(Serialize, Deserialize)]
#[serde(default)]
pub struct App {
    tab: Tab,
    valves: Vec<ValveDesign>,
    valve_designer: valve_designer::ValveDesigner,
    circuits: circuit_editor::CircuitEditor,
    amp_lab: amp_lab::AmpLab,
    isa_designer: isa_designer::IsaDesigner,
    computer: computer::ComputerPanel,
}

impl Default for App {
    fn default() -> Self {
        App {
            tab: Tab::Tubes,
            valves: Vec::new(),
            valve_designer: Default::default(),
            circuits: Default::default(),
            amp_lab: Default::default(),
            isa_designer: Default::default(),
            computer: Default::default(),
        }
    }
}

/// Every buildable tube: measured models, templates and the user's own designs.
fn all_tubes(valves: &[ValveDesign]) -> Vec<Tube> {
    let built = presets().into_iter().chain(valves.iter().cloned()).map(|d| d.report()).filter(|r| r.errors.is_empty()).map(|r| r.tube);
    catalog().into_iter().chain(built).collect()
}

fn find_tube(tubes: &[Tube], name: &str) -> Tube {
    tubes.iter().find(|t| t.name == name).cloned().unwrap_or_else(|| catalog()[0].clone())
}

/// Combo box over amplifying tubes (diodes cannot switch or amplify); true when the choice changed.
fn tube_combo(ui: &mut egui::Ui, id: &str, tubes: &[Tube], name: &mut String) -> bool {
    let before = name.clone();
    egui::ComboBox::from_id_salt(id).selected_text(name.as_str()).width(220.0).show_ui(ui, |ui| {
        for t in tubes.iter().filter(|t| t.kind != Kind::Diode) {
            ui.selectable_value(name, t.name.clone(), t.name.as_str());
        }
    });
    *name != before
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        setup_style(&cc.egui_ctx);
        let mut app: App = cc.storage.and_then(|s| eframe::get_value(s, eframe::APP_KEY)).unwrap_or_default();
        // Saved data is user-editable on disk: clamp designs into buildable ranges.
        app.valves.iter_mut().for_each(ValveDesign::sanitize);
        app.circuits.sanitize();
        app.isa_designer.sanitize();
        app.computer.sanitize();
        app
    }
}

fn setup_style(ctx: &egui::Context) {
    ctx.set_theme(egui::Theme::Dark);
    ctx.style_mut_of(egui::Theme::Dark, |style| {
        let v = &mut style.visuals;
        v.panel_fill = BG;
        v.window_fill = PANEL;
        v.extreme_bg_color = Color32::from_rgb(8, 9, 12);
        v.faint_bg_color = Color32::from_rgb(26, 30, 38);
        v.selection.bg_fill = Color32::from_rgb(130, 82, 20);
        v.selection.stroke = Stroke::new(1.0, AMBER);
        v.widgets.inactive.weak_bg_fill = METAL;
        v.widgets.inactive.bg_fill = METAL;
        v.widgets.hovered.weak_bg_fill = Color32::from_rgb(58, 52, 40);
        v.widgets.hovered.bg_stroke = Stroke::new(1.0, AMBER);
        v.widgets.active.weak_bg_fill = Color32::from_rgb(110, 72, 24);
        v.slider_trailing_fill = true;
        style.spacing.item_spacing = egui::vec2(8.0, 6.0);
        style.spacing.button_padding = egui::vec2(10.0, 4.0);
        style.spacing.slider_width = 170.0;
        for (ts, size) in [(TextStyle::Body, 15.0), (TextStyle::Button, 15.0), (TextStyle::Heading, 22.0), (TextStyle::Monospace, 14.0), (TextStyle::Small, 12.0)] {
            let family = if ts == TextStyle::Monospace { egui::FontFamily::Monospace } else { egui::FontFamily::Proportional };
            style.text_styles.insert(ts, FontId::new(size, family));
        }
    });
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        egui::Panel::top("header")
            .frame(egui::Frame::new().fill(Color32::from_rgb(18, 20, 27)).inner_margin(egui::Margin::symmetric(14, 8)))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let (rect, _) = ui.allocate_exact_size(egui::vec2(26.0, 34.0), egui::Sense::hover());
                    draw_tube(ui.painter(), rect, ui.input(|i| i.time), 0.5, TubeLook::default());
                    ui.label(RichText::new("VAKUUM-SIMULATOR").size(24.0).strong().color(AMBER));
                    ui.add_space(24.0);
                    for (tab, label) in [
                        (Tab::Tubes, "🔬 Röhren-Designer"),
                        (Tab::Amp, "📈 Verstärker"),
                        (Tab::Circuits, "🔀 Schaltungen"),
                        (Tab::Designer, "📜 Befehlssatz"),
                        (Tab::Computer, "💡 Röhrencomputer"),
                    ] {
                        let text = RichText::new(label).size(17.0);
                        if ui.selectable_label(self.tab == tab, text).clicked() {
                            self.tab = tab;
                        }
                    }
                });
            });

        let tubes = all_tubes(&self.valves);
        egui::CentralPanel::default().frame(egui::Frame::new().fill(BG).inner_margin(12)).show(ui, |ui| match self.tab {
            Tab::Tubes => self.valve_designer.ui(ui, &mut self.valves),
            Tab::Amp => self.amp_lab.ui(ui, &tubes),
            Tab::Circuits => self.circuits.ui(ui, &tubes),
            Tab::Designer => {
                if let Some(isa) = self.isa_designer.ui(ui, &tubes) {
                    self.computer.build(isa);
                    self.tab = Tab::Computer;
                }
            }
            Tab::Computer => self.computer.ui(ui, &tubes),
        });
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        eframe::set_value(storage, eframe::APP_KEY, self);
    }
}
