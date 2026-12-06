//! Two-pass assembler for any instruction set from the designer.
//! Line: `[marke:] BEFEHL [operanden]` or `[marke:] DAT wert, "text", …`; `;` starts a comment.
//! Values: decimal, 0x hex, 0b binary, 'z' characters, labels and sums like `tabelle+3`.
//! Mnemonics, registers and labels ignore upper and lower case.
use super::{mask, Isa};
use std::collections::HashMap;

#[derive(Debug, PartialEq)]
pub struct AsmError {
    pub line: usize,
    pub msg: String,
}

/// Byte index of the first `c` outside quotes.
fn find_outside(s: &str, c: char) -> Option<usize> {
    let mut quote = None;
    for (i, ch) in s.char_indices() {
        match quote {
            Some(q) if ch == q => quote = None,
            Some(_) => {}
            None if ch == '"' || ch == '\'' => quote = Some(ch),
            None if ch == c => return Some(i),
            None => {}
        }
    }
    None
}

fn split_outside(s: &str, c: char) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut rest = s;
    while let Some(i) = find_outside(rest, c) {
        parts.push(rest[..i].trim());
        rest = &rest[i + c.len_utf8()..];
    }
    parts.push(rest.trim());
    parts
}

fn is_ident(s: &str) -> bool {
    s.chars().next().is_some_and(|c| c.is_alphabetic() || c == '_') && s.chars().all(|c| c.is_alphanumeric() || c == '_')
}

/// Latin-1 code, as the teletype prints it.
fn latin1(c: char) -> Result<i64, String> {
    if (c as u32) < 256 { Ok(c as i64) } else { Err(format!("Das Zeichen „{c}“ hat der Fernschreiber nicht")) }
}

/// The characters of a `"text"` item.
fn string_item(item: &str) -> Option<Result<Vec<i64>, String>> {
    let inner = item.strip_prefix('"')?;
    Some(match inner.strip_suffix('"') {
        Some(text) => text.chars().map(latin1).collect(),
        None => Err(format!("Beim Text {item} fehlt das schließende \"")),
    })
}

/// Sum of numbers, characters and labels joined by + and -.
fn eval(expr: &str, labels: &HashMap<String, i64>) -> Result<i64, String> {
    let mut rest = expr.trim();
    if rest.is_empty() {
        return Err("Wert fehlt".into());
    }
    let mut total = 0i64;
    let mut sign = 1;
    loop {
        loop {
            rest = rest.trim_start();
            if let Some(r) = rest.strip_prefix('-') {
                sign = -sign;
                rest = r;
            } else if let Some(r) = rest.strip_prefix('+') {
                rest = r;
            } else {
                break;
            }
        }
        let (value, r) = term(rest, labels)?;
        total = total.wrapping_add(sign * value);
        rest = r.trim_start();
        sign = match rest.chars().next() {
            None => return Ok(total),
            Some('+') => 1,
            Some('-') => -1,
            Some(_) => return Err(format!("„{rest}“ verstehe ich nicht")),
        };
        rest = &rest[1..];
    }
}

fn term<'a>(s: &'a str, labels: &HashMap<String, i64>) -> Result<(i64, &'a str), String> {
    if let Some(r) = s.strip_prefix('\'') {
        let mut chars = r.chars();
        let c = chars.next().ok_or("Zeichen in ' ' fehlt")?;
        let rest = chars.as_str().strip_prefix('\'').ok_or("Beim Zeichen fehlt das schließende '")?;
        return Ok((latin1(c)?, rest));
    }
    if s.starts_with('#') {
        return Err("„#“ steht nur vor Zahlen-Operanden (Format „Zahl n“)".into());
    }
    let end = s.find(|c: char| !c.is_alphanumeric() && c != '_').unwrap_or(s.len());
    let (t, rest) = s.split_at(end);
    if t.is_empty() {
        return Err(format!("Wert erwartet bei „{s}“"));
    }
    let up = t.to_uppercase();
    let value = if !t.starts_with(|c: char| c.is_ascii_digit()) {
        labels.get(&up).copied().ok_or_else(|| format!("Unbekannte Marke „{t}“"))
    } else if let Some(h) = up.strip_prefix("0X") {
        i64::from_str_radix(h, 16).map_err(|_| format!("„{t}“ ist keine Hex-Zahl"))
    } else if let Some(b) = up.strip_prefix("0B") {
        i64::from_str_radix(b, 2).map_err(|_| format!("„{t}“ ist keine Binärzahl"))
    } else {
        t.parse().map_err(|_| format!("„{t}“ ist keine Zahl"))
    };
    Ok((value?, rest))
}

pub fn assemble(src: &str, isa: &Isa) -> Result<Vec<u64>, AsmError> {
    let err = |line: usize, msg: String| AsmError { line: line + 1, msg };
    if let Some(e) = isa.check().0.into_iter().next() {
        return Err(AsmError { line: 0, msg: format!("Der Befehlssatz hat Fehler: {e}") });
    }
    let mut labels = HashMap::new();
    let mut stmts = Vec::new();
    let mut size = 0;
    for (ln, raw) in src.lines().enumerate() {
        let mut text = raw[..find_outside(raw, ';').unwrap_or(raw.len())].trim();
        if let Some(i) = find_outside(text, ':') {
            let label = text[..i].trim();
            if !is_ident(label) {
                return Err(err(ln, format!("Ungültige Marke „{label}“")));
            }
            if labels.insert(label.to_uppercase(), size as i64).is_some() {
                return Err(err(ln, format!("Marke „{label}“ gibt es doppelt")));
            }
            text = text[i + 1..].trim();
        }
        if text.is_empty() {
            continue;
        }
        let (name, args) = text.split_once(char::is_whitespace).map_or((text, ""), |(a, b)| (a, b.trim()));
        let name = name.to_uppercase();
        size += if name == "DAT" {
            split_outside(args, ',').iter().map(|item| string_item(item).map_or(Ok(1), |chars| chars.map(|c| c.len()))).sum::<Result<usize, String>>().map_err(|m| err(ln, m))?
        } else {
            isa.instr_words as usize
        };
        if size > isa.memory_words {
            return Err(err(ln, format!("Programm zu groß: {size} Wörter, der Speicher hat nur {}", isa.memory_words)));
        }
        stmts.push((ln, name, args));
    }

    let layout = isa.layout();
    let w = isa.word_bits;
    let mut out = Vec::with_capacity(size);
    for (ln, name, args) in stmts {
        let value = |arg: &str| eval(arg, &labels).map_err(|m| err(ln, m));
        if name == "DAT" {
            for item in split_outside(args, ',') {
                if let Some(chars) = string_item(item) {
                    out.extend(chars.map_err(|m| err(ln, m))?.into_iter().map(|c| c as u64));
                    continue;
                }
                let v = value(item)?;
                if v < -(1i64 << (w - 1)) || v > mask(w) as i64 {
                    return Err(err(ln, format!("Zahl {v} passt nicht in {w} Bit")));
                }
                out.push(v as u64 & mask(w));
            }
            continue;
        }
        let Some(op) = isa.instructions.iter().position(|i| i.mnemonic.eq_ignore_ascii_case(&name)) else {
            return Err(err(ln, format!("Unbekannter Befehl „{name}“")));
        };
        let ins = &isa.instructions[op];
        let f = ins.format;
        let ops = if args.is_empty() { Vec::new() } else { split_outside(args, ',') };
        let want = f.regs() as usize + f.has_field() as usize;
        if ops.len() != want {
            return Err(err(ln, if want == 0 { format!("{} hat keine Operanden", ins.mnemonic) } else { format!("So schreibt man den Befehl: {} {}", ins.mnemonic, f.example()) }));
        }
        let reg = |s: &str| {
            isa.registers.iter().position(|r| r.name.eq_ignore_ascii_case(s)).map(|i| i as u64).ok_or_else(|| {
                let all: Vec<&str> = isa.registers.iter().map(|r| r.name.as_str()).collect();
                err(ln, format!("„{s}“ ist kein Register (es gibt {})", all.join(", ")))
            })
        };
        let r = if f.regs() >= 1 { reg(ops[0])? } else { 0 };
        let s = if f.regs() == 2 { reg(ops[1])? } else { 0 };
        let fb = layout.field_bits(f);
        let field = if !f.has_field() {
            0
        } else if f.field_is_addr() {
            let v = value(ops[want - 1])?;
            if !(0..=mask(fb) as i64).contains(&v) {
                return Err(err(ln, format!("Adresse {v} passt nicht ins {fb}-Bit-Adressfeld (0…{})", mask(fb))));
            }
            v as u64
        } else {
            let arg = ops[want - 1];
            let v = value(arg.strip_prefix('#').unwrap_or(arg))?;
            if v < -(1i64 << (fb - 1)) || v > mask(fb) as i64 {
                return Err(err(ln, format!("Zahl {v} passt nicht ins {fb}-Bit-Zahlenfeld")));
            }
            v as u64 & mask(fb)
        };
        let word = layout.encode(op, f, r, s, field);
        let n = isa.instr_words;
        out.extend((0..n).map(|k| word >> ((n - 1 - k) * w) & mask(w)));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::isa::{presets::presets, Format};

    fn vr1() -> Isa {
        presets().remove(0)
    }

    #[test]
    fn labels_numbers_and_sums() {
        let src = "start: LDA wert ; Kommentar\n  ADD wert+1\n  jmp START\nwert: DAT -1\n DAT 0x10\n DAT 0b11";
        assert_eq!(assemble(src, &vr1()).unwrap(), vec![0x1003, 0x3004, 0x8000, 0xFFFF, 0x10, 3]);
    }

    #[test]
    fn errors_name_the_line() {
        let isa = vr1();
        assert_eq!(assemble("LDA 1\nFOO 2", &isa).unwrap_err().line, 2);
        assert_eq!(assemble("LDA nix", &isa).unwrap_err().line, 1);
        assert_eq!(assemble("LDI 4096", &isa).unwrap_err().line, 1);
        assert_eq!(assemble("DAT 0\nDAT 0\nDAT 0", &Isa { memory_words: 2, ..isa.clone() }).unwrap_err().line, 3);
        assert!(assemble("OUT 3", &isa).is_err());
        assert!(assemble("a: HLT\nA: HLT", &isa).is_err());
        assert!(assemble("LDA #3", &isa).unwrap_err().msg.contains('#'));
    }

    #[test]
    fn registers_text_and_two_word_instructions() {
        let isa = presets().into_iter().find(|i| i.name == "RX-8").unwrap();
        let p = assemble("x: LDI r1, #'A'\n MOV R2, R1\n DAT \"a;b, c:\", 'z', x+1\n DAT -1", &isa).unwrap();
        assert_eq!(p.len(), 4 + 7 + 2 + 1);
        assert_eq!(&p[4..], &[b'a' as u64, b';' as u64, b'b' as u64, b',' as u64, b' ' as u64, b'c' as u64, b':' as u64, b'z' as u64, 1, 255]);
        let l = isa.layout();
        let ldi = isa.instructions.iter().position(|i| i.mnemonic == "LDI").unwrap();
        assert_eq!(p[0] << 8 | p[1], l.encode(ldi, Format::RegImm, 1, 0, 65));
        assert!(assemble("MOV R1", &isa).unwrap_err().msg.contains("MOV r, s"));
        assert!(assemble("MOV R1, X9", &isa).unwrap_err().msg.contains("kein Register"));
        assert!(assemble("DAT \"offen", &isa).is_err());
    }
}
