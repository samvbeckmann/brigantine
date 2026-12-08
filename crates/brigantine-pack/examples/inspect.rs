//! Loads a pack, runs its scripts and prints what was found:
//! `cargo run -p brigantine-pack --example inspect -- <pack> [variant]`.

use std::collections::BTreeMap;

use brigantine_pack::Runtime;

fn main() {
    let mut args = std::env::args().skip(1);
    let path = args.next().expect("usage: inspect <pack.zip|folder> [variant]");
    let variant = args.next().unwrap_or_default();
    let t = std::time::Instant::now();
    let rt = Runtime::open(path.as_ref(), &variant).unwrap_or_else(|e| panic!("{e}"));
    let elapsed = t.elapsed();
    let t2 = std::time::Instant::now();
    rt.evaluate();
    let eval = t2.elapsed();
    let c = rt.core();
    let pack = &c.pack;
    println!("{} {} (uid {}), variant {:?}, loaded in {elapsed:?}, logic pass {eval:?}", pack.info.name, pack.info.version, pack.info.uid, pack.variant);
    println!(
        "items {}, maps {}, locations {}, sections {} ({} refs), pins {}, layouts {}",
        pack.items.len(),
        pack.maps.len(),
        pack.locations.locations.len(),
        pack.locations.sections.len(),
        pack.locations.sections.iter().filter(|s| s.is_ref()).count(),
        pack.locations.pins().len(),
        pack.layouts.len(),
    );
    let mut by_level: BTreeMap<u8, usize> = BTreeMap::new();
    for (l, v) in c.levels.pins.iter().zip(&c.levels.pin_visible) {
        if *v {
            *by_level.entry(*l).or_default() += 1;
        }
    }
    println!(
        "pins by level (visible {} of {}): {by_level:?}",
        c.levels.pin_visible.iter().filter(|v| **v).count(),
        c.levels.pins.len()
    );
    println!("lua items {}, lua codes {:?}", rt.lua_item_looks().len(), c.lua_codes.keys().take(10).collect::<Vec<_>>());
    let warnings = pack.all_warnings();
    println!("warnings ({}):", warnings.len());
    for w in warnings.iter().take(15) {
        println!("  {w}");
    }
    let log = rt.log_lines();
    println!("script log ({} lines):", log.len());
    for l in log.iter().take(30) {
        println!("  {l}");
    }
}
