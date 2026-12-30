"""Collects the licence texts of every library inside VoiceRust for Windows and macOS and its Windows installer.
Run from the project folder: python assets/licenses.py"""
import json, pathlib, subprocess
found = {}
WINDOWS, MAC = "x86_64-pc-windows-gnu", "aarch64-apple-darwin"
for manifest, target in (("Cargo.toml", WINDOWS), ("Cargo.toml", MAC), ("installer/Cargo.toml", WINDOWS)):
    meta = json.loads(subprocess.check_output(
        ["cargo", "metadata", "--format-version", "1", "--locked", "--offline",
         "--filter-platform", target, "--manifest-path", manifest]))
    nodes = {n["id"]: n for n in meta["resolve"]["nodes"]}
    todo, seen = [meta["resolve"]["root"]], set()
    while todo:
        i = todo.pop()
        if i in seen:
            continue
        seen.add(i)
        # Build and test tools are not part of the programs.
        todo += [d["pkg"] for d in nodes[i]["deps"] if any(k["kind"] is None for k in d["dep_kinds"])]
    for p in meta["packages"]:
        if p["id"] in seen and p["source"]:
            found[p["name"], p["version"]] = p
texts, out = {}, ["VoiceRust uses the following open-source libraries.\n"]
for (name, version), p in sorted(found.items()):
    folder = pathlib.Path(p["manifest_path"]).parent
    files = sorted(f for f in folder.iterdir() if f.is_file() and f.name.upper().startswith(("LICENSE", "LICENCE", "COPYING", "NOTICE", "UNLICENSE")))
    marks = []
    for f in files:
        text = "\n".join(l.rstrip() for l in f.read_text("utf-8", "replace").splitlines()).strip()
        marks.append(texts.setdefault(text, len(texts) + 1))
    out.append(f"{name} {version}  {p['license'] or 'see text'}  {p['repository'] or ''}  texts: {', '.join(map(str, marks)) or 'none shipped'}")
for text, number in texts.items():
    out.append(f"\n{'=' * 72}\nText {number}\n{'=' * 72}\n{text}")
pathlib.Path("assets/THIRD-PARTY.txt").write_text("\n".join(out) + "\n", "utf-8", newline="\n")
print(len(found), "libraries,", len(texts), "texts; without a text:", [f"{n} ({p['license']})" for (n, _), p in sorted(found.items()) if f"{n} {p['version']}" in "\n".join(o for o in out if "none shipped" in o)])
