"""Draws the autumn leaf atlases for the Season control (`src/seasons.rs`) into assets/textures/.

The trees' foliage is alpha-clipped cards cut from a 4x4 atlas (`tools/blender/sakura.py`). In
autumn the season swaps each tree's atlas for one drawn here, tile for tile in the same grid:

* `koyo_sakura.png`: the Somei-Yoshino's leaves turned red-orange to yellow, ovate and doubly
  toothed, fewer to a tile than the blossom they replace, so the crown thins.
* `koyo_maple_crimson.png`, `koyo_maple_scarlet.png`: the two near momiji at their peak, one deep
  crimson, one scarlet with orange sprays.
* `koyo_maple_mixed.png`: the far hills' green maples, turned a mix of yellow, orange and red with
  a few still green-gold.
* `koyo_litter.png`: a 2x2 atlas of single leaves for the falling leaves (`petals.rs`) and the
  leaves lying on the ground (`fallen.rs`): a red and an orange momiji, a red-orange and a
  yellow-brown sakura leaf, stem at the top of each cell.

Colors are sRGB, as the Blender build writes its atlases. Run: `python -P -E tools/seasons_atlases.py`.
"""

import math
import random
import sys
from pathlib import Path

import numpy as np
from PIL import Image

OUT = Path(__file__).resolve().parent.parent / "assets" / "textures"
N = 2048

# Momiji at their peak, sRGB: crimson to scarlet, from the cyanidin that builds in the cooling
# leaf (research note), and the carotenoid oranges and yellows of leaves that make less of it.
CRIMSON = [(0.55, 0.03, 0.05), (0.68, 0.05, 0.06), (0.45, 0.02, 0.06), (0.75, 0.1, 0.06)]
SCARLET = [(0.86, 0.12, 0.04), (0.92, 0.3, 0.05), (0.8, 0.07, 0.04), (0.95, 0.45, 0.08)]
MIXED = [(0.93, 0.66, 0.12), (0.9, 0.45, 0.07), (0.78, 0.16, 0.05), (0.84, 0.78, 0.22), (0.62, 0.62, 0.14)]
# Somei-Yoshino in autumn: red-orange to bright orange, some yellow (RHS, Keele arboretum).
SAKURA = [(0.82, 0.28, 0.06), (0.72, 0.14, 0.05), (0.9, 0.5, 0.1), (0.88, 0.68, 0.18)]
SPOT = np.array([0.32, 0.16, 0.06])


def blend(img, x0, y0, col, alpha):
    region = img[y0 : y0 + alpha.shape[0], x0 : x0 + alpha.shape[1]]
    a = alpha[..., None]
    region[..., :3] = col * a + region[..., :3] * (1 - a)
    region[..., 3] = alpha + region[..., 3] * (1 - alpha)


def frame(img, cx, cy, size):
    h, w, _ = img.shape
    x0, x1 = int(max(0, cx - size - 2)), int(min(w, cx + size + 3))
    y0, y1 = int(max(0, cy - size - 2)), int(min(h, cy + size + 3))
    if x0 >= x1 or y0 >= y1:
        return None
    ys, xs = np.mgrid[y0:y1, x0:x1].astype(np.float64)
    return x0, y0, (xs - cx) / size, (ys - cy) / size


def momiji(img, cx, cy, size, rot, color, rng):
    """A seven-lobed Japanese maple leaf, stem toward rot + pi (as `sakura.py` draws it), colored
    from a warmer base to its own color at the lobe tips."""
    f = frame(img, cx, cy, size)
    if f is None:
        return
    x0, y0, dx, dy = f
    inside = np.zeros(dx.shape, bool)
    rib = np.zeros(dx.shape, bool)
    reach = np.zeros(dx.shape)
    for k in range(7):
        ang = rot + (k - 3) * math.radians(38)
        length = (1.0, 0.92, 0.78, 0.5)[abs(k - 3)]
        c, s = math.cos(ang), math.sin(ang)
        u, v = (c * dx + s * dy) / length, -s * dx + c * dy
        uc = np.clip(u, 0, 1)
        half = 0.2 * np.clip(np.sin(np.pi * uc), 0, 1) ** 0.7 * (1 - 0.45 * uc)
        lobe = (u > 0) & (u < 1) & (np.abs(v) < half * length)
        lobe &= ~((np.abs(v) > half * length * 0.82) & (np.sin(u * 70) > 0.4))
        inside |= lobe
        reach = np.where(lobe, np.maximum(reach, uc), reach)
        rib |= (u > 0) & (u < 0.85) & (np.abs(v) < 0.012)
    along = math.cos(rot) * dx + math.sin(rot) * dy
    stem = (np.abs(-math.sin(rot) * dx + math.cos(rot) * dy) < 0.02) & (along > -0.45) & (along < 0)
    if not (inside | stem).any():
        return
    color = np.array(color)
    # The base of the blade colors last: warmer and yellower toward the stem on some leaves.
    warm = rng.uniform(0.0, 0.45)
    base = np.clip(color * np.array([1.05, 1.6, 1.2]) + np.array([0.05, 0.12, 0.0]), 0, 1)
    t = np.clip(reach, 0, 1)[..., None]
    col = color * t + (color * (1 - warm) + base * warm) * (1 - t)
    col = col * (0.82 + 0.28 * np.clip(np.hypot(dx, dy), 0, 1))[..., None]
    col = np.where(rib[..., None], col * 1.2 + 0.03, col)
    col = np.where(stem[..., None], (color * 0.6)[None, None, :], col)
    blend(img, x0, y0, np.clip(col, 0, 1), (inside | stem).astype(np.float64))


def sakura_leaf(img, cx, cy, size, rot, color, rng):
    """An ovate cherry leaf with a pointed tip and a doubly toothed edge, stem toward rot + pi,
    with a pale midrib, side veins and a few brown spots of age."""
    f = frame(img, cx, cy, size)
    if f is None:
        return
    x0, y0, dx, dy = f
    c, s = math.cos(rot), math.sin(rot)
    # u along the leaf from its base (-0.55) to its tip (1.0), v across.
    u, v = c * dx + s * dy, -s * dx + c * dy
    t = np.clip((u + 0.55) / 1.55, 0, 1)
    half = 0.36 * np.sin(np.pi * t**0.8) ** 0.9 * (1 - 0.35 * t)
    teeth = 0.018 * (np.sin(t * 95) > 0.2) + 0.012 * (np.sin(t * 190) > 0.5)
    inside = (t > 0) & (t < 1) & (np.abs(v) < half - teeth)
    stem = (np.abs(v) < 0.022) & (u < -0.5) & (u > -0.85)
    if not (inside | stem).any():
        return
    color = np.array(color)
    rib = (np.abs(v) < 0.014) & inside
    vein = inside & (np.abs(np.sin((u - np.abs(v) * 0.9) * 22)) < 0.12) & (np.abs(v) < half * 0.85)
    col = np.broadcast_to(color, dx.shape + (3,)).copy()
    col *= (0.85 + 0.25 * np.clip(np.abs(v) / np.maximum(half, 1e-3), 0, 1))[..., None]
    col = np.where(rib[..., None], col * 1.15 + 0.04, col)
    col = np.where(vein[..., None], col * 0.88, col)
    for _ in range(rng.randint(0, 4)):
        su, sv = rng.uniform(-0.3, 0.8), rng.uniform(-0.2, 0.2)
        r = rng.uniform(0.03, 0.07)
        spot = ((u - su) ** 2 + (v - sv) ** 2) < r * r
        col = np.where(spot[..., None], SPOT * 0.7 + col * 0.3, col)
    col = np.where(stem[..., None], (color * 0.55)[None, None, :], col)
    blend(img, x0, y0, np.clip(col, 0, 1), (inside | stem).astype(np.float64))


def pick(rng, palette):
    return np.array(palette[rng.randrange(len(palette))])


def maple_tile(rng, t, palette):
    img = np.zeros((t, t, 4))
    base = pick(rng, palette)
    leaves = rng.randint(7, 11)
    for i in range(leaves):
        depth = i / max(1, leaves - 1)
        ang, dist = rng.uniform(0, 2 * math.pi), (rng.random() ** 0.7) * t * 0.28
        cx, cy = t / 2 + math.cos(ang) * dist, t / 2 + math.sin(ang) * dist
        tint = pick(rng, palette) if rng.random() < 0.35 else base
        color = tint * (0.72 + 0.28 * depth) * rng.uniform(0.9, 1.08)
        momiji(img, cx, cy, t * rng.uniform(0.13, 0.18), ang + rng.uniform(-0.6, 0.6), color, rng)
    return img


def sakura_tile(rng, t):
    """Two to six leaves at a shoot's end, a looser spray than the blossom's clump: by peak color
    the cherry has dropped a good share of its leaves, so the crown reads thin."""
    img = np.zeros((t, t, 4))
    base = pick(rng, SAKURA)
    leaves = rng.choice([2, 3, 4, 4, 5, 6])
    for i in range(leaves):
        depth = i / max(1, leaves - 1)
        ang, dist = rng.uniform(0, 2 * math.pi), (rng.random() ** 0.8) * t * 0.27
        cx, cy = t / 2 + math.cos(ang) * dist, t / 2 + math.sin(ang) * dist
        tint = pick(rng, SAKURA) if rng.random() < 0.4 else base
        color = tint * (0.7 + 0.3 * depth) * rng.uniform(0.9, 1.08)
        sakura_leaf(img, cx, cy, t * rng.uniform(0.2, 0.27), ang + rng.uniform(-0.7, 0.7), color, rng)
    return img


def finish(big, n):
    """Box-filters the 2x drawing down and bleeds color into the clear texels, so mipmaps do not
    darken the leaves' edges (as `sakura.py` does)."""
    small = big.reshape(n, 2, n, 2, 4).mean(axis=(1, 3))
    rgb, a = small[..., :3], small[..., 3:4]
    filled = np.where(a > 0, rgb / np.maximum(a, 1e-6), 0)
    blur, weight = filled.copy(), (a > 0).astype(np.float64)
    for _ in range(6):
        blur = (np.roll(blur, 1, 0) + np.roll(blur, -1, 0) + np.roll(blur, 1, 1) + np.roll(blur, -1, 1) + blur) / 5
        weight = (np.roll(weight, 1, 0) + np.roll(weight, -1, 0) + np.roll(weight, 1, 1) + np.roll(weight, -1, 1) + weight) / 5
    bled = np.where(a > 0, filled, blur / np.maximum(weight, 1e-6))
    return np.concatenate([np.clip(bled, 0, 1), a], -1)


def save(name, arr):
    img = Image.fromarray((np.clip(arr, 0, 1) * 255 + 0.5).astype(np.uint8), "RGBA")
    img.save(OUT / name)
    print(f"{name}: {arr.shape[1]}x{arr.shape[0]}, cover {arr[..., 3].mean():.3f}")


def atlas(name, seed, tile):
    rng = random.Random(seed)
    t = N // 4 * 2
    big = np.zeros((t * 4, t * 4, 4))
    for k in range(16):
        tx, ty = k % 4, k // 4
        big[ty * t : (ty + 1) * t, tx * t : (tx + 1) * t] = tile(rng, t)
    save(name, finish(big, N))


def litter(name, seed):
    """Single leaves, one to a cell of a 2x2 atlas, stem at the top (v = 0, where the petal quad
    pivots) and tip at the bottom."""
    rng = random.Random(seed)
    n = 512
    t = n // 2 * 2
    big = np.zeros((t * 2, t * 2, 4))
    down = math.pi / 2
    cells = [
        lambda img: momiji(img, t / 2, t * 0.42, t * 0.52, down, np.array(SCARLET[0]), rng),
        lambda img: momiji(img, t / 2, t * 0.42, t * 0.52, down, np.array(MIXED[1]), rng),
        lambda img: sakura_leaf(img, t / 2, t * 0.52, t * 0.47, down, np.array(SAKURA[0]), rng),
        lambda img: sakura_leaf(img, t / 2, t * 0.52, t * 0.47, down, np.array(MIXED[0]) * 0.85, rng),
    ]
    for k, draw in enumerate(cells):
        img = np.zeros((t, t, 4))
        draw(img)
        tx, ty = k % 2, k // 2
        big[ty * t : (ty + 1) * t, tx * t : (tx + 1) * t] = img
    save(name, finish(big, n))


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    only = sys.argv[1:]
    jobs = {
        "koyo_sakura.png": lambda: atlas("koyo_sakura.png", 21, sakura_tile),
        "koyo_maple_crimson.png": lambda: atlas("koyo_maple_crimson.png", 22, lambda r, t: maple_tile(r, t, CRIMSON + SCARLET[:1])),
        "koyo_maple_scarlet.png": lambda: atlas("koyo_maple_scarlet.png", 23, lambda r, t: maple_tile(r, t, SCARLET + CRIMSON[1:2])),
        "koyo_maple_mixed.png": lambda: atlas("koyo_maple_mixed.png", 24, lambda r, t: maple_tile(r, t, MIXED)),
        "koyo_litter.png": lambda: litter("koyo_litter.png", 25),
    }
    for name, job in jobs.items():
        if not only or name in only:
            job()


if __name__ == "__main__":
    main()
