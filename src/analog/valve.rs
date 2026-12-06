//! Physical tube design: geometry and materials turn into an electrical model.
//! Textbook approximations: Child–Langmuir space charge, Vogdes–Elder amplification factor,
//! Richardson emission, Stefan–Boltzmann heating, coaxial capacitances.
//! Good for trends and comparisons, not for building real tubes.
use super::tubes::{Kind, Tube};
use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

const EPS0: f64 = 8.854e-12;
/// Child–Langmuir constant for a plane diode, A/V^1.5 · m² / m².
const CHILD: f64 = 2.334e-6;
const SIGMA: f64 = 5.670e-8;
const K_EV: f64 = 8.617e-5;
/// Smallest gap between electrodes that can be built, in mm.
pub const MIN_GAP_MM: f64 = 0.05;
/// Stray capacitance of leads and socket per electrode, in pF.
const LEAD_PF: f64 = 0.3;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum CathodeType {
    Oxide,
    Thoriated,
    Tungsten,
}

impl CathodeType {
    pub const ALL: [CathodeType; 3] = [CathodeType::Oxide, CathodeType::Thoriated, CathodeType::Tungsten];

    pub fn name(self) -> &'static str {
        match self {
            CathodeType::Oxide => "Oxidkathode",
            CathodeType::Thoriated => "Thorierter Wolframfaden",
            CathodeType::Tungsten => "Reiner Wolframfaden",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            CathodeType::Oxide => "Nickelröhrchen mit Barium-/Strontiumoxid, indirekt geheizt. Viel Strom bei wenig Heizleistung – Standard in Radios und Rechnern.",
            CathodeType::Thoriated => "Direkt geheizter Faden mit Thorium. Robust gegen hohe Spannungen, braucht aber viel Heizleistung. Typisch für Senderöhren.",
            CathodeType::Tungsten => "Reiner Wolframfaden, sehr heiß. Fast unverwüstlich, aber wenig Strom pro Watt Heizung.",
        }
    }

    /// Richardson constant (A/cm²K²) and work function (eV).
    fn richardson(self) -> (f64, f64) {
        match self {
            CathodeType::Oxide => (0.01, 1.0),
            CathodeType::Thoriated => (3.0, 2.63),
            CathodeType::Tungsten => (60.0, 4.54),
        }
    }

    fn emissivity(self) -> f64 {
        match self {
            CathodeType::Oxide => 0.3,
            CathodeType::Thoriated => 0.25,
            CathodeType::Tungsten => 0.3,
        }
    }

    /// Lowest, highest and nominal temperature in K.
    pub fn temp_range(self) -> (f64, f64, f64) {
        match self {
            CathodeType::Oxide => (950.0, 1250.0, 1050.0),
            CathodeType::Thoriated => (1800.0, 2150.0, 1950.0),
            CathodeType::Tungsten => (2300.0, 2800.0, 2500.0),
        }
    }

    /// Life at nominal temperature (h) and the temperature rise (K) that shortens it by e.
    fn life(self) -> (f64, f64) {
        match self {
            CathodeType::Oxide => (10_000.0, 40.0),
            CathodeType::Thoriated => (6_000.0, 60.0),
            CathodeType::Tungsten => (20_000.0, 80.0),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum GridRole {
    Control,
    Screen,
    Suppressor,
}

impl GridRole {
    pub fn name(self) -> &'static str {
        match self {
            GridRole::Control => "Steuergitter g1",
            GridRole::Screen => "Schirmgitter g2",
            GridRole::Suppressor => "Bremsgitter g3",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum GridMaterial {
    Molybdenum,
    Tungsten,
    NickelManganese,
    GoldPlated,
}

impl GridMaterial {
    pub const ALL: [GridMaterial; 4] = [GridMaterial::Molybdenum, GridMaterial::Tungsten, GridMaterial::NickelManganese, GridMaterial::GoldPlated];

    pub fn name(self) -> &'static str {
        match self {
            GridMaterial::Molybdenum => "Molybdän",
            GridMaterial::Tungsten => "Wolfram",
            GridMaterial::NickelManganese => "Nickel-Mangan",
            GridMaterial::GoldPlated => "vergoldet",
        }
    }

    /// Temperature in K above which the grid starts to emit or deform.
    fn max_temp(self) -> f64 {
        match self {
            GridMaterial::Molybdenum => 1900.0,
            GridMaterial::Tungsten => 2500.0,
            GridMaterial::NickelManganese => 1100.0,
            GridMaterial::GoldPlated => 1000.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum AnodeMaterial {
    Nickel,
    BlackNickel,
    Molybdenum,
    Graphite,
    Copper,
}

impl AnodeMaterial {
    pub const ALL: [AnodeMaterial; 5] = [AnodeMaterial::Nickel, AnodeMaterial::BlackNickel, AnodeMaterial::Molybdenum, AnodeMaterial::Graphite, AnodeMaterial::Copper];

    pub fn name(self) -> &'static str {
        match self {
            AnodeMaterial::Nickel => "Nickel",
            AnodeMaterial::BlackNickel => "geschwärztes Nickel",
            AnodeMaterial::Molybdenum => "Molybdän",
            AnodeMaterial::Graphite => "Graphit",
            AnodeMaterial::Copper => "Kupfer (Außenanode)",
        }
    }

    /// Plate loading in W/cm² the material can radiate away.
    fn loading(self) -> f64 {
        match self {
            AnodeMaterial::Nickel => 0.6,
            AnodeMaterial::BlackNickel => 1.2,
            AnodeMaterial::Molybdenum => 2.5,
            AnodeMaterial::Graphite => 4.0,
            AnodeMaterial::Copper => 25.0,
        }
    }

    /// Secondary electrons per primary electron, the cause of the tetrode kink.
    fn secondary(self) -> f64 {
        match self {
            AnodeMaterial::Nickel => 0.6,
            AnodeMaterial::BlackNickel => 0.45,
            AnodeMaterial::Molybdenum => 0.5,
            AnodeMaterial::Graphite => 0.15,
            AnodeMaterial::Copper => 0.5,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Envelope {
    Glass,
    HardGlass,
    Metal,
    Ceramic,
}

impl Envelope {
    pub const ALL: [Envelope; 4] = [Envelope::Glass, Envelope::HardGlass, Envelope::Metal, Envelope::Ceramic];

    pub fn name(self) -> &'static str {
        match self {
            Envelope::Glass => "Weichglas",
            Envelope::HardGlass => "Hartglas",
            Envelope::Metal => "Metall",
            Envelope::Ceramic => "Keramik",
        }
    }

    /// Cooling factor for plate dissipation and life factor.
    fn factors(self) -> (f64, f64) {
        match self {
            Envelope::Glass => (1.0, 1.0),
            Envelope::HardGlass => (1.3, 1.1),
            Envelope::Metal => (1.2, 1.1),
            Envelope::Ceramic => (1.6, 1.4),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Socket {
    Miniature7,
    Noval9,
    Octal8,
    Loktal8,
    Nuvistor5,
}

impl Socket {
    pub const ALL: [Socket; 5] = [Socket::Miniature7, Socket::Noval9, Socket::Octal8, Socket::Loktal8, Socket::Nuvistor5];

    pub fn name(self) -> &'static str {
        match self {
            Socket::Miniature7 => "Miniatur (7 Stifte)",
            Socket::Noval9 => "Noval (9 Stifte)",
            Socket::Octal8 => "Oktal (8 Stifte)",
            Socket::Loktal8 => "Loktal (8 Stifte)",
            Socket::Nuvistor5 => "Nuvistor (5 Stifte)",
        }
    }

    pub fn pins(self) -> usize {
        match self {
            Socket::Miniature7 => 7,
            Socket::Noval9 => 9,
            Socket::Octal8 | Socket::Loktal8 => 8,
            Socket::Nuvistor5 => 5,
        }
    }

    /// Pin positions around the circle, counted in slots, and the slot count.
    pub fn slots(self) -> usize {
        match self {
            Socket::Miniature7 => 8,
            Socket::Noval9 => 10,
            Socket::Nuvistor5 => 6,
            Socket::Octal8 | Socket::Loktal8 => 8,
        }
    }
}

/// What a socket pin is connected to. Systems count from 0.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Pin {
    Free,
    Heater,
    Cathode(u8),
    Grid(u8, u8),
    Anode(u8),
    Shield,
}

impl Pin {
    /// Datasheet label: a, g1, k, f; a second system gets a dash (a').
    pub fn label(self) -> String {
        let sys = |s: u8| if s > 0 { "'" } else { "" };
        match self {
            Pin::Free => "–".into(),
            Pin::Heater => "f".into(),
            Pin::Cathode(s) => format!("k{}", sys(s)),
            Pin::Grid(s, g) => format!("g{g}{}", sys(s)),
            Pin::Anode(s) => format!("a{}", sys(s)),
            Pin::Shield => "s".into(),
        }
    }

    pub fn long_name(self, systems: u32) -> String {
        let sys = |s: u8| if systems > 1 { format!(" (System {})", s + 1) } else { String::new() };
        match self {
            Pin::Free => "frei".into(),
            Pin::Heater => "Heizung".into(),
            Pin::Cathode(s) => format!("Kathode{}", sys(s)),
            Pin::Grid(s, g) => format!("Gitter {g}{}", sys(s)),
            Pin::Anode(s) => format!("Anode{}", sys(s)),
            Pin::Shield => "Abschirmung".into(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Grid {
    pub role: GridRole,
    /// Distance from the cathode surface in mm.
    pub dist_mm: f64,
    pub wire_um: f64,
    /// Winding pitch (wire to wire) in mm.
    pub pitch_mm: f64,
    pub material: GridMaterial,
    /// Suppressor tied to the cathode inside the tube (saves a pin).
    pub to_cathode: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ValveDesign {
    pub name: String,
    pub systems: u32,
    pub cathode: CathodeType,
    pub cathode_temp_k: f64,
    pub cathode_d_mm: f64,
    pub length_mm: f64,
    pub grids: Vec<Grid>,
    /// Distance from the cathode surface to the plate in mm.
    pub anode_dist_mm: f64,
    pub anode: AnodeMaterial,
    pub fins: bool,
    pub beam_plates: bool,
    pub envelope: Envelope,
    pub heater_v: f64,
    /// Long-life construction (computer grade): cleaner materials, tighter checks.
    pub special_quality: bool,
    pub socket: Socket,
    pub pins: Vec<Pin>,
}

impl Default for ValveDesign {
    fn default() -> Self {
        presets().remove(0)
    }
}

/// Everything the designer shows about a design.
pub struct Report {
    pub tube: Tube,
    pub mu: f64,
    /// Space-charge perveance in A/V^1.5.
    pub perveance: f64,
    pub cathode_area_cm2: f64,
    pub heater_a: f64,
    pub emission_ma: f64,
    pub anode_area_cm2: f64,
    pub transit_mhz: f64,
    pub screen_share: f64,
    pub grid_temp_k: f64,
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
}

/// Amplification factor of a grid of parallel wires (Vogdes–Elder).
pub fn grid_mu(dist_to_next_mm: f64, pitch_mm: f64, wire_um: f64) -> f64 {
    let x = 2.0 * PI * (wire_um / 2000.0) / pitch_mm;
    let coth = 1.0 / x.tanh();
    let mu = (2.0 * PI * dist_to_next_mm / pitch_mm - x.cosh().ln()) / coth.ln();
    if mu.is_finite() { mu.clamp(0.5, 1000.0) } else { 1000.0 }
}

/// Capacitance of coaxial cylinders (radii in mm, length in mm) in pF.
fn coax_pf(r1: f64, r2: f64, len_mm: f64) -> f64 {
    2.0 * PI * EPS0 * len_mm * 1e-3 / (r2 / r1).ln() * 1e12
}

impl ValveDesign {
    /// Tube family from the grid stack.
    pub fn kind(&self) -> Kind {
        let roles: Vec<GridRole> = self.grids.iter().map(|g| g.role).collect();
        match roles.as_slice() {
            [] => Kind::Diode,
            [GridRole::Control] => Kind::Triode,
            [GridRole::Control, GridRole::Screen] => Kind::Tetrode,
            _ => Kind::Pentode,
        }
    }

    /// Valid next grid roles for the "add grid" button.
    pub fn next_grid_role(&self) -> Option<GridRole> {
        match self.grids.len() {
            0 => Some(GridRole::Control),
            1 => Some(GridRole::Screen),
            2 => Some(GridRole::Suppressor),
            _ => None,
        }
    }

    /// Adds the next grid halfway between the last electrode and the plate.
    pub fn add_grid(&mut self) {
        let Some(role) = self.next_grid_role() else { return };
        let last = self.grids.last().map_or(0.0, |g| g.dist_mm);
        let dist = if self.grids.is_empty() { (self.anode_dist_mm * 0.1).max(0.1) } else { (last + self.anode_dist_mm) / 2.0 };
        let (wire_um, pitch_mm) = match role {
            GridRole::Control => (40.0, 0.25),
            GridRole::Screen => (60.0, 0.5),
            GridRole::Suppressor => (80.0, 1.0),
        };
        self.grids.push(Grid { role, dist_mm: dist, wire_um, pitch_mm, material: GridMaterial::Molybdenum, to_cathode: role == GridRole::Suppressor });
        if self.grids.len() < 3 {
            self.beam_plates = false;
        }
        self.auto_pins();
    }

    pub fn remove_last_grid(&mut self) {
        self.grids.pop();
        self.auto_pins();
    }

    /// Pins the design needs, in the order auto-assignment uses.
    pub fn required_pins(&self) -> Vec<Pin> {
        let mut v = vec![Pin::Heater, Pin::Heater];
        for s in 0..self.systems as u8 {
            v.push(Pin::Cathode(s));
            for (i, g) in self.grids.iter().enumerate() {
                if !(g.role == GridRole::Suppressor && g.to_cathode) {
                    v.push(Pin::Grid(s, i as u8 + 1));
                }
            }
            v.push(Pin::Anode(s));
        }
        v
    }

    /// Fills the socket with the required pins in order, the rest free.
    pub fn auto_pins(&mut self) {
        let n = self.socket.pins();
        self.pins = self.required_pins().into_iter().chain(std::iter::repeat(Pin::Free)).take(n).collect();
    }

    /// Choices for a pin's combo box.
    pub fn pin_choices(&self) -> Vec<Pin> {
        let mut v = vec![Pin::Free, Pin::Heater];
        for p in self.required_pins() {
            if !v.contains(&p) {
                v.push(p);
            }
        }
        v.push(Pin::Shield);
        v
    }

    /// Clamps values from the editor or a save file into buildable ranges.
    pub fn sanitize(&mut self) {
        let fix = |x: &mut f64, lo: f64, hi: f64, default: f64| *x = if x.is_finite() { x.clamp(lo, hi) } else { default };
        self.systems = self.systems.clamp(1, 2);
        let (lo, hi, nominal) = self.cathode.temp_range();
        fix(&mut self.cathode_temp_k, lo, hi, nominal);
        fix(&mut self.cathode_d_mm, 0.02, 20.0, 1.0);
        fix(&mut self.length_mm, 2.0, 200.0, 10.0);
        fix(&mut self.anode_dist_mm, 0.1, 50.0, 1.5);
        fix(&mut self.heater_v, 1.0, 50.0, 6.3);
        self.grids.truncate(3);
        for g in &mut self.grids {
            fix(&mut g.dist_mm, 0.01, 50.0, 0.2);
            fix(&mut g.wire_um, 5.0, 2000.0, 50.0);
            fix(&mut g.pitch_mm, 0.02, 20.0, 0.3);
        }
        if self.grids.len() < 3 {
            self.beam_plates = false;
        }
        let roles = [GridRole::Control, GridRole::Screen, GridRole::Suppressor];
        for (g, role) in self.grids.iter_mut().zip(roles) {
            g.role = role;
        }
        if self.pins.len() != self.socket.pins() {
            self.pins.resize(self.socket.pins(), Pin::Free);
        }
    }

    pub fn report(&self) -> Report {
        let mut errors = Vec::new();
        let mut warnings = Vec::new();
        let kind = self.kind();
        let rk = self.cathode_d_mm / 2.0;
        let len = self.length_mm;
        let area_cm2 = PI * self.cathode_d_mm * len / 100.0;
        let area_m2 = area_cm2 * 1e-4;
        let ra = rk + self.anode_dist_mm;
        let t = self.cathode_temp_k;

        // Geometry: every electrode further out than the one before, wires apart.
        let mut last = 0.0;
        for g in &self.grids {
            if g.dist_mm - last < MIN_GAP_MM - 1e-9 {
                errors.push(format!("{}: zu nah am inneren Nachbarn (mindestens {MIN_GAP_MM} mm).", g.role.name()));
            }
            if g.pitch_mm < 2.0 * g.wire_um / 1000.0 {
                errors.push(format!("{}: Steigung kleiner als zwei Drahtstärken – die Drähte berühren sich.", g.role.name()));
            }
            if g.wire_um < 10.0 {
                errors.push(format!("{}: Draht dünner als 10 µm reißt beim Wickeln.", g.role.name()));
            }
            last = g.dist_mm;
        }
        if self.anode_dist_mm - last < MIN_GAP_MM - 1e-9 {
            errors.push("Anode zu nah am äußersten Gitter.".into());
        }

        // Space-charge current through the control grid plane.
        let first = self.grids.first();
        let next_dist = self.grids.get(1).map_or(self.anode_dist_mm, |g| g.dist_mm);
        let (mu, perveance, ex, kp) = match first {
            None => {
                let d = self.anode_dist_mm * 1e-3;
                (1.0, CHILD * area_m2 / (d * d), 1.5, 1.0)
            }
            Some(g1) => {
                let d1 = g1.dist_mm.max(1e-3);
                let mu = grid_mu(next_dist - d1, g1.pitch_mm, g1.wire_um);
                let spacing = 1.0 + (next_dist / d1).powf(4.0 / 3.0) / mu;
                let perveance = CHILD * area_m2 / (d1 * 1e-3).powi(2) / spacing.powf(1.5);
                // Coarse grids leave "islands" of emission: softer cut-off, lower exponent.
                let island = g1.pitch_mm / d1;
                let ex = (1.5 - 0.1 * island.min(2.5)).clamp(1.2, 1.5);
                let width = t / 11_600.0 + 250.0 / mu * (0.08 + 0.05 * island.min(4.0));
                (mu, perveance, ex, 250.0 / width)
            }
        };

        // Koren's 2·E^ex/kg1 matches Child's G·E^1.5 at a typical effective voltage.
        let e_ref: f64 = 3.0;
        let child_at = perveance * e_ref.powf(1.5);
        let mut tube = Tube {
            name: self.name.clone(),
            kind,
            mu,
            ex,
            kg1: 2.0 * e_ref.powf(ex) / child_at,
            kp,
            kvb: 300.0,
            kg2: 0.0,
            kink: 0.0,
            ..Tube::default()
        };
        let mut screen_share = 0.0;
        if kind.has_screen() {
            let g2 = &self.grids[1];
            let mut s = (1.6 * g2.wire_um / 1000.0 / g2.pitch_mm).clamp(0.03, 0.6);
            if self.beam_plates {
                s *= 0.4; // screen wires hide behind the control-grid wires
            }
            screen_share = s;
            tube.kg1 = PI * e_ref.powf(ex) / ((1.0 - s) * child_at);
            tube.kg2 = e_ref.powf(ex) / (s * child_at);
            let d2a = self.anode_dist_mm - g2.dist_mm;
            tube.kvb = if self.beam_plates { 4.0 + 2.5 * d2a } else { 10.0 + 8.0 * d2a };
            let delta = self.anode.secondary();
            tube.kink = match (kind, self.beam_plates) {
                (Kind::Tetrode, false) => 0.8 * delta,
                (_, true) => 0.05 * delta,
                _ => 0.0,
            };
        }

        // Emission (Richardson) and heating (radiation plus end losses), per system.
        let (a_r, work) = self.cathode.richardson();
        let j = a_r * t * t * (-work / (K_EV * t)).exp();
        tube.i_sat = j * area_cm2;
        let p_sys = self.cathode.emissivity() * SIGMA * t.powi(4) * area_m2 * 1.15;
        tube.heater_w = p_sys * self.systems as f64;
        tube.systems = self.systems;

        // Plate dissipation.
        let anode_area_cm2 = 2.0 * PI * ra * len / 100.0;
        let (cooling, life_factor) = self.envelope.factors();
        let mut loading = self.anode.loading();
        if self.anode == AnodeMaterial::Copper && matches!(self.envelope, Envelope::Glass | Envelope::HardGlass) {
            loading = 1.0;
            warnings.push("Kupferanode bringt nur als Außenanode im Metall- oder Keramikkolben etwas.".into());
        }
        tube.pa_max = anode_area_cm2 * loading * cooling * if self.fins { 1.6 } else { 1.0 };

        // Capacitances.
        let r1 = rk + first.map_or(0.0, |g| g.dist_mm);
        let r2 = rk + next_dist;
        match kind {
            Kind::Diode => {
                tube.c_out = coax_pf(rk, ra, len) + LEAD_PF;
            }
            Kind::Triode => {
                tube.c_in = coax_pf(rk, r1, len) + LEAD_PF;
                tube.c_ga = 0.6 * coax_pf(r1, ra, len) + LEAD_PF;
                tube.c_out = coax_pf(rk, ra, len) / mu + LEAD_PF;
            }
            Kind::Tetrode | Kind::Pentode => {
                tube.c_in = coax_pf(rk, r1, len) + 0.6 * coax_pf(r1, r2, len) + LEAD_PF;
                tube.c_ga = 0.01 * coax_pf(r1, ra, len);
                tube.c_out = coax_pf(r2, ra, len) + LEAD_PF;
            }
        }

        // Electron transit time to the control grid at about 3 V.
        let v = (2.0 * 1.602e-19 * 3.0 / 9.109e-31f64).sqrt();
        let d1 = first.map_or(self.anode_dist_mm, |g| g.dist_mm) * 1e-3;
        let transit_mhz = 1.0 / (2.0 * PI * 3.0 * d1 / v) / 1e6;

        // Life.
        let (life0, scale) = self.cathode.life();
        let (_, _, nominal) = self.cathode.temp_range();
        tube.life_h = life0 * (-(t - nominal) / scale).exp() * life_factor * if self.special_quality { 5.0 } else { 1.0 };

        // Grids near a hot filament run hot.
        let grid_temp_k = 0.45 * t + 150.0;
        for g in &self.grids {
            if grid_temp_k > g.material.max_temp() {
                warnings.push(format!("{} aus {}: wird bei {:.0} K zu heiß und sendet selbst Elektronen aus.", g.role.name(), g.material.name(), grid_temp_k));
            }
        }
        if tube.i_sat < 3e-3 {
            warnings.push("Die Kathode liefert kaum Strom – größer machen oder heißer heizen.".into());
        }
        if mu > 250.0 {
            warnings.push("Sehr hoher Verstärkungsfaktor: winzige Gitterspannungen sperren die Röhre.".into());
        }
        if tube.heater_w > 30.0 {
            warnings.push(format!("Heizleistung {:.0} W – das ist ein Heizofen.", tube.heater_w));
        }
        if kind == Kind::Tetrode && !self.beam_plates {
            warnings.push("Tetrode ohne Bremsgitter: Sekundärelektronen erzeugen den Tetrodenknick.".into());
        }

        // Pins.
        let required = self.required_pins();
        if required.len() > self.socket.pins() {
            errors.push(format!("Der Sockel hat {} Stifte, die Röhre braucht {}.", self.socket.pins(), required.len()));
        }
        let heaters = self.pins.iter().filter(|p| **p == Pin::Heater).count();
        if heaters < 2 {
            errors.push("Die Heizung braucht zwei Stifte.".into());
        }
        for p in required.iter().filter(|p| **p != Pin::Heater) {
            if !self.pins.contains(p) {
                errors.push(format!("Anschluss fehlt: {}.", p.long_name(self.systems)));
            }
        }

        Report {
            heater_a: tube.heater_w / self.heater_v,
            emission_ma: tube.i_sat * 1e3,
            tube,
            mu,
            perveance,
            cathode_area_cm2: area_cm2,
            anode_area_cm2,
            transit_mhz,
            screen_share,
            grid_temp_k,
            errors,
            warnings,
        }
    }
}

fn design(name: &str, systems: u32, cathode_d_mm: f64, length_mm: f64, grids: Vec<Grid>, anode_dist_mm: f64, anode: AnodeMaterial, socket: Socket) -> ValveDesign {
    let mut d = ValveDesign {
        name: name.into(),
        systems,
        cathode: CathodeType::Oxide,
        cathode_temp_k: 1050.0,
        cathode_d_mm,
        length_mm,
        grids,
        anode_dist_mm,
        anode,
        fins: false,
        beam_plates: false,
        envelope: Envelope::Glass,
        heater_v: 6.3,
        special_quality: false,
        socket,
        pins: Vec::new(),
    };
    d.auto_pins();
    d
}

fn grid(role: GridRole, dist_mm: f64, wire_um: f64, pitch_mm: f64) -> Grid {
    Grid { role, dist_mm, wire_um, pitch_mm, material: GridMaterial::Molybdenum, to_cathode: role == GridRole::Suppressor }
}

/// Built-in design templates, modelled loosely on well-known tubes.
pub fn presets() -> Vec<ValveDesign> {
    use GridRole::*;
    let mut v = vec![
        design("ECC83-Nachbau (Vorverstärker)", 2, 1.2, 10.5, vec![grid(Control, 0.2, 50.0, 0.2)], 1.5, AnodeMaterial::BlackNickel, Socket::Noval9),
        design("ECC82-Nachbau (Treiber)", 2, 1.2, 10.5, vec![grid(Control, 0.15, 80.0, 0.5)], 1.5, AnodeMaterial::BlackNickel, Socket::Noval9),
        design("5965-Nachbau (Rechnerröhre)", 2, 1.3, 11.0, vec![grid(Control, 0.12, 30.0, 0.18)], 1.1, AnodeMaterial::BlackNickel, Socket::Noval9),
        design("EF86-Nachbau (Pentode)", 1, 1.2, 10.0, vec![grid(Control, 0.2, 40.0, 0.17), grid(Screen, 0.7, 60.0, 0.5), grid(Suppressor, 1.2, 80.0, 1.2)], 2.2, AnodeMaterial::Nickel, Socket::Noval9),
        design("Tetrode ohne Bremsgitter", 1, 1.2, 10.0, vec![grid(Control, 0.2, 40.0, 0.17), grid(Screen, 0.7, 60.0, 0.5)], 2.2, AnodeMaterial::Nickel, Socket::Noval9),
        design("6L6-Nachbau (Strahltetrode)", 1, 2.4, 25.0, vec![grid(Control, 0.35, 80.0, 0.6), grid(Screen, 1.1, 90.0, 1.0), grid(Suppressor, 2.0, 100.0, 2.0)], 5.0, AnodeMaterial::BlackNickel, Socket::Octal8),
        design("EAA91-Nachbau (Doppeldiode)", 2, 1.0, 6.0, vec![], 0.4, AnodeMaterial::Nickel, Socket::Miniature7),
    ];
    // The 5965 is a long-life computer tube.
    v[2].special_quality = true;
    // A beam tetrode: beam plates instead of a wound suppressor.
    v[5].beam_plates = true;
    v[5].fins = true;
    for d in &mut v {
        d.auto_pins();
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    fn find(name: &str) -> Report {
        presets().into_iter().find(|d| d.name.contains(name)).unwrap().report()
    }

    #[test]
    fn presets_build_without_errors() {
        for d in presets() {
            let r = d.report();
            assert!(r.errors.is_empty(), "{}: {:?}", d.name, r.errors);
            assert!(r.tube.is_valid(), "{}: {:?}", d.name, r.tube);
        }
    }

    #[test]
    fn triode_templates_land_near_their_models() {
        let ecc83 = find("ECC83");
        assert!((70.0..140.0).contains(&ecc83.mu), "mu {}", ecc83.mu);
        let ia = ecc83.tube.plate_current(250.0, -2.0, 0.0);
        assert!((0.5e-3..2.5e-3).contains(&ia), "ia {ia}");
        assert!((1.2..2.6).contains(&ecc83.tube.heater_w), "heater {}", ecc83.tube.heater_w);
        let ecc82 = find("ECC82");
        assert!((12.0..35.0).contains(&ecc82.mu), "mu {}", ecc82.mu);
        let ia = ecc82.tube.plate_current(250.0, -8.5, 0.0);
        assert!((5e-3..20e-3).contains(&ia), "ia {ia}");
    }

    #[test]
    fn computer_tube_switches_faster_and_lives_longer() {
        let (fast, audio) = (find("5965"), find("ECC83"));
        assert!(fast.tube.max_clock_khz() > 2.0 * audio.tube.max_clock_khz());
        assert!(fast.tube.life_h > 3.0 * audio.tube.life_h);
    }

    #[test]
    fn denser_grid_raises_mu_and_hotter_cathode_trades_life_for_emission() {
        let base = presets().remove(0);
        let dense = ValveDesign { grids: vec![Grid { pitch_mm: 0.12, ..base.grids[0].clone() }], ..base.clone() };
        assert!(dense.report().mu > base.report().mu * 1.3);
        let hot = ValveDesign { cathode_temp_k: 1150.0, ..base.clone() };
        let (r0, r1) = (base.report(), hot.report());
        assert!(r1.emission_ma > 2.0 * r0.emission_ma);
        assert!(r1.tube.life_h < r0.tube.life_h / 3.0);
        assert!(r1.tube.heater_w > r0.tube.heater_w);
    }

    #[test]
    fn suppressor_removes_the_kink_and_beam_plates_sharpen_the_knee() {
        let tetrode = find("Tetrode");
        assert!(tetrode.tube.kink > 0.3);
        assert_eq!(find("EF86").tube.kink, 0.0);
        assert!(find("6L6").tube.kvb < find("EF86").tube.kvb);
    }

    #[test]
    fn broken_designs_are_reported() {
        let mut d = presets().remove(0);
        d.grids[0].dist_mm = 0.01;
        d.grids[0].pitch_mm = 0.05;
        d.socket = Socket::Nuvistor5;
        d.pins = vec![Pin::Free; 5];
        let r = d.report();
        assert!(r.errors.len() >= 4, "{:?}", r.errors);
    }

    #[test]
    fn auto_pins_fit_and_suppressor_to_cathode_saves_a_pin() {
        let mut d = find_design("EF86");
        assert_eq!(d.required_pins().len(), 6);
        d.grids[2].to_cathode = false;
        assert_eq!(d.required_pins().len(), 7);
        d.auto_pins();
        assert!(d.report().errors.is_empty());
    }

    fn find_design(name: &str) -> ValveDesign {
        presets().into_iter().find(|d| d.name.contains(name)).unwrap()
    }
}
