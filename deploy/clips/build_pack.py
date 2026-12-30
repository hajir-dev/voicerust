from pathlib import Path
import json,hashlib,struct,sys
root=Path(__file__).resolve().parents[2]
src=Path(sys.argv[1])
dest=Path(sys.argv[2])
pack=bytearray()
for row in json.loads((root/'assets/clips.json').read_text()):
    data=(src/(row['slug']+'.mp3')).read_bytes()
    if len(data)>500000 or hashlib.sha256(data).hexdigest()!=row['sha256']:
        raise ValueError(row['slug'])
    pack.extend(struct.pack('<I',len(data)))
    pack.extend(data)
dest.write_bytes(pack)
print('Bundle SHA-256',hashlib.sha256(pack).hexdigest())
