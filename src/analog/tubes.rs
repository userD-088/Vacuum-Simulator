use serde::{Deserialize, Serialize};
use std::f64::consts::{FRAC_PI_2, PI};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Kind {
    Diode,
    #[default]
    Triode,
    Tetrode,
    Pentode,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Kind::Diode => "Diode",
            Kind::Triode => "Triode",
            Kind::Tetrode => "Tetrode",
            Kind::Pentode => "Pentode",
        }
    }

    pub fn has_screen(self) -> bool {
        matches!(self, Kind::Tetrode | Kind::Pentode)
    }
}

/// Electrical model after Norman Koren (triode and pentode equations),
/// plus cathode emission limit, tetrode kink and the figures a computer builder needs.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Tube {
    pub name: String,
    pub kind: Kind,
    pub mu: f64,
    pub ex: f64,
    pub kg1: f64,
    pub kp: f64,
    pub kvb: f64,
    /// Screen-grid current factor (tetrode, pentode).
    pub kg2: f64,
    /// Depth of the tetrode dip caused by secondary emission, 0 = none.
    pub kink: f64,
    /// Cathode emission limit per system in A, 0 = unlimited.
    pub i_sat: f64,
    /// Heater power per glass envelope in W.
    pub heater_w: f64,
    /// Electrode systems per envelope (2 = double triode).
    pub systems: u32,
    /// Maximum plate dissipation per system in W.
    pub pa_max: f64,
    /// Input, output and grid-plate capacitance in pF.
    pub c_in: f64,
    pub c_out: f64,
    pub c_ga: f64,
    /// Average life in hours.
    pub life_h: f64,
}

impl Default for Tube {
    fn default() -> Self {
        catalog().remove(0)
    }
}

/// Wiring capacitance of a logic node and its voltage swing, for switching speed.
const WIRING_PF: f64 = 20.0;
const LOGIC_SWING_V: f64 = 50.0;

fn softplus(x: f64) -> f64 {
    if x > 30.0 { x } else { x.exp().ln_1p() }
}

impl Tube {
    /// Plate and screen current in A for plate, grid and screen voltage against the cathode.
    pub fn currents(&self, va: f64, vg: f64, vs: f64) -> (f64, f64) {
        let (ia, is) = match self.kind {
            Kind::Diode => (if va > 0.0 { 2.0 * va.powf(self.ex) / self.kg1 } else { 0.0 }, 0.0),
            Kind::Triode => {
                let e1 = va / self.kp * softplus(self.kp * (1.0 / self.mu + vg / (self.kvb + va * va).sqrt()));
                (if e1 > 0.0 { 2.0 * e1.powf(self.ex) / self.kg1 } else { 0.0 }, 0.0)
            }
            Kind::Tetrode | Kind::Pentode => {
                let vs = vs.max(1e-3);
                let e1 = vs / self.kp * softplus(self.kp * (1.0 / self.mu + vg / vs));
                let full = PI * e1.powf(self.ex) / self.kg1;
                let mut ia = if va > 0.0 { full * (va / self.kvb).atan() / FRAC_PI_2 } else { 0.0 };
                if self.kink > 0.0 && va > 0.0 && va < vs {
                    ia *= 1.0 - self.kink * (PI * va / vs).sin().powi(2);
                }
                // Electrons the plate does not take land on the screen.
                (ia, e1.powf(self.ex) / self.kg2 + (full - ia))
            }
        };
        let total = ia + is;
        if self.i_sat > 0.0 && total > 0.0 {
            let f = 1.0 / (1.0 + (total / self.i_sat).powi(4)).powf(0.25);
            (ia * f, is * f)
        } else {
            (ia, is)
        }
    }

    /// Plate current; `vs` is the screen voltage (ignored for diodes and triodes).
    pub fn plate_current(&self, va: f64, vg: f64, vs: f64) -> f64 {
        self.currents(va, vg, vs).0
    }

    /// Transconductance (A/V) and plate resistance (Ω) at an operating point.
    pub fn small_signal(&self, va: f64, vg: f64, vs: f64) -> (f64, f64) {
        let h = 1e-4;
        let gm = (self.plate_current(va, vg + h, vs) - self.plate_current(va, vg - h, vs)) / (2.0 * h);
        let gp = (self.plate_current(va + h, vg, vs) - self.plate_current(va - h, vg, vs)) / (2.0 * h);
        (gm, if gp > 1e-12 { 1.0 / gp } else { f64::INFINITY })
    }

    /// Time to swing a logic node: wiring plus tube capacitance, charged by the fully-on current.
    pub fn switch_time_s(&self) -> f64 {
        let c = (WIRING_PF + self.c_in + self.c_out + 2.0 * self.c_ga) * 1e-12;
        c * LOGIC_SWING_V / self.plate_current(150.0, 0.0, 150.0).max(1e-9)
    }

    /// Fastest sensible logic clock: ten switching times per period.
    pub fn max_clock_khz(&self) -> f64 {
        if self.kind == Kind::Diode { 0.0 } else { 1.0 / (10.0 * self.switch_time_s()) / 1e3 }
    }

    pub fn is_valid(&self) -> bool {
        let pos = |x: f64| x > 0.0 && x.is_finite();
        [self.mu, self.ex, self.kg1, self.kp, self.kvb, self.pa_max, self.life_h].into_iter().all(pos)
            && (!self.kind.has_screen() || pos(self.kg2))
            && (0.0..1.0).contains(&self.kink)
            && self.i_sat >= 0.0
            && self.heater_w >= 0.0
            && [self.c_in, self.c_out, self.c_ga].iter().all(|c| *c >= 0.0 && c.is_finite())
            && (1..=4).contains(&self.systems)
    }
}

/// Built-in tubes measured by Koren, with datasheet figures.
pub fn catalog() -> Vec<Tube> {
    let t = |name: &str, mu, ex, kg1, kp, c: [f64; 3], pa_max, i_sat| Tube {
        name: name.into(),
        kind: Kind::Triode,
        mu,
        ex,
        kg1,
        kp,
        kvb: 300.0,
        kg2: 0.0,
        kink: 0.0,
        i_sat,
        heater_w: 1.89,
        systems: 2,
        pa_max,
        c_in: c[0],
        c_out: c[1],
        c_ga: c[2],
        life_h: 10_000.0,
    };
    vec![
        t("12AX7", 100.0, 1.4, 1060.0, 600.0, [1.6, 0.46, 1.7], 1.0, 0.05),
        t("12AT7", 60.0, 1.35, 460.0, 300.0, [2.2, 0.5, 1.5], 2.5, 0.1),
        t("12AU7", 21.5, 1.3, 1180.0, 84.0, [1.6, 0.5, 1.5], 2.75, 0.12),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    pub fn test_pentode() -> Tube {
        Tube { name: "P".into(), kind: Kind::Pentode, mu: 35.0, ex: 1.35, kg1: 2000.0, kp: 150.0, kvb: 20.0, kg2: 8000.0, systems: 1, ..Tube::default() }
    }

    #[test]
    fn ecc83_matches_datasheet_point() {
        // Datasheet: 250 V plate, -2 V grid -> about 1.2 mA. Koren's fit lands near 1 mA.
        let ip = catalog()[0].plate_current(250.0, -2.0, 0.0);
        assert!((0.8e-3..1.5e-3).contains(&ip), "{ip}");
    }

    #[test]
    fn cut_off_and_reverse_give_no_current() {
        let t = &catalog()[0];
        assert!(t.plate_current(250.0, -10.0, 0.0) < 1e-6);
        assert_eq!(t.plate_current(-50.0, 0.0, 0.0), 0.0);
    }

    #[test]
    fn small_signal_matches_mu() {
        // gm * ri is the amplification factor, close to mu in the active region.
        let t = &catalog()[0];
        let (gm, ri) = t.small_signal(250.0, -1.5, 0.0);
        assert!((gm * ri / t.mu - 1.0).abs() < 0.25, "{}", gm * ri);
        // Datasheet 12AX7: gm about 1.6 mA/V, ri about 62 kΩ.
        assert!((1.0e-3..2.5e-3).contains(&gm), "{gm}");
    }

    #[test]
    fn switching_tubes_are_faster() {
        let c = catalog();
        // 12AU7 (a classic computer tube) must beat the high-mu 12AX7.
        assert!(c[2].max_clock_khz() > 3.0 * c[0].max_clock_khz());
    }

    #[test]
    fn pentode_conserves_cathode_current_and_ignores_plate_voltage() {
        let p = test_pentode();
        let total = |va| {
            let (a, s) = p.currents(va, -2.0, 150.0);
            a + s
        };
        assert!((total(20.0) / total(300.0) - 1.0).abs() < 1e-9);
        // Above the knee the plate current barely depends on the plate voltage.
        let (a1, a2) = (p.plate_current(150.0, -2.0, 150.0), p.plate_current(300.0, -2.0, 150.0));
        assert!(a2 / a1 < 1.1, "{a1} {a2}");
    }

    #[test]
    fn tetrode_has_a_kink_and_saturation_caps_current() {
        let t = Tube { kind: Kind::Tetrode, kink: 0.5, ..test_pentode() };
        let ia = |va| t.plate_current(va, 0.0, 200.0);
        assert!(ia(100.0) < ia(40.0), "dynatron region: current falls while voltage rises");
        let capped = Tube { i_sat: 1e-3, ..catalog()[2].clone() };
        assert!(capped.plate_current(300.0, 0.0, 0.0) < 1.01e-3);
    }
}
