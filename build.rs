include!("assets/resources.rs");
fn main() {
    println!("cargo:rerun-if-changed=assets/resources.rs");
    // Other systems have no resource files. See package.sh for the macOS bundle.
    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        println!("cargo:rerun-if-changed=assets/Info.plist");
        let info = std::fs::read_to_string("assets/Info.plist").expect("Info.plist");
        let out = Path::new(&env::var("OUT_DIR").unwrap()).join("Info.plist");
        let version = env::var("CARGO_PKG_VERSION").unwrap();
        std::fs::write(&out, info.replace("@VERSION@", &version)).unwrap();
        // The microphone dialog needs its explanation in the program itself.
        println!(
            "cargo:rustc-link-arg-bins=-Wl,-sectcreate,__TEXT,__info_plist,{}",
            out.display()
        );
        return;
    }
    let version = env::var("CARGO_PKG_VERSION").unwrap();
    embed(Path::new("assets/voicerust.ico"), &version, "VoiceRust", None);
}
