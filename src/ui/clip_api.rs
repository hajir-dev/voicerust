use super::net;
use crate::clip_build::{build_id, build_key};
use ed25519_dalek::Signer;

const BASE: &str = "https://cdn.finty.space/voicerust/v1";

pub(super) fn download() -> Result<Vec<u8>, String> {
    let exe = std::env::current_exe().map_err(|_| "VoiceRust".to_string())?;
    #[cfg(test)]
    let exe = std::env::var_os("VOICERUST_TEST_EXE")
        .map(std::path::PathBuf::from)
        .unwrap_or(exe);
    let key = build_key(&exe).map_err(|_| "VoiceRust".to_string())?;
    let public = hex::encode(key.verifying_key().as_bytes());
    let nonce = net::post(&format!("{BASE}/challenge"), &public, 64)
        .filter(|b| b.len() == 64 && b.iter().all(u8::is_ascii_hexdigit))
        .ok_or_else(|| format!("Build {}", build_id(&key)))?;
    let nonce = String::from_utf8(nonce).unwrap();
    let sig = key.sign(format!("VoiceRust cdn.finty.space /voicerust/v1/pack {nonce}").as_bytes());
    net::post(
        &format!("{BASE}/pack"),
        &format!("{public}{nonce}{}", hex::encode(sig.to_bytes())),
        8_000_000,
    )
    .ok_or_else(|| format!("Build {}", build_id(&key)))
}
