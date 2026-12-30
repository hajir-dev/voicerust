// Shared by both build scripts. Writes icon, version and manifest as a Windows
// resource file, so no resource compiler or C preprocessor is needed.
use std::{env, path::Path, process::Command};
fn wide(s: &str) -> Vec<u8> {
    s.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect()
}
fn pad(b: &mut Vec<u8>) {
    b.resize(b.len().next_multiple_of(4), 0)
}
fn entry(out: &mut Vec<u8>, kind: u16, id: u16, data: &[u8]) {
    out.extend((data.len() as u32).to_le_bytes());
    out.extend(32u32.to_le_bytes());
    for v in [0xffff, kind, 0xffff, id, 0, 0, 0x1030, 0x0409, 0, 0, 0, 0] {
        out.extend(v.to_le_bytes());
    }
    out.extend(data);
    pad(out);
}
fn node(key: &str, text: bool, value: &[u8], children: &[Vec<u8>]) -> Vec<u8> {
    let count = if text { value.len() / 2 } else { value.len() };
    let mut b = vec![0, 0];
    b.extend((count as u16).to_le_bytes());
    b.extend((text as u16).to_le_bytes());
    b.extend(wide(key));
    pad(&mut b);
    b.extend(value);
    for c in children {
        pad(&mut b);
        b.extend(c);
    }
    let len = (b.len() as u16).to_le_bytes();
    b[..2].copy_from_slice(&len);
    b
}
fn version_info(version: &str, description: &str, file: &str) -> Vec<u8> {
    let mut n = [0u32; 4];
    for (n, part) in n.iter_mut().zip(version.split('.')) {
        *n = part.parse().unwrap_or(0);
    }
    let (high, low) = (n[0] << 16 | n[1], n[2] << 16 | n[3]);
    let fixed: Vec<u8> = [
        0xfeef04bd, 0x10000, high, low, high, low, 0x3f, 0, 0x40004, 1, 0, 0, 0,
    ]
    .into_iter()
    .flat_map(u32::to_le_bytes)
    .collect();
    let strings: Vec<_> = [
        ("FileDescription", description),
        ("FileVersion", version),
        ("OriginalFilename", file),
        ("ProductName", "VoiceRust"),
        ("ProductVersion", version),
    ]
    .map(|(k, v)| node(k, true, &wide(v), &[]))
    .into();
    let table = node("040904B0", true, &[], &strings);
    let translation = node("Translation", false, &[9, 4, 0xb0, 4], &[]);
    node(
        "VS_VERSION_INFO",
        false,
        &fixed,
        &[
            node("StringFileInfo", true, &[], &[table]),
            node("VarFileInfo", true, &[], &[translation]),
        ],
    )
}
const MANIFEST: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0"><trustInfo xmlns="urn:schemas-microsoft-com:asm.v3"><security><requestedPrivileges><requestedExecutionLevel level="asInvoker" uiAccess="false"/></requestedPrivileges></security></trustInfo><compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1"><application><supportedOS Id="{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}"/></application></compatibility></assembly>"#;
/// `bin` limits the resources to one binary. None applies them to all of them.
fn embed(icon: &Path, version: &str, description: &str, bin: Option<&str>) {
    println!("cargo:rerun-if-changed={}", icon.display());
    let ico = std::fs::read(icon).expect("icon");
    let count = u16::from_le_bytes([ico[4], ico[5]]) as usize;
    let mut res = vec![];
    entry(&mut res, 0, 0, &[]);
    // The leading empty entry marks a 32-bit resource file and has no flags.
    res[8..32].copy_from_slice(&[
        0xff, 0xff, 0, 0, 0xff, 0xff, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    ]);
    let mut group = ico[..6].to_vec();
    for i in 0..count {
        let e = &ico[6 + i * 16..][..16];
        let at = |n: usize| u32::from_le_bytes(e[n..n + 4].try_into().unwrap()) as usize;
        let id = i as u16 + 1;
        entry(&mut res, 3, id, &ico[at(12)..][..at(8)]);
        group.extend(&e[..12]);
        group.extend(id.to_le_bytes());
    }
    entry(&mut res, 14, 1, &group);
    let file = format!("{}.exe", bin.unwrap_or("voicerust"));
    entry(&mut res, 16, 1, &version_info(version, description, &file));
    entry(&mut res, 24, 1, MANIFEST.as_bytes());
    let out = Path::new(&env::var("OUT_DIR").unwrap()).join(bin.unwrap_or("app"));
    let source = out.with_extension("res");
    std::fs::write(&source, res).unwrap();
    let mut object = source.clone();
    if env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("gnu") {
        object = out.with_extension("o");
        let done = Command::new("windres")
            .args(["-J", "res", "-O", "coff", "-F", "pe-x86-64", "-i"])
            .arg(&source)
            .arg("-o")
            .arg(&object)
            .status();
        if !done.is_ok_and(|s| s.success()) {
            println!("cargo:warning=windres is missing, so the program gets no icon");
            return;
        }
    }
    match bin {
        Some(b) => println!("cargo:rustc-link-arg-bin={b}={}", object.display()),
        None => println!("cargo:rustc-link-arg-bins={}", object.display()),
    }
}
