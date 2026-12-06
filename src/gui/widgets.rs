//! Drawing helpers: glow, lamps, switches, nixie digits and the animated tube.
use eframe::egui::{self, pos2, vec2, Align2, Color32, CornerRadius, FontId, Painter, Pos2, Rect, Response, Sense, Stroke, StrokeKind, Ui};

pub const AMBER: Color32 = Color32::from_rgb(255, 176, 64);
pub const PHOSPHOR: Color32 = Color32::from_rgb(90, 255, 140);
pub const NEON: Color32 = Color32::from_rgb(255, 110, 40);
pub const BG: Color32 = Color32::from_rgb(12, 14, 19);
pub const PANEL: Color32 = Color32::from_rgb(22, 26, 34);
pub const METAL: Color32 = Color32::from_rgb(34, 38, 46);
pub const DIM: Color32 = Color32::from_rgb(140, 146, 160);
pub const RED: Color32 = Color32::from_rgb(255, 70, 60);

pub fn alpha(c: Color32, a: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), (a.clamp(0.0, 1.0) * 255.0) as u8)
}

pub fn lerp(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t) as u8;
    Color32::from_rgb(m(a.r(), b.r()), m(a.g(), b.g()), m(a.b(), b.b()))
}

/// Soft halo: a few transparent circles around a point.
pub fn glow(p: &Painter, c: Pos2, r: f32, color: Color32, strength: f32) {
    if strength <= 0.01 {
        return;
    }
    for i in (1..=4).rev() {
        p.circle_filled(c, r * (1.0 + 0.7 * i as f32), alpha(color, 0.10 * strength / i as f32));
    }
}

/// A panel lamp; `level` 0..1 is its brightness.
pub fn lamp(ui: &mut Ui, level: f32, color: Color32) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::hover());
    let p = ui.painter();
    let c = rect.center();
    p.circle_filled(c, 8.0, Color32::from_rgb(8, 8, 10));
    glow(p, c, 5.0, color, level);
    p.circle_filled(c, 5.5, lerp(lerp(Color32::from_rgb(40, 30, 26), color, 0.15), color, level));
    if level > 0.3 {
        p.circle_filled(c + vec2(-1.5, -1.5), 1.8, alpha(Color32::WHITE, 0.6 * level));
    }
    p.circle_stroke(c, 8.0, Stroke::new(1.0, Color32::from_rgb(70, 74, 84)));
    resp
}

/// Toggle lever; returns true when flipped.
pub fn toggle_switch(ui: &mut Ui, on: &mut bool) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(18.0, 30.0), Sense::click());
    let p = ui.painter();
    let c = rect.center();
    p.rect_filled(Rect::from_center_size(c, vec2(14.0, 14.0)), 3.0, Color32::from_rgb(60, 64, 72));
    p.circle_filled(c, 4.0, Color32::from_rgb(20, 20, 24));
    let tip = c + vec2(0.0, if *on { -12.0 } else { 12.0 });
    p.line_segment([c, tip], Stroke::new(4.0, Color32::from_rgb(210, 212, 220)));
    p.circle_filled(tip, 3.5, if resp.hovered() { AMBER } else { Color32::from_rgb(235, 236, 240) });
    if resp.clicked() {
        *on = !*on;
    }
    resp.clicked()
}

/// Nixie-tube style digits.
pub fn nixie(ui: &mut Ui, text: &str, digits: usize) {
    let text = format!("{text:>digits$}");
    let w = 19.0;
    let (rect, _) = ui.allocate_exact_size(vec2(w * text.chars().count() as f32 + 4.0, 32.0), Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, 4.0, Color32::from_rgb(10, 8, 8));
    for (i, ch) in text.chars().enumerate() {
        let cell = Rect::from_min_size(rect.min + vec2(2.0 + i as f32 * w, 2.0), vec2(w - 2.0, 28.0));
        p.rect_filled(cell, 3.0, Color32::from_rgb(30, 22, 20));
        let c = cell.center();
        p.text(c, Align2::CENTER_CENTER, "8", FontId::monospace(22.0), Color32::from_rgb(52, 36, 30));
        if ch != ' ' {
            glow(p, c, 8.0, NEON, 0.9);
            for d in [vec2(-0.7, 0.0), vec2(0.7, 0.0), vec2(0.0, 0.7)] {
                p.text(c + d, Align2::CENTER_CENTER, ch, FontId::monospace(22.0), alpha(NEON, 0.45));
            }
            p.text(c, Align2::CENTER_CENTER, ch, FontId::monospace(22.0), Color32::from_rgb(255, 190, 120));
        }
    }
}

/// Framed panel section with an amber title.
pub fn section<R>(ui: &mut Ui, title: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    egui::Frame::new()
        .fill(PANEL)
        .stroke(Stroke::new(1.0, Color32::from_rgb(48, 54, 66)))
        .corner_radius(8)
        .inner_margin(10)
        .show(ui, |ui| {
            // Frames inherit the parent's layout; sections always stack vertically.
            ui.vertical(|ui| {
                ui.label(egui::RichText::new(title).color(AMBER).strong().size(16.0));
                ui.add_space(4.0);
                add(ui)
            })
            .inner
        })
        .inner
}

/// Big number with a caption, for stat cards.
pub fn stat_card(ui: &mut Ui, value: &str, caption: &str, color: Color32) {
    egui::Frame::new().fill(METAL).corner_radius(8).inner_margin(egui::Margin::symmetric(14, 8)).show(ui, |ui| {
        ui.vertical(|ui| {
            ui.label(egui::RichText::new(value).size(26.0).strong().color(color));
            ui.label(egui::RichText::new(caption).color(DIM));
        });
    });
}

/// German number format: 1.234.567
pub fn fmt_int(n: f64) -> String {
    let s = format!("{:.0}", n.abs());
    let mut out = String::new();
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push('.');
        }
        out.push(ch);
    }
    if n < -0.5 { format!("-{out}") } else { out }
}

/// German decimal comma with `d` decimals.
pub fn fmt_f(x: f64, d: usize) -> String {
    let s = format!("{x:.d$}").replace('.', ",");
    // "-0,00" reads oddly; show it as zero.
    if s.trim_start_matches('-').chars().all(|c| c == '0' || c == ',') { s.trim_start_matches('-').to_string() } else { s }
}

/// What the animated tube looks like.
#[derive(Clone, Copy)]
pub struct TubeLook {
    pub grids: usize,
    pub systems: u32,
    pub beam: bool,
    pub metal: bool,
    pub pins: usize,
}

impl Default for TubeLook {
    fn default() -> Self {
        TubeLook { grids: 1, systems: 1, beam: false, metal: false, pins: 7 }
    }
}

const GRID_COLORS: [Color32; 3] = [Color32::from_rgb(170, 150, 110), Color32::from_rgb(120, 170, 130), Color32::from_rgb(130, 150, 190)];

pub fn grid_color(i: usize) -> Color32 {
    GRID_COLORS[i.min(2)]
}

/// Animated tube: glowing heater, grids, plates and electrons. `current` 0..1.
pub fn draw_tube(p: &Painter, rect: Rect, time: f64, current: f32, look: TubeLook) {
    let w = rect.width();
    let base_h = rect.height() * 0.13;
    let glass = Rect::from_min_max(pos2(rect.left() + w * 0.15, rect.top()), pos2(rect.right() - w * 0.15, rect.bottom() - base_h));
    let r = (glass.width() / 2.0).min(120.0) as u8;
    let round = CornerRadius { nw: r, ne: r, sw: 6, se: 6 };
    let flicker = 0.93 + 0.07 * (time * 7.3).sin() as f32 * (time * 3.1).cos() as f32;

    // Warm light behind the glass.
    let center = glass.center();
    glow(p, center, glass.width() * 0.3, NEON, 0.55 * flicker);
    p.rect_filled(glass, round, Color32::from_rgba_unmultiplied(170, 190, 225, 14));

    // Getter flash at the top.
    let getter = Rect::from_min_max(glass.min, pos2(glass.right(), glass.top() + glass.height() * 0.14));
    p.rect_filled(getter, CornerRadius { nw: r, ne: r, sw: 0, se: 0 }, Color32::from_rgba_unmultiplied(70, 70, 82, 200));

    let top = glass.top() + glass.height() * 0.24;
    let bottom = glass.bottom() - glass.height() * 0.12;

    // Mica spacers.
    for y in [top - 6.0, bottom + 6.0] {
        p.line_segment([pos2(glass.left() + 8.0, y), pos2(glass.right() - 8.0, y)], Stroke::new(3.0, Color32::from_rgba_unmultiplied(200, 200, 190, 90)));
    }

    let n_sys = look.systems.clamp(1, 2) as usize;
    let half = glass.width() / 2.0 / n_sys as f32;
    for s in 0..n_sys {
        let cx = glass.left() + half * (2 * s + 1) as f32;
        electrodes(p, cx, half, top, bottom, time, current, flicker, &look);
    }

    if look.metal {
        p.rect_filled(glass, round, Color32::from_rgba_unmultiplied(92, 96, 108, 175));
        let mut y = glass.top() + 18.0;
        while y < glass.bottom() - 6.0 {
            p.line_segment([pos2(glass.left() + 3.0, y), pos2(glass.right() - 3.0, y)], Stroke::new(1.0, Color32::from_rgba_unmultiplied(150, 154, 166, 60)));
            y += 9.0;
        }
    }
    // Glass outline and reflection.
    p.rect_stroke(glass, round, Stroke::new(1.5, Color32::from_rgba_unmultiplied(210, 225, 255, 110)), StrokeKind::Inside);
    p.line_segment(
        [pos2(glass.left() + 7.0, glass.top() + glass.height() * 0.25), pos2(glass.left() + 7.0, glass.bottom() - 14.0)],
        Stroke::new(2.5, Color32::from_rgba_unmultiplied(255, 255, 255, 40)),
    );

    // Bakelite base with pins.
    let base = Rect::from_min_max(pos2(glass.left() - 4.0, glass.bottom()), pos2(glass.right() + 4.0, rect.bottom() - 8.0));
    p.rect_filled(base, 4.0, Color32::from_rgb(28, 24, 22));
    p.rect_stroke(base, 4.0, Stroke::new(1.0, Color32::from_rgb(60, 52, 46)), StrokeKind::Inside);
    let pins = look.pins.max(2);
    for i in 0..pins {
        let x = base.left() + 8.0 + i as f32 * (base.width() - 16.0) / (pins - 1) as f32;
        p.line_segment([pos2(x, base.bottom()), pos2(x, rect.bottom())], Stroke::new(2.0, Color32::from_rgb(170, 170, 176)));
    }
}

/// One electrode system centred at `cx`, `half` wide on each side.
#[allow(clippy::too_many_arguments)]
fn electrodes(p: &Painter, cx: f32, half: f32, top: f32, bottom: f32, time: f64, current: f32, flicker: f32, look: &TubeLook) {
    let plate_gap = half * 0.6;

    // Electrons fly from the cathode to both plates.
    let n = (current.clamp(0.0, 1.0) * 70.0 / look.systems.max(1) as f32) as usize;
    for i in 0..n {
        let phase = ((time * 0.9 + i as f64 * 0.618_034) % 1.0) as f32;
        let y = top + ((i as f32 * 0.381_966 + 0.13) % 1.0) * (bottom - top);
        let dir = if i % 2 == 0 { 1.0 } else { -1.0 };
        let x = cx + dir * (6.0 + phase * (plate_gap - 10.0));
        p.circle_filled(pos2(x, y), 1.6, Color32::from_rgba_unmultiplied(130, 150, 255, (220.0 * (1.0 - 0.6 * phase)) as u8));
    }

    // Plates, with blue fluorescence where the electrons land.
    for dir in [-1.0f32, 1.0] {
        let x0 = cx + dir * plate_gap;
        let plate = Rect::from_two_pos(pos2(x0, top), pos2(x0 + dir * half * 0.16, bottom));
        p.rect_filled(plate, 2.0, Color32::from_rgb(78, 80, 90));
        p.rect_stroke(plate, 2.0, Stroke::new(1.0, Color32::from_rgb(120, 122, 132)), StrokeKind::Inside);
        let inner = Rect::from_two_pos(pos2(x0, top), pos2(x0 - dir * 4.0, bottom));
        p.rect_filled(inner, 0.0, Color32::from_rgba_unmultiplied(90, 110, 255, (90.0 * current.clamp(0.0, 1.0)) as u8));
    }

    // Grid windings, innermost first; beam plates replace the third grid.
    for g in 0..look.grids {
        let gx = plate_gap * (0.25 + 0.6 * (g + 1) as f32 / (look.grids + 1) as f32);
        let color = grid_color(g);
        if g == 2 && look.beam {
            for dir in [-1.0f32, 1.0] {
                for (y0, y1) in [(top - 2.0, top + 14.0), (bottom - 14.0, bottom + 2.0)] {
                    p.line_segment([pos2(cx + dir * gx, y0), pos2(cx + dir * (gx - 6.0), y1)], Stroke::new(2.5, color));
                }
            }
            continue;
        }
        for dir in [-1.0f32, 1.0] {
            p.line_segment([pos2(cx + dir * gx, top - 4.0), pos2(cx + dir * gx, bottom + 4.0)], Stroke::new(1.5, color));
        }
        let mut y = top;
        while y < bottom {
            p.line_segment([pos2(cx - gx, y), pos2(cx + gx, y + 1.5)], Stroke::new(0.8, alpha(color, 0.6)));
            y += 5.0 + 2.5 * g as f32;
        }
    }

    // Cathode with glowing heater.
    let cathode = Rect::from_center_size(pos2(cx, (top + bottom) / 2.0), vec2(6.0, bottom - top));
    let mut y = cathode.top() + 6.0;
    while y < cathode.bottom() {
        glow(p, pos2(cx, y), 3.5, NEON, 0.35 * flicker);
        y += 14.0;
    }
    p.rect_filled(cathode, 2.0, lerp(Color32::from_rgb(120, 70, 50), Color32::from_rgb(255, 150, 70), flicker));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn german_numbers() {
        assert_eq!(fmt_int(1234567.0), "1.234.567");
        assert_eq!(fmt_int(999.0), "999");
        assert_eq!(fmt_int(-4096.0), "-4.096");
        assert_eq!(fmt_f(3.14159, 2), "3,14");
        assert_eq!(fmt_f(-0.0001, 2), "0,00");
        assert_eq!(fmt_f(-1.5, 1), "-1,5");
    }
}
