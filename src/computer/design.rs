//! Computer designer: turns architecture choices into tube count, power and speed.
//! The figures are rough estimates in the spirit of early-1950s machines.
use crate::analog::tubes::{catalog, Triode};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum MemoryTech {
    Williams,
    DelayLine,
    Drum,
}

impl MemoryTech {
    pub const ALL: [MemoryTech; 3] = [MemoryTech::Williams, MemoryTech::DelayLine, MemoryTech::Drum];

    pub fn name(self) -> &'static str {
        match self {
            MemoryTech::Williams => "Williams-Röhre",
            MemoryTech::DelayLine => "Quecksilber-Laufzeitspeicher",
            MemoryTech::Drum => "Magnettrommel",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            MemoryTech::Williams => "Bits als Leuchtpunkte auf einer Bildröhre. Schneller Zugriff, aber viele Röhren pro Bildschirm.",
            MemoryTech::DelayLine => "Bits laufen als Schallwellen durch Quecksilber. Wenig Röhren, aber man muss warten, bis das Wort vorbeikommt.",
            MemoryTech::Drum => "Bits auf einer rotierenden Magnettrommel. Sehr billig und groß, aber langsam.",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Design {
    pub name: String,
    pub word_bits: u32,
    pub memory_words: usize,
    pub memory: MemoryTech,
    pub clock_khz: f64,
    pub multiplier: bool,
    pub tube: Triode,
}

pub struct Stats {
    pub sections: Vec<(&'static str, u32)>,
    pub tubes: u32,
    pub power_kw: f64,
    pub access_us: f64,
    pub instr_us: f64,
    pub ops_per_s: f64,
    pub mtbf_h: f64,
    pub max_clock_khz: f64,
    pub cabinets: u32,
}

/// Envelopes per register bit (flip-flop + gate driver), per adder bit, and fixed blocks.
const PER_REGISTER_BIT: u32 = 2;
const ADDER_PER_BIT: u32 = 8;
const CONTROL: u32 = 400;
const IO: u32 = 100;
const CLOCK_AND_SUPPLY: u32 = 60;
/// Hours until one particular tube fails, a typical 1950s figure.
const TUBE_LIFE_H: f64 = 100_000.0;
const PLATE_W: f64 = 2.5;
const TUBES_PER_CABINET: u32 = 400;
/// 8 bits leave 4 address bits, the 16 words the smallest machine needs.
pub const MIN_BITS: u32 = 8;
pub const MAX_BITS: u32 = 24;

impl Design {
    pub fn standard() -> Self {
        Design {
            name: "VR-1".into(),
            word_bits: 16,
            memory_words: 256,
            memory: MemoryTech::Williams,
            clock_khz: 500.0,
            multiplier: true,
            tube: catalog()[2].clone(),
        }
    }

    pub fn presets() -> Vec<Design> {
        vec![
            Design { name: "Winzling-8".into(), word_bits: 8, memory_words: 16, memory: MemoryTech::DelayLine, clock_khz: 200.0, multiplier: false, ..Design::standard() },
            Design::standard(),
            Design { name: "Trommel-20".into(), word_bits: 20, memory_words: 4096, memory: MemoryTech::Drum, clock_khz: 300.0, multiplier: true, ..Design::standard() },
        ]
    }

    pub fn max_memory_words(&self) -> usize {
        1 << (self.word_bits - 4).min(12)
    }

    /// Clamps values a user (or an old save file) may have put out of range.
    pub fn sanitize(&mut self) {
        self.word_bits = self.word_bits.clamp(MIN_BITS, MAX_BITS);
        self.memory_words = self.memory_words.clamp(16, self.max_memory_words()).next_power_of_two().min(self.max_memory_words());
        self.clock_khz = self.clock_khz.clamp(10.0, self.tube.max_clock_khz().max(10.0));
    }

    pub fn stats(&self) -> Stats {
        let w = self.word_bits;
        let addr = (self.memory_words as f64).log2().ceil() as u32;
        let bits = self.memory_words as u32 * w;
        // Registers: accumulator, instruction register, memory buffer, program counter, address register.
        let registers = PER_REGISTER_BIT * (3 * w + 2 * addr);
        let (memory, extra_w, access_us) = match self.memory {
            MemoryTech::Williams => {
                let crts = bits.div_ceil(1024);
                (crts * 41 + 120, crts as f64 * 30.0, 12.0)
            }
            MemoryTech::DelayLine => {
                let lines = bits.div_ceil(576);
                // Average wait is half a circulation of 576 bits at the clock rate.
                (lines * 12 + 150, lines as f64 * 60.0, 576.0 / 2.0 / self.clock_khz * 1e3)
            }
            // 3000 rpm: 20 ms per turn, half a turn on average.
            MemoryTech::Drum => (4 * w + 200, 1500.0, 10_000.0),
        };
        let mut sections = vec![
            ("Register", registers),
            ("Rechenwerk", ADDER_PER_BIT * w),
            ("Steuerwerk", CONTROL),
            ("Speicher", memory),
            ("Ein-/Ausgabe", IO),
            ("Takt & Netzteil", CLOCK_AND_SUPPLY),
        ];
        if self.multiplier {
            sections.push(("Multiplizierwerk", 4 * w + 80));
        }
        let tubes: u32 = sections.iter().map(|s| s.1).sum();
        let logic_us = (w + 10) as f64 / self.clock_khz * 1e3;
        // Fetch plus one operand access per instruction.
        let instr_us = 2.0 * access_us + logic_us;
        Stats {
            sections,
            tubes,
            power_kw: (tubes as f64 * (self.tube.heater_w + PLATE_W) + extra_w) / 1e3,
            access_us,
            instr_us,
            ops_per_s: 1e6 / instr_us,
            mtbf_h: TUBE_LIFE_H / tubes as f64,
            max_clock_khz: self.tube.max_clock_khz(),
            cabinets: tubes.div_ceil(TUBES_PER_CABINET),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn standard_machine_is_plausible() {
        let s = Design::standard().stats();
        assert!((800..3000).contains(&s.tubes), "{}", s.tubes);
        assert!((1000.0..100_000.0).contains(&s.ops_per_s), "{}", s.ops_per_s);
        assert!(s.power_kw > 1.0);
    }

    #[test]
    fn memory_tech_trades_speed_for_tubes() {
        let d = |memory| Design { memory, ..Design::standard() }.stats();
        let (crt, drum) = (d(MemoryTech::Williams), d(MemoryTech::Drum));
        assert!(crt.ops_per_s > 50.0 * drum.ops_per_s);
        assert!(crt.tubes > drum.tubes);
    }

    #[test]
    fn sanitize_keeps_memory_addressable() {
        let mut d = Design { word_bits: 8, memory_words: 4096, clock_khz: 1e9, ..Design::standard() };
        d.sanitize();
        assert_eq!(d.memory_words, 16);
        let mut d = Design { word_bits: 2, memory_words: 0, ..Design::standard() };
        d.sanitize();
        assert_eq!((d.word_bits, d.memory_words), (MIN_BITS, 16));
        assert!(d.clock_khz <= d.tube.max_clock_khz());
    }
}
