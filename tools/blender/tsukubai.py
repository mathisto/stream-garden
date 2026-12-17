"""Builds an original tsukubai (a low stone water basin) with its kakehi (bamboo spout) and a
bamboo ladle, and exports them as glTF.

Run headless:

    blender -b --factory-startup --python tools/blender/tsukubai.py -- --out assets/models/tsukubai

Output: <out>/basin.glb, <out>/kakehi.glb and <out>/stats.json.

The basin is a lathed boulder: a squat, bulging stone with a round bowl carved into its flat top,
roughened with layered 3D noise. Its surface is the weathered granite of stone.py, baked by
Cycles into one atlas: wet, dark and glossy in the bowl and on the rim, a film of algae below
the waterline, moss and lichen on the dry outside. The
kakehi is a bamboo post with a cut pole laid across its top, sloping down to pour over the bowl;
a ladle (hishaku) rests across the basin's rim. The bowl's water and the pouring stream are drawn
by the game, so they can move. Origin at the basin's center on the ground; Blender X runs from the
spout toward the basin, Z is up. The spout's mouth is at SPOUT, exported in stats.json.
"""

import json
import math
import os
import sys

import bmesh
import bpy
from mathutils import Vector, noise

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import culm as surface  # noqa: E402
from bake import ROOT, bake_uvs, setup_cycles  # noqa: E402

BASIN_BAKE = 1024  # atlas size, px: about 1.3 mm a pixel

# Weathered granite, linear (docs/research/2026-12-13-garden-materials.md puts clean granite near
# 0.3; a garden basin's is dirtier and darker). The blotch lerps toward STONE_LIGHT.
STONE = (0.12, 0.122, 0.12)
STONE_LIGHT = (0.22, 0.222, 0.212)
MOSS = (0.045, 0.07, 0.02)
# Dried bamboo, linear (docs/research/2026-12-13-bamboo-materials.md): cured straw, and a grayer
# weathered tone; the shared culm texture (culm.py) adds the fibers and the satin finish.
BAMBOO = [(0.24, 0.2, 0.1), (0.21, 0.19, 0.13)]
# Per-vertex bamboo colors, filled in by tube() and written by kakehi().
SHADES = {}
WATER_Z = 0.29
BOWL_R = 0.135
SPOUT = (-0.09, 0.0, 0.52)


def parse_out():
    argv = sys.argv[sys.argv.index("--") + 1 :] if "--" in sys.argv else []
    out = "assets/models/tsukubai"
    if "--out" in argv:
        out = argv[argv.index("--out") + 1]
    return os.path.abspath(out)


def material(ob, name, color, rough):
    if name == "Bamboo":
        ob.data.materials.append(surface.material(name))
        return
    m = bpy.data.materials.new(name)
    m.use_nodes = True
    bsdf = m.node_tree.nodes["Principled BSDF"]
    bsdf.inputs["Roughness"].default_value = rough
    if color is None:
        # Vertex colored: the exporter writes COLOR_0 when the material reads it.
        attr = m.node_tree.nodes.new("ShaderNodeVertexColor")
        attr.layer_name = "Color"
        m.node_tree.links.new(attr.outputs["Color"], bsdf.inputs["Base Color"])
    else:
        bsdf.inputs["Base Color"].default_value = (*color, 1)
    ob.data.materials.append(m)


def lerp(a, b, t):
    return tuple(x + (y - x) * t for x, y in zip(a, b))


def stone_color(p, n, dent, wet):
    """Granite mottled at two scales, darker in its dents and where it stays wet, with lichen
    and moss on the upper outside."""
    speck = noise.noise(p * 38.0)
    blotch = noise.fractal(p * 6.0 + Vector((7, 0, 0)), 0.6, 2.0, 3)
    c = lerp(STONE, STONE_LIGHT, 0.5 + 0.35 * blotch)
    c = tuple(x * (0.85 + 0.3 * speck) for x in c)
    c = tuple(x * (1.0 - min(0.5, max(0.0, -dent) * 9.0)) for x in c)
    moss = noise.fractal(p * 4.0 + Vector((0, 3, 0)), 0.6, 2.0, 3)
    if wet <= 0.0 and n.z > -0.2 and moss > 0.15:
        c = lerp(c, MOSS, min(1.0, (moss - 0.15) * 3.0) * (0.4 + 0.6 * max(0.0, n.z)))
    lichen = noise.noise(p * 14.0 + Vector((2, 2, 2)))
    if wet <= 0.0 and lichen > 0.45:
        c = lerp(c, (0.3, 0.31, 0.24), 0.5)
    return lerp(c, tuple(x * 0.45 for x in c), wet)


def basin(bm):
    """The stone: a lathe profile (radius, height) from the ground up and over into the bowl,
    roughened with 3D noise and colored per vertex."""
    key = [
        (0.0, -0.06), (0.2, -0.06), (0.25, 0.0), (0.3, 0.08), (0.315, 0.16), (0.3, 0.24),
        (0.27, 0.3), (0.22, 0.325), (0.17, 0.33), (BOWL_R + 0.01, 0.325), (BOWL_R, 0.3),
        (BOWL_R - 0.015, 0.25), (0.09, 0.21), (0.04, 0.195), (0.0, 0.19),
    ]
    # Three rings between each pair of key points, so the noise has vertices to move.
    profile = []
    for (r0, z0), (r1, z1) in zip(key, key[1:]):
        for t in (0.0, 0.34, 0.67):
            profile.append((r0 + (r1 - r0) * t, z0 + (z1 - z0) * t, len(profile)))
    profile.append((*key[-1], len(profile)))
    rim = next(i for i, (r, z, _) in enumerate(profile) if r <= BOWL_R + 0.011 and z > 0.3)
    # Point attributes for stone.py: where the stone stays wet, and where algae films it below
    # the water. The rim's outer lip is splashed, so half wet. Made before any vertex: adding a
    # layer later reallocates the vertices and orphans references to them.
    wet_layer = bm.verts.layers.float.new("wet")
    algae_layer = bm.verts.layers.float.new("algae")
    segs = 96
    rings = []
    meta = {}
    for i, (r, z, _) in enumerate(profile):
        if r == 0.0:
            v = bm.verts.new((0.0, 0.0, z))
            v[wet_layer] = 1.0
            v[algae_layer] = 1.0 if z < WATER_Z else 0.0
            meta[v] = (0.0, 1.0)
            rings.append([v])
            continue
        ring = []
        inside = i > rim
        for k in range(segs):
            a = 2 * math.pi * k / segs
            p = Vector((r * math.cos(a), r * math.sin(a), z))
            if inside:
                dent = noise.noise(p * 20.0) * 0.003
            else:
                dent = noise.fractal(p * 3.0, 0.55, 2.1, 3) * 0.05 + noise.fractal(p * 13.0, 0.5, 2.0, 3) * 0.012
            out = Vector((math.cos(a), math.sin(a), 0.0))
            v = bm.verts.new(p + out * dent + Vector((0, 0, dent * 0.5 if 3 < i < rim - 2 else 0.0)))
            wet = 1.0 if inside else (0.6 if i >= rim - 1 else 0.0)
            v[wet_layer] = wet
            v[algae_layer] = 1.0 if inside and v.co.z < WATER_Z + 0.006 else 0.0
            meta[v] = (dent, wet)
            ring.append(v)
        rings.append(ring)
    for a, b in zip(rings, rings[1:]):
        if len(a) == 1:
            quads = [(a[0], b[(k + 1) % segs], b[k]) for k in range(segs)]
        elif len(b) == 1:
            quads = [(a[k], a[(k + 1) % segs], b[0]) for k in range(segs)]
        else:
            quads = [(a[k], a[(k + 1) % segs], b[(k + 1) % segs], b[k]) for k in range(segs)]
        for q in quads:
            f = bm.faces.new(q)
            f.smooth = True
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces)


def tube(bm, p0, p1, r, mat, node_every=0.3, segs=10, open_end=False, slant=0.0):
    """A bamboo pole with a bulge at each node, as in fence.py. `slant` cuts the far end on a
    bias: its top edge is set back along the pole by `slant` times the height above the axis, so
    the open mouth faces up and forward."""
    p0, p1 = Vector(p0), Vector(p1)
    axis = p1 - p0
    length = axis.length
    d = axis.normalized()
    side = d.cross(Vector((0, 0, 1)) if abs(d.z) < 0.9 else Vector((1, 0, 0))).normalized()
    up = d.cross(side).normalized()
    stations = [(0.0, 1.0)]
    t = node_every * 0.5
    while t < length - 0.02:
        for dt, bulge in ((-0.007, 1.0), (0.0, 1.12), (0.007, 1.0)):
            if 0.0 < t + dt < length:
                stations.append((t + dt, bulge))
        t += node_every
    stations.append((length, 1.0))
    rings = []
    tone = tuple(c / surface.MEAN for c in BAMBOO[mat])
    seed = Vector(p0) * 3.1
    uvl = bm.loops.layers.uv.get("UVMap") or bm.loops.layers.uv.new("UVMap")
    for s, bulge in stations:
        c = p0 + d * s
        ring = []
        for k in range(segs):
            a = 2 * math.pi * k / segs
            v = bm.verts.new(c + (side * math.cos(a) + up * math.sin(a)) * r * bulge)
            # Long faint streaks along the pole, darker toward the ends and at each node.
            streak = noise.fractal(seed + Vector((math.cos(a) * 2.5, math.sin(a) * 2.5, s * 0.6)), 0.6, 2.0, 3)
            shade = (0.82 + 0.3 * streak) * (0.55 if bulge > 1.0 else 1.0) * (0.75 + 0.25 * min(1.0, s / 0.05, (length - s) / 0.05))
            SHADES[v] = tuple(x * shade for x in tone)
            ring.append(v)
        rings.append(ring)
    if slant:
        for v in rings[-1]:
            v.co -= d * slant * (v.co - p1).z
    for (s0, _), (s1, _), a, b in zip(stations, stations[1:], rings, rings[1:]):
        for k in range(segs):
            f = bm.faces.new((a[k], a[(k + 1) % segs], b[(k + 1) % segs], b[k]))
            f.material_index, f.smooth = 0, True
            for loop, c in zip(f.loops, (surface.uv(k, segs, s0), surface.uv(k + 1, segs, s0), surface.uv(k + 1, segs, s1), surface.uv(k, segs, s1))):
                loop[uvl].uv = c
    f = bm.faces.new(rings[0])
    f.material_index = 0
    if open_end:
        # A hollow mouth: an inner sleeve, dark inside.
        inner = [bm.verts.new(p1 + (v.co - p1) * 0.7 - d * 0.04) for v in rings[-1]]
        for v in inner:
            SHADES[v] = (0.02, 0.018, 0.01)
        for k in range(segs):
            f = bm.faces.new((rings[-1][k], rings[-1][(k + 1) % segs], inner[(k + 1) % segs], inner[k]))
            f.material_index = 0
        f = bm.faces.new(inner)
        f.material_index = 0
    else:
        f = bm.faces.new(rings[-1])
        f.material_index = 0


def kakehi(bm):
    post_x = -0.62
    top = 0.62
    tube(bm, (post_x, 0, -0.1), (post_x, 0, top), 0.034, 0, node_every=0.28, segs=12)
    # A short crosspiece cradles the spout.
    tube(bm, (post_x, -0.07, top - 0.03), (post_x, 0.07, top - 0.03), 0.014, 1, node_every=1.0, segs=8)
    tube(bm, (post_x - 0.12, 0, top + 0.03), SPOUT, 0.021, 1, node_every=0.26, segs=10, open_end=True)
    # The ladle, resting across the rim: a thin handle and a small cup at its end.
    tube(bm, (-0.2, -0.17, 0.335), (0.16, 0.12, 0.345), 0.007, 1, node_every=1.0, segs=6)
    tube(bm, (0.16, 0.12, 0.33), (0.16, 0.12, 0.4), 0.03, 0, node_every=1.0, segs=12)
    layer = bm.loops.layers.float_color.new("Color")
    for f in bm.faces:
        for loop in f.loops:
            loop[layer] = (*SHADES[loop.vert], 1.0)


def export(name, build, mats, out):
    """Builds and exports one part. `mats` is a list of (name, color, rough) materials, or
    "granite" for stone.py's baked stone."""
    bpy.ops.wm.read_factory_settings(use_empty=True)
    bm = bmesh.new()
    build(bm)
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
    me = bpy.data.meshes.new(name)
    bm.to_mesh(me)
    bm.free()
    ob = bpy.data.objects.new(name, me)
    bpy.context.collection.objects.link(ob)
    if mats == "granite":
        from stone import bake_stone

        review_dir = os.path.join(ROOT, ".scratch", "bake", name)
        os.makedirs(review_dir, exist_ok=True)
        me.uv_layers.new(name="UVMap")
        bake_uvs(ob, smart=True, source="UVMap")
        setup_cycles()
        bake_stone(ob, "BasinGranite", BASIN_BAKE, review_dir, moss=1.0, lichen=0.8, wet=True)
        for o in bpy.data.objects:
            o.select_set(o == ob)
        bpy.ops.export_scene.gltf(
            filepath=os.path.join(out, name + ".glb"),
            export_format="GLB",
            use_selection=True,
            export_tangents=True,
            export_vertex_color="NONE",
            export_image_format="JPEG",
            export_image_quality=90,
        )
        return sum(len(p.vertices) - 2 for p in me.polygons)
    for m in mats:
        material(ob, *m)
    surface.export_vertex_colors(me)
    ob.select_set(True)
    bpy.ops.export_scene.gltf(filepath=os.path.join(out, name + ".glb"), export_format="GLB", use_selection=True, **surface.EXPORT)
    return sum(len(p.vertices) - 2 for p in me.polygons)


def main():
    out = parse_out()
    os.makedirs(out, exist_ok=True)
    stone = "granite"
    bamboo = [("Bamboo", None, 0.5)]
    stats = {
        "basin_tris": export("basin", basin, stone, out),
        "kakehi_tris": export("kakehi", kakehi, bamboo, out),
        # glTF is Y-up: Blender (x, y, z) exports as (x, z, -y).
        "spout": [SPOUT[0], SPOUT[2], -SPOUT[1]],
        "water_y": WATER_Z,
        "bowl_r": BOWL_R,
    }
    with open(os.path.join(out, "stats.json"), "w") as f:
        json.dump(stats, f, indent=1)
    print("tsukubai", stats)


if __name__ == "__main__":
    main()
