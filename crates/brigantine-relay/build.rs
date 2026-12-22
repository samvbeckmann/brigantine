//! Embeds the admin page and the players' page, built by `npm run build:admin` into `admin-dist`.
//! Without it the relay still builds, with a note in the page's place.

use std::path::Path;

fn main() {
    let out = std::env::var("OUT_DIR").unwrap();
    let dist = Path::new(env!("CARGO_MANIFEST_DIR")).join("admin-dist");
    println!("cargo:rerun-if-changed=admin-dist");
    println!("cargo:rerun-if-changed=build.rs");
    for (name, missing) in [
        ("index.html", "<!doctype html><title>Brigantine Relay</title><p>The admin page is not in this build. Run <code>npm run build:admin</code>, then build the relay again."),
        ("admin.js", ""),
        ("admin.css", ""),
        ("room/index.html", "<!doctype html><title>Brigantine Relay</title><p>This link connects Brigantine to a room. Copy the whole address and paste it into Brigantine, under Room in the top bar."),
        ("room/room.js", ""),
        ("room/room.css", ""),
    ] {
        let bytes = std::fs::read(dist.join(name)).unwrap_or_else(|_| missing.into());
        let to = Path::new(&out).join(name);
        std::fs::create_dir_all(to.parent().unwrap()).unwrap();
        std::fs::write(to, bytes).unwrap();
    }
}
