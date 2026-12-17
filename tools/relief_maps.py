"""Builds the depth maps for relief (parallax) mapping from measured height maps.

    python -P tools/relief_maps.py

Bevy's `StandardMaterial::depth_map` wants white for the bottom and black for the top, the
opposite of a height map, so each map is inverted. Each is blurred by about one pixel, as Bevy's
documentation advises against steep steps, and stretched to the full 0-1 range so that the
material's `parallax_depth_scale` alone sets the relief.

- Bark: the Poly Haven scans' own height maps (`*_disp_2k.jpg`, fetched by
  tools/fetch_textures.py), at the bark color's resolution. They tile, so the blur wraps.
- Thatch: the height baked onto the azumaya's roof atlas by tools/blender/azumaya.py
  (`.scratch/bake/azumaya/thatch_height.png`). The atlas does not tile.

Also prints how many meters one UV unit covers on each surface, which `src/relief.rs` needs to
turn a relief in centimeters into a `parallax_depth_scale`. Output: assets/textures/relief_<name>.png.
See docs/research/2026-12-14-surface-depth.md.
"""

import json
import struct
from pathlib import Path

import numpy as np
from PIL import Image

ROOT = Path(__file__).resolve().parent.parent
TEX = ROOT / "assets" / "vendor" / "textures"
OUT = ROOT / "assets" / "textures"

# (output name, source, size px, tiles, meters per UV unit or a model's material to measure)
MAPS = [
    ("sakura_bark", TEX / "sakura_bark" / "sakura_bark_disp_2k.jpg", 1024, True, 1.6),
    ("hackberry_bark", TEX / "japanese_hackberry_bark" / "japanese_hackberry_bark_disp_2k.jpg", 1024, True, 1.89),
    ("pine_bark", TEX / "pine_bark" / "pine_bark_disp_2k.jpg", 1024, True, 1.0),
    ("thatch", ROOT / ".scratch" / "bake" / "azumaya" / "thatch_height.png", 2048, False, ("azumaya/azumaya.glb", "Thatch")),
]


def blur(h: np.ndarray, wrap: bool) -> np.ndarray:
    """A 3x3 binomial blur (about one pixel)."""
    if not wrap:
        h = np.pad(h, 1, mode="edge")
    k = (0.25, 0.5, 0.25)
    for axis in (0, 1):
        h = sum(w * np.roll(h, s, axis) for w, s in zip(k, (-1, 0, 1)))
    return h if wrap else h[1:-1, 1:-1]


def meters_per_uv(model: str, material: str) -> float:
    """Median ratio of world edge length to UV edge length over the material's triangles."""
    b = (ROOT / "assets" / "models" / model).read_bytes()
    n = struct.unpack("<I", b[12:16])[0]
    j = json.loads(b[20 : 20 + n])
    bin_at = 20 + n + 8
    mat = next(i for i, m in enumerate(j["materials"]) if m["name"] == material)

    def read(acc_i: int) -> np.ndarray:
        acc = j["accessors"][acc_i]
        view = j["bufferViews"][acc["bufferView"]]
        comps = {"SCALAR": 1, "VEC2": 2, "VEC3": 3}[acc["type"]]
        dtype = {5126: np.float32, 5125: np.uint32, 5123: np.uint16}[acc["componentType"]]
        start = bin_at + view.get("byteOffset", 0) + acc.get("byteOffset", 0)
        return np.frombuffer(b, dtype, acc["count"] * comps, start).reshape(acc["count"], comps)

    ratios = []
    for mesh in j["meshes"]:
        for p in mesh["primitives"]:
            if p.get("material") != mat:
                continue
            pos, uv = read(p["attributes"]["POSITION"]), read(p["attributes"]["TEXCOORD_0"])
            tri = read(p["indices"]).reshape(-1, 3)
            for a, c in ((0, 1), (1, 2), (2, 0)):
                world = np.linalg.norm(pos[tri[:, a]] - pos[tri[:, c]], axis=1)
                tex = np.linalg.norm(uv[tri[:, a]] - uv[tri[:, c]], axis=1)
                ok = tex > 1e-5
                ratios.append(world[ok] / tex[ok])
    return float(np.median(np.concatenate(ratios)))


def main() -> None:
    for name, src, size, tiles, scale in MAPS:
        img = Image.open(src).convert("F")
        if img.size != (size, size):
            img = img.resize((size, size), Image.Resampling.LANCZOS)
        h = np.asarray(img, dtype=np.float64)
        h = blur(h, tiles)
        lo, hi = np.percentile(h, 0.5), np.percentile(h, 99.5)
        depth = 1.0 - np.clip((h - lo) / (hi - lo), 0.0, 1.0)
        Image.fromarray(np.round(depth * 255).astype(np.uint8), "L").save(OUT / f"relief_{name}.png", optimize=True)
        m = scale if isinstance(scale, float) else meters_per_uv(*scale)
        print(f"relief_{name}.png: {size} px, {m:.3f} m per UV unit, mean depth {depth.mean():.2f}")


if __name__ == "__main__":
    main()
