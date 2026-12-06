use serde::{Deserialize, Serialize};

/// Triode after Norman Koren's model. Fields are public so users can define their own tubes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Triode {
    pub name: String,
    pub mu: f64,
    pub ex: f64,
    pub kg1: f64,
    pub kp: f64,
    pub kvb: f64,
    /// Heater power per glass envelope in watts.
    pub heater_w: f64,
}

/// Stray capacitance and voltage swing of a typical 1950s logic node, for switching speed.
const LOGIC_NODE_F: f64 = 50e-12;
const LOGIC_SWING_V: f64 = 50.0;

impl Triode {
    fn new(name: &str, mu: f64, ex: f64, kg1: f64, kp: f64, kvb: f64) -> Self {
        Triode { name: name.into(), mu, ex, kg1, kp, kvb, heater_w: 1.9 }
    }

    /// Plate current in ampere for plate-cathode and grid-cathode voltage.
    // shortcut: no grid current (Vgk > 0 draws nothing), add a grid diode when flip-flops need it
    pub fn plate_current(&self, vpk: f64, vgk: f64) -> f64 {
        let x = self.kp * (1.0 / self.mu + vgk / (self.kvb + vpk * vpk).sqrt());
        let softplus = if x > 30.0 { x } else { x.exp().ln_1p() };
        let e1 = vpk / self.kp * softplus;
        if e1 > 0.0 { 2.0 * e1.powf(self.ex) / self.kg1 } else { 0.0 }
    }

    /// Transconductance (A/V) and plate resistance (Ω) at an operating point.
    pub fn small_signal(&self, vpk: f64, vgk: f64) -> (f64, f64) {
        let h = 1e-4;
        let gm = (self.plate_current(vpk, vgk + h) - self.plate_current(vpk, vgk - h)) / (2.0 * h);
        let gp = (self.plate_current(vpk + h, vgk) - self.plate_current(vpk - h, vgk)) / (2.0 * h);
        (gm, if gp > 0.0 { 1.0 / gp } else { f64::INFINITY })
    }

    /// Time to swing a logic node, from the fully-on current at 150 V.
    pub fn switch_time_s(&self) -> f64 {
        LOGIC_NODE_F * LOGIC_SWING_V / self.plate_current(150.0, 0.0).max(1e-9)
    }

    /// Fastest sensible logic clock: ten switching times per period.
    pub fn max_clock_khz(&self) -> f64 {
        1.0 / (10.0 * self.switch_time_s()) / 1e3
    }

    pub fn is_valid(&self) -> bool {
        [self.mu, self.ex, self.kg1, self.kp, self.kvb, self.heater_w].iter().all(|x| *x > 0.0 && x.is_finite())
    }
}

/// Built-in tubes, parameters from Koren's published fits.
pub fn catalog() -> Vec<Triode> {
    vec![
        Triode::new("12AX7", 100.0, 1.4, 1060.0, 600.0, 300.0),
        Triode::new("12AT7", 60.0, 1.35, 460.0, 300.0, 300.0),
        Triode::new("12AU7", 21.5, 1.3, 1180.0, 84.0, 300.0),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ecc83_matches_datasheet_point() {
        // Datasheet: 250 V plate, -2 V grid -> about 1.2 mA. Koren's fit lands near 1 mA.
        let ip = catalog()[0].plate_current(250.0, -2.0);
        assert!((0.8e-3..1.5e-3).contains(&ip), "{ip}");
    }

    #[test]
    fn cut_off_and_reverse_give_no_current() {
        let t = &catalog()[0];
        assert!(t.plate_current(250.0, -10.0) < 1e-6);
        assert_eq!(t.plate_current(-50.0, 0.0), 0.0);
    }

    #[test]
    fn small_signal_matches_mu() {
        // gm * ri is the amplification factor, close to mu in the active region.
        let t = &catalog()[0];
        let (gm, ri) = t.small_signal(250.0, -1.5);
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
}
