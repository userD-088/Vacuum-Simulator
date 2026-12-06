//! A machine that runs any instruction set from the designer.
use super::sem::{BinOp, Expr, Stmt, Target, UnOp, Var};
use super::{mask, Format, Isa, Layout};
use std::sync::Arc;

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
    Reg(usize),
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
pub struct Cpu {
    pub isa: Isa,
    pub layout: Layout,
    code: Arc<Vec<Vec<Stmt>>>,
    pub regs: Vec<u64>,
    pub flags: Vec<bool>,
    pub pc: usize,
    /// Last instruction, all its words.
    pub ir: u64,
    pub mem: Vec<u64>,
    pub switches: u64,
    pub output: Vec<String>,
    line_open: bool,
    pub status: Status,
    pub steps: u64,
    pub cycles: u64,
    pub accesses: u64,
    pub faults: Vec<Fault>,
    carry: bool,
    /// r, s and the address or number field of the running instruction.
    fields: [u64; 3],
    rng: u64,
}

impl Cpu {
    /// Builds the machine; fails if the design has errors.
    pub fn new(isa: &Isa) -> Result<Self, String> {
        if let Some(e) = isa.check().0.into_iter().next() {
            return Err(e);
        }
        let code = (0..isa.instructions.len()).map(|i| isa.parse(i)).collect::<Result<Vec<_>, _>>()?;
        Ok(Cpu {
            isa: isa.clone(),
            layout: isa.layout(),
            code: Arc::new(code),
            regs: vec![0; isa.registers.len()],
            flags: vec![false; isa.flags.len()],
            pc: 0,
            ir: 0,
            mem: vec![0; isa.memory_words],
            switches: 0,
            output: Vec::new(),
            line_open: false,
            status: Status::Ready,
            steps: 0,
            cycles: 0,
            accesses: 0,
            faults: Vec::new(),
            carry: false,
            fields: [0; 3],
            rng: 0x9E37_79B9_7F4A_7C15,
        })
    }

    pub fn word_mask(&self) -> u64 {
        mask(self.isa.word_bits)
    }

    /// Two's complement reading of a word.
    pub fn signed(&self, x: u64) -> i64 {
        let w = self.isa.word_bits;
        let x = x & self.word_mask();
        if x >> (w - 1) == 1 { x as i64 - (1i64 << w) } else { x as i64 }
    }

    /// Loads a program and clears registers and output. Burnt-out tubes stay burnt out.
    pub fn load(&mut self, program: &[u64]) -> Result<(), String> {
        if program.len() > self.mem.len() {
            return Err(format!("Programm hat {} Wörter, der Speicher nur {}", program.len(), self.mem.len()));
        }
        self.regs.fill(0);
        self.flags.fill(false);
        self.mem.fill(0);
        self.mem[..program.len()].copy_from_slice(program);
        self.pc = 0;
        self.ir = 0;
        self.output.clear();
        self.line_open = false;
        self.status = Status::Ready;
        (self.steps, self.cycles, self.accesses) = (0, 0, 0);
        self.carry = false;
        self.apply_faults();
        Ok(())
    }

    /// The instruction starting at `addr`, its words joined.
    pub fn instruction_at(&self, addr: usize) -> u64 {
        (0..self.isa.instr_words as usize).fold(0, |acc, k| acc << self.isa.word_bits | self.mem[(addr + k) % self.mem.len()])
    }

    pub fn step(&mut self) {
        if self.status != Status::Ready {
            return;
        }
        if let Err(e) = self.exec_next() {
            self.status = Status::Error(e);
        }
        self.steps += 1;
        self.apply_faults();
    }

    fn exec_next(&mut self) -> Result<(), String> {
        let at = self.pc;
        self.ir = self.instruction_at(at);
        self.accesses += self.isa.instr_words as u64;
        let op = self.layout.opcode(self.ir) as usize;
        let Some(ins) = self.isa.instructions.get(op) else {
            return Err(format!("Adresse {at}: Befehlscode {op} gibt es nicht"));
        };
        let (r, s, f) = self.layout.fields(self.ir, ins.format);
        let name = ins.mnemonic.clone();
        self.fields = [r, s, f];
        self.cycles += ins.cycles as u64;
        self.pc = (at + self.isa.instr_words as usize) % self.mem.len();
        let code = Arc::clone(&self.code);
        self.exec(&code[op]).map_err(|e| format!("Adresse {at} ({name}): {e}"))
    }

    fn exec(&mut self, stmts: &[Stmt]) -> Result<(), String> {
        for s in stmts {
            if self.status != Status::Ready {
                break;
            }
            match s {
                Stmt::Assign(t, e) => {
                    let v = self.eval(e)?;
                    self.assign(t, v)?;
                }
                Stmt::If(c, yes, no) => {
                    let branch = if self.eval(c)? != 0 { yes } else { no };
                    self.exec(branch)?;
                }
                Stmt::Halt => self.status = Status::Halted,
                Stmt::Out(e) => {
                    let v = self.eval(e)?;
                    self.line_open = false;
                    self.print(v.to_string());
                }
                Stmt::OutC(e) => {
                    // Latin-1, so ä, ö, ü and ß fit into 8 bits.
                    let c = (self.eval(e)? & 0xFF) as u8;
                    if c == b'\n' {
                        if !self.line_open {
                            self.print(String::new());
                        }
                        self.line_open = false;
                    } else {
                        if !self.line_open {
                            self.print(String::new());
                            self.line_open = true;
                        }
                        self.output.last_mut().unwrap().push(c as char);
                    }
                }
            }
        }
        Ok(())
    }

    fn print(&mut self, line: String) {
        if self.output.len() >= MAX_OUTPUT {
            self.output.drain(..MAX_OUTPUT / 2);
        }
        self.output.push(line);
    }

    fn addr(&self, a: i64) -> Result<usize, String> {
        if (0..self.mem.len() as i64).contains(&a) {
            Ok(a as usize)
        } else {
            Err(format!("Adresse {a} gibt es nicht (nur {} Wörter Speicher)", self.mem.len()))
        }
    }

    fn reg_index(&self, i: i64) -> Result<usize, String> {
        if (0..self.regs.len() as i64).contains(&i) {
            Ok(i as usize)
        } else {
            Err(format!("Register Nummer {i} gibt es nicht"))
        }
    }

    fn set_reg(&mut self, i: usize, v: i64) {
        let bits = self.isa.registers[i].bits;
        self.carry = (v >> bits) & 1 == 1;
        self.regs[i] = v as u64 & mask(bits);
    }

    fn assign(&mut self, t: &Target, v: i64) -> Result<(), String> {
        match t {
            Target::Reg(i) => self.set_reg(*i, v),
            Target::RegAt(e) => {
                let i = self.eval(e)?;
                let i = self.reg_index(i)?;
                self.set_reg(i, v);
            }
            Target::Flag(i) => self.flags[*i] = v != 0,
            Target::Pc => self.pc = self.addr(v).map_err(|_| format!("Sprung nach {v}: diese Adresse gibt es nicht"))?,
            Target::Mem(e) => {
                let a = self.eval(e)?;
                let i = self.addr(a)?;
                let w = self.isa.word_bits;
                self.accesses += 1;
                self.carry = (v >> w) & 1 == 1;
                self.mem[i] = v as u64 & mask(w);
            }
        }
        Ok(())
    }

    fn eval(&mut self, e: &Expr) -> Result<i64, String> {
        Ok(match e {
            Expr::Num(n) => *n,
            Expr::Var(v) => match v {
                Var::Reg(i) => self.regs[*i] as i64,
                Var::Flag(i) => self.flags[*i] as i64,
                Var::Pc => self.pc as i64,
                Var::In => (self.switches & self.word_mask()) as i64,
                Var::Carry => self.carry as i64,
                Var::Field(c) => self.fields[match c {
                    'r' => 0,
                    's' => 1,
                    _ => 2,
                }] as i64,
            },
            Expr::Mem(a) => {
                let a = self.eval(a)?;
                let i = self.addr(a)?;
                self.accesses += 1;
                self.mem[i] as i64
            }
            Expr::RegAt(i) => {
                let i = self.eval(i)?;
                self.regs[self.reg_index(i)?] as i64
            }
            Expr::Un(op, x) => {
                let v = self.eval(x)?;
                match op {
                    UnOp::Neg => v.wrapping_neg(),
                    UnOp::Not => !v,
                    UnOp::LNot => (v == 0) as i64,
                    UnOp::Msb => (v >> (self.isa.word_bits - 1)) & 1,
                    UnOp::Signed => self.signed(v as u64),
                }
            }
            Expr::Bin(op, a, b) => {
                let x = self.eval(a)?;
                // && and || only look at the right side when they need it.
                match (op, x != 0) {
                    (BinOp::LAnd, false) => return Ok(0),
                    (BinOp::LOr, true) => return Ok(1),
                    (BinOp::LAnd | BinOp::LOr, _) => return Ok((self.eval(b)? != 0) as i64),
                    _ => {}
                }
                let y = self.eval(b)?;
                match op {
                    BinOp::Add => x.wrapping_add(y),
                    BinOp::Sub => x.wrapping_sub(y),
                    BinOp::Mul => x.wrapping_mul(y),
                    BinOp::Div | BinOp::Rem if y == 0 => return Err("Division durch null".into()),
                    BinOp::Div => x.wrapping_div(y),
                    BinOp::Rem => x.wrapping_rem(y),
                    BinOp::And => x & y,
                    BinOp::Or => x | y,
                    BinOp::Xor => x ^ y,
                    BinOp::Shl => if (0..64).contains(&y) { x.wrapping_shl(y as u32) } else { 0 },
                    BinOp::Shr => if (0..64).contains(&y) { ((x as u64) >> y) as i64 } else { 0 },
                    BinOp::Eq => (x == y) as i64,
                    BinOp::Ne => (x != y) as i64,
                    BinOp::Lt => (x < y) as i64,
                    BinOp::Le => (x <= y) as i64,
                    BinOp::Gt => (x > y) as i64,
                    BinOp::Ge => (x >= y) as i64,
                    BinOp::LAnd | BinOp::LOr => unreachable!(),
                }
            }
        })
    }

    /// "ADD R1, R2" style text for an instruction word.
    pub fn disassemble(&self, word: u64) -> String {
        let op = self.layout.opcode(word) as usize;
        let Some(ins) = self.isa.instructions.get(op) else { return format!("??? (Code {op})") };
        let (r, s, f) = self.layout.fields(word, ins.format);
        let reg = |i: u64| self.isa.registers.get(i as usize).map_or(format!("R?{i}"), |r| r.name.clone());
        let m = &ins.mnemonic;
        match ins.format {
            Format::None => m.clone(),
            Format::Addr => format!("{m} {f}"),
            Format::Imm => format!("{m} #{f}"),
            Format::Reg => format!("{m} {}", reg(r)),
            Format::RegAddr => format!("{m} {}, {f}", reg(r)),
            Format::RegImm => format!("{m} {}, #{f}", reg(r)),
            Format::RegReg => format!("{m} {}, {}", reg(r), reg(s)),
        }
    }

    fn apply_faults(&mut self) {
        for f in self.faults.clone() {
            let slot = match f.loc {
                Loc::Reg(i) if i < self.regs.len() => &mut self.regs[i],
                Loc::Mem(i) if i < self.mem.len() => &mut self.mem[i],
                _ => continue,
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
        let regs = self.regs.len();
        // Registers are busy all the time, so their tubes count four times.
        let r = self.random() as usize % (self.mem.len() + 4 * regs);
        let (loc, width, place) = if r < 4 * regs {
            let i = r / 4;
            (Loc::Reg(i), self.isa.registers[i].bits, format!("Register {}", self.isa.registers[i].name))
        } else {
            let i = r - 4 * regs;
            (Loc::Mem(i), self.isa.word_bits, format!("Speicherwort {i}"))
        };
        let bit = (self.random() % width as u64) as u32;
        let stuck_at = self.random() % 2 == 1;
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
    use crate::isa::presets::presets;

    fn vr1(word_bits: u32, memory_words: usize) -> Cpu {
        let mut isa = Isa { word_bits, memory_words, ..presets().remove(0) };
        isa.registers[0].bits = word_bits;
        Cpu::new(&isa).unwrap()
    }

    fn op(c: &Cpu, op: usize, arg: u64) -> u64 {
        c.layout.encode(op, c.isa.instructions[op].format, 0, 0, arg)
    }

    #[test]
    fn arithmetic_wraps_and_prints_signed() {
        let mut c = vr1(8, 16);
        let p = [op(&c, 1, 5), op(&c, 4, 6), op(&c, 15, 0), op(&c, 0, 0), 0, 3, 5];
        c.load(&p).unwrap();
        for _ in 0..10 {
            c.step();
        }
        assert_eq!(c.status, Status::Halted);
        assert_eq!(c.output, vec!["-2"]);
        assert_eq!(c.regs[0], 0xFE);
    }

    #[test]
    fn bad_address_and_unknown_opcode_stop_the_machine() {
        let mut c = vr1(16, 16);
        c.load(&[op(&c, 1, 100)]).unwrap();
        c.step();
        assert!(matches!(&c.status, Status::Error(e) if e.contains("100")));
        assert!(c.load(&[0; 17]).is_err());
        let mut small = Cpu::new(&Isa::minimal("x")).unwrap();
        small.load(&[7 << 9]).unwrap();
        small.step();
        assert!(matches!(&small.status, Status::Error(e) if e.contains("Befehlscode 7")));
    }

    #[test]
    fn stuck_bit_survives_writes_until_repair() {
        let mut c = vr1(16, 16);
        c.faults.push(Fault { loc: Loc::Reg(0), bit: 0, stuck_at: true });
        c.load(&[op(&c, 7, 4), op(&c, 7, 4)]).unwrap();
        c.step();
        assert_eq!(c.regs[0], 5, "reloading does not fix a dead tube");
        c.repair();
        c.step();
        assert_eq!(c.regs[0], 4);
    }

    #[test]
    fn carry_flags_stack_and_text() {
        let isa = presets().into_iter().find(|i| i.name == "RX-8").unwrap();
        let mut c = Cpu::new(&isa).unwrap();
        let src = "LDI R0, #200\nLDI R1, #100\nADD R0, R1\nPUSH R0\nPOP R2\nLDI R3, #'H'\nPUTC R3\nLDI R3, #'i'\nPUTC R3\nOUT R2\nHLT";
        c.load(&crate::isa::asm::assemble(src, &isa).unwrap()).unwrap();
        for _ in 0..20 {
            c.step();
        }
        assert_eq!(c.status, Status::Halted);
        let flag = |name: &str| c.flags[isa.flags.iter().position(|f| f.name == name).unwrap()];
        assert!(flag("C"), "200 + 100 overflows 8 bits");
        assert_eq!(c.output, vec!["Hi", "44"]);
        assert_eq!(c.regs[4], 0, "stack pointer back where it started");
        assert_eq!(c.disassemble(c.instruction_at(8)), "POP R2");
    }
}
