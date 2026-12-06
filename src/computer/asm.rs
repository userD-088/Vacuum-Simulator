//! Two-pass assembler.
//! Line: `[label:] MNEMONIC [operand]` or `[label:] DAT value`; `;` starts a comment.
//! Operands: decimal, 0x hex, 0b binary, labels, and sums like `tabelle+3`.
use super::machine::MNEMONICS;
use std::collections::HashMap;

#[derive(Debug, PartialEq)]
pub struct AsmError {
    pub line: usize,
    pub msg: String,
}

pub fn assemble(src: &str, word_bits: u32, mem_words: usize) -> Result<Vec<u64>, AsmError> {
    let err = |line: usize, msg: String| AsmError { line: line + 1, msg };
    let mut labels = HashMap::new();
    let mut stmts = Vec::new();
    for (ln, raw) in src.lines().enumerate() {
        let mut text = raw.split(';').next().unwrap().trim().to_uppercase();
        if let Some((label, rest)) = text.split_once(':') {
            let label = label.trim().to_string();
            if label.is_empty() || !label.chars().all(|c| c.is_alphanumeric() || c == '_') || label.starts_with(|c: char| c.is_ascii_digit()) {
                return Err(err(ln, format!("Ungültige Marke '{label}'")));
            }
            if labels.insert(label.clone(), stmts.len() as i64).is_some() {
                return Err(err(ln, format!("Marke '{label}' gibt es doppelt")));
            }
            text = rest.trim().to_string();
        }
        if !text.is_empty() {
            stmts.push((ln, text));
        }
    }
    if stmts.len() > mem_words {
        return Err(err(stmts[mem_words].0, format!("Programm zu groß: {} Wörter, Speicher hat nur {mem_words}", stmts.len())));
    }

    let operand_max = (1i64 << (word_bits - 4)) - 1;
    let mut out = Vec::with_capacity(stmts.len());
    for (ln, text) in stmts {
        let (name, arg) = text.split_once(char::is_whitespace).map_or((text.as_str(), ""), |(a, b)| (a, b.trim()));
        let value = |arg: &str| eval(arg, &labels).map_err(|m| err(ln, m));
        if name == "DAT" {
            let v = value(arg)?;
            if v < -(1i64 << (word_bits - 1)) || v >= 1i64 << word_bits {
                return Err(err(ln, format!("Zahl {v} passt nicht in {word_bits} Bit")));
            }
            out.push(v as u64 & ((1u64 << word_bits) - 1));
            continue;
        }
        let Some(op) = MNEMONICS.iter().position(|m| *m == name) else {
            return Err(err(ln, format!("Unbekannter Befehl '{name}'")));
        };
        let needs_arg = !matches!(name, "HLT" | "IN" | "OUT");
        let v = match (needs_arg, arg.is_empty()) {
            (true, true) => return Err(err(ln, format!("{name} braucht eine Adresse oder Zahl"))),
            (false, false) => return Err(err(ln, format!("{name} hat keinen Operanden"))),
            (true, false) => value(arg)?,
            (false, true) => 0,
        };
        if !(0..=operand_max).contains(&v) {
            return Err(err(ln, format!("Operand {v} außerhalb 0…{operand_max}")));
        }
        out.push((op as u64) << (word_bits - 4) | v as u64);
    }
    Ok(out)
}

/// Sum of numbers and labels joined by + and -.
fn eval(expr: &str, labels: &HashMap<String, i64>) -> Result<i64, String> {
    let expr = expr.replace(' ', "");
    if expr.is_empty() {
        return Err("Operand fehlt".into());
    }
    let mut total = 0i64;
    let mut sign = 1;
    let mut term = String::new();
    for c in expr.chars().chain(std::iter::once('+')) {
        if (c == '+' || c == '-') && !term.is_empty() {
            total += sign * term_value(&term, labels)?;
            term.clear();
            sign = if c == '-' { -1 } else { 1 };
        } else if c == '-' {
            sign = -sign;
        } else if c != '+' {
            term.push(c);
        }
    }
    Ok(total)
}

fn term_value(t: &str, labels: &HashMap<String, i64>) -> Result<i64, String> {
    let parsed = if let Some(h) = t.strip_prefix("0X") {
        i64::from_str_radix(h, 16).ok()
    } else if let Some(b) = t.strip_prefix("0B") {
        i64::from_str_radix(b, 2).ok()
    } else {
        t.parse().ok()
    };
    parsed.or_else(|| labels.get(t).copied()).ok_or_else(|| format!("Unbekannte Marke oder Zahl '{t}'"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_numbers_and_sums() {
        let src = "start: LDA wert ; Kommentar\n  ADD wert+1\n  JMP start\nwert: DAT -1\n DAT 0x10\n DAT 0b11";
        let p = assemble(src, 16, 256).unwrap();
        assert_eq!(p, vec![0x1003, 0x3004, 0x8000, 0xFFFF, 0x10, 3]);
    }

    #[test]
    fn errors_name_the_line() {
        assert_eq!(assemble("LDA 1\nFOO 2", 16, 256).unwrap_err().line, 2);
        assert_eq!(assemble("LDA nix", 16, 256).unwrap_err().line, 1);
        assert_eq!(assemble("LDI 4096", 16, 256).unwrap_err().line, 1);
        assert_eq!(assemble("DAT 0\nDAT 0\nDAT 0", 16, 2).unwrap_err().line, 3);
        assert!(assemble("OUT 3", 16, 256).is_err());
        assert!(assemble("a: HLT\na: HLT", 16, 256).is_err());
    }
}
