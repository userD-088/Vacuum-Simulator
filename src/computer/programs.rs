//! Demo programs for the built-in computer.

pub const DEMOS: [(&str, &str); 7] = [
    ("Lauflicht", LAUFLICHT),
    ("Binärzähler", ZAEHLER),
    ("Fibonacci-Zahlen", FIBONACCI),
    ("Primzahlen", PRIMZAHLEN),
    ("Quadratzahlen (MUL)", QUADRATE),
    ("Schalter-Addierer", ADDIERER),
    ("Bildspeicher-Kunst", BILD),
];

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
; Ohne Multiplizierwerk (Computer-Designer) bleibt der Rechner bei MUL stehen.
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::computer::{asm::assemble, machine::{Machine, Status}};

    fn run(src: &str, switches: u64, steps: usize) -> Machine {
        let mut m = Machine::new(16, 256, true);
        m.switches = switches;
        m.load(&assemble(src, 16, 256).unwrap()).unwrap();
        for _ in 0..steps {
            m.step();
        }
        m
    }

    #[test]
    fn all_demos_assemble_and_run_without_error() {
        for (name, src) in DEMOS {
            let m = run(src, 0x0304, 200_000);
            assert!(!matches!(m.status, Status::Error(_)), "{name}: {:?}", m.status);
        }
    }

    #[test]
    fn fibonacci_until_overflow() {
        let m = run(FIBONACCI, 0, 10_000);
        assert_eq!(m.status, Status::Halted);
        assert_eq!(&m.output[..8], &[0, 1, 1, 2, 3, 5, 8, 13]);
        assert_eq!(*m.output.last().unwrap(), 28657);
    }

    #[test]
    fn primes_below_500() {
        let m = run(PRIMZAHLEN, 0, 2_000_000);
        assert_eq!(m.status, Status::Halted);
        assert_eq!(&m.output[..6], &[2, 3, 5, 7, 11, 13]);
        assert_eq!(m.output.len(), 95);
    }

    #[test]
    fn squares_and_switch_adder() {
        let m = run(QUADRATE, 0, 10_000);
        assert_eq!(m.output, (1..=20).map(|n| n * n).collect::<Vec<_>>());
        let m = run(ADDIERER, 0x0304, 1_000);
        assert_eq!(m.output, vec![7]);
    }

    #[test]
    fn fibonacci_fits_a_tiny_8_bit_machine() {
        let mut m = Machine::new(8, 16, false);
        m.load(&assemble(FIBONACCI, 8, 16).unwrap()).unwrap();
        for _ in 0..1000 {
            m.step();
        }
        assert_eq!(*m.output.last().unwrap(), 89);
    }

    #[test]
    fn picture_demo_draws_into_upper_memory() {
        let m = run(BILD, 0, 50_000);
        assert!(m.mem[128..].iter().any(|w| *w != 0));
    }
}
