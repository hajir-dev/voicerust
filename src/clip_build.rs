//! Build-level access for public desktop clients, not hardware attestation.
//! Anyone with the same executable can reproduce this proof. Never use it
//! to authenticate a person or to authorize access to personal data.
use ed25519_dalek::SigningKey;
use sha2::{Digest, Sha256};
use std::{fs::File, io, path::Path};

pub fn build_key(file: &Path) -> io::Result<SigningKey> {
    let mut hash = Sha256::new();
    hash.update(b"VoiceRust/clip-build/v1\0");
    io::copy(&mut File::open(file)?, &mut hash)?;
    Ok(SigningKey::from_bytes(&hash.finalize().into()))
}

pub fn build_id(key: &SigningKey) -> String {
    hex::encode(&Sha256::digest(key.verifying_key().as_bytes())[..12])
}
