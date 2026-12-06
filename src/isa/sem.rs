//! The little language that says what an instruction does, e.g. `A = A + M[a]; C = carry`.
//!
//! Statements, separated by `;` or new lines:
//!   `ziel = ausdruck`, `if bedingung then anweisung [else anweisung]`, `if bedingung { … } else { … }`,
//!   `halt`, `out x` (Zahl drucken), `outc x` (Zeichen drucken).
//! Targets: registers, flags, `PC`, `M[adresse]`, `R[nummer]`.
//! Values: numbers (`42`, `0x2A`, `0b101`), registers, flags, `PC`, `M[…]`, `R[…]`, `IN` (switches),
//!   `carry` (bit that fell out of the last register or memory write), the operand fields
//!   `a` (address), `n` (number), `r` and `s` (register numbers), and `msb(x)`, `signed(x)`.
//! Operators like C: `+ - * / % & | ^ ~ << >> == != < <= > >= && || !`.
use super::Format;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Var {
    Reg(usize),
    Flag(usize),
    Pc,
    In,
    Carry,
    /// Operand field: 'a', 'n', 'r' or 's'.
    Field(char),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    And,
    Or,
    Xor,
    Shl,
    Shr,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    LAnd,
    LOr,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum UnOp {
    Neg,
    Not,
    LNot,
    Msb,
    Signed,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Expr {
    Num(i64),
    Var(Var),
    Mem(Box<Expr>),
    RegAt(Box<Expr>),
    Un(UnOp, Box<Expr>),
    Bin(BinOp, Box<Expr>, Box<Expr>),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Target {
    Reg(usize),
    Flag(usize),
    Pc,
    Mem(Expr),
    RegAt(Expr),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Stmt {
    Assign(Target, Expr),
    If(Expr, Vec<Stmt>, Vec<Stmt>),
    Halt,
    Out(Expr),
    OutC(Expr),
}

/// Words with a fixed meaning; registers and flags may not use them.
pub const RESERVED: [&str; 17] = ["PC", "M", "R", "IN", "a", "n", "r", "s", "carry", "if", "then", "else", "halt", "out", "outc", "msb", "signed"];

/// What the names in a semantics text refer to.
pub struct Names<'a> {
    pub registers: &'a [String],
    pub flags: &'a [String],
    pub format: Format,
}

#[derive(Clone, Debug, PartialEq)]
enum Tok {
    Num(i64),
    Ident(String),
    Op(&'static str),
    Sep,
}

const OPS: [&str; 30] = ["==", "!=", "<=", ">=", "<<", ">>", "&&", "||", "+", "-", "*", "/", "%", "&", "|", "^", "~", "!", "<", ">", "=", "(", ")", "[", "]", "{", "}", ";", ",", "\n"];

fn lex(src: &str) -> Result<Vec<Tok>, String> {
    let mut toks = Vec::new();
    let mut rest = src;
    while let Some(c) = rest.chars().next() {
        if rest.starts_with("//") {
            rest = rest.find('\n').map_or("", |i| &rest[i..]);
        } else if c == '\n' || c == ';' {
            toks.push(Tok::Sep);
            rest = &rest[1..];
        } else if c.is_whitespace() {
            rest = &rest[c.len_utf8()..];
        } else if c.is_ascii_digit() {
            let end = rest.find(|ch: char| !ch.is_ascii_alphanumeric() && ch != '_').unwrap_or(rest.len());
            let text = rest[..end].replace('_', "");
            let value = if let Some(h) = text.strip_prefix("0x").or_else(|| text.strip_prefix("0X")) {
                i64::from_str_radix(h, 16)
            } else if let Some(b) = text.strip_prefix("0b").or_else(|| text.strip_prefix("0B")) {
                i64::from_str_radix(b, 2)
            } else {
                text.parse()
            };
            toks.push(Tok::Num(value.map_err(|_| format!("„{}“ ist keine Zahl", &rest[..end]))?));
            rest = &rest[end..];
        } else if c.is_alphabetic() || c == '_' {
            let end = rest.find(|ch: char| !ch.is_alphanumeric() && ch != '_').unwrap_or(rest.len());
            toks.push(Tok::Ident(rest[..end].to_string()));
            rest = &rest[end..];
        } else if let Some(op) = OPS.iter().find(|op| rest.starts_with(**op)) {
            toks.push(Tok::Op(op));
            rest = &rest[op.len()..];
        } else {
            return Err(format!("Zeichen „{c}“ verstehe ich nicht"));
        }
    }
    Ok(toks)
}

struct Parser<'a> {
    toks: Vec<Tok>,
    pos: usize,
    names: &'a Names<'a>,
}

/// Binary operators from loosest to tightest binding.
const LEVELS: [&[(&str, BinOp)]; 10] = [
    &[("||", BinOp::LOr)],
    &[("&&", BinOp::LAnd)],
    &[("|", BinOp::Or)],
    &[("^", BinOp::Xor)],
    &[("&", BinOp::And)],
    &[("==", BinOp::Eq), ("!=", BinOp::Ne)],
    &[("<=", BinOp::Le), (">=", BinOp::Ge), ("<", BinOp::Lt), (">", BinOp::Gt)],
    &[("<<", BinOp::Shl), (">>", BinOp::Shr)],
    &[("+", BinOp::Add), ("-", BinOp::Sub)],
    &[("*", BinOp::Mul), ("/", BinOp::Div), ("%", BinOp::Rem)],
];

impl Parser<'_> {
    fn peek(&self) -> Option<&Tok> {
        self.toks.get(self.pos)
    }

    fn is_op(&self, op: &str) -> bool {
        matches!(self.peek(), Some(Tok::Op(o)) if *o == op)
    }

    fn expect_op(&mut self, op: &str) -> Result<(), String> {
        if self.is_op(op) {
            self.pos += 1;
            Ok(())
        } else {
            Err(format!("„{op}“ erwartet{}", self.near()))
        }
    }

    fn is_word(&self, w: &str) -> bool {
        matches!(self.peek(), Some(Tok::Ident(i)) if i == w)
    }

    fn near(&self) -> String {
        match self.peek() {
            Some(Tok::Ident(i)) => format!(" bei „{i}“"),
            Some(Tok::Num(n)) => format!(" bei „{n}“"),
            Some(Tok::Op(o)) => format!(" bei „{o}“"),
            Some(Tok::Sep) | None => " am Zeilenende".into(),
        }
    }

    fn skip_seps(&mut self) {
        while self.peek() == Some(&Tok::Sep) {
            self.pos += 1;
        }
    }

    /// Statements until `}` (when `braced`) or the end.
    fn block(&mut self, braced: bool) -> Result<Vec<Stmt>, String> {
        let mut out = Vec::new();
        loop {
            self.skip_seps();
            match self.peek() {
                None if braced => return Err("„}“ fehlt".into()),
                None => return Ok(out),
                Some(Tok::Op("}")) if braced => {
                    self.pos += 1;
                    return Ok(out);
                }
                _ => out.push(self.stmt()?),
            }
            if !matches!(self.peek(), None | Some(Tok::Sep) | Some(Tok::Op("}"))) {
                return Err(format!("Neue Anweisung erst nach „;“ oder Zeilenumbruch{}", self.near()));
            }
        }
    }

    /// One statement, or a braced block after `then`/`else`.
    fn branch(&mut self) -> Result<Vec<Stmt>, String> {
        if self.is_op("{") {
            self.pos += 1;
            self.block(true)
        } else {
            Ok(vec![self.stmt()?])
        }
    }

    fn stmt(&mut self) -> Result<Stmt, String> {
        if self.is_word("if") {
            self.pos += 1;
            let cond = self.expr()?;
            if self.is_word("then") {
                self.pos += 1;
            } else if !self.is_op("{") {
                return Err(format!("Nach der Bedingung kommt „then“ oder „{{“{}", self.near()));
            }
            let yes = self.branch()?;
            // `else` may follow on the next line.
            let save = self.pos;
            self.skip_seps();
            let no = if self.is_word("else") {
                self.pos += 1;
                self.branch()?
            } else {
                self.pos = save;
                Vec::new()
            };
            return Ok(Stmt::If(cond, yes, no));
        }
        for (word, make) in [("out", Stmt::Out as fn(Expr) -> Stmt), ("outc", Stmt::OutC)] {
            if self.is_word(word) {
                self.pos += 1;
                return Ok(make(self.expr()?));
            }
        }
        if self.is_word("halt") {
            self.pos += 1;
            return Ok(Stmt::Halt);
        }
        let target = match self.peek().cloned() {
            Some(Tok::Ident(name)) => {
                self.pos += 1;
                match name.as_str() {
                    "M" => Target::Mem(self.index()?),
                    "R" => Target::RegAt(self.index()?),
                    "PC" => Target::Pc,
                    _ => match self.resolve(&name)? {
                        Var::Reg(i) => Target::Reg(i),
                        Var::Flag(i) => Target::Flag(i),
                        _ => return Err(format!("„{name}“ kann man nur lesen, nicht beschreiben")),
                    },
                }
            }
            _ => return Err(format!("Anweisung erwartet{}", self.near())),
        };
        if self.is_op("==") {
            return Err("Zuweisung schreibt man mit einem „=“".into());
        }
        self.expect_op("=")?;
        Ok(Stmt::Assign(target, self.expr()?))
    }

    fn index(&mut self) -> Result<Expr, String> {
        self.expect_op("[")?;
        let e = self.expr()?;
        self.expect_op("]")?;
        Ok(e)
    }

    fn resolve(&self, name: &str) -> Result<Var, String> {
        let n = self.names;
        if let Some(i) = n.registers.iter().position(|r| r == name) {
            return Ok(Var::Reg(i));
        }
        if let Some(i) = n.flags.iter().position(|f| f == name) {
            return Ok(Var::Flag(i));
        }
        let f = n.format;
        match name {
            "PC" => Ok(Var::Pc),
            "IN" => Ok(Var::In),
            "carry" => Ok(Var::Carry),
            "a" if f.field_is_addr() => Ok(Var::Field('a')),
            "n" if f.has_field() && !f.field_is_addr() => Ok(Var::Field('n')),
            "r" if f.regs() >= 1 => Ok(Var::Field('r')),
            "s" if f.regs() == 2 => Ok(Var::Field('s')),
            "a" | "n" | "r" | "s" => Err(format!("Das Befehlsformat „{}“ hat kein Feld „{name}“", f.name())),
            _ => Err(format!("Unbekannter Name „{name}“")),
        }
    }

    fn expr(&mut self) -> Result<Expr, String> {
        self.binary(0)
    }

    fn binary(&mut self, level: usize) -> Result<Expr, String> {
        if level == LEVELS.len() {
            return self.unary();
        }
        let mut left = self.binary(level + 1)?;
        'outer: loop {
            for (text, op) in LEVELS[level] {
                if self.is_op(text) {
                    self.pos += 1;
                    let right = self.binary(level + 1)?;
                    left = Expr::Bin(*op, Box::new(left), Box::new(right));
                    continue 'outer;
                }
            }
            return Ok(left);
        }
    }

    fn unary(&mut self) -> Result<Expr, String> {
        for (text, op) in [("-", UnOp::Neg), ("~", UnOp::Not), ("!", UnOp::LNot)] {
            if self.is_op(text) {
                self.pos += 1;
                return Ok(Expr::Un(op, Box::new(self.unary()?)));
            }
        }
        match self.peek().cloned() {
            Some(Tok::Num(n)) => {
                self.pos += 1;
                Ok(Expr::Num(n))
            }
            Some(Tok::Op("(")) => {
                self.pos += 1;
                let e = self.expr()?;
                self.expect_op(")")?;
                Ok(e)
            }
            Some(Tok::Ident(name)) => {
                self.pos += 1;
                match name.as_str() {
                    "M" => Ok(Expr::Mem(Box::new(self.index()?))),
                    "R" => Ok(Expr::RegAt(Box::new(self.index()?))),
                    "msb" | "signed" => {
                        self.expect_op("(")?;
                        let e = self.expr()?;
                        self.expect_op(")")?;
                        Ok(Expr::Un(if name == "msb" { UnOp::Msb } else { UnOp::Signed }, Box::new(e)))
                    }
                    _ => Ok(Expr::Var(self.resolve(&name)?)),
                }
            }
            _ => Err(format!("Wert erwartet{}", self.near())),
        }
    }
}

pub fn parse(src: &str, names: &Names) -> Result<Vec<Stmt>, String> {
    let mut p = Parser { toks: lex(src)?, pos: 0, names };
    let out = p.block(false)?;
    if p.peek().is_some() {
        return Err(format!("Unerwartetes Zeichen{}", p.near()));
    }
    Ok(out)
}

/// Hardware an instruction needs, for the tube count.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Uses {
    pub adder: bool,
    /// Logic kinds as bits: AND, OR, XOR, NOT.
    pub logic: u8,
    pub shift: bool,
    pub mul: bool,
    pub div: bool,
    pub compare: bool,
    pub statements: u32,
    pub mem_accesses: u32,
}

pub fn uses(stmts: &[Stmt]) -> Uses {
    fn expr(e: &Expr, u: &mut Uses) {
        match e {
            Expr::Num(_) | Expr::Var(_) => {}
            Expr::Mem(i) => {
                u.mem_accesses += 1;
                expr(i, u);
            }
            Expr::RegAt(i) => expr(i, u),
            Expr::Un(op, x) => {
                match op {
                    UnOp::Neg => u.adder = true,
                    UnOp::Not => u.logic |= 8,
                    _ => {}
                }
                expr(x, u);
            }
            Expr::Bin(op, a, b) => {
                match op {
                    BinOp::Add | BinOp::Sub | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => u.adder = true,
                    BinOp::Mul => u.mul = true,
                    BinOp::Div | BinOp::Rem => u.div = true,
                    BinOp::And => u.logic |= 1,
                    BinOp::Or => u.logic |= 2,
                    BinOp::Xor => u.logic |= 4,
                    BinOp::Shl | BinOp::Shr => u.shift = true,
                    BinOp::Eq | BinOp::Ne => u.compare = true,
                    BinOp::LAnd | BinOp::LOr => {}
                }
                expr(a, u);
                expr(b, u);
            }
        }
    }
    fn walk(stmts: &[Stmt], u: &mut Uses) {
        for s in stmts {
            u.statements += 1;
            match s {
                Stmt::Assign(t, e) => {
                    match t {
                        Target::Mem(i) => {
                            u.mem_accesses += 1;
                            expr(i, u);
                        }
                        Target::RegAt(i) => expr(i, u),
                        _ => {}
                    }
                    expr(e, u);
                }
                Stmt::If(c, a, b) => {
                    expr(c, u);
                    walk(a, u);
                    walk(b, u);
                }
                Stmt::Out(e) | Stmt::OutC(e) => expr(e, u),
                Stmt::Halt => {}
            }
        }
    }
    let mut u = Uses::default();
    walk(stmts, &mut u);
    u
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(format: Format) -> (Vec<String>, Vec<String>, Format) {
        (vec!["A".into(), "B".into()], vec!["Z".into(), "C".into()], format)
    }

    fn p(src: &str, format: Format) -> Result<Vec<Stmt>, String> {
        let (r, f, fmt) = names(format);
        parse(src, &Names { registers: &r, flags: &f, format: fmt })
    }

    #[test]
    fn precedence_and_statements() {
        let s = p("A = A + M[a] * 2; C = carry\nif Z then PC = a else halt", Format::Addr).unwrap();
        assert_eq!(s.len(), 3);
        let Stmt::Assign(Target::Reg(0), Expr::Bin(BinOp::Add, _, right)) = &s[0] else { panic!("{:?}", s[0]) };
        assert!(matches!(**right, Expr::Bin(BinOp::Mul, _, _)));
        assert!(matches!(&s[2], Stmt::If(_, yes, no) if yes.len() == 1 && no == &vec![Stmt::Halt]));
        let s = p("if A == 0 {\n  B = 1\n  out B\n}\nelse { outc 65 }", Format::None).unwrap();
        assert!(matches!(&s[0], Stmt::If(_, yes, no) if yes.len() == 2 && no.len() == 1));
    }

    #[test]
    fn helpful_errors() {
        assert!(p("A = n", Format::Addr).unwrap_err().contains("kein Feld"));
        assert!(p("X = 1", Format::None).unwrap_err().contains("Unbekannter"));
        assert!(p("A == 1", Format::None).unwrap_err().contains("einem „=“"));
        assert!(p("IN = 3", Format::None).unwrap_err().contains("nur lesen"));
        assert!(p("if Z { A = 1", Format::None).unwrap_err().contains("}"));
        assert!(p("A = 1 B = 2", Format::None).is_err());
        assert!(p("A = 0x1G", Format::None).is_err());
    }

    #[test]
    fn counts_hardware() {
        let s = p("A = A * M[a]; M[a] = A & 3 ^ B; C = A < B", Format::Addr).unwrap();
        let u = uses(&s);
        assert!(u.mul && u.adder && !u.div);
        assert_eq!((u.logic.count_ones(), u.mem_accesses, u.statements), (2, 2, 3));
    }
}
