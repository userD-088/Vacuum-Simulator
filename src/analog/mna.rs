//! Modified nodal analysis with Newton-Raphson, the method SPICE uses.
use super::tubes::Tube;

/// Node index; 0 is ground.
pub type Node = usize;

#[derive(Clone, Debug)]
pub enum Element {
    Resistor { a: Node, b: Node, ohms: f64 },
    Capacitor { a: Node, b: Node, farads: f64 },
    VSource { pos: Node, neg: Node, volts: f64 },
    /// offset + amp * sin(2π·hz·t)
    VSine { pos: Node, neg: Node, offset: f64, amp: f64, hz: f64 },
    /// Any tube; `screen` is the screen grid of tetrodes and pentodes.
    Tube { plate: Node, grid: Node, screen: Option<Node>, cathode: Node, model: Tube },
}

#[derive(Debug, PartialEq)]
pub enum SolveError {
    InvalidValue,
    Singular,
    NoConvergence,
}

#[derive(Default)]
pub struct Circuit {
    pub nodes: usize,
    pub elements: Vec<Element>,
}

const GMIN: f64 = 1e-12;
const MAX_STEP: f64 = 50.0;
const TOL: f64 = 1e-9;

impl Circuit {
    pub fn node(&mut self) -> Node {
        self.nodes += 1;
        self.nodes
    }

    pub fn add(&mut self, e: Element) {
        self.elements.push(e);
    }

    /// DC operating point (capacitors open). Returns node voltages, index 0 is ground.
    pub fn operating_point(&self) -> Result<Vec<f64>, SolveError> {
        self.check()?;
        self.newton(vec![0.0; self.nodes + 1], 0.0, None)
    }

    /// Backward-Euler transient from the operating point: `steps` points spaced `dt` apart.
    pub fn transient(&self, dt: f64, steps: usize) -> Result<Vec<Vec<f64>>, SolveError> {
        if !(dt > 0.0) {
            return Err(SolveError::InvalidValue);
        }
        let mut out = vec![self.operating_point()?];
        for k in 1..steps {
            let prev = out.last().unwrap();
            let v = self.newton(prev.clone(), k as f64 * dt, Some((dt, prev)))?;
            out.push(v);
        }
        Ok(out)
    }

    fn check(&self) -> Result<(), SolveError> {
        let ok = |x: f64| x > 0.0 && x.is_finite();
        for e in &self.elements {
            let valid = match e {
                Element::Resistor { ohms, .. } => ok(*ohms),
                Element::Capacitor { farads, .. } => ok(*farads),
                Element::VSource { volts, .. } => volts.is_finite(),
                Element::VSine { offset, amp, hz, .. } => offset.is_finite() && amp.is_finite() && hz.is_finite(),
                Element::Tube { model, .. } => model.is_valid(),
            };
            if !valid {
                return Err(SolveError::InvalidValue);
            }
        }
        Ok(())
    }

    /// Newton iteration at time `t`; `caps` = (dt, previous voltages) turns capacitors on.
    fn newton(&self, mut v: Vec<f64>, t: f64, caps: Option<(f64, &[f64])>) -> Result<Vec<f64>, SolveError> {
        let n = self.nodes;
        let srcs = self
            .elements
            .iter()
            .filter(|e| matches!(e, Element::VSource { .. } | Element::VSine { .. }))
            .count();
        let size = n + srcs;

        for _ in 0..500 {
            let mut a = vec![vec![0.0; size]; size];
            let mut z = vec![0.0; size];
            let mut src = n;
            for i in 0..n {
                a[i][i] += GMIN;
            }
            for e in &self.elements {
                match e {
                    Element::Resistor { a: p, b: q, ohms } => vccs(&mut a, *p, *q, *p, *q, 1.0 / ohms),
                    Element::Capacitor { a: p, b: q, farads } => {
                        if let Some((dt, prev)) = caps {
                            let g = farads / dt;
                            vccs(&mut a, *p, *q, *p, *q, g);
                            inject(&mut z, *p, *q, g * (prev[*p] - prev[*q]));
                        }
                    }
                    Element::VSource { pos, neg, volts } => {
                        stamp_source(&mut a, &mut z, src, *pos, *neg, *volts);
                        src += 1;
                    }
                    Element::VSine { pos, neg, offset, amp, hz } => {
                        let volts = offset + amp * (std::f64::consts::TAU * hz * t).sin();
                        stamp_source(&mut a, &mut z, src, *pos, *neg, volts);
                        src += 1;
                    }
                    Element::Tube { plate, grid, screen, cathode, model } => {
                        stamp_tube(&mut a, &mut z, &v, [*plate, *grid, screen.unwrap_or(0)], screen.is_some(), *cathode, model);
                    }
                }
            }
            let x = solve(a, z).ok_or(SolveError::Singular)?;
            let step = (1..=n).map(|i| (x[i - 1] - v[i]).abs()).fold(0.0, f64::max);
            let scale = if step > MAX_STEP { MAX_STEP / step } else { 1.0 };
            for i in 1..=n {
                v[i] += scale * (x[i - 1] - v[i]);
            }
            if step < TOL {
                return Ok(v);
            }
        }
        Err(SolveError::NoConvergence)
    }
}

/// Linearised tube: plate and screen currents as functions of the terminal voltages.
fn stamp_tube(a: &mut [Vec<f64>], z: &mut [f64], v: &[f64], t: [Node; 3], has_screen: bool, k: Node, model: &Tube) {
    let vt = [v[t[0]] - v[k], v[t[1]] - v[k], if has_screen { v[t[2]] - v[k] } else { 0.0 }];
    let f = |x: [f64; 3]| {
        let (ia, is) = model.currents(x[0], x[1], x[2]);
        [ia, is]
    };
    let i0 = f(vt);
    let terms = if has_screen { 3 } else { 2 };
    let mut g = [[0.0; 3]; 2];
    for c in 0..terms {
        let h = 1e-6 * (1.0 + vt[c].abs());
        let (mut up, mut dn) = (vt, vt);
        up[c] += h;
        dn[c] -= h;
        let (hi, lo) = (f(up), f(dn));
        for out in 0..2 {
            g[out][c] = (hi[out] - lo[out]) / (2.0 * h);
        }
    }
    for (out, node) in [(0, t[0]), (1, t[2])] {
        if out == 1 && !has_screen {
            continue;
        }
        let mut constant = i0[out];
        for c in 0..terms {
            vccs(a, node, k, t[c], k, g[out][c]);
            constant -= g[out][c] * vt[c];
        }
        inject(z, k, node, constant);
    }
}

fn row(node: Node) -> Option<usize> {
    node.checked_sub(1)
}

/// Current g*(V(cp)-V(cn)) flowing from node `p` through the element to node `q`.
fn vccs(a: &mut [Vec<f64>], p: Node, q: Node, cp: Node, cn: Node, g: f64) {
    for (r, sr) in [(row(p), 1.0), (row(q), -1.0)] {
        for (c, sc) in [(row(cp), 1.0), (row(cn), -1.0)] {
            if let (Some(r), Some(c)) = (r, c) {
                a[r][c] += sr * sc * g;
            }
        }
    }
}

/// Constant current `i` pushed into node `p` and taken out of node `q`.
fn inject(z: &mut [f64], p: Node, q: Node, i: f64) {
    if let Some(r) = row(p) {
        z[r] += i;
    }
    if let Some(r) = row(q) {
        z[r] -= i;
    }
}

fn stamp_source(a: &mut [Vec<f64>], z: &mut [f64], k: usize, pos: Node, neg: Node, volts: f64) {
    for (node, s) in [(pos, 1.0), (neg, -1.0)] {
        if let Some(i) = row(node) {
            a[k][i] += s;
            a[i][k] += s;
        }
    }
    z[k] = volts;
}

/// Gaussian elimination with partial pivoting.
// shortcut: dense O(n^3), fine up to a few hundred nodes; switch to a sparse solver for big circuits
fn solve(mut a: Vec<Vec<f64>>, mut b: Vec<f64>) -> Option<Vec<f64>> {
    let n = b.len();
    for k in 0..n {
        let p = (k..n).max_by(|&i, &j| a[i][k].abs().total_cmp(&a[j][k].abs()))?;
        if a[p][k].abs() < 1e-18 {
            return None;
        }
        a.swap(k, p);
        b.swap(k, p);
        for i in k + 1..n {
            let f = a[i][k] / a[k][k];
            for j in k..n {
                a[i][j] -= f * a[k][j];
            }
            b[i] -= f * b[k];
        }
    }
    let mut x = vec![0.0; n];
    for k in (0..n).rev() {
        let s: f64 = (k + 1..n).map(|j| a[k][j] * x[j]).sum();
        x[k] = (b[k] - s) / a[k][k];
    }
    Some(x)
}

/// Classic common-cathode stage: 250 V supply, 100k plate, 1.5k cathode, 1M grid leak.
/// Returns the circuit and its (plate, cathode) nodes.
pub fn common_cathode(model: Tube) -> (Circuit, Node, Node) {
    let mut c = Circuit::default();
    let (bplus, plate, grid, cathode) = (c.node(), c.node(), c.node(), c.node());
    c.add(Element::VSource { pos: bplus, neg: 0, volts: 250.0 });
    c.add(Element::Resistor { a: bplus, b: plate, ohms: 100e3 });
    c.add(Element::Resistor { a: grid, b: 0, ohms: 1e6 });
    c.add(Element::Resistor { a: cathode, b: 0, ohms: 1.5e3 });
    c.add(Element::Tube { plate, grid, screen: None, cathode, model });
    (c, plate, cathode)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analog::tubes::catalog;

    #[test]
    fn voltage_divider() {
        let mut c = Circuit::default();
        let (top, mid) = (c.node(), c.node());
        c.add(Element::VSource { pos: top, neg: 0, volts: 10.0 });
        c.add(Element::Resistor { a: top, b: mid, ohms: 1e3 });
        c.add(Element::Resistor { a: mid, b: 0, ohms: 1e3 });
        let v = c.operating_point().unwrap();
        assert!((v[mid] - 5.0).abs() < 1e-6);
    }

    #[test]
    fn zero_resistor_rejected() {
        let mut c = Circuit::default();
        let a = c.node();
        c.add(Element::Resistor { a, b: 0, ohms: 0.0 });
        assert_eq!(c.operating_point(), Err(SolveError::InvalidValue));
    }

    #[test]
    fn rc_lowpass_at_corner_frequency() {
        // At f = 1/(2πRC) the output amplitude is 1/√2 of the input.
        let (r, cap) = (1e3, 1e-6);
        let hz = 1.0 / (std::f64::consts::TAU * r * cap);
        let mut c = Circuit::default();
        let (inp, out) = (c.node(), c.node());
        c.add(Element::VSine { pos: inp, neg: 0, offset: 0.0, amp: 1.0, hz });
        c.add(Element::Resistor { a: inp, b: out, ohms: r });
        c.add(Element::Capacitor { a: out, b: 0, farads: cap });
        let per = 1000;
        let wave = c.transient(1.0 / (hz * per as f64), 10 * per).unwrap();
        let peak = wave[8 * per..].iter().map(|v| v[out].abs()).fold(0.0, f64::max);
        assert!((peak - 0.7071).abs() < 0.01, "{peak}");
    }

    #[test]
    fn common_cathode_stage_bias() {
        let (c, plate, cathode) = common_cathode(catalog()[0].clone());
        let v = c.operating_point().unwrap();
        let (vp, vk) = (v[plate], v[cathode]);
        // Typical 12AX7 stage sits around 170 V plate and 1.2 V cathode.
        assert!((150.0..190.0).contains(&vp), "plate {vp}");
        assert!((0.9..1.6).contains(&vk), "cathode {vk}");
        // Same current through plate and cathode resistor (KCL).
        let (ia, ik) = ((250.0 - vp) / 100e3, vk / 1.5e3);
        assert!((ia - ik).abs() < 1e-9, "{ia} vs {ik}");
    }
}
