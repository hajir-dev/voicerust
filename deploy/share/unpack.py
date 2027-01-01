"""Writes the clips of a shared soundboard to a folder, for review."""
import json
import pathlib
import sys

data = pathlib.Path(sys.argv[1]).read_bytes()
out = pathlib.Path(sys.argv[2])
assert data[:8] == b"VRBOARD1"
size = int.from_bytes(data[8:12], "little")
head = json.loads(data[12:12 + size])
at = 12 + size
out.mkdir(parents=True, exist_ok=True)
print(head["name"])
for n, clip in enumerate(head["clips"], 1):
    assert clip["format"] in ("wav", "mp3")
    # Names come from strangers, so they never become part of a path.
    (out / f"{n:02}.{clip['format']}").write_bytes(data[at:at + clip["size"]])
    print(f"{n:02} {clip['name']!r}")
    at += clip["size"]
