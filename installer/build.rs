include!("../assets/resources.rs");
fn main() {
    for f in ["../assets/resources.rs", "../Cargo.toml"] {
        println!("cargo:rerun-if-changed={f}");
    }
    // The installer always carries the version of the program.
    let manifest = std::fs::read_to_string("../Cargo.toml").unwrap();
    let version = manifest
        .lines()
        .find_map(|l| l.strip_prefix("version = \"")?.split('"').next())
        .unwrap();
    println!("cargo:rustc-env=APP_VERSION={version}");
    // The unmodified package from vb-audio.com. Without it, setup only installs VoiceRust.
    println!("cargo:rerun-if-changed=vbcable");
    let pack = std::fs::read_dir("vbcable")
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .find(|p| p.extension().is_some_and(|e| e == "zip"));
    let pack = pack.map_or_else(
        || {
            let empty = Path::new(&env::var("OUT_DIR").unwrap()).join("empty.zip");
            std::fs::write(&empty, []).unwrap();
            empty
        },
        |p| std::fs::canonicalize(p).unwrap(),
    );
    println!("cargo:rustc-env=CABLE_PACK={}", pack.display());
    let icon = Path::new("../assets/voicerust.ico");
    embed(icon, version, "VoiceRust Setup", Some("setup"));
    embed(icon, version, "VoiceRust Uninstaller", Some("uninstall"));
}
