"""Builds assets/textures/ground_detail_*.jpg from Poly Haven's CC0 aerial_grass_rock maps.

The ground's color comes from the terrain's vertex tints; this texture only adds detail. We keep
a third of the photo's color, so grass and stone still differ in hue, and scale each channel so
its mean in linear light is 0.5: the shader multiplies by the tint, and the tint doubles it back.

It also writes assets/textures/moss_detail.jpg and moss_normal.jpg from ambientCG's CC0 Moss002
cushion moss at 1024 px. The color is scaled per channel so its mean in linear light is the moss
albedo of sugigoke cushions in sun, (0.07, 0.11, 0.025), and the ground shader (assets/shaders/ground.wesl) uses it as it is.

    python tools/ground_detail.py
"""

import numpy as np
from PIL import Image

SRC = "assets/vendor/textures/aerial_grass_rock/aerial_grass_rock_diff_2k.jpg"
OUT = "assets/textures/ground_detail.jpg"
KEEP_CHROMA = 0.35

rgb = np.asarray(Image.open(SRC).convert("RGB"), dtype=np.float64) / 255.0
lin = rgb**2.2
lum = (lin @ np.array([0.2126, 0.7152, 0.0722]))[..., None]
mixed = lum + (lin - lum) * KEEP_CHROMA
mixed *= 0.5 / mixed.reshape(-1, 3).mean(0)
out = np.clip(mixed, 0, 1) ** (1 / 2.2)
Image.fromarray((out * 255 + 0.5).astype(np.uint8)).save(OUT, quality=90)
print(OUT, "mean linear", (out**2.2).reshape(-1, 3).mean(0))

MOSS_SRC = "assets/vendor/textures/Moss002/Moss002_diff_2k.jpg"
MOSS_OUT = "assets/textures/moss_detail.jpg"
MOSS = np.array([0.07, 0.11, 0.025])

moss = Image.open(MOSS_SRC).convert("RGB").resize((1024, 1024), Image.LANCZOS)
lin = (np.asarray(moss, dtype=np.float64) / 255.0) ** 2.2
lin *= MOSS / lin.reshape(-1, 3).mean(0)
out = np.clip(lin, 0, 1) ** (1 / 2.2)
Image.fromarray((out * 255 + 0.5).astype(np.uint8)).save(MOSS_OUT, quality=90)
print(MOSS_OUT, "mean linear", (out**2.2).reshape(-1, 3).mean(0))

# Its OpenGL normal map at the same size, for the cushions' relief.
MOSS_NORMAL = "assets/textures/moss_normal.jpg"
Image.open("assets/vendor/textures/Moss002/Moss002_nor_gl_2k.jpg").convert("RGB").resize(
    (1024, 1024), Image.LANCZOS
).save(MOSS_NORMAL, quality=92)
print(MOSS_NORMAL)
