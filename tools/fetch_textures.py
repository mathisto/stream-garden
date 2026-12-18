"""Downloads the CC0 texture sets the Blender scripts and texture tools bake from.

    python tools/fetch_textures.py [id ...]

Each set lands in assets/vendor/textures/<id>/ as <id>_<map>_2k.jpg (diffuse, roughness, OpenGL
normal, displacement, the paint mask where the set has one, and the opacity of a cut-out leaf). assets/vendor/
is gitignored. Most sets are bake inputs whose baked results ship inside the models; the game itself
loads aerial_grass_rock and mossy_rock from there, so run this before the first launch.

Poly Haven's public API lists the files (https://api.polyhaven.com/files/<id>); ambientCG's
(https://ambientcg.com/api/v2/full_json?id=<id>&include=downloadData) lists a zip per
resolution, from which only the named images are read. Both license everything CC0
(https://polyhaven.com/license, https://ambientcg.com/license). Sets already on disk are skipped.
"""

import io
import json
import os
import sys
import urllib.request
import zipfile

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "assets", "vendor", "textures")
# The sets the game and the Blender scripts use, and why.
SETS = {
    "aerial_grass_rock": "render.rs loads its normal map for the meadow; tools/ground_detail.py its color",
    "mossy_rock": "slab.rs loads it for the stepping stones and the kneeling stone",
    "hinoki_planks": "bridge: the grain under the paint and on the rail tops",
    "wood_planks_grey": "bridge: weathered deck boards",
    "wood_peeling_paint_weathered": "bridge: where paint flakes off (its mask)",
    "moss_wood": "bridge: moss and algae on the underside and the piles",
    "tiger_rock": "stone.py: granite relief and grain, retinted gray, for lanterns and the basin",
    "thatch_roof_angled": "azumaya.py: the roof's stalks, retinted to aged kaya",
    "japanese_cedar_bark": "azumaya.py: the barked cedar posts",
    "japanese_cedar_planks": "azumaya.py: beams and benches, weathered toward silver",
    "sakura_bark": "sakura.py: the cherry trees' bark, lenticels around the trunk",
    "pine_bark": "pine.py: the black pine's plated bark",
    "japanese_hackberry_bark": "sakura.py --species maple*: smooth gray bark, the nearest scan to a Japanese maple's",
}
# ambientCG sets: id -> why. Their zips hold <id>_2K-JPG_<Map>.jpg.
ACG_SETS = {
    "Leaf001": "tools/leaves.py: the leaf the clipped shrubs' canopy texture is built from",
    "Moss002": "tools/ground_detail.py: cushion moss for the moss lawns round the pond and the garden",
}
ACG_MAPS = {"Color": "diff", "Roughness": "rough", "NormalGL": "nor_gl", "Opacity": "opacity"}
MAPS = {"Diffuse": "diff", "Rough": "rough", "nor_gl": "nor_gl", "Mask": "mask", "Displacement": "disp"}
AGENT = {"User-Agent": "stream-garden-texture-fetch/1.0"}


def get(url):
    with urllib.request.urlopen(urllib.request.Request(url, headers=AGENT), timeout=60) as r:
        return r.read()


def fetch(asset):
    out = os.path.join(ROOT, asset)
    os.makedirs(out, exist_ok=True)
    files = json.loads(get(f"https://api.polyhaven.com/files/{asset}"))
    for key, short in MAPS.items():
        if key not in files:
            continue
        path = os.path.join(out, f"{asset}_{short}_2k.jpg")
        if os.path.exists(path):
            continue
        entry = files[key]["2k"]["jpg"]
        data = get(entry["url"])
        if len(data) != entry["size"]:
            sys.exit(f"{asset} {short}: got {len(data)} bytes, expected {entry['size']}")
        with open(path, "wb") as f:
            f.write(data)
        print(f"{asset} {short}: {len(data) // 1024} KB")


def fetch_acg(asset):
    out = os.path.join(ROOT, asset)
    want = {f"{asset}_2K-JPG_{k}.jpg": os.path.join(out, f"{asset}_{v}_2k.jpg") for k, v in ACG_MAPS.items()}
    # A set without a map (Moss002 has no opacity) counts as fetched once its color is here.
    if os.path.exists(want[f"{asset}_2K-JPG_Color.jpg"]):
        return
    os.makedirs(out, exist_ok=True)
    info = json.loads(get(f"https://ambientcg.com/api/v2/full_json?id={asset}&include=downloadData"))
    downloads = [
        d
        for folder in info["foundAssets"][0]["downloadFolders"].values()
        for cat in folder["downloadFiletypeCategories"].values()
        for d in cat["downloads"]
        if d["attribute"] == "2K-JPG"
    ]
    entry = downloads[0]
    data = get(entry["downloadLink"])
    if len(data) != entry["size"]:
        sys.exit(f"{asset}: got {len(data)} bytes, expected {entry['size']}")
    # Read only the images we name, by exact member name, and write them under our own names.
    with zipfile.ZipFile(io.BytesIO(data)) as z:
        for member, path in want.items():
            if member in z.namelist():
                with open(path, "wb") as f:
                    f.write(z.read(member))
                print(f"{asset} {os.path.basename(path)}: {os.path.getsize(path) // 1024} KB")


if __name__ == "__main__":
    for a in sys.argv[1:] or [*SETS, *ACG_SETS]:
        fetch_acg(a) if a in ACG_SETS else fetch(a)
