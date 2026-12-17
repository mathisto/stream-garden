"""Draws the dry garden's gravel: assets/textures/karesansui_{color,normal}.png and the starting
height field the game rakes, assets/textures/karesansui_field.bin.

The bed is GARDEN_U meters along the river by GARDEN_V meters away from it, and the textures
cover it once. Each stone sits in a small island of moss with a ragged edge. Rake lines run the
bed's length; around each island they turn into rings, as a gardener rakes them, and the rings
end where the straight lines begin. Stones and sizes must match `GARDEN_STONES` in
src/scenery.rs.

The ridges are geometry now (src/gravel.rs simulates the gravel), so the textures carry only
the grain and the moss. The field file holds the gravel's starting thickness and a wall mask
(moss and stones) on the simulation's grid, FIELD_NU by FIELD_NV points spanning the bed:
the bytes b"RILLGRV1", u32 nu, u32 nv, then nu*nv f32 thicknesses in meters (rows along v),
then nu*nv u8 walls, all little-endian.

    python tools/karesansui.py
"""

import numpy as np
from PIL import Image

GARDEN_U, GARDEN_V = 5.0, 2.6
PX_PER_M = 400
# (u, v, radius) in meters, matching src/scenery.rs.
STONES = [(1.3, 1.4, 0.32), (3.2, 0.95, 0.22), (3.75, 1.8, 0.17)]
PITCH = 0.065  # meters between rake lines
RINGS = 5  # rings around each stone
DEPTH = 0.012  # groove depth, meters
EDGE = 0.07  # smooth, unraked band along the border, meters
FIELD_NU, FIELD_NV = 500, 260  # src/gravel.rs NU, NV
LAYER = 0.024  # gravel under the deepest groove, meters: ridges make it 2.4 to 3.6 cm thick

nu, nv = int(GARDEN_U * PX_PER_M), int(GARDEN_V * PX_PER_M)
u = (np.arange(nu) + 0.5) / PX_PER_M
v = (np.arange(nv) + 0.5) / PX_PER_M
U, V = np.meshgrid(u, v)

rng = np.random.default_rng(3)


def smooth_noise(cells_u: int, cells_v: int) -> np.ndarray:
    """Value noise: a coarse random grid resized smoothly to the texture, in [0, 1]."""
    coarse = (rng.random((cells_v, cells_u)) * 255).astype(np.uint8)
    return np.asarray(Image.fromarray(coarse).resize((nu, nv), Image.BICUBIC), dtype=np.float64) / 255


# Moss islands: each stone's moss reaches 9 to 22 cm past its edge, wavering with the angle.
WAVES = [[(rng.uniform(0.01, 0.035), k, rng.uniform(0, 2 * np.pi)) for k in (2, 3, 5, 7)] for _ in STONES]


def islands(U, V):
    """Distance past the nearest moss island's edge (negative inside)."""
    moss_dist = np.full(U.shape, np.inf)
    for (su, sv, r), waves in zip(STONES, WAVES):
        angle = np.arctan2(V - sv, U - su)
        reach = 0.15 + sum(a * np.sin(k * angle + ph) for a, k, ph in waves)
        moss_dist = np.minimum(moss_dist, np.hypot(U - su, V - sv) - r - reach)
    return moss_dist


def raked(U, V, moss_dist):
    """The raked surface's height above the groove bottoms, 0 to DEPTH."""
    # Straight lines along the length; rings within the ring band past an island's edge.
    best = np.maximum(moss_dist, 0.0)
    phase = np.where(best < RINGS * PITCH, best / PITCH, V / PITCH)
    ridge = (0.5 + 0.5 * np.cos(2 * np.pi * phase)) ** 1.4
    # The border band and the stones' own footprint are left smooth.
    edge = np.minimum.reduce([U, V, GARDEN_U - U, GARDEN_V - V])
    smooth = np.clip(edge / EDGE, 0, 1) * np.clip(best / 0.02, 0, 1)
    return DEPTH * (0.55 + (ridge - 0.55) * smooth)


moss_dist = islands(U, V)
moss = np.clip(-moss_dist / 0.012, 0, 1)  # 1 inside, a soft centimeter of edge
# The textures keep a flat bed: the ridges are the simulation's geometry.
height = np.full(U.shape, DEPTH * 0.55)

grain = rng.random((nv, nu))
# Grains a few pixels across: blur the noise a little by averaging shifted copies.
grain = (grain + np.roll(grain, 1, 0) + np.roll(grain, 1, 1) + np.roll(grain, (1, 1), (0, 1))) / 4
height = height + (grain - 0.5) * 0.002
# Moss stands a little proud of the gravel in soft cushions.
cushion = smooth_noise(120, 62)
height = height * (1 - moss) + moss * (DEPTH * 1.2 + 0.006 * cushion + (grain - 0.5) * 0.0015)

gy, gx = np.gradient(height, 1.0 / PX_PER_M)
normal = np.dstack([-gx, gy, np.ones_like(gx)])
normal /= np.linalg.norm(normal, axis=2, keepdims=True)
Image.fromarray(((normal * 0.5 + 0.5) * 255 + 0.5).astype(np.uint8)).save("assets/textures/karesansui_normal.png")

base = np.array([0.62, 0.6, 0.56])  # pale granite gravel, sRGB
shade = 0.88 + 0.12 * (0.33 + grain * 0.4)
dark = rng.random((nv, nu)) > 0.985
color = base[None, None, :] * shade[..., None]
color[dark] *= 0.6
# Moss: deep green in the hollows, fresher yellow-green on the cushions' tops.
tone = np.clip(0.55 * cushion + 0.45 * smooth_noise(400, 208), 0, 1)
moss_col = np.array([0.19, 0.26, 0.1])[None, None, :] * (1 - tone[..., None]) + np.array([0.34, 0.4, 0.16])[None, None, :] * tone[..., None]
moss_col = moss_col * (0.8 + 0.4 * grain[..., None])
color = color * (1 - moss[..., None]) + moss_col * moss[..., None]
Image.fromarray((np.clip(color, 0, 1) * 255 + 0.5).astype(np.uint8)).save("assets/textures/karesansui_color.png")
# The simulation's starting field, on its own grid of points spanning the bed edge to edge.
FU, FV = np.meshgrid(np.linspace(0, GARDEN_U, FIELD_NU), np.linspace(0, GARDEN_V, FIELD_NV))
field_dist = islands(FU, FV)
thickness = (LAYER + raked(FU, FV, field_dist)).astype("<f4")
walls = (field_dist < 0.0).astype(np.uint8)
with open("assets/textures/karesansui_field.bin", "wb") as f:
    f.write(b"RILLGRV1" + np.array([FIELD_NU, FIELD_NV], dtype="<u4").tobytes() + thickness.tobytes() + walls.tobytes())
print("karesansui", nu, "x", nv, "field", FIELD_NU, "x", FIELD_NV, "walls", int(walls.sum()))
