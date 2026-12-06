use vacsim::analog::{mna::common_cathode, tubes::catalog};

fn main() {
    for tube in catalog() {
        println!("== {} ==", tube.name);
        print!("Vpk\\Vgk ");
        let grids = [0.0, -1.0, -2.0, -3.0, -4.0];
        for g in grids {
            print!("{g:>8.1}V");
        }
        println!();
        for vpk in (50..=300).step_by(50) {
            print!("{vpk:>6}V ");
            for g in grids {
                print!("{:>7.2}mA", tube.plate_current(vpk as f64, g) * 1e3);
            }
            println!();
        }
        let (c, plate, cathode) = common_cathode(tube.clone());
        match c.operating_point() {
            Ok(v) => println!("Verstärkerstufe: Anode {:.1} V, Kathode {:.2} V\n", v[plate], v[cathode]),
            Err(e) => println!("Verstärkerstufe: Fehler {e:?}\n"),
        }
    }
    // Keeps the window open when the .exe is started by double-click.
    println!("Enter drücken zum Beenden ...");
    let _ = std::io::stdin().read_line(&mut String::new());
}
