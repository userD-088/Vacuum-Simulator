//! Common-cathode amplifier stage, simulated in the time domain.
use super::mna::{Circuit, Element, SolveError};
use super::tubes::Triode;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AmpParams {
    pub bplus: f64,
    pub ra: f64,
    pub rk: f64,
    pub bypass: bool,
    pub vin: f64,
    pub hz: f64,
}

impl Default for AmpParams {
    fn default() -> Self {
        AmpParams { bplus: 250.0, ra: 100e3, rk: 1.5e3, bypass: true, vin: 0.5, hz: 1000.0 }
    }
}

const RLOAD: f64 = 1e6;
const CK: f64 = 100e-6;
const COUT: f64 = 1e-6;
const SAMPLES: usize = 200;
const PERIODS: usize = 4;
const SHOWN: usize = 2;

pub struct AmpResult {
    /// Time in ms for the shown periods.
    pub t_ms: Vec<f64>,
    pub vin: Vec<f64>,
    pub vout: Vec<f64>,
    /// Plate-cathode voltage and plate current (mA) along the waveform.
    pub vpk: Vec<f64>,
    pub ia_ma: Vec<f64>,
    pub vp_dc: f64,
    pub vk_dc: f64,
    pub ia_dc_ma: f64,
    pub gain: f64,
    pub thd: f64,
}

pub fn simulate(tube: &Triode, p: &AmpParams) -> Result<AmpResult, SolveError> {
    let mut c = Circuit::default();
    let (bplus, plate, grid, cathode, out) = (c.node(), c.node(), c.node(), c.node(), c.node());
    c.add(Element::VSource { pos: bplus, neg: 0, volts: p.bplus });
    c.add(Element::VSine { pos: grid, neg: 0, offset: 0.0, amp: p.vin, hz: p.hz });
    c.add(Element::Resistor { a: bplus, b: plate, ohms: p.ra });
    c.add(Element::Resistor { a: cathode, b: 0, ohms: p.rk });
    if p.bypass {
        c.add(Element::Capacitor { a: cathode, b: 0, farads: CK });
    }
    c.add(Element::Capacitor { a: plate, b: out, farads: COUT });
    c.add(Element::Resistor { a: out, b: 0, ohms: RLOAD });
    c.add(Element::Triode { plate, grid, cathode, model: tube.clone() });

    let dt = 1.0 / (p.hz * SAMPLES as f64);
    let wave = c.transient(dt, PERIODS * SAMPLES + 1)?;
    let dc = &wave[0];
    let shown = &wave[(PERIODS - SHOWN) * SAMPLES..];
    let pick = |f: &dyn Fn(&Vec<f64>) -> f64| shown.iter().map(f).collect::<Vec<f64>>();
    let ia = |v: &Vec<f64>| tube.plate_current(v[plate] - v[cathode], v[grid] - v[cathode]) * 1e3;

    let vout = pick(&|v| v[out]);
    // Integer number of periods, so harmonic k sits in DFT bin k*SHOWN.
    let full = &vout[..SHOWN * SAMPLES];
    let h = |k: usize| harmonic(full, k * SHOWN);
    let h1 = h(1);
    let thd = (2..=10).map(|k| h(k).powi(2)).sum::<f64>().sqrt() / h1.max(1e-12);

    Ok(AmpResult {
        t_ms: (0..shown.len()).map(|i| i as f64 * dt * 1e3).collect(),
        vin: pick(&|v| v[grid]),
        vpk: pick(&|v| v[plate] - v[cathode]),
        ia_ma: pick(&ia),
        vout,
        vp_dc: dc[plate],
        vk_dc: dc[cathode],
        ia_dc_ma: ia(dc),
        gain: h1 / p.vin.max(1e-12),
        thd,
    })
}

/// Amplitude of DFT bin `k`.
fn harmonic(x: &[f64], k: usize) -> f64 {
    let n = x.len() as f64;
    let (mut re, mut im) = (0.0, 0.0);
    for (i, v) in x.iter().enumerate() {
        let ph = std::f64::consts::TAU * (k * i) as f64 / n;
        re += v * ph.cos();
        im += v * ph.sin();
    }
    2.0 * (re * re + im * im).sqrt() / n
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analog::tubes::catalog;

    fn expected_gain(p: &AmpParams, r: &AmpResult, t: &Triode) -> f64 {
        let (gm, ri) = t.small_signal(r.vp_dc - r.vk_dc, -r.vk_dc);
        let mu = gm * ri;
        let load = p.ra * RLOAD / (p.ra + RLOAD);
        let rk = if p.bypass { 0.0 } else { p.rk };
        mu * load / (load + ri + (mu + 1.0) * rk)
    }

    #[test]
    fn small_signal_gain_matches_theory() {
        let t = &catalog()[0];
        for bypass in [true, false] {
            let p = AmpParams { vin: 0.01, bypass, ..Default::default() };
            let r = simulate(t, &p).unwrap();
            let want = expected_gain(&p, &r, t);
            assert!((r.gain / want - 1.0).abs() < 0.05, "bypass {bypass}: {} vs {want}", r.gain);
            assert!(r.thd < 0.01, "clean at small signal: {}", r.thd);
        }
    }

    #[test]
    fn overdrive_distorts() {
        let p = AmpParams { vin: 5.0, ..Default::default() };
        let r = simulate(&catalog()[0], &p).unwrap();
        assert!(r.thd > 0.1, "{}", r.thd);
        assert!(r.gain < 50.0);
    }
}
