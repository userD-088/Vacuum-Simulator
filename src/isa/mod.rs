//! Instruction-set designer: word size, memory, registers, flags and instructions with their meaning,
//! and what a tube machine with that instruction set would cost.
pub mod asm;
pub mod cpu;
pub mod presets;
pub mod sem;

use crate::analog::tubes::Tube;
use sem::{Names, Stmt, RESERVED};
use serde::{Deserialize, Serialize};

pub const MIN_WORD: u32 = 4;
pub const MAX_WORD: u32 = 32;
pub const MIN_MEMORY: usize = 16;
pub const MAX_MEMORY: usize = 65_536;
pub const MAX_CYCLES: u32 = 1000;

pub fn mask(bits: u32) -> u64 {
    if bits >= 64 { u64::MAX } else { (1u64 << bits) - 1 }
}

pub fn is_ident(s: &str) -> bool {
    s.chars().next().is_some_and(|c| c.is_alphabetic() || c == '_') && s.chars().all(|c| c.is_alphanumeric() || c == '_')
}

/// `src` with every whole word `old` replaced by `new`.
fn replace_word(src: &str, old: &str, new: &str) -> String {
    let mut out = String::with_capacity(src.len());
    let mut rest = src;
    while let Some(c) = rest.chars().next() {
        let end = if c.is_alphanumeric() || c == '_' { rest.find(|ch: char| !ch.is_alphanumeric() && ch != '_').unwrap_or(rest.len()) } else { c.len_utf8() };
        out.push_str(if &rest[..end] == old { new } else { &rest[..end] });
        rest = &rest[end..];
    }
    out
}

/// Bits needed to number `n` things (at least 1).
pub fn bits_for(n: usize) -> u32 {
    if n <= 2 { 1 } else { usize::BITS - (n - 1).leading_zeros() }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum MemoryTech {
    Williams,
    DelayLine,
    Drum,
    Core,
    TubeRegisters,
}

impl MemoryTech {
    pub const ALL: [MemoryTech; 5] = [MemoryTech::Williams, MemoryTech::DelayLine, MemoryTech::Drum, MemoryTech::Core, MemoryTech::TubeRegisters];

    pub fn name(self) -> &'static str {
        match self {
            MemoryTech::Williams => "Williams-Röhre",
            MemoryTech::DelayLine => "Quecksilber-Laufzeitspeicher",
            MemoryTech::Drum => "Magnettrommel",
            MemoryTech::Core => "Magnetkernspeicher",
            MemoryTech::TubeRegisters => "Röhren-Flipflops",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            MemoryTech::Williams => "Bits als Leuchtpunkte auf einer Bildröhre (1948). Schneller Zugriff, aber viele Röhren pro Bildschirm und empfindlich.",
            MemoryTech::DelayLine => "Bits laufen als Schallwellen durch Quecksilber (1949). Wenig Röhren, aber man muss warten, bis das Wort vorbeikommt.",
            MemoryTech::Drum => "Bits auf einer rotierenden Magnettrommel. Sehr billig und groß, aber langsam.",
            MemoryTech::Core => "Winzige Ferritringe, die ihre Magnetisierung behalten (ab 1953). Schnell, zuverlässig, behält die Daten beim Ausschalten.",
            MemoryTech::TubeRegisters => "Jedes Bit ein Röhren-Flipflop wie bei der ENIAC. Am schnellsten – und ein Meer aus Röhren.",
        }
    }
}

/// Operands of an instruction.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Format {
    None,
    Addr,
    Imm,
    Reg,
    RegAddr,
    RegImm,
    RegReg,
}

impl Format {
    pub const ALL: [Format; 7] = [Format::None, Format::Addr, Format::Imm, Format::Reg, Format::RegAddr, Format::RegImm, Format::RegReg];

    pub fn name(self) -> &'static str {
        match self {
            Format::None => "ohne Operand",
            Format::Addr => "Adresse a",
            Format::Imm => "Zahl n",
            Format::Reg => "Register r",
            Format::RegAddr => "Register r, Adresse a",
            Format::RegImm => "Register r, Zahl n",
            Format::RegReg => "Register r, Register s",
        }
    }

    /// How the operands look in assembler.
    pub fn example(self) -> &'static str {
        match self {
            Format::None => "",
            Format::Addr => "a",
            Format::Imm => "#n",
            Format::Reg => "r",
            Format::RegAddr => "r, a",
            Format::RegImm => "r, #n",
            Format::RegReg => "r, s",
        }
    }

    pub fn regs(self) -> u32 {
        match self {
            Format::Reg | Format::RegAddr | Format::RegImm => 1,
            Format::RegReg => 2,
            _ => 0,
        }
    }

    /// Has an address or number field.
    pub fn has_field(self) -> bool {
        matches!(self, Format::Addr | Format::Imm | Format::RegAddr | Format::RegImm)
    }

    pub fn field_is_addr(self) -> bool {
        matches!(self, Format::Addr | Format::RegAddr)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Register {
    pub name: String,
    pub bits: u32,
    #[serde(default)]
    pub description: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Flag {
    pub name: String,
    #[serde(default)]
    pub description: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Instruction {
    pub mnemonic: String,
    pub format: Format,
    pub semantics: String,
    /// Clock cycles of the arithmetic and control unit, memory accesses come on top.
    pub cycles: u32,
    #[serde(default)]
    pub description: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Program {
    pub name: String,
    pub source: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Isa {
    pub name: String,
    pub word_bits: u32,
    /// Memory words per instruction (1 or 2).
    pub instr_words: u32,
    pub memory_words: usize,
    pub memory: MemoryTech,
    /// Tube the logic is built from.
    pub tube: String,
    pub clock_khz: f64,
    pub registers: Vec<Register>,
    pub flags: Vec<Flag>,
    /// The opcode is the position in this list.
    pub instructions: Vec<Instruction>,
    pub programs: Vec<Program>,
}

impl Default for Isa {
    fn default() -> Self {
        presets::presets().remove(0)
    }
}

/// Bits of an instruction from the top: opcode, register fields, then the address or number field.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layout {
    pub total: u32,
    pub opcode: u32,
    pub reg: u32,
}

impl Layout {
    pub fn field_bits(&self, f: Format) -> u32 {
        if f.has_field() { self.total.saturating_sub(self.opcode + f.regs() * self.reg) } else { 0 }
    }

    pub fn opcode(&self, word: u64) -> u64 {
        word >> (self.total - self.opcode) & mask(self.opcode)
    }

    /// Register numbers r and s and the address or number field.
    pub fn fields(&self, word: u64, f: Format) -> (u64, u64, u64) {
        let below = self.total - self.opcode;
        let r = if f.regs() >= 1 { word >> (below - self.reg) & mask(self.reg) } else { 0 };
        let s = if f.regs() == 2 { word >> (below - 2 * self.reg) & mask(self.reg) } else { 0 };
        (r, s, word & mask(self.field_bits(f)))
    }

    pub fn encode(&self, op: usize, f: Format, r: u64, s: u64, field: u64) -> u64 {
        let below = self.total - self.opcode;
        let mut w = (op as u64) << below;
        if f.regs() >= 1 {
            w |= (r & mask(self.reg)) << (below - self.reg);
        }
        if f.regs() == 2 {
            w |= (s & mask(self.reg)) << (below - 2 * self.reg);
        }
        w | field & mask(self.field_bits(f))
    }
}

/// What the machine costs and how fast it is.
pub struct Stats {
    /// Tube envelopes per unit.
    pub sections: Vec<(&'static str, u32)>,
    pub tubes: u32,
    pub systems: u32,
    pub power_kw: f64,
    pub access_us: f64,
    pub instr_us: f64,
    pub ops_per_s: f64,
    pub mtbf_h: f64,
    pub cabinets: u32,
    pub max_clock_khz: f64,
}

/// Triode systems per register bit (flip-flop plus gating), per adder bit and so on.
const REG_BIT: u32 = 4;
const ADDER_BIT: u32 = 16;
const LOGIC_BIT: u32 = 4;
const SHIFT_BIT: u32 = 4;
const TUBES_PER_CABINET: u32 = 400;

impl Isa {
    /// A small accumulator machine to start a new design from.
    pub fn minimal(name: &str) -> Isa {
        let ins = |m: &str, format, semantics: &str, cycles, description: &str| Instruction { mnemonic: m.into(), format, semantics: semantics.into(), cycles, description: description.into() };
        Isa {
            name: name.into(),
            word_bits: 12,
            instr_words: 1,
            memory_words: 256,
            memory: MemoryTech::Williams,
            tube: "12AU7".into(),
            clock_khz: 500.0,
            registers: vec![Register { name: "A".into(), bits: 12, description: "Akkumulator".into() }],
            flags: Vec::new(),
            instructions: vec![
                ins("HLT", Format::None, "halt", 1, "Anhalten"),
                ins("LDA", Format::Addr, "A = M[a]", 2, "A := Speicher[a]"),
                ins("STA", Format::Addr, "M[a] = A", 2, "Speicher[a] := A"),
                ins("ADD", Format::Addr, "A = A + M[a]", 14, "A := A + Speicher[a]"),
                ins("JMP", Format::Addr, "PC = a", 1, "Springe nach a"),
                ins("JZ", Format::Addr, "if A == 0 then PC = a", 1, "Springe nach a, wenn A = 0"),
                ins("OUT", Format::None, "out signed(A)", 2, "A drucken"),
            ],
            programs: Vec::new(),
        }
    }

    /// Why register or flag `old` cannot be called `name`; None if it can.
    pub fn name_problem(&self, name: &str, old: &str) -> Option<&'static str> {
        let taken = self.registers.iter().map(|r| &r.name).chain(self.flags.iter().map(|f| &f.name)).any(|n| n != old && n.eq_ignore_ascii_case(name));
        if !is_ident(name) {
            Some("nur Buchstaben, Ziffern und _, vorne ein Buchstabe")
        } else if RESERVED.contains(&name) {
            Some("das Wort hat in der Befehlssprache schon eine Bedeutung")
        } else if taken {
            Some("den Namen gibt es schon")
        } else {
            None
        }
    }

    /// Renames a register or flag, in what every instruction does and in the example programs too.
    pub fn rename(&mut self, old: &str, new: &str) {
        for name in self.registers.iter_mut().map(|r| &mut r.name).chain(self.flags.iter_mut().map(|f| &mut f.name)) {
            if name == old {
                *name = new.into();
            }
        }
        for text in self.instructions.iter_mut().map(|i| &mut i.semantics).chain(self.programs.iter_mut().map(|p| &mut p.source)) {
            *text = replace_word(text, old, new);
        }
    }

    pub fn layout(&self) -> Layout {
        Layout { total: self.word_bits * self.instr_words, opcode: bits_for(self.instructions.len()), reg: bits_for(self.registers.len()) }
    }

    pub fn addr_bits(&self) -> u32 {
        bits_for(self.memory_words)
    }

    pub fn names(&self) -> (Vec<String>, Vec<String>) {
        (self.registers.iter().map(|r| r.name.clone()).collect(), self.flags.iter().map(|f| f.name.clone()).collect())
    }

    /// Parses one instruction's semantics.
    pub fn parse(&self, i: usize) -> Result<Vec<Stmt>, String> {
        let (registers, flags) = self.names();
        let ins = &self.instructions[i];
        sem::parse(&ins.semantics, &Names { registers: &registers, flags: &flags, format: ins.format })
    }

    /// Errors stop the machine from being built; warnings are worth a look.
    pub fn check(&self) -> (Vec<String>, Vec<String>) {
        let mut errors = Vec::new();
        let mut warnings = Vec::new();
        let mut seen: Vec<String> = Vec::new();
        for (kind, name) in self.registers.iter().map(|r| ("Register", &r.name)).chain(self.flags.iter().map(|f| ("Flag", &f.name))) {
            if !is_ident(name) {
                errors.push(format!("{kind} „{name}“: nur Buchstaben, Ziffern und _, vorne ein Buchstabe."));
            } else if RESERVED.contains(&name.as_str()) {
                errors.push(format!("{kind} „{name}“: das Wort ist schon vergeben."));
            } else if seen.contains(&name.to_uppercase()) {
                errors.push(format!("Den Namen „{name}“ gibt es doppelt."));
            }
            seen.push(name.to_uppercase());
        }
        for r in &self.registers {
            if !(1..=MAX_WORD).contains(&r.bits) {
                errors.push(format!("Register {}: 1 bis {MAX_WORD} Bit.", r.name));
            }
        }
        if self.instructions.is_empty() {
            errors.push("Der Befehlssatz braucht mindestens einen Befehl.".into());
        }
        let l = self.layout();
        let mut mnemonics: Vec<String> = Vec::new();
        let mut halts = false;
        for (i, ins) in self.instructions.iter().enumerate() {
            let m = &ins.mnemonic;
            if !is_ident(m) || m.eq_ignore_ascii_case("DAT") {
                errors.push(format!("Befehl „{m}“: Name aus Buchstaben und Ziffern (DAT ist reserviert)."));
            } else if mnemonics.contains(&m.to_uppercase()) {
                errors.push(format!("Den Befehl {m} gibt es doppelt."));
            }
            mnemonics.push(m.to_uppercase());
            let need = l.opcode + ins.format.regs() * l.reg + ins.format.has_field() as u32;
            if need > l.total {
                errors.push(format!("{m}: braucht {need} Bit, ein Befehl hat aber nur {} – mehr Wortbreite oder zwei Wörter je Befehl.", l.total));
            } else if ins.format.field_is_addr() && l.field_bits(ins.format) < self.addr_bits() {
                let fb = l.field_bits(ins.format);
                warnings.push(format!("{m}: Das Adressfeld hat nur {fb} Bit und erreicht nur {} von {} Wörtern.", 1u64 << fb, self.memory_words));
            }
            if ins.format.regs() > 0 && self.registers.is_empty() {
                errors.push(format!("{m}: braucht ein Register, es gibt aber keins."));
            }
            match self.parse(i) {
                Ok(code) => {
                    if code.is_empty() {
                        warnings.push(format!("{m} tut nichts."));
                    }
                    halts |= contains_halt(&code);
                }
                Err(e) => errors.push(format!("{m}: {e}")),
            }
        }
        if !self.instructions.is_empty() && !halts {
            warnings.push("Kein Befehl enthält „halt“ – Programme können nie anhalten.".into());
        }
        (errors, warnings)
    }

    /// Clamps values from the editor or a save file into a buildable range.
    pub fn sanitize(&mut self) {
        self.word_bits = self.word_bits.clamp(MIN_WORD, MAX_WORD);
        self.instr_words = self.instr_words.clamp(1, 2);
        self.memory_words = self.memory_words.clamp(MIN_MEMORY, MAX_MEMORY).next_power_of_two();
        self.clock_khz = if self.clock_khz.is_finite() { self.clock_khz.clamp(1.0, 100_000.0) } else { 100.0 };
        for r in &mut self.registers {
            r.bits = r.bits.clamp(1, MAX_WORD);
        }
        for i in &mut self.instructions {
            i.cycles = i.cycles.clamp(1, MAX_CYCLES);
        }
    }

    pub fn stats(&self, tube: &Tube) -> Stats {
        let w = self.word_bits;
        let addr = self.addr_bits();
        let l = self.layout();
        let words = self.memory_words as u32;
        let bits = words * w;
        let uses: Vec<sem::Uses> = (0..self.instructions.len()).map(|i| self.parse(i).map(|c| sem::uses(&c)).unwrap_or_default()).collect();
        let any = |f: fn(&sem::Uses) -> bool| uses.iter().any(f);
        let register_bits: u32 = self.registers.iter().map(|r| r.bits).sum::<u32>() + self.flags.len() as u32 + l.total + w + addr;
        let mut alu = 0;
        if any(|u| u.adder) {
            alu += ADDER_BIT * w;
        }
        alu += LOGIC_BIT * w * uses.iter().fold(0, |m, u| m | u.logic).count_ones();
        if any(|u| u.shift) {
            alu += SHIFT_BIT * w;
        }
        if any(|u| u.compare) {
            alu += 2 * w;
        }
        let statements: u32 = uses.iter().map(|u| u.statements).sum();
        let mut systems = vec![
            ("Register & Flags", REG_BIT * register_bits),
            ("Befehlszähler", (REG_BIT + 2) * addr),
            ("Rechenwerk", alu),
            ("Steuerwerk", 300 + 20 * self.instructions.len() as u32 + 8 * statements),
        ];
        if any(|u| u.mul) {
            systems.push(("Multiplizierwerk", 8 * w + 160));
        }
        if any(|u| u.div) {
            systems.push(("Dividierwerk", 12 * w + 240));
        }
        let max_clock = tube.max_clock_khz().max(1.0);
        let clock = self.clock_khz.min(max_clock);
        let (memory, extra_w, access_us) = match self.memory {
            MemoryTech::Williams => {
                let crts = bits.div_ceil(1024);
                (2 * (crts * 41 + 120), crts as f64 * 30.0, 12.0)
            }
            MemoryTech::DelayLine => {
                let lines = bits.div_ceil(576);
                // Average wait: half a circulation of 576 bits at the clock rate.
                (2 * (lines * 12 + 150), lines as f64 * 60.0, 288.0 / clock * 1e3)
            }
            // 3000 rpm: 20 ms per turn, half a turn on average.
            MemoryTech::Drum => (2 * (4 * w + 200), 1500.0, 10_000.0),
            MemoryTech::Core => {
                let side = (words as f64).sqrt().ceil() as u32;
                (4 * 2 * side + 6 * w + 100, 200.0, 8.0)
            }
            MemoryTech::TubeRegisters => (REG_BIT * bits + 2 * words, 0.0, 2.0 / clock * 1e3),
        };
        systems.push(("Speicher", memory));
        systems.push(("Ein-/Ausgabe", 200));
        systems.push(("Takt & Netzteil", 120));
        let per = tube.systems.max(1);
        let sections: Vec<(&'static str, u32)> = systems.iter().map(|(n, s)| (*n, s.div_ceil(per))).collect();
        let tubes: u32 = sections.iter().map(|s| s.1).sum();
        let total_systems: u32 = systems.iter().map(|s| s.1).sum();
        // A logic stage conducts about half the time.
        let plate_w = tube.plate_current(150.0, 0.0, 150.0) * 150.0 * 0.5;
        let power_w = tubes as f64 * tube.heater_w + total_systems as f64 * plate_w + extra_w;
        let times: Vec<f64> = self.instructions.iter().zip(&uses).map(|(i, u)| i.cycles as f64 / clock * 1e3 + (self.instr_words + u.mem_accesses) as f64 * access_us).collect();
        let instr_us = if times.is_empty() { 1.0 } else { times.iter().sum::<f64>() / times.len() as f64 };
        Stats {
            sections,
            tubes,
            systems: total_systems,
            power_kw: power_w / 1e3,
            access_us,
            instr_us,
            ops_per_s: 1e6 / instr_us,
            mtbf_h: tube.life_h / tubes.max(1) as f64,
            cabinets: tubes.div_ceil(TUBES_PER_CABINET),
            max_clock_khz: max_clock,
        }
    }
}

fn contains_halt(code: &[Stmt]) -> bool {
    code.iter().any(|s| match s {
        Stmt::Halt => true,
        Stmt::If(_, a, b) => contains_halt(a) || contains_halt(b),
        _ => false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analog::tubes::catalog;

    #[test]
    fn presets_are_clean() {
        for isa in presets::presets() {
            let (errors, warnings) = isa.check();
            assert!(errors.is_empty(), "{}: {errors:?}", isa.name);
            assert!(warnings.is_empty(), "{}: {warnings:?}", isa.name);
        }
        assert!(Isa::minimal("x").check().0.is_empty());
    }

    #[test]
    fn layout_packs_fields_from_the_top() {
        let l = Layout { total: 16, opcode: 5, reg: 3 };
        let w = l.encode(21, Format::RegReg, 4, 2, 0);
        assert_eq!(l.opcode(w), 21);
        assert_eq!(l.fields(w, Format::RegReg), (4, 2, 0));
        let w = l.encode(1, Format::RegAddr, 3, 0, 200);
        assert_eq!(l.field_bits(Format::RegAddr), 8);
        assert_eq!(l.fields(w, Format::RegAddr), (3, 0, 200));
        assert_eq!((bits_for(16), bits_for(17), bits_for(5), bits_for(1)), (4, 5, 3, 1));
    }

    #[test]
    fn renaming_follows_into_the_instructions() {
        let mut isa = presets::presets().remove(0);
        assert_eq!(isa.name_problem("a", "A"), Some("das Wort hat in der Befehlssprache schon eine Bedeutung"));
        assert!(isa.name_problem("1X", "A").is_some());
        assert_eq!(isa.name_problem("Akku", "A"), None);
        isa.rename("A", "Akku");
        assert_eq!(isa.instructions[3].semantics, "Akku = Akku + M[a]");
        assert!(isa.check().0.is_empty());
        let mut rx = presets::presets().remove(2);
        rx.rename("R0", "AX");
        for p in &rx.programs {
            assert!(asm::assemble(&p.source, &rx).is_ok(), "{}", p.name);
        }
    }

    #[test]
    fn bad_designs_are_reported() {
        let mut isa = Isa::minimal("x");
        isa.registers.push(Register { name: "PC".into(), bits: 8, description: String::new() });
        isa.registers.push(Register { name: "a".into(), bits: 8, description: String::new() });
        isa.instructions[1].semantics = "A = M[n]".into();
        isa.instructions.push(isa.instructions[0].clone());
        isa.word_bits = 4;
        let (errors, _) = isa.check();
        assert!(errors.len() >= 4, "{errors:?}");
    }

    #[test]
    fn memory_tech_trades_speed_for_tubes() {
        let tube = &catalog()[2];
        let with = |memory| Isa { memory, ..presets::presets().remove(0) }.stats(tube);
        let (crt, drum, flipflops) = (with(MemoryTech::Williams), with(MemoryTech::Drum), with(MemoryTech::TubeRegisters));
        assert!(crt.ops_per_s > 50.0 * drum.ops_per_s);
        assert!(crt.tubes > drum.tubes);
        assert!(flipflops.tubes > 3 * crt.tubes);
        assert!((500..5000).contains(&crt.tubes), "{}", crt.tubes);
    }
}
