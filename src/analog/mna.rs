//! Modified nodal analysis with Newton-Raphson, the method SPICE uses.
use super::tubes::Triode;

/// Node index; 0 is ground.
pub type Node = usize;

#[derive(Clone, Debug)]
pub enum Element {
    Resistor { a: Node, b: Node, ohms: f64 },
    VSource { pos: Node, neg: Node, volts: f64 },
    Triode { plate: Node, grid: Node, cathode: Node, model: Triode },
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

    /// DC operating point. Returns node voltages, index 0 is ground.
    pub fn operating_point(&self) -> Result<Vec<f64>, SolveError> {
        let n = self.nodes;
        let mut srcs = 0;
        for e in &self.elements {
            match e {
                Element::Resistor { ohms, .. } if !(*ohms > 0.0 && ohms.is_finite()) => {
                    return Err(SolveError::InvalidValue)
                }
                Element::VSource { .. } => srcs += 1,
                _ => {}
            }
        }
        let size = n + srcs;
        let mut v = vec![0.0; n + 1];

        for _ in 0..500 {
            let mut a = vec![vec![0.0; size]; size];
            let mut z = vec![0.0; size];
            let mut src = n;
            for i in 0..n {
                a[i][i] += GMIN;
            }
            for e in &self.elements {
                match e {
                    Element::Resistor { a: p, b: q, ohms } => {
                        let g = 1.0 / ohms;
                        vccs(&mut a, *p, *q, *p, *q, g);
                    }
                    Element::VSource { pos, neg, volts } => {
                        if let Some(i) = row(*pos) {
                            a[src][i] += 1.0;
                            a[i][src] += 1.0;
                        }
                        if let Some(i) = row(*neg) {
                            a[src][i] -= 1.0;
                            a[i][src] -= 1.0;
                        }
                        z[src] = *volts;
                        src += 1;
                    }
                    Element::Triode { plate, grid, cathode, model } => {
                        let (vpk, vgk) = (v[*plate] - v[*cathode], v[*grid] - v[*cathode]);
                        let h = 1e-6;
                        let ip = model.plate_current(vpk, vgk);
                        let gp = (model.plate_current(vpk + h, vgk) - model.plate_current(vpk - h, vgk)) / (2.0 * h);
                        let gm = (model.plate_current(vpk, vgk + h) - model.plate_current(vpk, vgk - h)) / (2.0 * h);
                        vccs(&mut a, *plate, *cathode, *plate, *cathode, gp);
                        vccs(&mut a, *plate, *cathode, *grid, *cathode, gm);
                        let ieq = ip - gp * vpk - gm * vgk;
                        if let Some(i) = row(*plate) {
                            z[i] -= ieq;
                        }
                        if let Some(i) = row(*cathode) {
                            z[i] += ieq;
                        }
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
pub fn common_cathode(model: Triode) -> (Circuit, Node, Node) {
    let mut c = Circuit::default();
    let (bplus, plate, grid, cathode) = (c.node(), c.node(), c.node(), c.node());
    c.add(Element::VSource { pos: bplus, neg: 0, volts: 250.0 });
    c.add(Element::Resistor { a: bplus, b: plate, ohms: 100e3 });
    c.add(Element::Resistor { a: grid, b: 0, ohms: 1e6 });
    c.add(Element::Resistor { a: cathode, b: 0, ohms: 1.5e3 });
    c.add(Element::Triode { plate, grid, cathode, model });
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
