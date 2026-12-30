import hashlib
from io import BytesIO
import json
from pathlib import Path
import tempfile
import unittest
from cryptography.exceptions import InvalidSignature
from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PrivateKey
import receive


class Activation(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.key = Ed25519PrivateKey.generate()
        receive.BASE = Path(self.tmp.name)
        receive.BUILDS = receive.BASE/"builds"
        for name in ["downloads", "releases", "builds"]:
            (receive.BASE/name).mkdir()

    def packet(self, version, data=b"setup"):
        names = [f"VoiceRust-Setup-{version}.exe", f"VoiceRust-{version}.dmg", "PRIVACY.md", "TERMS.md"]
        files = [data, b"mac", b"privacy", b"terms"]
        items = [dict(name=n, size=len(f), build_id=f"{i:024x}",
                      digest="sha256:"+hashlib.sha256(f).hexdigest())
                 for i, (n, f) in enumerate(zip(names, files))]
        payload = json.dumps(dict(tag_name="v"+version, draft=False, prerelease=False,
                                  assets=items[:2], documents=items[2:])).encode()+b"\n"
        return b"VoiceRust-CDN-1\n"+self.key.sign(payload).hex().encode()+b"\n"+payload+b"".join(files)

    def send(self, data):
        receive.receive(BytesIO(data), self.key.public_key())

    def test_activation_and_recovery(self):
        packet = self.packet("1.0.0")
        self.send(packet)
        (receive.BUILDS/("0"*24)).unlink()
        self.send(packet)
        self.assertEqual(len(list(receive.BUILDS.iterdir())), 2)
        with self.assertRaises(ValueError):
            self.send(self.packet("1.0.0", b"different"))
        with self.assertRaises(ValueError):
            self.send(self.packet("1.1.0")[:-1])
        with self.assertRaises(InvalidSignature):
            self.send(packet.replace(b"v1.0.0", b"v2.0.0"))
        self.assertEqual((receive.BASE/"current").resolve().name, "1.0.0")
        self.send(self.packet("1.1.0"))
        with self.assertRaises(ValueError):
            self.send(packet)
        self.assertEqual((receive.BASE/"current").resolve().name, "1.1.0")


if __name__ == "__main__":
    unittest.main()
