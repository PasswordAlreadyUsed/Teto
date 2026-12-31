use std::path::Path;

/// The databases `services::{odb, relations}` embed, so that a first start needs no network.
const DATABASES: &[&str] = &["anime-offline-database.json.zst", "anime-relations.txt"];

/// Stages the databases into `OUT_DIR`, as the app's build script does with the artwork.
fn main() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/data");
    for file in DATABASES {
        let file = data.join(file);
        embed::rerun_if_changed(&file);
        embed::staged(&file);
    }
    println!("cargo:rerun-if-changed=build.rs");
}
