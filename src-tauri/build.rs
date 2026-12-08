use std::io::Write;
use std::path::{Path, PathBuf};

/// Zips `bridge/brigantine_bridge` into `brigantine_bridge.apworld` in
/// OUT_DIR, for the app to install into the user's Archipelago.
fn build_apworld() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("../bridge/brigantine_bridge");
    println!("cargo:rerun-if-changed={}", src.display());
    let mut files: Vec<PathBuf> = Vec::new();
    let mut stack = vec![src.clone()];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).expect("bridge folder") {
            let p = entry.expect("bridge entry").path();
            if p.is_dir() {
                if p.file_name().is_some_and(|n| n != "__pycache__") {
                    stack.push(p);
                }
            } else {
                println!("cargo:rerun-if-changed={}", p.display());
                files.push(p);
            }
        }
    }
    files.sort();
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("brigantine_bridge.apworld");
    let mut zip = zip::ZipWriter::new(std::fs::File::create(&out).expect("create apworld"));
    // A fixed timestamp keeps the archive identical between builds, so the
    // installed copy can be compared byte for byte.
    let opts = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated)
        .last_modified_time(zip::DateTime::default());
    for f in files {
        let rel = f.strip_prefix(&src).unwrap().to_string_lossy().replace('\\', "/");
        zip.start_file(format!("brigantine_bridge/{rel}"), opts).expect("zip entry");
        zip.write_all(&std::fs::read(&f).expect("read bridge file")).expect("zip write");
    }
    zip.finish().expect("finish apworld");
}

fn main() {
    build_apworld();
    tauri_build::build()
}
