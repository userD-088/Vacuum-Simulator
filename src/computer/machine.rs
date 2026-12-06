//! Accumulator machine in the style of the early 1950s.
//! Word = 4-bit opcode + (word_bits - 4)-bit operand, two's complement data.

pub const MNEMONICS: [&str; 16] = [
    "HLT", "LDA", "STA", "ADD", "SUB", "AND", "XOR", "LDI", "JMP", "JZ", "JN", "SHL", "SHR", "MUL", "IN", "OUT",
];

/// What the opcodes do, for the help panel.
pub const DESCRIPTIONS: [&str; 16] = [
    "Anhalten",
    "Akku := Speicher[a]",
    "Speicher[a] := Akku",
    "Akku := Akku + Speicher[a]",
    "Akku := Akku − Speicher[a]",
    "Akku := Akku UND Speicher[a]",
    "Akku := Akku XOR Speicher[a]",
    "Akku := Zahl n",
    "Springe nach a",
    "Springe nach a, wenn Akku = 0",
    "Springe nach a, wenn Akku negativ",
    "Akku um n Bit nach links schieben",
    "Akku um n Bit nach rechts schieben",
    "Akku := Akku × Speicher[a] (Multiplizierwerk)",
    "Akku := Eingabeschalter",
    "Akku auf dem Fernschreiber drucken",
];

pub const MUL: u64 = 13;
/// Teletype paper kept in memory.
const MAX_OUTPUT: usize = 10_000;

#[derive(Clone, Debug, PartialEq)]
pub enum Status {
    Ready,
    Halted,
    Error(String),
}

/// Where a burnt-out tube sits.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Loc {
    Acc,
    Mem(usize),
}

/// A bit stuck at a value because its flip-flop tube died.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fault {
    pub loc: Loc,
    pub bit: u32,
    pub stuck_at: bool,
}

#[derive(Clone, Debug)]
pub struct Machine {
    pub word_bits: u32,
    pub has_mul: bool,
    pub mem: Vec<u64>,
    pub acc: u64,
    pub pc: usize,
    pub ir: u64,
    pub switches: u64,
    pub output: Vec<i64>,
    pub status: Status,
    pub steps: u64,
    pub faults: Vec<Fault>,
    rng: u64,
}

impl Machine {
    pub fn new(word_bits: u32, mem_words: usize, has_mul: bool) -> Self {
        assert!((6..=32).contains(&word_bits), "word length {word_bits}");
        assert!(mem_words >= 1 && mem_words <= 1 << (word_bits - 4), "memory {mem_words}");
        Machine {
            word_bits,
            has_mul,
            mem: vec![0; mem_words],
            acc: 0,
            pc: 0,
            ir: 0,
            switches: 0,
            output: Vec::new(),
            status: Status::Ready,
            steps: 0,
            faults: Vec::new(),
            rng: 0x9E37_79B9_7F4A_7C15,
        }
    }

    pub fn mask(&self) -> u64 {
        (1u64 << self.word_bits) - 1
    }

    pub fn operand_bits(&self) -> u32 {
        self.word_bits - 4
    }

    pub fn signed(&self, x: u64) -> i64 {
        let x = x & self.mask();
        if x >> (self.word_bits - 1) == 1 { x as i64 - (1i64 << self.word_bits) } else { x as i64 }
    }

    pub fn decode(&self, word: u64) -> (u64, u64) {
        (word >> self.operand_bits() & 0xF, word & ((1 << self.operand_bits()) - 1))
    }

    /// "ADD 42" style text for a memory word.
    pub fn disassemble(&self, word: u64) -> String {
        let (op, arg) = self.decode(word);
        match op {
            0 | 14 | 15 => MNEMONICS[op as usize].to_string(),
            _ => format!("{} {arg}", MNEMONICS[op as usize]),
        }
    }

    /// Loads a program and clears registers and output. Burnt-out tubes stay burnt out.
    pub fn load(&mut self, program: &[u64]) -> Result<(), String> {
        if program.len() > self.mem.len() {
            return Err(format!("Programm hat {} Wörter, Speicher nur {}", program.len(), self.mem.len()));
        }
        let fresh = Machine::new(self.word_bits, self.mem.len(), self.has_mul);
        *self = Machine { switches: self.switches, rng: self.rng, faults: std::mem::take(&mut self.faults), ..fresh };
        self.mem[..program.len()].copy_from_slice(program);
        self.apply_faults();
        Ok(())
    }

    fn mem_index(&self, a: u64) -> Result<usize, String> {
        if (a as usize) < self.mem.len() {
            Ok(a as usize)
        } else {
            Err(format!("Adresse {a} gibt es nicht (nur {} Wörter Speicher)", self.mem.len()))
        }
    }

    pub fn step(&mut self) {
        if self.status != Status::Ready {
            return;
        }
        if let Err(e) = self.exec() {
            self.status = Status::Error(e);
        }
        self.steps += 1;
        self.apply_faults();
    }

    fn exec(&mut self) -> Result<(), String> {
        let m = self.mask();
        self.ir = self.mem[self.pc];
        let (op, arg) = self.decode(self.ir);
        self.pc = (self.pc + 1) % self.mem.len();
        let read = |s: &Self| s.mem_index(arg).map(|i| s.mem[i]);
        match op {
            0 => self.status = Status::Halted,
            1 => self.acc = read(self)?,
            2 => {
                let i = self.mem_index(arg)?;
                self.mem[i] = self.acc;
            }
            3 => self.acc = self.acc.wrapping_add(read(self)?) & m,
            4 => self.acc = self.acc.wrapping_sub(read(self)?) & m,
            5 => self.acc &= read(self)?,
            6 => self.acc ^= read(self)?,
            7 => self.acc = arg,
            8 => self.pc = self.mem_index(arg)?,
            9 if self.acc == 0 => self.pc = self.mem_index(arg)?,
            10 if self.acc >> (self.word_bits - 1) == 1 => self.pc = self.mem_index(arg)?,
            9 | 10 => {}
            11 => self.acc = if arg >= 64 { 0 } else { (self.acc << arg) & m },
            12 => self.acc = if arg >= 64 { 0 } else { self.acc >> arg },
            MUL if !self.has_mul => return Err("MUL: Dieser Rechner hat kein Multiplizierwerk".into()),
            MUL => self.acc = self.acc.wrapping_mul(read(self)?) & m,
            14 => self.acc = self.switches & m,
            15 => {
                if self.output.len() >= MAX_OUTPUT {
                    self.output.drain(..MAX_OUTPUT / 2);
                }
                self.output.push(self.signed(self.acc));
            }
            _ => unreachable!(),
        }
        Ok(())
    }

    fn apply_faults(&mut self) {
        for f in self.faults.clone() {
            let slot = match f.loc {
                Loc::Acc => &mut self.acc,
                Loc::Mem(i) => &mut self.mem[i],
            };
            if f.stuck_at { *slot |= 1 << f.bit } else { *slot &= !(1 << f.bit) }
        }
    }

    fn random(&mut self) -> u64 {
        // xorshift64
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 7;
        self.rng ^= self.rng << 17;
        self.rng
    }

    /// True with probability `p`.
    pub fn chance(&mut self, p: f64) -> bool {
        ((self.random() >> 11) as f64 / (1u64 << 53) as f64) < p
    }

    /// Burns out one random register or memory tube. Returns a description.
    pub fn break_random_tube(&mut self) -> String {
        let bit = (self.random() % self.word_bits as u64) as u32;
        let stuck_at = self.random() % 2 == 1;
        let r = self.random() as usize % (self.mem.len() + 4);
        let (loc, place) = if r < 4 { (Loc::Acc, "Akkumulator".to_string()) } else { (Loc::Mem(r - 4), format!("Speicherwort {}", r - 4)) };
        self.faults.push(Fault { loc, bit, stuck_at });
        self.apply_faults();
        format!("Röhre durchgebrannt: {place}, Bit {bit} hängt auf {}", stuck_at as u8)
    }

    pub fn repair(&mut self) {
        self.faults.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn op(m: &Machine, op: u64, arg: u64) -> u64 {
        op << m.operand_bits() | arg
    }

    #[test]
    fn arithmetic_wraps_and_signs() {
        let mut m = Machine::new(8, 16, false);
        let p = [op(&m, 1, 5), op(&m, 4, 6), op(&m, 15, 0), op(&m, 0, 0), 0, 3, 5];
        m.load(&p).unwrap();
        for _ in 0..10 {
            m.step();
        }
        assert_eq!(m.status, Status::Halted);
        assert_eq!(m.output, vec![-2]); // 3 - 5 in 8-bit two's complement
        assert_eq!(m.acc, 0xFE);
    }

    #[test]
    fn missing_multiplier_and_bad_address_stop_the_machine() {
        let mut m = Machine::new(8, 16, false);
        m.load(&[op(&m, MUL, 0)]).unwrap();
        m.step();
        assert!(matches!(m.status, Status::Error(_)));

        let mut m = Machine::new(16, 16, true);
        m.load(&[op(&m, 1, 100)]).unwrap();
        assert!(m.load(&[0; 17]).is_err());
        m.step();
        assert!(matches!(m.status, Status::Error(_)));
    }

    #[test]
    fn stuck_bit_survives_writes_until_repair() {
        let mut m = Machine::new(16, 16, true);
        m.faults.push(Fault { loc: Loc::Acc, bit: 0, stuck_at: true });
        m.load(&[op(&m, 7, 4), op(&m, 7, 4)]).unwrap();
        m.step();
        assert_eq!(m.acc, 5, "reloading does not fix a dead tube");
        m.repair();
        m.step();
        assert_eq!(m.acc, 4);
    }
}
