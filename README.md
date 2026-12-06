# Vakuum-Simulator

Simulator für Elektronenröhren und Röhrencomputer, geschrieben in Rust (egui).

- **Röhren-Labor:** Trioden nach dem Koren-Modell, Kennlinienfeld, Arbeitspunkt, eigene Röhren bauen.
- **Verstärker:** Kathodenbasis-Stufe im Zeitverlauf (MNA-Löser mit Newton-Verfahren), Oszilloskop, Arbeitsgerade, Klirrfaktor.
- **Röhrencomputer:** fertiger Rechner „VR-1“ mit Bedienfeld, Williams-Röhren-Speicher, Fernschreiber, Assembler und Beispielprogrammen.
- **Computer-Designer:** eigenen Rechner entwerfen (Wortbreite, Speicher, Speichertechnik, Logikröhre, Takt) und sofort laufen lassen.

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
