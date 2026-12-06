# Vakuum-Simulator

Simulator für Elektronenröhren und Röhrencomputer, geschrieben in Rust (egui).

- **Röhren-Designer:** eigene Röhren bauen – Kathode (Oxid, thoriert, Wolfram), beliebig viele Gitter mit Abstand, Draht, Steigung und Material (Steuer-, Schirm-, Bremsgitter), Anode, Kühlfahnen, Strahlbleche, Kolben, Sockel und Pin-Belegung. Daraus werden Verstärkung, Strom, Kennlinien, Schaltzeit und Lebensdauer berechnet. Nachbauten von ECC83, ECC82, 5965, EF86, 6L6 u. a. als Vorlagen.
- **Verstärker:** Kathodenbasis-Stufe mit jeder Röhre (auch Pentoden mit Schirmgitter) im Zeitverlauf (MNA-Löser mit Newton-Verfahren), Oszilloskop, Arbeitsgerade, Klirrfaktor.
- **Schaltungen:** digitale Schaltungen aus Röhrengattern zeichnen (NICHT, UND, ODER, NAND, NOR, XOR, Flipflops, Takt), eigene Schaltungen als Bausteine wiederverwenden, live simulieren, Wahrheitstabelle, Röhrenzahl, Leistung und maximaler Takt für die gewählte (auch selbst gebaute) Röhre. Beispiele: Halbaddierer bis 4-Bit-Addierer, Zähler.
- **Befehlssatz:** eigenen Rechner entwerfen – Wortbreite, Befehle aus 1 oder 2 Wörtern, Speichergröße und -technik (Williams-Röhre, Laufzeitspeicher, Trommel, Kernspeicher, Röhren-Flipflops), Register, Flags und Befehle. Was ein Befehl tut, beschreibt eine kleine Sprache (`A = A + M[a]; C = carry`, `if Z then PC = a`, `out`, `halt` …). Röhrenzahl, Leistung, Tempo und Ausfallrate werden geschätzt. Vorlagen: VR-1 (Akkumulator), Trommel-20, RX-8 (Register, Flags, Stapel, Unterprogramme).
- **Röhrencomputer:** führt jeden entworfenen Befehlssatz aus – Bedienfeld mit Lämpchen für alle Register und Flags, Speicherbild, Fernschreiber (Zahlen und Text), Assembler mit Marken, Texten und Beispielprogrammen, Röhrenausfälle.

## Bauen

```bash
cargo run --release
```

Windows-.exe von Linux aus (braucht `gcc-mingw-w64-x86-64`):

```bash
rustup target add x86_64-pc-windows-gnu
cargo build --release --target x86_64-pc-windows-gnu
```

## Tests

```bash
cargo test --release
```
