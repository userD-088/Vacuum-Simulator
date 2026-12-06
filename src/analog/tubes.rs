/// Triode after Norman Koren's model. Fields are public so users can define their own tubes.
#[derive(Clone, Debug, PartialEq)]
pub struct Triode {
    pub name: String,
    pub mu: f64,
    pub ex: f64,
    pub kg1: f64,
    pub kp: f64,
    pub kvb: f64,
}

impl Triode {
    fn new(name: &str, mu: f64, ex: f64, kg1: f64, kp: f64, kvb: f64) -> Self {
        Triode { name: name.into(), mu, ex, kg1, kp, kvb }
    }

    /// Plate current in ampere for plate-cathode and grid-cathode voltage.
    // shortcut: no grid current (Vgk > 0 draws nothing), add a grid diode when flip-flops need it
    pub fn plate_current(&self, vpk: f64, vgk: f64) -> f64 {
        let x = self.kp * (1.0 / self.mu + vgk / (self.kvb + vpk * vpk).sqrt());
        let softplus = if x > 30.0 { x } else { x.exp().ln_1p() };
        let e1 = vpk / self.kp * softplus;
        if e1 > 0.0 { 2.0 * e1.powf(self.ex) / self.kg1 } else { 0.0 }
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
}
