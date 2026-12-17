"""The bamboo surface every bamboo model shares: a generated, tiling culm texture and its material.

No CC0 scan of a bamboo culm exists (docs/research/2026-12-13-bamboo-materials.md), so this builds
one from filtered noise, the way the note's procedural recipe describes it:

* color: a gray multiplier around 1 (the models' vertex colors carry the hue): fine fibers along
  the axis, longer faint streaks, a soft mottle, and sparse small specks;
* roughness: satin, 0.52 to 0.68 (measured gloss on an untreated culm is 8.8 GU at 60 degrees,
  far from the mirror our old 0.4 gave), rougher on the specks;
* normal: the fibers as shallow ridges across the circumference.

All noise is filtered in the frequency domain, so the texture tiles. The texture wraps the culm
once around (U) and repeats every REPEAT_M meters along it (V): `uv(k, segs, s)` gives a ring
vertex's coordinates. glTF multiplies COLOR_0 into the base color texture, and Bevy does too, so
each model divides its vertex colors by MEAN to land on the measured color.
"""

import bpy
import numpy as np

REPEAT_M = 0.6
W, H = 256, 1024
SEED = 2026


def uv(k, segs, s):
    return (k / segs, s / REPEAT_M)


def _noise(rng, su, sv):
    """Unit-variance noise with correlation lengths su (across) and sv (along), in pixels; tiles."""
    white = rng.standard_normal((H, W))
    fv = np.fft.fftfreq(H)[:, None]
    fu = np.fft.fftfreq(W)[None, :]
    filt = np.exp(-0.5 * ((fu * su * 2 * np.pi) ** 2 + (fv * sv * 2 * np.pi) ** 2))
    out = np.real(np.fft.ifft2(np.fft.fft2(white) * filt))
    return out / out.std()


def _fields():
    rng = np.random.default_rng(SEED)
    fibers = _noise(rng, 0.8, 40.0)
    streaks = _noise(rng, 5.0, 160.0)
    mottle = _noise(rng, 18.0, 60.0)
    specks = np.clip((_noise(rng, 1.2, 1.2) - 2.9) * 2.0, 0.0, 1.0)
    color = 0.82 * (1.0 + 0.045 * fibers + 0.06 * streaks + 0.05 * mottle) * (1.0 - 0.3 * specks)
    rough = 0.6 + 0.03 * fibers + 0.035 * mottle + 0.12 * specks
    height = 0.7 * fibers + 0.3 * streaks
    return np.clip(color, 0.0, 1.0), np.clip(rough, 0.45, 0.8), height


COLOR, ROUGH, HEIGHT = _fields()
MEAN = float(COLOR.mean())


def _srgb(x):
    return np.where(x <= 0.0031308, 12.92 * x, 1.055 * np.power(x, 1 / 2.4) - 0.055)


def _image(name, rgb, srgb):
    if name in bpy.data.images:
        return bpy.data.images[name]
    img = bpy.data.images.new(name, W, H, alpha=False)
    img.colorspace_settings.name = "sRGB" if srgb else "Non-Color"
    px = np.ones((H, W, 4), dtype=np.float32)
    px[..., :3] = _srgb(rgb) if srgb else rgb
    img.pixels.foreach_set(px.ravel())
    img.pack()
    return img


def images():
    color = _image("culm_color", np.repeat(COLOR[..., None], 3, axis=2), True)
    rough = _image("culm_rough", np.repeat(ROUGH[..., None], 3, axis=2), False)
    # Rows run along V (Blender images start at the bottom); OpenGL normals, +Y along V.
    du = np.roll(HEIGHT, -1, axis=1) - np.roll(HEIGHT, 1, axis=1)
    dv = np.roll(HEIGHT, -1, axis=0) - np.roll(HEIGHT, 1, axis=0)
    n = np.stack([-0.05 * du, -0.05 * dv, np.ones_like(du)], axis=2)
    n /= np.linalg.norm(n, axis=2, keepdims=True)
    normal = _image("culm_normal", n * 0.5 + 0.5, False)
    return color, rough, normal


def material(name, uv_map="UVMap"):
    """A material reading the culm maps; the model's COLOR_0 tints it."""
    color, rough, normal = images()
    m = bpy.data.materials.new(name)
    m.use_nodes = True
    nt = m.node_tree
    bsdf = nt.nodes["Principled BSDF"]
    uvn = nt.nodes.new("ShaderNodeUVMap")
    uvn.uv_map = uv_map

    def tex(img):
        nd = nt.nodes.new("ShaderNodeTexImage")
        nd.image = img
        nt.links.new(uvn.outputs["UV"], nd.inputs["Vector"])
        return nd.outputs["Color"]

    nt.links.new(tex(color), bsdf.inputs["Base Color"])
    nt.links.new(tex(rough), bsdf.inputs["Roughness"])
    nm = nt.nodes.new("ShaderNodeNormalMap")
    nm.uv_map = uv_map
    nt.links.new(tex(normal), nm.inputs["Color"])
    nt.links.new(nm.outputs["Normal"], bsdf.inputs["Normal"])
    return m


def export_vertex_colors(me, layer="Color"):
    """Makes `layer` the active color attribute, the one glTF exports as COLOR_0."""
    me.color_attributes.active_color = me.color_attributes[layer]
    me.color_attributes.render_color_index = list(me.color_attributes).index(me.color_attributes[layer])


# Keyword arguments for bpy.ops.export_scene.gltf: COLOR_0 from the named color attribute only
# (custom attributes such as _WIND stay custom), tangents for the normal map.
EXPORT = dict(export_vertex_color="NAME", export_vertex_color_name="Color", export_all_vertex_colors=False, export_tangents=True)
