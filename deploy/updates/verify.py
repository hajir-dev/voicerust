import json
import hashlib
from pathlib import Path
import subprocess
import sys
from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PublicKey


def fetch(path):
    return subprocess.check_output(["curl", "-q", "-fsS", "--retry", "3", "--max-time", "120",
                                    "https://cdn.finty.space/voicerust/" + path])


release = json.loads(Path(sys.argv[1]).read_bytes())
expected = {a["name"]: a["digest"] for a in release["assets"]}
raw = fetch("updates/latest.json")
key = Ed25519PublicKey.from_public_bytes(bytes.fromhex(Path(__file__).with_name("public.hex").read_text()))
key.verify(bytes.fromhex(fetch("updates/latest.sig").decode()), raw)
info = json.loads(raw)
if info["tag_name"] != release["tag_name"] or len(info["assets"]) != 2:
    raise ValueError("Unexpected live version")
for a in info["assets"]:
    data = fetch("downloads/" + a["name"])
    if not (len(data) == a["size"] and
            "sha256:"+hashlib.sha256(data).hexdigest() == a["digest"] == expected[a["name"]]):
        raise ValueError("Live installer mismatch")
    print("Verified", a["name"], a["digest"])
