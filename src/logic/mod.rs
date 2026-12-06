//! Digital circuits built from tube gates: parts, wires, building blocks and a unit-delay simulator.
//! One simulation step is one gate delay; the chosen tube turns gate counts into envelopes, watts and speed.
use crate::analog::tubes::Tube;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Building blocks may nest this deep.
const MAX_DEPTH: usize = 16;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Gate {
    Not,
    And,
    Or,
    Nand,
    Nor,
    Xor,
    Xnor,
}

impl Gate {
    pub const ALL: [Gate; 7] = [Gate::Not, Gate::And, Gate::Or, Gate::Nand, Gate::Nor, Gate::Xor, Gate::Xnor];

    pub fn name(self) -> &'static str {
        match self {
            Gate::Not => "NICHT",
            Gate::And => "UND",
            Gate::Or => "ODER",
            Gate::Nand => "NAND",
            Gate::Nor => "NOR",
            Gate::Xor => "XOR",
            Gate::Xnor => "XNOR",
        }
    }

    /// IEC symbol in the box.
    pub fn symbol(self) -> &'static str {
        match self {
            Gate::Not => "1",
            Gate::And | Gate::Nand => "&",
            Gate::Or | Gate::Nor => "≥1",
            Gate::Xor | Gate::Xnor => "=1",
        }
    }

    /// Drawn with a small circle at the output.
    pub fn inverted(self) -> bool {
        matches!(self, Gate::Not | Gate::Nand | Gate::Nor | Gate::Xnor)
    }

    pub fn eval(self, ins: impl Iterator<Item = bool>) -> bool {
        let (mut all, mut any, mut odd) = (true, false, false);
        for v in ins {
            all &= v;
            any |= v;
            odd ^= v;
        }
        let v = match self {
            Gate::And | Gate::Nand => all,
            Gate::Or | Gate::Nor | Gate::Not => any,
            Gate::Xor | Gate::Xnor => odd,
        };
        v != self.inverted()
    }

    /// Triode systems for one gate with `n` inputs. The tube NOR is the cheapest gate:
    /// parallel triodes on one plate resistor; everything else needs extra inverters.
    pub fn systems(self, n: u32) -> u32 {
        match self {
            Gate::Not => 1,
            Gate::Nor => n,
            Gate::Or | Gate::Nand => n + 1,
            Gate::And => n + 2,
            Gate::Xor => 4 * (n - 1),
            Gate::Xnor => 4 * (n - 1) + 1,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum PartKind {
    Switch,
    Lamp,
    Clock,
    /// Gate with 1 to 4 inputs.
    Gate(Gate, u8),
    /// D flip-flop, rising clock edge: inputs D, C; outputs Q, /Q.
    FlipFlop,
    /// Another circuit used as a building block.
    Sub(String),
}

impl PartKind {
    pub fn name(&self) -> String {
        match self {
            PartKind::Switch => "Schalter".into(),
            PartKind::Lamp => "Lampe".into(),
            PartKind::Clock => "Takt".into(),
            PartKind::Gate(g, _) => g.name().into(),
            PartKind::FlipFlop => "D-Flipflop".into(),
            PartKind::Sub(name) => name.clone(),
        }
    }

    /// Triode systems of the part itself (a building block counts its insides).
    fn systems(&self) -> u32 {
        match self {
            PartKind::Switch | PartKind::Sub(_) => 0,
            PartKind::Lamp => 1,
            PartKind::Clock => 2,
            PartKind::Gate(g, n) => g.systems(*n as u32),
            PartKind::FlipFlop => 6,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Part {
    pub id: u32,
    pub kind: PartKind,
    pub x: i32,
    pub y: i32,
    #[serde(default)]
    pub label: String,
    /// Switch position.
    #[serde(default)]
    pub on: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PinRef {
    pub part: u32,
    pub output: bool,
    pub index: u8,
}

pub fn inp(part: u32, index: u8) -> PinRef {
    PinRef { part, output: false, index }
}

pub fn out(part: u32, index: u8) -> PinRef {
    PinRef { part, output: true, index }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Wire {
    pub a: PinRef,
    pub b: PinRef,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Circuit {
    pub name: String,
    /// Tube the gates are built from.
    pub tube: String,
    pub parts: Vec<Part>,
    pub wires: Vec<Wire>,
    pub next_id: u32,
}

impl Default for Circuit {
    fn default() -> Self {
        Circuit::new("Neue Schaltung")
    }
}

impl Circuit {
    pub fn new(name: &str) -> Self {
        Circuit { name: name.into(), tube: "12AU7".into(), parts: Vec::new(), wires: Vec::new(), next_id: 1 }
    }

    pub fn add(&mut self, kind: PartKind, x: i32, y: i32, label: &str) -> u32 {
        let id = self.next_id;
        self.next_id += 1;
        self.parts.push(Part { id, kind, x, y, label: label.into(), on: false });
        id
    }

    pub fn part(&self, id: u32) -> Option<&Part> {
        self.parts.iter().find(|p| p.id == id)
    }

    /// Joins two pins; false for a pin joined to itself or a wire that already exists.
    pub fn connect(&mut self, a: PinRef, b: PinRef) -> bool {
        if a == b || self.wires.iter().any(|w| (w.a == a && w.b == b) || (w.a == b && w.b == a)) {
            return false;
        }
        self.wires.push(Wire { a, b });
        true
    }

    pub fn remove_part(&mut self, id: u32) {
        self.parts.retain(|p| p.id != id);
        self.wires.retain(|w| w.a.part != id && w.b.part != id);
    }

    /// Used as a building block, the switches become its inputs and the lamps its outputs, top to bottom.
    pub fn ports(&self) -> (Vec<&Part>, Vec<&Part>) {
        let sorted = |kind: PartKind| {
            let mut v: Vec<&Part> = self.parts.iter().filter(|p| p.kind == kind).collect();
            v.sort_by_key(|p| (p.y, p.x));
            v
        };
        (sorted(PartKind::Switch), sorted(PartKind::Lamp))
    }

    /// Repairs a hand-edited save file: unique ids and wires only between existing parts.
    pub fn sanitize(&mut self) {
        let mut seen = std::collections::HashSet::new();
        self.parts.retain(|p| seen.insert(p.id));
        for p in &mut self.parts {
            if let PartKind::Gate(g, n) = &mut p.kind {
                *n = if *g == Gate::Not { 1 } else { (*n).clamp(2, 4) };
            }
        }
        self.next_id = self.next_id.max(self.parts.iter().map(|p| p.id + 1).max().unwrap_or(1));
        let ids: Vec<u32> = self.parts.iter().map(|p| p.id).collect();
        self.wires.retain(|w| ids.contains(&w.a.part) && ids.contains(&w.b.part));
    }
}

/// Size and pin names of a part, in grid units.
pub struct Shape {
    pub w: i32,
    pub h: i32,
    pub ins: Vec<String>,
    pub outs: Vec<String>,
}

pub fn shape(kind: &PartKind, lib: &[Circuit]) -> Shape {
    let blank = |n: usize| vec![String::new(); n];
    let (ins, outs) = match kind {
        PartKind::Switch | PartKind::Clock => (blank(0), blank(1)),
        PartKind::Lamp => (blank(1), blank(0)),
        PartKind::Gate(_, n) => (blank(*n as usize), blank(1)),
        PartKind::FlipFlop => (vec!["D".into(), "C".into()], vec!["Q".into(), "/Q".into()]),
        PartKind::Sub(name) => match lib.iter().find(|c| c.name == *name) {
            Some(c) => {
                let (i, o) = c.ports();
                let names = |v: Vec<&Part>| v.iter().map(|p| p.label.clone()).collect();
                (names(i), names(o))
            }
            None => (Vec::new(), Vec::new()),
        },
    };
    let (w, h) = match kind {
        PartKind::Switch | PartKind::Lamp => (2, 2),
        PartKind::Clock => (3, 2),
        PartKind::Gate(..) => (3, if ins.len() % 2 == 0 { ins.len() as i32 + 2 } else { ins.len() as i32 + 1 }),
        PartKind::FlipFlop => (4, 4),
        PartKind::Sub(_) => (5, ins.len().max(outs.len()).max(1) as i32 + 1),
    };
    Shape { w, h, ins, outs }
}

impl Shape {
    /// Pin position relative to the part's top-left corner. Gates leave the middle row free
    /// for an even number of inputs, so the output sits centred between them.
    pub fn pin(&self, kind: &PartKind, output: bool, k: usize) -> (i32, i32) {
        let k = k as i32;
        let n = self.ins.len() as i32;
        let y = match kind {
            PartKind::Gate(..) if output => self.h / 2,
            PartKind::Gate(..) if n % 2 == 0 && k >= n / 2 => k + 2,
            PartKind::FlipFlop => 1 + 2 * k,
            _ => 1 + k,
        };
        (if output { self.w } else { 0 }, y)
    }
}

/// Simulated element after building blocks are taken apart.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ElemKind {
    Gate(Gate),
    FlipFlop,
    Clock,
    /// Top-level switch with its part id.
    Switch(u32),
    Lamp,
}

#[derive(Clone, Debug)]
pub struct Elem {
    pub kind: ElemKind,
    pub ins: Vec<usize>,
    pub outs: Vec<usize>,
}

/// The whole circuit as primitive elements on numbered nets.
#[derive(Clone, Debug)]
pub struct Flat {
    pub nets: usize,
    pub elems: Vec<Elem>,
    /// Net of each pin of the top-level parts.
    pub pin_net: HashMap<PinRef, usize>,
    pub systems: u32,
}

struct Builder<'a> {
    lib: &'a [Circuit],
    parent: Vec<usize>,
    elems: Vec<Elem>,
    systems: u32,
    stack: Vec<String>,
}

impl Builder<'_> {
    fn new_net(&mut self) -> usize {
        self.parent.push(self.parent.len());
        self.parent.len() - 1
    }

    fn find(&mut self, mut x: usize) -> usize {
        while self.parent[x] != x {
            self.parent[x] = self.parent[self.parent[x]];
            x = self.parent[x];
        }
        x
    }

    fn union(&mut self, a: usize, b: usize) {
        let (a, b) = (self.find(a), self.find(b));
        self.parent[a] = b;
    }

    /// Adds `c`; `ports` are the nets on the instance pins when `c` is used as a building block.
    fn expand(&mut self, c: &Circuit, ports: Option<(&[usize], &[usize])>) -> Result<HashMap<PinRef, usize>, String> {
        if self.stack.contains(&c.name) {
            return Err(format!("Der Baustein „{}“ steckt in sich selbst.", c.name));
        }
        if self.stack.len() >= MAX_DEPTH {
            return Err(format!("Bausteine sind tiefer als {MAX_DEPTH} Ebenen verschachtelt."));
        }
        self.stack.push(c.name.clone());
        let lib = self.lib;
        let mut pin_net = HashMap::new();
        let mut pins = Vec::new();
        for p in &c.parts {
            let s = shape(&p.kind, lib);
            let ins: Vec<usize> = (0..s.ins.len()).map(|_| self.new_net()).collect();
            let outs: Vec<usize> = (0..s.outs.len()).map(|_| self.new_net()).collect();
            for (k, n) in ins.iter().enumerate() {
                pin_net.insert(inp(p.id, k as u8), *n);
            }
            for (k, n) in outs.iter().enumerate() {
                pin_net.insert(out(p.id, k as u8), *n);
            }
            pins.push((ins, outs));
        }
        for w in &c.wires {
            if let (Some(&a), Some(&b)) = (pin_net.get(&w.a), pin_net.get(&w.b)) {
                self.union(a, b);
            }
        }
        let (in_ports, out_ports) = c.ports();
        for (p, (ins, outs)) in c.parts.iter().zip(pins) {
            let kind = match (&p.kind, ports) {
                (PartKind::Gate(g, _), _) => ElemKind::Gate(*g),
                (PartKind::FlipFlop, _) => ElemKind::FlipFlop,
                (PartKind::Clock, _) => ElemKind::Clock,
                (PartKind::Switch, None) => ElemKind::Switch(p.id),
                (PartKind::Lamp, None) => ElemKind::Lamp,
                (PartKind::Switch, Some((pi, _))) => {
                    let k = in_ports.iter().position(|q| q.id == p.id).unwrap();
                    self.union(outs[0], pi[k]);
                    continue;
                }
                (PartKind::Lamp, Some((_, po))) => {
                    let k = out_ports.iter().position(|q| q.id == p.id).unwrap();
                    self.union(ins[0], po[k]);
                    continue;
                }
                (PartKind::Sub(name), _) => {
                    let sub = lib.iter().find(|x| x.name == *name).ok_or_else(|| format!("Den Baustein „{name}“ gibt es nicht mehr."))?;
                    self.expand(sub, Some((&ins, &outs)))?;
                    continue;
                }
            };
            self.systems += p.kind.systems();
            self.elems.push(Elem { kind, ins, outs });
        }
        self.stack.pop();
        Ok(pin_net)
    }
}

/// Takes all building blocks apart. Fails on a block that contains itself or no longer exists.
pub fn flatten(lib: &[Circuit], top: &Circuit) -> Result<Flat, String> {
    let mut b = Builder { lib, parent: Vec::new(), elems: Vec::new(), systems: 0, stack: Vec::new() };
    let pin_net = b.expand(top, None)?;
    let mut dense = HashMap::new();
    let mut map = vec![0; b.parent.len()];
    for (i, m) in map.iter_mut().enumerate() {
        let root = b.find(i);
        let next = dense.len();
        *m = *dense.entry(root).or_insert(next);
    }
    let mut elems = b.elems;
    for e in &mut elems {
        e.ins.iter_mut().chain(e.outs.iter_mut()).for_each(|n| *n = map[*n]);
    }
    let pin_net = pin_net.into_iter().map(|(k, n)| (k, map[n])).collect();
    Ok(Flat { nets: dense.len(), elems, pin_net, systems: b.systems })
}

/// Gate count, flip-flops and the longest gate chain between sources (switches, clock, flip-flops) and sinks.
pub struct Stats {
    pub systems: u32,
    pub gates: usize,
    pub flipflops: usize,
    pub depth: u32,
    /// The gates feed back into themselves somewhere (a latch or an oscillator).
    pub feedback: bool,
}

impl Flat {
    pub fn stats(&self) -> Stats {
        let gates: Vec<&Elem> = self.elems.iter().filter(|e| matches!(e.kind, ElemKind::Gate(_))).collect();
        let mut level = vec![0u32; self.nets];
        let mut feedback = false;
        for round in 0..=gates.len() {
            let mut changed = false;
            for e in &gates {
                let l = e.ins.iter().map(|&n| level[n]).max().unwrap_or(0) + 1;
                if l > level[e.outs[0]] {
                    level[e.outs[0]] = l;
                    changed = true;
                }
            }
            if !changed {
                break;
            }
            feedback = round == gates.len();
        }
        Stats {
            systems: self.systems,
            gates: gates.len(),
            flipflops: self.elems.iter().filter(|e| e.kind == ElemKind::FlipFlop).count(),
            depth: level.into_iter().max().unwrap_or(0),
            feedback,
        }
    }
}

/// What the circuit costs when built from `tube`.
pub struct Figures {
    pub envelopes: u32,
    pub watts: f64,
    pub gate_delay_s: f64,
    pub max_clock_hz: f64,
}

pub fn figures(s: &Stats, tube: &Tube) -> Figures {
    let envelopes = s.systems.div_ceil(tube.systems.max(1));
    // A gate conducts about half the time.
    let plate_w = tube.plate_current(150.0, 0.0, 150.0) * 150.0 * 0.5;
    let delay = tube.switch_time_s();
    Figures {
        envelopes,
        watts: envelopes as f64 * tube.heater_w + s.systems as f64 * plate_w,
        gate_delay_s: delay,
        // A flip-flop is worth two gate delays; the clock needs a high and a low phase.
        max_clock_hz: 1.0 / (2.0 * (s.depth + 2) as f64 * delay),
    }
}

/// Unit-delay simulation: every step each element looks at last step's nets.
#[derive(Clone)]
pub struct Sim {
    pub flat: Flat,
    pub values: Vec<bool>,
    ff: Vec<bool>,
    last_clk: Vec<bool>,
    capture: bool,
    pub steps: u64,
}

impl Sim {
    /// Powers the circuit up: nets settle with flip-flops holding 0, so no edge appears from nowhere.
    pub fn new(flat: Flat, switch: &impl Fn(u32) -> bool, clock: bool) -> Self {
        let (n, e) = (flat.nets, flat.elems.len());
        let mut sim = Sim { flat, values: vec![false; n], ff: vec![false; e], last_clk: vec![false; e], capture: false, steps: 0 };
        sim.settle(switch, clock, 200);
        sim.capture = true;
        sim.steps = 0;
        sim
    }

    /// One gate delay; true if any net changed. Several outputs on one net act as a wired OR.
    pub fn step(&mut self, switch: &impl Fn(u32) -> bool, clock: bool) -> bool {
        let mut next = vec![false; self.flat.nets];
        for (i, e) in self.flat.elems.iter().enumerate() {
            match e.kind {
                ElemKind::Gate(g) => next[e.outs[0]] |= g.eval(e.ins.iter().map(|&n| self.values[n])),
                ElemKind::FlipFlop => {
                    let clk = self.values[e.ins[1]];
                    if self.capture && clk && !self.last_clk[i] {
                        self.ff[i] = self.values[e.ins[0]];
                    }
                    self.last_clk[i] = clk;
                    next[e.outs[0]] |= self.ff[i];
                    next[e.outs[1]] |= !self.ff[i];
                }
                ElemKind::Clock => next[e.outs[0]] |= clock,
                ElemKind::Switch(id) => next[e.outs[0]] |= switch(id),
                ElemKind::Lamp => {}
            }
        }
        self.steps += 1;
        let changed = next != self.values;
        self.values = next;
        changed
    }

    /// Steps until nothing changes; false if still changing after `max` steps (oscillator or race).
    pub fn settle(&mut self, switch: &impl Fn(u32) -> bool, clock: bool, max: usize) -> bool {
        (0..max).any(|_| !self.step(switch, clock))
    }

    pub fn pin(&self, pin: &PinRef) -> bool {
        self.flat.pin_net.get(pin).is_some_and(|&n| self.values[n])
    }
}

pub struct TruthTable {
    pub inputs: Vec<String>,
    pub outputs: Vec<String>,
    pub rows: Vec<(Vec<bool>, Vec<bool>)>,
}

/// Lamps for every switch combination, first switch as the highest bit. Clock low, flip-flops at 0.
pub fn truth_table(lib: &[Circuit], c: &Circuit, max_inputs: usize) -> Result<TruthTable, String> {
    let flat = flatten(lib, c)?;
    let (ins, outs) = c.ports();
    if ins.len() > max_inputs {
        return Err(format!("Mehr als {max_inputs} Schalter – die Tabelle hätte {} Zeilen.", 1u64 << ins.len().min(63)));
    }
    let label = |p: &Part, i: usize, base: &str| if p.label.is_empty() { format!("{base}{}", i + 1) } else { p.label.clone() };
    let mut rows = Vec::new();
    for bits in 0..1u32 << ins.len() {
        let row: Vec<bool> = (0..ins.len()).map(|i| bits >> (ins.len() - 1 - i) & 1 == 1).collect();
        let switch = |id: u32| ins.iter().position(|p| p.id == id).is_some_and(|i| row[i]);
        let sim = Sim::new(flat.clone(), &switch, false);
        rows.push((row.clone(), outs.iter().map(|p| sim.pin(&inp(p.id, 0))).collect()));
    }
    Ok(TruthTable {
        inputs: ins.iter().enumerate().map(|(i, p)| label(p, i, "E")).collect(),
        outputs: outs.iter().enumerate().map(|(i, p)| label(p, i, "A")).collect(),
        rows,
    })
}

/// Renames a circuit and every building block that uses it.
pub fn rename(lib: &mut [Circuit], old: &str, new: &str) {
    for c in lib.iter_mut() {
        if c.name == old {
            c.name = new.to_string();
        }
        for p in &mut c.parts {
            if p.kind == PartKind::Sub(old.to_string()) {
                p.kind = PartKind::Sub(new.to_string());
            }
        }
    }
}

/// Circuits that use `name` as a building block.
pub fn users(lib: &[Circuit], name: &str) -> Vec<String> {
    lib.iter().filter(|c| c.parts.iter().any(|p| p.kind == PartKind::Sub(name.to_string()))).map(|c| c.name.clone()).collect()
}

/// Orthogonal wire path in grid units from an output pin to an input pin, trying to stay clear of
/// part rectangles `[x0, y0, x1, y1]`. The first and last segment may touch their own parts.
pub fn route(from: (f32, f32), to: (f32, f32), own: (Option<usize>, Option<usize>), obstacles: &[[f32; 4]]) -> Vec<(f32, f32)> {
    let (x1, y1) = from;
    let (x2, y2) = to;
    let hits = |path: &[(f32, f32)]| {
        let last = path.len() - 2;
        path.windows(2).enumerate().any(|(i, s)| {
            obstacles.iter().enumerate().any(|(k, r)| !((i == 0 && own.0 == Some(k)) || (i == last && own.1 == Some(k))) && crosses(s[0], s[1], r))
        })
    };
    // Spread parallel wires: the source row picks a lane.
    let lane = ((y1.round() as i32).rem_euclid(3) - 1) as f32 * 0.5;
    let offsets = |n: usize| (0..n).map(|k| ((k + 1) / 2) as f32 * 0.5 * if k % 2 == 0 { 1.0 } else { -1.0 });
    if x2 >= x1 + 1.0 {
        let mid = (x1 + x2) / 2.0 + lane;
        let z = |xm: f32| vec![from, (xm, y1), (xm, y2), to];
        let candidates = offsets(4 * (x2 - x1) as usize + 4).map(|o| mid + o).filter(|x| *x > x1 && *x < x2);
        return candidates.map(z).find(|p| !hits(p)).unwrap_or_else(|| z(((x1 + x2) / 2.0).clamp(x1, x2)));
    }
    // Backwards: out to the right, along a free row, back in from the left.
    let xa = x1 + 0.5;
    let xb = x2 - if y2 >= y1 { 0.5 } else { 1.0 };
    let loop_at = |ym: f32| vec![from, (xa, y1), (xa, ym), (xb, ym), (xb, y2), to];
    let mid = (y1 + y2) / 2.0 + lane * 0.5;
    offsets(160).map(|o| loop_at(mid + o)).find(|p| !hits(p)).unwrap_or_else(|| loop_at(mid))
}

fn crosses(a: (f32, f32), b: (f32, f32), r: &[f32; 4]) -> bool {
    const MARGIN: f32 = 0.25;
    let (lx, hx) = (a.0.min(b.0), a.0.max(b.0));
    let (ly, hy) = (a.1.min(b.1), a.1.max(b.1));
    lx < r[2] + MARGIN && hx > r[0] - MARGIN && ly < r[3] + MARGIN && hy > r[1] - MARGIN
}

/// Ready-made circuits; later ones use earlier ones as building blocks.
pub fn examples() -> Vec<Circuit> {
    use PartKind::{Clock, FlipFlop, Lamp, Sub, Switch};
    let gate = |g: Gate, n: u8| PartKind::Gate(g, n);

    let mut ha = Circuit::new("Halbaddierer");
    let a = ha.add(Switch, 2, 2, "A");
    let b = ha.add(Switch, 2, 7, "B");
    let x = ha.add(gate(Gate::Xor, 2), 9, 2, "");
    let n = ha.add(gate(Gate::And, 2), 9, 8, "");
    let s = ha.add(Lamp, 16, 3, "S");
    let c = ha.add(Lamp, 16, 9, "C");
    for (p, q) in [(out(a, 0), inp(x, 0)), (out(a, 0), inp(n, 0)), (out(b, 0), inp(x, 1)), (out(b, 0), inp(n, 1)), (out(x, 0), inp(s, 0)), (out(n, 0), inp(c, 0))] {
        ha.connect(p, q);
    }

    let mut fa = Circuit::new("Volladdierer");
    let a = fa.add(Switch, 2, 2, "A");
    let b = fa.add(Switch, 2, 6, "B");
    let ci = fa.add(Switch, 2, 16, "Cin");
    let h1 = fa.add(Sub("Halbaddierer".into()), 8, 2, "");
    let h2 = fa.add(Sub("Halbaddierer".into()), 17, 8, "");
    let o = fa.add(gate(Gate::Or, 2), 26, 12, "");
    let s = fa.add(Lamp, 33, 8, "S");
    let co = fa.add(Lamp, 33, 13, "Cout");
    for (p, q) in [
        (out(a, 0), inp(h1, 0)),
        (out(b, 0), inp(h1, 1)),
        (out(h1, 0), inp(h2, 0)),
        (out(ci, 0), inp(h2, 1)),
        (out(h1, 1), inp(o, 0)),
        (out(h2, 1), inp(o, 1)),
        (out(h2, 0), inp(s, 0)),
        (out(o, 0), inp(co, 0)),
    ] {
        fa.connect(p, q);
    }

    let mut add4 = Circuit::new("4-Bit-Addierer");
    let mut carry = None;
    for k in 0..4i32 {
        let a = add4.add(Switch, 2, 2 + 7 * k, &format!("A{k}"));
        let b = add4.add(Switch, 2, 5 + 7 * k, &format!("B{k}"));
        let f = add4.add(Sub("Volladdierer".into()), 12 + 9 * k, 2 + 7 * k, "");
        let s = add4.add(Lamp, 50, 2 + 7 * k, &format!("S{k}"));
        add4.connect(out(a, 0), inp(f, 0));
        add4.connect(out(b, 0), inp(f, 1));
        add4.connect(out(f, 0), inp(s, 0));
        if let Some(c) = carry {
            add4.connect(out(c, 1), inp(f, 2));
        }
        carry = Some(f);
    }
    let c4 = add4.add(Lamp, 50, 30, "Übertrag");
    add4.connect(out(carry.unwrap(), 1), inp(c4, 0));

    let mut rs = Circuit::new("RS-Flipflop (NOR)");
    let set = rs.add(Switch, 2, 2, "S");
    let reset = rs.add(Switch, 2, 10, "R");
    let top = rs.add(gate(Gate::Nor, 2), 9, 2, "");
    let bottom = rs.add(gate(Gate::Nor, 2), 9, 8, "");
    let nq = rs.add(Lamp, 16, 3, "/Q");
    let q = rs.add(Lamp, 16, 9, "Q");
    for (p, r) in [(out(set, 0), inp(top, 0)), (out(bottom, 0), inp(top, 1)), (out(top, 0), inp(bottom, 0)), (out(reset, 0), inp(bottom, 1)), (out(top, 0), inp(nq, 0)), (out(bottom, 0), inp(q, 0))] {
        rs.connect(p, r);
    }

    let mut counter = Circuit::new("4-Bit-Zähler");
    let clk = counter.add(Clock, 2, 6, "Takt");
    let mut prev = out(clk, 0);
    for k in 0..4i32 {
        let ff = counter.add(FlipFlop, 9 + 9 * k, 4, "");
        let lamp = counter.add(Lamp, 15 + 9 * k, 0, &format!("Q{k}"));
        counter.connect(prev, inp(ff, 1));
        counter.connect(out(ff, 1), inp(ff, 0));
        counter.connect(out(ff, 0), inp(lamp, 0));
        prev = out(ff, 1);
    }

    vec![ha, fa, add4, rs, counter]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lib() -> Vec<Circuit> {
        examples()
    }

    fn get<'a>(lib: &'a [Circuit], name: &str) -> &'a Circuit {
        lib.iter().find(|c| c.name == name).unwrap()
    }

    /// Settles with the given switch positions (by label) and returns the lamps (by label).
    fn run(lib: &[Circuit], c: &Circuit, on: &[&str]) -> Vec<(String, bool)> {
        let flat = flatten(lib, c).unwrap();
        let ids: Vec<u32> = c.parts.iter().filter(|p| on.contains(&p.label.as_str())).map(|p| p.id).collect();
        let switch = |id: u32| ids.contains(&id);
        let mut sim = Sim::new(flat, &switch, false);
        assert!(sim.settle(&switch, false, 100));
        c.ports().1.iter().map(|p| (p.label.clone(), sim.pin(&inp(p.id, 0)))).collect()
    }

    #[test]
    fn half_and_full_adder_tables() {
        let lib = lib();
        let t = truth_table(&lib, get(&lib, "Halbaddierer"), 8).unwrap();
        let rows: Vec<Vec<bool>> = t.rows.iter().map(|r| r.1.clone()).collect();
        assert_eq!(rows, vec![vec![false, false], vec![true, false], vec![true, false], vec![false, true]]);
        let t = truth_table(&lib, get(&lib, "Volladdierer"), 8).unwrap();
        assert_eq!(t.inputs, vec!["A", "B", "Cin"]);
        for (ins, outs) in t.rows {
            let sum = ins.iter().filter(|b| **b).count();
            assert_eq!((outs[0], outs[1]), (sum % 2 == 1, sum >= 2), "{ins:?}");
        }
    }

    #[test]
    fn four_bit_adder_through_two_levels_of_blocks() {
        let lib = lib();
        let c = get(&lib, "4-Bit-Addierer");
        // 5 + 7 = 12
        let lamps = run(&lib, c, &["A0", "A2", "B0", "B1", "B2"]);
        let value: u32 = lamps.iter().filter(|l| l.1).map(|(name, _)| if name == "Übertrag" { 16 } else { 1 << name[1..].parse::<u32>().unwrap() }).sum();
        assert_eq!(value, 12);
        // 15 + 1 = 16
        let lamps = run(&lib, c, &["A0", "A1", "A2", "A3", "B0"]);
        assert_eq!(lamps.iter().filter(|l| l.1).map(|l| l.0.as_str()).collect::<Vec<_>>(), vec!["Übertrag"]);
        let s = flatten(&lib, c).unwrap().stats();
        assert_eq!(s.gates, 20);
        assert!(!s.feedback);
    }

    #[test]
    fn nor_latch_remembers() {
        let lib = lib();
        let c = get(&lib, "RS-Flipflop (NOR)");
        let flat = flatten(&lib, c).unwrap();
        let id = |label: &str| c.parts.iter().find(|p| p.label == label).unwrap().id;
        let (s, r, q) = (id("S"), id("R"), id("Q"));
        let mut sim = Sim::new(flat, &|_| false, false);
        let q_now = |sim: &Sim| sim.pin(&inp(q, 0));
        sim.settle(&|i| i == s, false, 50);
        assert!(q_now(&sim));
        sim.settle(&|_| false, false, 50);
        assert!(q_now(&sim), "keeps the bit");
        sim.settle(&|i| i == r, false, 50);
        assert!(!q_now(&sim));
        assert!(sim.flat.stats().feedback);
    }

    #[test]
    fn counter_counts_clock_edges() {
        let lib = lib();
        let c = get(&lib, "4-Bit-Zähler");
        let mut sim = Sim::new(flatten(&lib, c).unwrap(), &|_| false, false);
        for _ in 0..5 {
            sim.settle(&|_| false, true, 50);
            sim.settle(&|_| false, false, 50);
        }
        let lamps: Vec<bool> = c.ports().1.iter().map(|p| sim.pin(&inp(p.id, 0))).collect();
        assert_eq!(lamps, vec![true, false, true, false], "5 = 0101");
    }

    #[test]
    fn blocks_cannot_contain_themselves_and_renames_follow() {
        let mut lib = lib();
        let me = lib[0].name.clone();
        lib[0].add(PartKind::Sub(me.clone()), 30, 2, "");
        assert!(flatten(&lib, &lib[0]).unwrap_err().contains("selbst"));
        let mut lib = examples();
        rename(&mut lib, "Halbaddierer", "HA");
        assert_eq!(users(&lib, "HA"), vec!["Volladdierer"]);
        assert!(flatten(&lib, get(&lib, "Volladdierer")).is_ok());
    }

    #[test]
    fn costs_follow_the_tube() {
        let lib = lib();
        let s = flatten(&lib, get(&lib, "Halbaddierer")).unwrap().stats();
        assert_eq!(s.systems, 4 + 4 + 2, "XOR, AND and two lamp drivers");
        let tubes = crate::analog::tubes::catalog();
        let (slow, fast) = (figures(&s, &tubes[0]), figures(&s, &tubes[2]));
        assert_eq!(slow.envelopes, 5);
        assert!(fast.max_clock_hz > 3.0 * slow.max_clock_hz);
    }

    #[test]
    fn wires_go_around_parts() {
        let block = [[4.0, 4.0, 6.0, 6.0]];
        let path = route((0.0, 2.0), (10.0, 8.0), (None, None), &block);
        assert!(path.windows(2).all(|s| !crosses(s[0], s[1], &block[0])), "{path:?}");
        // A flip-flop feeding its own input loops around the box.
        let ff = [[9.0, 4.0, 13.0, 8.0]];
        let path = route((13.0, 7.0), (9.0, 5.0), (Some(0), Some(0)), &ff);
        assert_eq!(path.len(), 6);
        assert!(path[2].1 < 4.0 || path[2].1 > 8.0, "{path:?}");
    }
}
