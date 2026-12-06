//! Ready-made instruction sets with demo programs.
use super::{Flag, Format, Instruction, Isa, MemoryTech, Program, Register};

fn ins(mnemonic: &str, format: Format, semantics: &str, cycles: u32, description: &str) -> Instruction {
    Instruction { mnemonic: mnemonic.into(), format, semantics: semantics.into(), cycles, description: description.into() }
}

fn reg(name: &str, bits: u32, description: &str) -> Register {
    Register { name: name.into(), bits, description: description.into() }
}

fn programs(list: &[(&str, &str)]) -> Vec<Program> {
    list.iter().map(|(name, source)| Program { name: (*name).into(), source: (*source).into() }).collect()
}

pub fn presets() -> Vec<Isa> {
    use Format::*;
    let vr1_instructions = vec![
        ins("HLT", None, "halt", 1, "Anhalten"),
        ins("LDA", Addr, "A = M[a]", 2, "A := Speicher[a]"),
        ins("STA", Addr, "M[a] = A", 2, "Speicher[a] := A"),
        ins("ADD", Addr, "A = A + M[a]", 4, "A := A + Speicher[a]"),
        ins("SUB", Addr, "A = A - M[a]", 4, "A := A − Speicher[a]"),
        ins("AND", Addr, "A = A & M[a]", 3, "A := A UND Speicher[a]"),
        ins("XOR", Addr, "A = A ^ M[a]", 3, "A := A XOR Speicher[a]"),
        ins("LDI", Imm, "A = n", 2, "A := Zahl n"),
        ins("JMP", Addr, "PC = a", 2, "Springe nach a"),
        ins("JZ", Addr, "if A == 0 then PC = a", 2, "Springe nach a, wenn A = 0"),
        ins("JN", Addr, "if msb(A) then PC = a", 2, "Springe nach a, wenn A negativ"),
        ins("SHL", Imm, "A = A << n", 3, "A um n Bit nach links schieben"),
        ins("SHR", Imm, "A = A >> n", 3, "A um n Bit nach rechts schieben"),
        ins("MUL", Addr, "A = A * M[a]", 20, "A := A × Speicher[a] (Multiplizierwerk)"),
        ins("IN", None, "A = IN", 2, "A := Eingabeschalter"),
        ins("OUT", None, "out signed(A)", 4, "A auf dem Fernschreiber drucken"),
    ];
    let flags = |z: &str| format!("Z = {z} == 0; N = msb({z})");
    let alu = |op: &str| format!("R[r] = R[r] {op} R[s]; C = carry; {}", flags("R[r]"));
    let logic = |op: &str| format!("R[r] = R[r] {op} R[s]; {}", flags("R[r]"));
    let rx8_instructions = vec![
        ins("HLT", None, "halt", 1, "Anhalten"),
        ins("LD", RegAddr, &format!("R[r] = M[a]; {}", flags("R[r]")), 2, "r := Speicher[a]"),
        ins("ST", RegAddr, "M[a] = R[r]", 2, "Speicher[a] := r"),
        ins("LDI", RegImm, &format!("R[r] = n; {}", flags("R[r]")), 1, "r := Zahl n"),
        ins("MOV", RegReg, "R[r] = R[s]", 1, "r := s"),
        ins("ADD", RegReg, &alu("+"), 2, "r := r + s, C = Übertrag"),
        ins("ADC", RegReg, &alu("+ C +"), 2, "r := r + s + C (für längere Zahlen)"),
        ins("SUB", RegReg, &alu("-"), 2, "r := r − s, C = Borgen"),
        ins("CMP", RegReg, "Z = R[r] == R[s]; C = R[r] < R[s]; N = msb(R[r] - R[s])", 2, "Vergleichen: setzt nur die Flags"),
        ins("AND", RegReg, &logic("&"), 1, "r := r UND s"),
        ins("OR", RegReg, &logic("|"), 1, "r := r ODER s"),
        ins("XOR", RegReg, &logic("^"), 1, "r := r XOR s"),
        ins("INC", Reg, &format!("R[r] = R[r] + 1; C = carry; {}", flags("R[r]")), 1, "r := r + 1"),
        ins("DEC", Reg, &format!("R[r] = R[r] - 1; C = carry; {}", flags("R[r]")), 1, "r := r − 1"),
        ins("SHL", Reg, &format!("R[r] = R[r] << 1; C = carry; {}", flags("R[r]")), 1, "r eins nach links, das obere Bit fällt nach C"),
        ins("SHR", Reg, &format!("C = R[r] & 1; R[r] = R[r] >> 1; {}", flags("R[r]")), 1, "r eins nach rechts, das untere Bit fällt nach C"),
        ins("JMP", Addr, "PC = a", 1, "Springe nach a"),
        ins("JZ", Addr, "if Z then PC = a", 1, "Springe, wenn Z (Ergebnis null / gleich)"),
        ins("JNZ", Addr, "if !Z then PC = a", 1, "Springe, wenn nicht Z"),
        ins("JC", Addr, "if C then PC = a", 1, "Springe, wenn C (Übertrag / kleiner)"),
        ins("JN", Addr, "if N then PC = a", 1, "Springe, wenn N (negativ)"),
        ins("CALL", Addr, "SP = SP - 1; M[SP] = PC; PC = a", 3, "Unterprogramm a aufrufen (Rücksprung auf den Stapel)"),
        ins("RET", None, "PC = M[SP]; SP = SP + 1", 3, "Zurück aus dem Unterprogramm"),
        ins("PUSH", Reg, "SP = SP - 1; M[SP] = R[r]", 2, "r auf den Stapel legen"),
        ins("POP", Reg, "R[r] = M[SP]; SP = SP + 1", 2, "r vom Stapel holen"),
        ins("IN", Reg, "R[r] = IN", 1, "r := Eingabeschalter"),
        ins("OUT", Reg, "out R[r]", 2, "r als Zahl drucken"),
        ins("PUTC", Reg, "outc R[r]", 2, "r als Buchstaben drucken (10 = neue Zeile)"),
        ins("LDR", RegReg, &format!("R[r] = M[R[s]]; {}", flags("R[r]")), 2, "r := Speicher[s] (s zeigt auf die Adresse)"),
        ins("STR", RegReg, "M[R[s]] = R[r]", 2, "Speicher[s] := r"),
    ];
    let vr1 = Isa {
        name: "VR-1".into(),
        word_bits: 16,
        instr_words: 1,
        memory_words: 256,
        memory: MemoryTech::Williams,
        tube: "12AU7".into(),
        clock_khz: 500.0,
        registers: vec![reg("A", 16, "Akkumulator: hier wird gerechnet")],
        flags: Vec::new(),
        instructions: vr1_instructions,
        programs: programs(&[
            ("Lauflicht", LAUFLICHT),
            ("Binärzähler", ZAEHLER),
            ("Fibonacci-Zahlen", FIBONACCI),
            ("Primzahlen", PRIMZAHLEN),
            ("Quadratzahlen (MUL)", QUADRATE),
            ("Schalter-Addierer", ADDIERER),
            ("Bildspeicher-Kunst", BILD),
        ]),
    };
    let drum = Isa {
        name: "Trommel-20".into(),
        word_bits: 20,
        memory_words: 4096,
        memory: MemoryTech::Drum,
        clock_khz: 300.0,
        registers: vec![reg("A", 20, "Akkumulator")],
        programs: programs(&[("Fibonacci-Zahlen", FIBONACCI), ("Primzahlen", PRIMZAHLEN), ("Quadratzahlen (MUL)", QUADRATE), ("Binärzähler", ZAEHLER)]),
        ..vr1.clone()
    };
    let rx8 = Isa {
        name: "RX-8".into(),
        word_bits: 8,
        instr_words: 2,
        memory_words: 256,
        memory: MemoryTech::Core,
        tube: "5965-Nachbau (Rechnerröhre)".into(),
        clock_khz: 1000.0,
        registers: vec![
            reg("R0", 8, "Allzweckregister"),
            reg("R1", 8, "Allzweckregister"),
            reg("R2", 8, "Allzweckregister"),
            reg("R3", 8, "Allzweckregister"),
            reg("SP", 8, "Stapelzeiger: der Stapel wächst vom Speicherende nach unten"),
        ],
        flags: vec![
            Flag { name: "Z".into(), description: "Null: das Ergebnis war 0".into() },
            Flag { name: "C".into(), description: "Übertrag: ein Bit ist herausgefallen".into() },
            Flag { name: "N".into(), description: "Negativ: das oberste Bit ist gesetzt".into() },
        ],
        instructions: rx8_instructions,
        programs: programs(&[
            ("Countdown", COUNTDOWN),
            ("Einmaleins (Unterprogramm)", EINMALEINS),
            ("Fibonacci mit Übertrag", FIBONACCI_RX),
            ("Hallo Welt", HALLO),
            ("Lauflicht", LAUFLICHT_RX),
        ]),
    };
    vec![vr1, drum, rx8]
}

const LAUFLICHT: &str = "\
; Lauflicht: ein Licht wandert im Akkumulator hin und her.
; Stell die Geschwindigkeit auf etwa 10 Befehle/s.
        LDI 1
links:  SHL 1
        JN rechts       ; oberstes Bit erreicht
        JMP links
rechts: SHR 1
        STA tmp
        SUB eins
        JZ wieder       ; unten angekommen
        LDA tmp
        JMP rechts
wieder: LDI 1
        JMP links
eins:   DAT 1
tmp:    DAT 0
";

const ZAEHLER: &str = "\
; Binärzähler: der Akkumulator zählt hoch.
; Die Lämpchen zeigen die Zahl in Binärschrift.
loop:   ADD eins
        JMP loop
eins:   DAT 1
";

const FIBONACCI: &str = "\
; Fibonacci-Zahlen, bis der Akkumulator überläuft.
; Jede Zahl ist die Summe der beiden davor.
loop:   LDA a
        OUT
        ADD b
        JN ende         ; Überlauf: Ergebnis wird negativ
        STA t
        LDA b
        STA a
        LDA t
        STA b
        JMP loop
ende:   LDA b
        OUT
        HLT
a:      DAT 0
b:      DAT 1
t:      DAT 0
";

const PRIMZAHLEN: &str = "\
; Primzahlen bis 500 durch Probedivision.
; Dieser Rechner kann nicht dividieren - also wird
; so lange abgezogen, bis ein Rest bleibt.
neu:    LDI 2
        STA d           ; erster Teiler
test:   LDA d
        SUB n
        JZ prim         ; kein Teiler gefunden
        LDA n
        STA r
rest:   LDA r
        SUB d
        JZ keine        ; geht glatt auf: nicht prim
        JN weiter       ; Rest bleibt: nächster Teiler
        STA r
        JMP rest
weiter: LDA d
        ADD eins
        STA d
        JMP test
prim:   LDA n
        OUT
keine:  LDA n
        ADD eins
        STA n
        SUB grenze
        JN neu
        HLT
n:      DAT 2
d:      DAT 0
r:      DAT 0
eins:   DAT 1
grenze: DAT 500
";

const QUADRATE: &str = "\
; Quadratzahlen 1 bis 20 mit dem Multiplizierwerk.
; Braucht den Befehl MUL - ohne ihn meldet der Assembler einen Fehler.
loop:   LDA n
        MUL n
        OUT
        LDA n
        ADD eins
        STA n
        SUB grenze
        JN loop
        HLT
n:      DAT 1
eins:   DAT 1
grenze: DAT 21
";

const ADDIERER: &str = "\
; Schalter-Addierer: obere 8 Schalter + untere 8 Schalter.
; Leg die Eingabeschalter um - der Fernschreiber druckt jede neue Summe.
loop:   IN
        SHR 8
        STA hi
        IN
        AND maske
        ADD hi
        STA neu
        SUB alt
        JZ loop         ; nichts geändert
        LDA neu
        STA alt
        OUT
        JMP loop
hi:     DAT 0
neu:    DAT 0
alt:    DAT -1
maske:  DAT 255
";

const BILD: &str = "\
; Bildspeicher-Kunst: malt Muster in die obere Speicherhälfte.
; Schau auf die Williams-Röhre! Der Befehl bei 'schreib' wird
; vom Programm selbst verändert - so machte man das 1950.
bild:   LDA schritt
        ADD eins
        STA schritt     ; jedes Bild ein neues Muster
        LDI 0
        STA muster
        LDA vorlage
        STA schreib
punkt:  LDA muster
schreib: STA 128
        ADD schritt
        STA muster
        LDA schreib
        ADD eins
        STA schreib
        SUB ende
        JZ bild
        JMP punkt
vorlage: STA 128
ende:   STA 256
muster: DAT 0
schritt: DAT 0
eins:   DAT 1
";

const COUNTDOWN: &str = "\
; Countdown von 10 bis 0.
; DEC setzt das Null-Flag Z, sobald R0 bei 0 ankommt.
        LDI R0, #10
loop:   OUT R0
        DEC R0
        JNZ loop
        OUT R0
        HLT
";

const EINMALEINS: &str = "\
; Einmaleins: druckt die 7er-Reihe.
; Das RX-8 kann nicht multiplizieren, also ruft es ein
; Unterprogramm auf, das addiert. CALL legt die Rücksprung-
; adresse auf den Stapel (Register SP), RET holt sie zurück.
        LDI R1, #1      ; Zähler 1 bis 10
reihe:  LDI R0, #7
        CALL mal
        OUT R2
        INC R1
        LDI R3, #11
        CMP R1, R3
        JNZ reihe
        HLT

; Unterprogramm: R2 := R0 × R1 (R1 mindestens 1), benutzt R3
mal:    LDI R2, #0
        MOV R3, R1
schl:   ADD R2, R0
        DEC R3
        JNZ schl
        RET
";

const FIBONACCI_RX: &str = "\
; Fibonacci-Zahlen, bis 8 Bit nicht mehr reichen.
; ADD setzt das Übertrags-Flag C, wenn ein Bit herausfällt.
        LDI R0, #0
        LDI R1, #1
loop:   OUT R0
        MOV R2, R0
        ADD R2, R1      ; R2 = R0 + R1
        JC ende         ; Überlauf über 255
        MOV R0, R1
        MOV R1, R2
        JMP loop
ende:   OUT R1
        HLT
";

const HALLO: &str = "\
; Hallo Welt: Text Zeichen für Zeichen auf den Fernschreiber.
; LDR holt das Wort, auf das R1 zeigt; PUTC druckt es als Buchstaben.
        LDI R1, #text
loop:   LDR R0, R1
        JZ ende         ; 0 markiert das Textende
        PUTC R0
        INC R1
        JMP loop
ende:   HLT
text:   DAT \"Hallo, Welt! Grüße aus der Röhre.\", 10, 0
";

const LAUFLICHT_RX: &str = "\
; Lauflicht: ein Licht wandert in R0 hin und her.
; Stell die Geschwindigkeit auf etwa 10 Befehle/s.
        LDI R0, #1
        LDI R1, #1      ; rechtes Ende zum Vergleichen
links:  SHL R0
        JN rechts       ; oberstes Bit erreicht
        JMP links
rechts: SHR R0
        CMP R0, R1
        JZ links        ; unten angekommen
        JMP rechts
";

#[cfg(test)]
mod tests {
    use super::*;
    use crate::isa::asm::assemble;
    use crate::isa::cpu::{Cpu, Status};

    fn run(isa: &Isa, program: &str, switches: u64, steps: usize) -> Cpu {
        let src = &isa.programs.iter().find(|p| p.name == program).unwrap().source;
        let mut c = Cpu::new(isa).unwrap();
        c.switches = switches;
        c.load(&assemble(src, isa).unwrap()).unwrap();
        for _ in 0..steps {
            c.step();
        }
        c
    }

    fn numbers(c: &Cpu) -> Vec<i64> {
        c.output.iter().map(|l| l.parse().unwrap()).collect()
    }

    fn get(name: &str) -> Isa {
        presets().into_iter().find(|i| i.name == name).unwrap()
    }

    #[test]
    fn all_demos_assemble_and_run_without_error() {
        for isa in presets() {
            for p in &isa.programs {
                let c = run(&isa, &p.name, 0x0304, 200_000);
                assert!(!matches!(c.status, Status::Error(_)), "{} / {}: {:?}", isa.name, p.name, c.status);
            }
        }
    }

    #[test]
    fn vr1_programs_behave_like_the_original_machine() {
        let vr1 = get("VR-1");
        let fib = numbers(&run(&vr1, "Fibonacci-Zahlen", 0, 10_000));
        assert_eq!((&fib[..8], *fib.last().unwrap()), (&[0, 1, 1, 2, 3, 5, 8, 13][..], 28657));
        let primes = run(&vr1, "Primzahlen", 0, 2_000_000);
        assert_eq!(primes.status, Status::Halted);
        assert_eq!((&numbers(&primes)[..6], primes.output.len()), (&[2, 3, 5, 7, 11, 13][..], 95));
        assert_eq!(numbers(&run(&vr1, "Quadratzahlen (MUL)", 0, 10_000)), (1..=20).map(|n| n * n).collect::<Vec<_>>());
        assert_eq!(run(&vr1, "Schalter-Addierer", 0x0304, 1_000).output, vec!["7"]);
        assert!(run(&vr1, "Bildspeicher-Kunst", 0, 50_000).mem[128..].iter().any(|w| *w != 0));
        let mut tiny = Isa { word_bits: 8, memory_words: 16, ..vr1 };
        tiny.registers[0].bits = 8;
        assert_eq!(numbers(&run(&tiny, "Fibonacci-Zahlen", 0, 1_000)).last(), Some(&89));
        assert_eq!(numbers(&run(&get("Trommel-20"), "Fibonacci-Zahlen", 0, 10_000)).last(), Some(&514229));
    }

    #[test]
    fn rx8_programs() {
        let rx = get("RX-8");
        assert_eq!(numbers(&run(&rx, "Countdown", 0, 1_000)), (0..=10).rev().collect::<Vec<_>>());
        assert_eq!(numbers(&run(&rx, "Einmaleins (Unterprogramm)", 0, 10_000)), (1..=10).map(|n| 7 * n).collect::<Vec<_>>());
        assert_eq!(numbers(&run(&rx, "Fibonacci mit Übertrag", 0, 1_000)), vec![0, 1, 1, 2, 3, 5, 8, 13, 21, 34, 55, 89, 144, 233]);
        let hello = run(&rx, "Hallo Welt", 0, 1_000);
        assert_eq!((hello.status, hello.output), (Status::Halted, vec!["Hallo, Welt! Grüße aus der Röhre.".to_string()]));
        let light = run(&rx, "Lauflicht", 0, 1_000);
        assert!(light.regs[0].is_power_of_two(), "{}", light.regs[0]);
    }
}
