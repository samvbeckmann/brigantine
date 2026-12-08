//! Loads a pack and prints what was found: `cargo run -p brigantine-pack --example inspect -- <pack> [variant]`.

use brigantine_pack::{Pack, TrackerState};

fn main() {
    let mut args = std::env::args().skip(1);
    let path = args.next().expect("usage: inspect <pack.zip|folder> [variant]");
    let variant = args.next().unwrap_or_default();
    let t = std::time::Instant::now();
    let pack = Pack::open(path.as_ref(), &variant).unwrap_or_else(|e| panic!("{e}"));
    let elapsed = t.elapsed();
    let st = TrackerState::new(&pack);
    println!("{} {} (uid {}), variant {:?}, loaded in {elapsed:?}", pack.info.name, pack.info.version, pack.info.uid, pack.variant);
    println!("variants: {:?}", pack.info.variants.iter().map(|v| &v.uid).collect::<Vec<_>>());
    println!(
        "items {}, maps {}, locations {}, sections {} ({} refs), pins {}, layouts {:?}",
        pack.items.len(),
        pack.maps.len(),
        pack.locations.locations.len(),
        pack.locations.sections.len(),
        pack.locations.sections.iter().filter(|s| s.is_ref()).count(),
        pack.locations.pins().len(),
        pack.layouts.keys().collect::<Vec<_>>()
    );
    println!("checks: {}", st.sections.iter().zip(&pack.locations.sections).filter(|(_, s)| !s.is_ref()).map(|(n, _)| n).sum::<i64>());
    let missing_imgs: Vec<_> = pack.maps.iter().filter_map(|m| m.img.as_ref()).filter(|p| pack.resolve(p).is_none()).collect();
    println!("map images missing: {missing_imgs:?}");
    println!("warnings ({}):", pack.warnings.len());
    for w in pack.warnings.iter().take(25) {
        println!("  {w}");
    }
}
