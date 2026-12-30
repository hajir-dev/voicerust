"""Publish only stable installers downloaded from a GitHub release."""
import hashlib
import json
import os
from pathlib import Path
import re
import struct
import subprocess
import sys
from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PrivateKey
from cryptography.hazmat.primitives.serialization import Encoding, PublicFormat


def build_id(exe):
    seed = hashlib.sha256(b"VoiceRust/clip-build/v1\0" + exe).digest()
    pub = Ed25519PrivateKey.from_private_bytes(seed).public_key()
    return hashlib.sha256(pub.public_bytes(Encoding.Raw, PublicFormat.Raw)).hexdigest()[:24]


def windows_exe(data):
    # The GNU setup embeds PROGRAM verbatim, alongside the smaller uninstaller.
    if not data.startswith(b"MZ"):
        raise ValueError("Not a Windows setup")
    candidates = []
    for m in re.finditer(b"MZ", data):
        start = m.start()
        if not start or start + 64 > len(data):
            continue
        pe = start + struct.unpack_from("<I", data, start + 60)[0]
        if data[pe:pe+6] != b"PE\0\0\x64\x86":
            continue
        count = struct.unpack_from("<H", data, pe + 6)[0]
        sections = pe + 24 + struct.unpack_from("<H", data, pe + 20)[0]
        end = max(sum(struct.unpack_from("<II", data, sections + i*40 + 16)) for i in range(count))
        symbols, n = struct.unpack_from("<II", data, pe + 12)
        if symbols:
            pos = symbols + 18*n
            end = max(end, pos + struct.unpack_from("<I", data, start + pos)[0])
        if end > 3_000_000 and start + end <= len(data):
            candidates.append(data[start:start+end])
    if len(candidates) != 1:
        raise ValueError("Expected one embedded VoiceRust binary")
    return candidates[0]


def make_bundle(folder, key):
    release = json.loads((folder / "release.json").read_bytes())
    tag = release["tag_name"]
    if release["draft"] or release["prerelease"] or not re.fullmatch(r"v[0-9]+\.[0-9]+\.[0-9]+", tag):
        raise ValueError("Expected a stable release")
    expected = {a["name"]: a for a in release["assets"]}
    assets, docs, contents = [], [], []
    for name in [f"VoiceRust-Setup-{tag[1:]}.exe", f"VoiceRust-{tag[1:]}.dmg", "PRIVACY.md", "TERMS.md"]:
        path = folder / name
        data = path.read_bytes()
        contents.append(data)
        item = dict(name=name, size=len(data), digest="sha256:"+hashlib.sha256(data).hexdigest())
        if name.endswith(".md"):
            docs.append(item)
            continue
        if any(expected[name][k] != val for k, val in item.items()):
            raise ValueError("Release checksum mismatch: " + name)
        if name.endswith(".exe"):
            exe = windows_exe(data)
        else:
            exe = subprocess.check_output(["7z", "e", "-so", str(path),
                                           "VoiceRust.app/Contents/MacOS/voicerust"])
            if exe[:4] not in (b"\xca\xfe\xba\xbe", b"\xca\xfe\xba\xbf"):
                raise ValueError("Expected a universal Mac application")
        item.update(build_id=build_id(exe), url="https://cdn.finty.space/voicerust/downloads/"+name)
        assets.append(item)
        print(name, item["build_id"], file=sys.stderr)
    notes = (release.get("body") or "").split("## Unduh")[0].strip()
    manifest = dict(tag_name=tag, draft=False, prerelease=False, body=notes,
                    assets=assets, documents=docs)
    raw = json.dumps(manifest, ensure_ascii=False, separators=(",", ":")).encode() + b"\n"
    return b"VoiceRust-CDN-1\n" + key.sign(raw).hex().encode() + b"\n" + raw + b"".join(contents)


if __name__ == "__main__":
    signer = Ed25519PrivateKey.from_private_bytes(bytes.fromhex(os.environ.pop("SIGNING_KEY")))
    if signer.public_key().public_bytes(Encoding.Raw, PublicFormat.Raw).hex() != Path(__file__).with_name("public.hex").read_text().strip():
        raise ValueError("Unexpected signing key")
    sys.stdout.buffer.write(make_bundle(Path(sys.argv[1]), signer))
