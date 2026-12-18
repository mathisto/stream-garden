"""Fetch Stream Garden's third-party assets into assets/vendor/ and record provenance.

Every asset is free to use: CC0 unless the table says otherwise. Downloads are not committed
(assets/vendor/ is gitignored); this script and assets/PROVENANCE.csv are, so a fresh checkout
can rebuild the folder. Run: python -I tools/fetch_assets.py
"""

import csv
import hashlib
import json
import sys
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
VENDOR = ROOT / "assets" / "vendor"
UA = {"User-Agent": "stream-garden-asset-fetch/0.1"}

# Poly Haven photo-scanned rocks, CC0. https://polyhaven.com/license
POLYHAVEN_ROCKS = [
    "rock_moss_set_01",
    "rock_moss_set_02",
    "boulder_01",
    "namaqualand_boulder_02",
    "namaqualand_boulder_03",
    "stone_01",
    "rock_07",
    "rock_09",
]

# (folder, url, page, author, license)
SOUNDS = [
    (
        "sounds/thimras-park-river",
        "https://opengameart.org/sites/default/files/park_ambience_river.wav",
        "https://opengameart.org/content/park-ambiences",
        "Thimras",
        "CC0-1.0",
    ),
    (
        "sounds/kurt-stream",
        "https://opengameart.org/sites/default/files/stream-waterfall.zip",
        "https://opengameart.org/content/stream-sounds",
        "kurt",
        "CC-BY-3.0 (credit: kurt, opengameart.org/content/stream-sounds)",
    ),
    (
        # A close-miked small forest stream, 4 min. Freesound's original needs a login; its
        # public high-quality preview (Vorbis, 48 kHz stereo, 192 kb/s) does not.
        "sounds/trp-brook",
        "https://cdn.freesound.org/previews/567/567730_97550-hq.ogg",
        "https://freesound.org/people/TRP/sounds/567730/",
        "TRP",
        "CC0-1.0",
    ),
    # The stream options (2026-12-14; docs/research/2026-12-14-stream-sound-options.md), all
    # Freesound high-quality previews. A: a full, dark Dolomites mountain stream (also D's body).
    (
        "sounds/bassimat-stream",
        "https://cdn.freesound.org/previews/869/869104_15636277-hq.ogg",
        "https://freesound.org/people/bassimat/sounds/869104/",
        "bassimat",
        "CC0-1.0",
    ),
    # B, and D's sparkle: a bright, detailed creek on a wide, uncorrelated pair (96 kHz source).
    (
        "sounds/bruno-auzet-creek",
        "https://cdn.freesound.org/previews/690/690325_11519060-hq.ogg",
        "https://freesound.org/people/bruno.auzet/sounds/690325/",
        "bruno.auzet",
        "CC0-1.0",
    ),
    # D's babble: a smooth, very steady alpine creek.
    (
        "sounds/vollkornbrot-creek",
        "https://cdn.freesound.org/previews/423/423623_2661213-hq.ogg",
        "https://freesound.org/people/vollkornbrot/sounds/423623/",
        "vollkornbrot",
        "CC0-1.0",
    ),
    # The plinks of B and D (tools/make_plinks.py): a calm trickle with sparse, clear drops.
    (
        "sounds/nox-sound-trickle",
        "https://cdn.freesound.org/previews/465/465619_9250976-hq.ogg",
        "https://freesound.org/people/Nox_Sound/sounds/465619/",
        "Nox_Sound",
        "CC0-1.0",
    ),
    # The shishi-odoshi's water (2026-12-14; tools/shishi_sounds.py cuts them): a tap filling a
    # bucket, then single drips, and a bucket poured out.
    (
        "sounds/levi_cunha-filling-bucket",
        "https://cdn.freesound.org/previews/657/657175_14124622-hq.ogg",
        "https://freesound.org/people/levi_cunha/sounds/657175/",
        "levi_cunha",
        "CC0-1.0",
    ),
    (
        "sounds/breviceps-bucket-pour",
        "https://cdn.freesound.org/previews/508/508178_9159316-hq.ogg",
        "https://freesound.org/people/Breviceps/sounds/508178/",
        "Breviceps",
        "CC0-1.0",
    ),
    # The leaf options (2026-12-14; docs/research/2026-12-14-leaf-sound-options.md). A: wind in
    # summer trees, the most body and the fewest clicks of twelve candidates.
    (
        "sounds/teadrinker-summer-trees",
        "https://cdn.freesound.org/previews/403/403051_338690-hq.ogg",
        "https://freesound.org/people/teadrinker/sounds/403051/",
        "teadrinker",
        "CC0-1.0",
    ),
    # B: one tree close by in gusts, with the roar of distant treetops in its lulls.
    (
        "sounds/anya-media-tree-gusts",
        "https://cdn.freesound.org/previews/523/523389_2010973-hq.ogg",
        "https://freesound.org/people/Anya_Media/sounds/523389/",
        "Anya_Media",
        "CC0-1.0",
    ),
]


def get(url: str) -> bytes:
    with urllib.request.urlopen(urllib.request.Request(url, headers=UA), timeout=120) as r:
        return r.read()


def save(path: Path, data: bytes) -> str:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(data)
    return hashlib.sha256(data).hexdigest()


def main() -> int:
    rows = []
    for rid in POLYHAVEN_ROCKS:
        info = json.loads(get(f"https://api.polyhaven.com/info/{rid}"))
        files = json.loads(get(f"https://api.polyhaven.com/files/{rid}"))["gltf"]["1k"]["gltf"]
        folder = VENDOR / "rocks" / rid
        if (folder / f"{rid}_1k.gltf").exists():
            print("have", rid)
        else:
            print("get ", rid)
            save(folder / Path(files["url"]).name, get(files["url"]))
            for rel, f in files.get("include", {}).items():
                save(folder / rel, get(f["url"]))
        authors = ", ".join(info.get("authors", {}))
        rows.append([f"rocks/{rid}", f"https://polyhaven.com/a/{rid}", authors, "CC0-1.0", files["url"]])

    for folder, url, page, author, lic in SOUNDS:
        path = VENDOR / folder / Path(url).name
        if path.exists():
            print("have", path.name)
        else:
            print("get ", path.name)
            save(path, get(url))
        rows.append([folder, page, author, lic, url])

    # Keep the rows other tools added (generated models, textures and sounds).
    csv_path = ROOT / "assets" / "PROVENANCE.csv"
    mine = {r[0] for r in rows}
    if csv_path.exists():
        with open(csv_path, newline="", encoding="utf-8") as f:
            rows += [r for r in list(csv.reader(f))[1:] if r and r[0] not in mine]
    with open(csv_path, "w", newline="", encoding="utf-8") as f:
        w = csv.writer(f)
        w.writerow(["asset", "page", "author", "license", "source_url"])
        w.writerows(rows)
    print("wrote assets/PROVENANCE.csv")
    return 0


if __name__ == "__main__":
    sys.exit(main())
