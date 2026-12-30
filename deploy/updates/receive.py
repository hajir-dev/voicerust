"""Forced SSH command. Accept only signed, bounded VoiceRust release streams."""
import fcntl
import hashlib
import json
import os
from pathlib import Path
import re
import sys
import tempfile
from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PublicKey

BASE = Path("/srv/voicerust-public")
BUILDS = Path("/etc/voicerust/builds")


def version(tag):
    if not re.fullmatch(r"v(0|[1-9][0-9]{0,8})(\.(0|[1-9][0-9]{0,8})){2}", tag):
        raise ValueError("Invalid release tag")
    return tuple(map(int, tag[1:].split(".")))


def store(path, data):
    if path.exists():
        if path.read_bytes() != data:
            raise ValueError(f"Immutable file differs: {path.name}")
        return
    with tempfile.NamedTemporaryFile(dir=BASE, delete=False) as tmp:
        tmp.write(data)
    os.chmod(tmp.name, 0o644)
    os.replace(tmp.name, path)


def receive(stream, key):
    if stream.readline(32) != b"VoiceRust-CDN-1\n":
        raise ValueError("Invalid protocol")
    signature = stream.readline(130).strip()
    payload = stream.readline(256001)
    if len(payload) > 256000 or not payload.endswith(b"\n"):
        raise ValueError("Invalid manifest size")
    key.verify(bytes.fromhex(signature.decode()), payload)
    info = json.loads(payload)
    tag = info["tag_name"]
    new = version(tag)
    v = tag[1:]
    assets = info["assets"]
    names = [f"VoiceRust-Setup-{v}.exe", f"VoiceRust-{v}.dmg"]
    if info["draft"] or info["prerelease"] or [a["name"] for a in assets] != names:
        raise ValueError("Invalid asset list")
    for a in assets:
        if not re.fullmatch("[0-9a-f]{24}", a["build_id"]):
            raise ValueError("Invalid build ID")
    docs = info["documents"]
    if [a["name"] for a in docs] != ["PRIVACY.md", "TERMS.md"]:
        raise ValueError("Invalid documents")
    with (BASE / ".publish.lock").open("a") as lock:
        fcntl.flock(lock, fcntl.LOCK_EX)
        current = BASE / "current/latest.json"
        previous = json.loads(current.read_bytes()) if current.exists() else None
        if previous and new < version(previous["tag_name"]):
            raise ValueError("Refusing downgrade")
        same = previous and tag == previous["tag_name"]
        if same and {a["name"]: a["digest"] for a in previous["assets"]} != {
                a["name"]: a["digest"] for a in assets}:
            raise ValueError("Cannot replace a published installer")
        folder = BASE / "releases" / v
        files = {}
        for a in assets + docs:
            size = a["size"]
            if not 0 < size <= (128 * 1024**2 if a in assets else 1024**2):
                raise ValueError("File size outside limits")
            data = stream.read(size)
            if len(data) != size or "sha256:" + hashlib.sha256(data).hexdigest() != a["digest"]:
                raise ValueError("Invalid data for " + a["name"])
            files[a["name"]] = data
        if stream.read(1):
            raise ValueError("Extra input")
        for name in names:
            store(BASE / "downloads" / name, files[name])
        if not same:
            folder.mkdir(mode=0o755, exist_ok=True)
            for a in docs:
                store(folder / a["name"], files[a["name"]])
            store(folder / "latest.json", payload)
            store(folder / "latest.sig", signature)
        for a in assets:
            entry = BUILDS / a["build_id"]
            if not entry.exists():
                entry.touch(mode=0o644, exist_ok=False)
        if not same:
            link = BASE / f".next-{os.getpid()}"
            link.symlink_to(folder)
            link.replace(BASE / "current")
        print(tag, "verified" if same else "activated", *(a["build_id"] for a in assets))


if __name__ == "__main__":
    os.umask(0o022)
    public = Path(__file__).with_name("public.hex").read_text().strip()
    receive(sys.stdin.buffer, Ed25519PublicKey.from_public_bytes(bytes.fromhex(public)))
