"""Shared tools for the Blender scripts that bake weathered materials: a small node-building
DSL for Cycles materials, scan loading and retinting, and baking a node material's color,
roughness, metallic and normal into images that a plain glTF material then reads.

Used by bridge.py and stone.py. A script makes an object, gives it a node material built with
`Nodes`, adds a 'bake' UV map with `bake_uvs`, calls `setup_cycles` and `bake`, then
`finalize` swaps in a plain Principled material that reads the baked maps.
"""

import math
import os

import bpy

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..")
TEX = os.path.join(ROOT, "assets", "vendor", "textures")


def sock(socks, ident):
    return next(s for s in socks if s.identifier == ident)


class Nodes:
    def __init__(self, mat, uv="grain"):
        mat.use_nodes = True
        self.tree = mat.node_tree
        self.tree.nodes.clear()
        self.out = self.tree.nodes.new("ShaderNodeOutputMaterial")
        geo = self.new("ShaderNodeNewGeometry")
        self.pos, self.normal = geo.outputs["Position"], geo.outputs["Normal"]
        sep = self.new("ShaderNodeSeparateXYZ")
        self.feed(sep.inputs[0], self.normal)
        self.nz = sep.outputs["Z"]
        sep = self.new("ShaderNodeSeparateXYZ")
        self.feed(sep.inputs[0], self.pos)
        self.py, self.pz = sep.outputs["Y"], sep.outputs["Z"]
        self.uv_name = uv
        self.uv = self.new("ShaderNodeUVMap", uv_map=uv).outputs["UV"]

    def new(self, kind, **props):
        nd = self.tree.nodes.new(kind)
        for k, v in props.items():
            setattr(nd, k, v)
        return nd

    def feed(self, s, v):
        if isinstance(v, bpy.types.NodeSocket):
            self.tree.links.new(v, s)
            return
        try:
            n = len(s.default_value)
        except TypeError:
            s.default_value = float(v)
            return
        v = tuple(v)[:3] if isinstance(v, (tuple, list)) else (v,) * 3
        s.default_value = v + (1.0,) if n == 4 else v

    def math(self, op, a, b=0.0, c=0.0, clamp=False):
        nd = self.new("ShaderNodeMath", operation=op, use_clamp=clamp)
        for i, v in enumerate((a, b, c)):
            self.feed(nd.inputs[i], v)
        return nd.outputs[0]

    def add(self, *xs, clamp=False):
        acc = xs[0]
        for x in xs[1:]:
            acc = self.math("ADD", acc, x)
        return self.math("ADD", acc, 0.0, clamp=True) if clamp else acc

    def mul(self, a, b):
        return self.math("MULTIPLY", a, b)

    def lin(self, x, k, b=0.0):
        return self.math("MULTIPLY_ADD", x, k, b)

    def smooth(self, x, lo, hi):
        nd = self.new("ShaderNodeMapRange", interpolation_type="SMOOTHSTEP", clamp=True)
        self.feed(nd.inputs["Value"], x)
        nd.inputs["From Min"].default_value, nd.inputs["From Max"].default_value = lo, hi
        return nd.outputs["Result"]

    def mix(self, fac, a, b, blend="MIX"):
        nd = self.new("ShaderNodeMix", data_type="RGBA", blend_type=blend, clamp_factor=True)
        self.feed(sock(nd.inputs, "Factor_Float"), fac)
        self.feed(sock(nd.inputs, "A_Color"), a)
        self.feed(sock(nd.inputs, "B_Color"), b)
        return sock(nd.outputs, "Result_Color")

    def scale(self, color, k):
        return self.mix(1.0, color, k, blend="MULTIPLY")

    def mixf(self, fac, a, b):
        nd = self.new("ShaderNodeMix", data_type="FLOAT", clamp_factor=True)
        self.feed(sock(nd.inputs, "Factor_Float"), fac)
        self.feed(sock(nd.inputs, "A_Float"), a)
        self.feed(sock(nd.inputs, "B_Float"), b)
        return sock(nd.outputs, "Result_Float")

    def noise(self, scale, detail=4.0, stretch=(1.0, 1.0, 1.0)):
        m = self.new("ShaderNodeMapping")
        self.feed(m.inputs["Vector"], self.pos)
        m.inputs["Scale"].default_value = stretch
        nd = self.new("ShaderNodeTexNoise")
        self.feed(nd.inputs["Vector"], m.outputs[0])
        nd.inputs["Scale"].default_value, nd.inputs["Detail"].default_value = scale, detail
        return nd.outputs["Fac"]

    def image(self, name, kind, size_m, rot=0.0, color=True):
        """A scan sampled on the grain UVs; `size_m` is the scan's real width."""
        img = bpy.data.images.load(os.path.join(TEX, name, f"{name}_{kind}_2k.jpg"), check_existing=True)
        img.colorspace_settings.name = "sRGB" if color else "Non-Color"
        m = self.new("ShaderNodeMapping")
        self.feed(m.inputs["Vector"], self.uv)
        m.inputs["Scale"].default_value = (1 / size_m, 1 / size_m, 1.0)
        m.inputs["Rotation"].default_value = (0.0, 0.0, rot)
        nd = self.new("ShaderNodeTexImage", image=img)
        self.feed(nd.inputs["Vector"], m.outputs[0])
        return nd.outputs["Color"]

    def bw(self, c):
        nd = self.new("ShaderNodeRGBToBW")
        self.feed(nd.inputs[0], c)
        return nd.outputs[0]

    def attr(self, name):
        return self.new("ShaderNodeAttribute", attribute_type="GEOMETRY", attribute_name=name).outputs["Fac"]

    def edge(self, radius=0.012):
        """1 on rounded arrises, 0 on flat faces: how far a Bevel node's normal swings."""
        b = self.new("ShaderNodeBevel", samples=4)
        b.inputs["Radius"].default_value = radius
        dot = self.new("ShaderNodeVectorMath", operation="DOT_PRODUCT")
        self.feed(dot.inputs[0], b.outputs["Normal"])
        self.feed(dot.inputs[1], self.normal)
        return self.smooth(self.math("SUBTRACT", 1.0, dot.outputs["Value"]), 0.01, 0.08)

    def crevice(self, dist=0.15):
        """1 in joints and corners (ambient occlusion), 0 in the open."""
        ao = self.new("ShaderNodeAmbientOcclusion", samples=4, only_local=False)
        ao.inputs["Distance"].default_value = dist
        return self.smooth(ao.outputs["AO"], 0.85, 0.35)

    def normal_map(self, c, strength):
        nd = self.new("ShaderNodeNormalMap", space="TANGENT", uv_map=self.uv_name)
        self.feed(nd.inputs["Strength"], strength)
        self.feed(nd.inputs["Color"], c)
        return nd.outputs["Normal"]

    def bump(self, height, strength, dist, normal=None):
        nd = self.new("ShaderNodeBump")
        self.feed(nd.inputs["Height"], height)
        nd.inputs["Strength"].default_value, nd.inputs["Distance"].default_value = strength, dist
        if normal is not None:
            self.feed(nd.inputs["Normal"], normal)
        return nd.outputs["Normal"]

    def finish(self, color, rough, metal, normal):
        bsdf = self.new("ShaderNodeBsdfPrincipled")
        self.feed(bsdf.inputs["Base Color"], color)
        self.feed(bsdf.inputs["Roughness"], rough)
        self.feed(bsdf.inputs["Metallic"], metal)
        self.feed(bsdf.inputs["Normal"], normal)
        self.feed(self.out.inputs["Surface"], bsdf.outputs[0])
        self.signals = {"color": color, "rough": rough, "metal": metal, "bsdf": bsdf.outputs[0]}


def mean_lum(name, kind="diff"):
    """Mean linear luminance of a scan, so it can be re-tinted to a measured color."""
    import numpy as np

    img = bpy.data.images.load(os.path.join(TEX, name, f"{name}_{kind}_2k.jpg"), check_existing=True)
    px = np.empty(len(img.pixels), dtype=np.float32)
    img.pixels.foreach_get(px)
    rgb = px.reshape(-1, 4)[::7, :3] ** 2.2
    return float((rgb @ np.array([0.2126, 0.7152, 0.0722], dtype=np.float32)).mean())


def load_scan(name, kind, size, gain=1.0, color=True):
    """A scan as an image to export directly: resized to `size` pixels square, its color scaled
    by `gain` in linear light (a number, or one per channel to shift the hue), and packed. For
    tiling textures that need no bake."""
    import numpy as np

    img = bpy.data.images.load(os.path.join(TEX, name, f"{name}_{kind}_2k.jpg"))
    img.name = f"{name}_{kind}"
    img.colorspace_settings.name = "sRGB" if color else "Non-Color"
    img.scale(size, size)
    if gain != 1.0:
        px = np.empty(len(img.pixels), dtype=np.float32)
        img.pixels.foreach_get(px)
        px = px.reshape(-1, 4)
        px[:, :3] = (px[:, :3] ** 2.2 * np.asarray(gain, dtype=np.float32)) ** (1 / 2.2)
        img.pixels.foreach_set(px.ravel())
    img.pack()
    return img


def tint(t, lum, target, mean):
    return t.scale(lum, tuple(c / mean for c in target))


def bake_uvs(ob, smart=False, source="grain"):
    """Adds the 'bake' UV map: a packed copy of the `source` unwrap (already laid out in
    meters, without overlaps), or with `smart`, a Smart UV Project for shapes whose source UVs
    overlap."""
    me = ob.data
    me.uv_layers.active = me.uv_layers[source]
    uv = me.uv_layers.new(name="bake")
    me.uv_layers.active = uv
    for o in bpy.context.view_layer.objects:
        o.select_set(o == ob)
    bpy.context.view_layer.objects.active = ob
    bpy.ops.object.mode_set(mode="EDIT")
    bpy.ops.mesh.select_all(action="SELECT")
    if smart:
        bpy.ops.uv.smart_project(angle_limit=math.radians(60), island_margin=0.004, area_weight=0.0, correct_aspect=True, scale_to_bounds=False)
    else:
        bpy.ops.uv.select_all(action="SELECT")
        bpy.ops.uv.pack_islands(rotate=True, margin=0.004)
    bpy.ops.object.mode_set(mode="OBJECT")


def setup_cycles(samples=16, threads=6, gpu=False):
    """Cycles for baking: on the CPU with a fixed thread count by default, so the rest of the
    machine stays free for whatever else is running."""
    scene = bpy.context.scene
    scene.render.engine = "CYCLES"
    if gpu:
        prefs = bpy.context.preferences.addons["cycles"].preferences
        prefs.compute_device_type = "OPTIX"
        for d in prefs.get_devices_for_type("OPTIX"):
            d.use = d.type != "CPU"
        scene.cycles.device = "GPU"
    else:
        scene.cycles.device = "CPU"
        scene.render.threads_mode, scene.render.threads = "FIXED", threads
    scene.cycles.samples = samples
    scene.render.bake.margin = 8


def bake(ob, t, part, res, maps, review):
    """Bakes `maps` of the object's node material (built by `t`) into images; returns {map: image}."""
    for o in bpy.context.view_layer.objects:
        o.select_set(o == ob)
    bpy.context.view_layer.objects.active = ob
    target = t.new("ShaderNodeTexImage")
    t.tree.nodes.active = target
    images = {}
    for kind in maps:
        img = bpy.data.images.new(f"{part}_{kind}", res, res, alpha=False)
        img.colorspace_settings.name = "sRGB" if kind == "color" else "Non-Color"
        target.image = img
        if kind == "normal":
            t.feed(t.out.inputs["Surface"], t.signals["bsdf"])
            bpy.ops.object.bake(type="NORMAL", normal_space="TANGENT", uv_layer="bake", margin=8)
        else:
            em = t.new("ShaderNodeEmission")
            t.feed(em.inputs["Color"], t.signals[kind])
            t.feed(t.out.inputs["Surface"], em.outputs[0])
            bpy.ops.object.bake(type="EMIT", uv_layer="bake", margin=8)
        img.filepath_raw = os.path.join(review, f"{part}_{kind}.png")
        img.file_format = "PNG"
        img.save()
        images[kind] = img
        print(f"BAKED {part} {kind}", flush=True)
    return images


def finalize(ob, name, images, metal=0.0, drop_uvs=("grain",), drop_attrs=()):
    """Swaps the node material for a plain one that reads the baked maps on the 'bake' UVs."""
    m = bpy.data.materials.new(name)
    m.use_nodes = True
    nt = m.node_tree
    bsdf = nt.nodes["Principled BSDF"]
    uv = nt.nodes.new("ShaderNodeUVMap")
    uv.uv_map = "bake"

    def tex(img):
        nd = nt.nodes.new("ShaderNodeTexImage")
        nd.image = img
        nt.links.new(uv.outputs["UV"], nd.inputs["Vector"])
        return nd.outputs["Color"]

    nt.links.new(tex(images["color"]), bsdf.inputs["Base Color"])
    nt.links.new(tex(images["rough"]), bsdf.inputs["Roughness"])
    if "metal" in images:
        nt.links.new(tex(images["metal"]), bsdf.inputs["Metallic"])
    else:
        bsdf.inputs["Metallic"].default_value = metal
    nm = nt.nodes.new("ShaderNodeNormalMap")
    nm.uv_map = "bake"
    nt.links.new(tex(images["normal"]), nm.inputs["Color"])
    nt.links.new(nm.outputs["Normal"], bsdf.inputs["Normal"])
    ob.data.materials.clear()
    ob.data.materials.append(m)
    me = ob.data
    for uv_name in drop_uvs:
        if uv_name in me.uv_layers:
            me.uv_layers.remove(me.uv_layers[uv_name])
    for a in drop_attrs:
        if a in me.attributes:
            me.attributes.remove(me.attributes[a])
