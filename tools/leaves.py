"""Builds the tiling leaf canopy textures for the clipped shrubs (karikomi), from a scanned leaf.

    python -P tools/leaves.py

Output: assets/textures/leaves_<kind>_{color,normal,rough}.png for kind in KINDS, 1024 pixels
square, tiling, covering TILE_M meters of shrub surface.

A sheared shrub's surface is a mat of small leaves lying more or less flat to it, several deep,
with dark gaps between them where the light dies inside the bush. So each texture is four layers
of leaves at random rotations and sizes, the deeper layers darker, over a near-black interior.
Every leaf is the CC0 ambientCG scan Leaf001 (tools/fetch_textures.py), cut from its opacity
map, retinted to the measured leaf color for its kind (docs/research/2026-12-13-garden-
materials.md), varied a little per leaf, and given its own tilt, so a glossy boxwood catches the
light leaf by leaf rather than as one sheen. Boxwood leaves are small, round-ended and waxy
(roughness about 0.4); azalea leaves are longer, softer and duller (about 0.6).

Leaf normals are rotated with their leaf, so the veins stay lit from the right side. Leaves are
pasted with wraparound, so the textures tile.
"""

import os

import numpy as np
from PIL import Image

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..")
SRC = os.path.join(ROOT, "assets", "vendor", "textures", "Leaf001")
OUT = os.path.join(ROOT, "assets", "textures")
N = 1024
TILE_M = 0.2  # meters of shrub surface one tile covers
PX_PER_M = N / TILE_M
# The two leaves in the scan: (x0, x1, y0, y1), pixels.
LEAVES = [(98, 943, 212, 1767), (1114, 1960, 221, 1771)]
# kind: linear leaf color, leaf length range (m), width over length, roughness, leaves per layer
KINDS = {
    "box": dict(color=(0.026, 0.09, 0.017), length=(0.012, 0.022), aspect=0.75, rough=0.4, count=520),
    "azalea": dict(color=(0.03, 0.1, 0.02), length=(0.02, 0.035), aspect=0.55, rough=0.6, count=200),
}
LAYERS = [0.22, 0.42, 0.7, 1.0]  # light reaching each layer, back to front
INTERIOR = np.array([0.006, 0.01, 0.004])  # linear: the dark inside of the shrub


def load(kind, gray=False):
    im = Image.open(os.path.join(SRC, f"Leaf001_{kind}_2k.jpg"))
    return np.asarray(im.convert("L" if gray else "RGB"), dtype=np.float32) / 255.0


def sprites():
    """(color linear, alpha, normal xyz, roughness) for each leaf in the scan, tip up."""
    color = load("diff") ** 2.2
    alpha = load("opacity", gray=True)
    normal = load("nor_gl") * 2.0 - 1.0
    rough = load("rough", gray=True)
    out = []
    for x0, x1, y0, y1 in LEAVES:
        sl = (slice(y0, y1), slice(x0, x1))
        a = alpha[sl]
        c = color[sl]
        mean = (c * a[..., None]).sum((0, 1)) / a.sum()
        out.append((c / mean, a, normal[sl], rough[sl]))
    return out


def resize(arr, w, h):
    """Resizes a float array (H, W) or (H, W, C) with Pillow, channel by channel."""
    if arr.ndim == 2:
        return np.asarray(Image.fromarray(arr).resize((w, h), Image.BILINEAR))
    return np.dstack([resize(arr[..., k], w, h) for k in range(arr.shape[2])])


def rotate(arr, deg):
    if arr.ndim == 2:
        return np.asarray(Image.fromarray(arr).rotate(deg, Image.BILINEAR, expand=True))
    return np.dstack([rotate(arr[..., k], deg) for k in range(arr.shape[2])])


def paste(dst, src, alpha, x, y):
    """Alpha-blends src over dst at (x, y), wrapping around the edges."""
    h, w = alpha.shape
    rows = (np.arange(h) + y) % N
    cols = (np.arange(w) + x) % N
    ix = np.ix_(rows, cols)
    a = alpha if src.ndim == 2 else alpha[..., None]
    dst[ix] = dst[ix] * (1 - a) + src * a


def build(name, color, length, aspect, rough, count, seed):
    rng = np.random.default_rng(seed)
    leaves = sprites()
    col = np.broadcast_to(INTERIOR, (N, N, 3)).copy()
    nrm = np.zeros((N, N, 3), np.float32)
    nrm[..., 2] = 1.0
    rgh = np.full((N, N), 0.9, np.float32)
    for light in LAYERS:
        for _ in range(count):
            c, a, n, r = leaves[rng.integers(len(leaves))]
            ln = rng.uniform(*length) * PX_PER_M
            h = max(4, int(ln))
            w = max(3, int(ln * aspect * rng.uniform(0.9, 1.1)))
            deg = rng.uniform(0, 360)
            flip = rng.random() < 0.5
            c2, a2, n2, r2 = (resize(x, w, h) for x in (c, a, n, r))
            if flip:
                c2, a2, n2, r2 = c2[:, ::-1], a2[:, ::-1], n2[:, ::-1].copy(), r2[:, ::-1]
                n2[..., 0] *= -1
            # A leaf tilts out of the surface a little; its normal leans with it.
            tilt = rng.normal(0.0, 0.28, 2)
            n2 = n2 + np.array([tilt[0], tilt[1], 0.0])
            # Rotate the image, then the normal vectors' XY by the same angle: Pillow turns the
            # image counterclockwise as seen, which for the normal's Y-up (OpenGL) frame is the
            # ordinary rotation.
            c2, a2, n2, r2 = (rotate(x, deg) for x in (c2, a2, n2, r2))
            t = np.radians(deg)
            nx, ny = n2[..., 0], n2[..., 1]
            n2 = np.dstack([nx * np.cos(t) - ny * np.sin(t), nx * np.sin(t) + ny * np.cos(t), n2[..., 2]])
            n2 /= np.linalg.norm(n2, axis=2, keepdims=True) + 1e-6
            # Each leaf a little different: lighter or darker, some yellower.
            tint = np.array(color) * rng.uniform(0.75, 1.25) * np.array([rng.uniform(0.85, 1.25), 1.0, rng.uniform(0.8, 1.1)])
            x, y = rng.integers(0, N, 2)
            paste(col, c2 * tint * light, a2, x, y)
            paste(nrm, n2, a2, x, y)
            paste(rgh, np.clip(rough * (0.85 + 0.3 * r2) + rng.normal(0, 0.05), 0.25, 1.0), a2, x, y)
    nrm /= np.linalg.norm(nrm, axis=2, keepdims=True) + 1e-6
    srgb = np.clip(col, 0, 1) ** (1 / 2.2)
    Image.fromarray((srgb * 255 + 0.5).astype(np.uint8)).save(os.path.join(OUT, f"leaves_{name}_color.png"))
    Image.fromarray(((nrm * 0.5 + 0.5) * 255 + 0.5).astype(np.uint8)).save(os.path.join(OUT, f"leaves_{name}_normal.png"))
    Image.fromarray((np.clip(rgh, 0, 1) * 255 + 0.5).astype(np.uint8)).save(os.path.join(OUT, f"leaves_{name}_rough.png"))
    print(name, "mean linear color", np.round(col.mean((0, 1)), 4), "covered", round(float((col.sum(2) > INTERIOR.sum() * 1.5).mean()), 3))


if __name__ == "__main__":
    for i, (name, k) in enumerate(KINDS.items()):
        build(name, seed=11 + i, **k)
