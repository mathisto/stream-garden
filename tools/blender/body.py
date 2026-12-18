"""Builds the walker's body: an adult man of 1.75 m from MakeHuman's base mesh, rigged, with the
head as its own mesh, and exports it as glTF for `src/body.rs`.

Run headless, with MPFB 2 installed as a Blender extension and the MakeHuman system assets in
its user data folder (see `docs/ASSETS.md`). We keep both in an isolated Blender user folder so
the owner's own Blender is untouched:

    BLENDER_USER_RESOURCES=.scratch/cloth/blender_user \
        blender -b --python tools/blender/body.py -- --out assets/models/body [--review] [--guest]

(no `--factory-startup`: that would turn the extension off).

Output: <out>/body.glb, <out>/stats.json, and with --review <out>/review/{front,side}.png.
With `--guest` it builds the pavilion's guest instead (phase 7): <out>/guest.glb,
<out>/guest_stats.json and <out>/review_guest/. The guest is the same generator with other
numbers: a man of about 55, 1.70 m, a little heavier and more muscled, the middle-aged skin,
slicked-back hair, and a broader, squarer face from MakeHuman's face targets.

What it does:

- MPFB makes the human from its macro sliders: male, about 32 years old, average muscle, weight
  and proportions, East Asian. The base mesh is MakeHuman's hm08 with its helper geometry
  masked off, about 13,000 quads.
- The "game_engine" rig (an Unreal-style skeleton) is fitted to it with MPFB's own weights. We
  rename its bones to plain names (`spine_01` -> `spine`, `calf_l` -> `shin_l`, `lowerarm_l` ->
  `forearm_l`, `ball_l` -> `toes_l`); the fingers keep theirs.
- The body is scaled to a stature of 1.75 m, feet on the ground at the origin.
- Faces weighted mostly to the head bone go to a second mesh, `body_head`, with the eyes and the
  eyebrows. The game draws it into shadows only for the walker, so first person sees the body
  and the shadow still has a head.
- Materials are plain Principled BSDFs that glTF carries: the skin's color map from the
  "young asian male" skin, a skin roughness, the eye and eyebrow maps (the eyebrows alpha-clipped).
- Every vertex keeps at most four bone weights, normalized, as Bevy wants.

The sizes along each bone that `src/body.rs` uses for its collision spheres are measured here
and printed (`--spheres`), from the distance of each bone's vertices to the bone's axis.
"""

import json
import math
import os
import sys

import bmesh
import bpy
from mathutils import Matrix, Vector

STATURE = 1.75
# MPFB's macro sliders: 0.5 is 25 years, 1.0 is 90, so 0.55 is about 32.
MACRO = {
    "gender": 1.0,
    "age": 0.55,
    "muscle": 0.5,
    "weight": 0.5,
    "proportions": 0.5,
    # 0.5 gives 1.63 m for this build and 0.8 gives 2.04; 0.59 lands near 1.75, and a uniform
    # scale of a percent or so takes it the rest of the way.
    "height": 0.59,
    "cupsize": 0.5,
    "firmness": 0.5,
    "race": {"asian": 1.0, "caucasian": 0.0, "african": 0.0},
}
SKIN = "skins/young_asian_male/young_asian_male.mhmat"
EYES = "eyes/low-poly/low-poly.mhclo"
EYE_COLOR = "eyes/materials/brown_eye.png"
BROWS = "eyebrows/eyebrow001/eyebrow001.mhclo"
BROWS_TEX = "eyebrows/eyebrow001/eyebrow001.png"
HAIR = "hair/short02/short02.mhclo"

# The guest in the pavilion (`--guest`): the same generator with other numbers. Face targets are
# MakeHuman's own (MPFB's `data/targets`), loaded as shape keys before the rig is fitted.
GUEST = {
    "name": "guest",
    "stature": 1.70,
    "macro": dict(
        MACRO,
        age=0.74,
        muscle=0.6,
        weight=0.6,
        proportions=0.55,
        height=0.55,
    ),
    "skin": "skins/middleage_asian_male/middleage_asian_male.mhmat",
    "hair": "hair/short04/short04.mhclo",
    "face": {
        "head-square": 0.45,
        "chin-width-incr": 0.35,
        "chin-prominent-incr": 0.25,
        "nose-scale-horiz-incr": 0.3,
        "nose-hump-incr": 0.25,
        "nose-flaring-incr": 0.2,
        "eyebrows-angle-down": 0.35,
        "l-cheek-bones-incr": 0.4,
        "r-cheek-bones-incr": 0.4,
        "head-age-incr": 0.3,
    },
}
WALKER = {"name": "body", "stature": STATURE, "macro": MACRO, "skin": SKIN, "hair": HAIR, "face": {}}

# Plain names for the game_engine rig's bones; the ones not listed keep their names.
RENAME = {
    "Root": "root",
    "spine_01": "spine",
    "spine_02": "spine_upper",
    "spine_03": "chest",
    "neck_01": "neck",
    "calf_l": "shin_l",
    "calf_r": "shin_r",
    "lowerarm_l": "forearm_l",
    "lowerarm_r": "forearm_r",
    "ball_l": "toes_l",
    "ball_r": "toes_r",
}


def args():
    argv = sys.argv[sys.argv.index("--") + 1 :] if "--" in sys.argv else []
    out = {"out": "assets/models/body", "review": False, "blend": False, "spheres": True,
           "who": WALKER}
    i = 0
    while i < len(argv):
        a = argv[i]
        if a == "--out":
            out["out"] = argv[i + 1]
            i += 1
        elif a == "--review":
            out["review"] = True
        elif a == "--blend":
            out["blend"] = True
        elif a == "--guest":
            out["who"] = GUEST
        i += 1
    return out


def mpfb():
    """MPFB's services, from the extension."""
    from bl_ext.user_default.mpfb.services.humanservice import HumanService
    from bl_ext.user_default.mpfb.services.locationservice import LocationService
    from bl_ext.user_default.mpfb.services.targetservice import TargetService

    return HumanService, LocationService, TargetService


def make_human(who):
    """The MPFB human, rigged, with eyes and eyebrows: (armature, body, [extras])."""
    HumanService, LocationService, TargetService = mpfb()
    data = LocationService.get_user_data()
    human = HumanService.create_human(
        mask_helpers=True,
        detailed_helpers=True,
        extra_vertex_groups=True,
        feet_on_ground=True,
        scale=0.1,
        macro_detail_dict=who["macro"],
    )
    human.name = "body"
    for target, weight in who["face"].items():
        path = TargetService.target_full_path(target)
        if path is None:
            raise SystemExit(f"no MakeHuman target {target}")
        TargetService.load_target(human, path, weight=weight)
    rig = HumanService.add_builtin_rig(human, "game_engine", import_weights=True)
    extras = []
    kinds = {EYES: "Eyes", BROWS: "Eyebrows", who["hair"]: "Hair"}
    for clo in (EYES, BROWS, who["hair"]):
        before = set(bpy.data.objects)
        HumanService.add_mhclo_asset(
            os.path.join(data, clo),
            human,
            asset_type=kinds[clo],
            subdiv_levels=0,
            material_type="MAKESKIN",
        )
        extras += [o for o in bpy.data.objects if o not in before and o.type == "MESH"]
    TargetService.bake_targets(human)
    return rig, human, extras, data


def apply_modifiers(ob, keep=("ARMATURE",)):
    bpy.context.view_layer.objects.active = ob
    for m in list(ob.modifiers):
        if m.type in keep:
            continue
        bpy.ops.object.modifier_apply(modifier=m.name)


def stature_scale(rig, meshes, stature):
    """Scales the rig and its meshes so the body stands `stature` tall, feet at z = 0."""
    body = meshes[0]
    zs = [(body.matrix_world @ v.co).z for v in body.data.vertices]
    lo, hi = min(zs), max(zs)
    k = stature / (hi - lo)
    print(f"body: MPFB height {hi - lo:.3f} m, scaled by {k:.4f}")
    for ob in bpy.data.objects:
        ob.select_set(False)
    rig.select_set(True)
    for m in meshes:
        m.select_set(True)
    bpy.context.view_layer.objects.active = rig
    rig.scale = rig.scale * k
    rig.location.z -= lo * k
    bpy.ops.object.transform_apply(location=True, rotation=True, scale=True)


def rename_bones(rig, meshes):
    for old, new in RENAME.items():
        b = rig.data.bones.get(old)
        if b is not None:
            b.name = new
            for m in meshes:
                g = m.vertex_groups.get(old)
                if g is not None:
                    g.name = new


def limit_weights(ob, bones):
    """At most four bone weights per vertex, summing to one; non-bone groups dropped."""
    bone_groups = {g.index for g in ob.vertex_groups if g.name in bones}
    for v in ob.data.vertices:
        ws = [(g.group, g.weight) for g in v.groups if g.group in bone_groups and g.weight > 1e-4]
        ws.sort(key=lambda t: -t[1])
        keep = ws[:4]
        total = sum(w for _, w in keep) or 1.0
        keepd = {i: w / total for i, w in keep}
        for g in list(v.groups):
            if g.group in keepd:
                g.weight = keepd[g.group]
            else:
                g.weight = 0.0
    for g in list(ob.vertex_groups):
        if g.name not in bones:
            ob.vertex_groups.remove(g)
    # Clean the zeroed entries.
    bpy.context.view_layer.objects.active = ob
    for o in bpy.data.objects:
        o.select_set(o == ob)
    bpy.ops.object.vertex_group_clean(group_select_mode="ALL", limit=1e-4)


def split_head(body, extras):
    """Moves the faces weighted mostly to `head` into their own mesh, joined with the eyes and
    eyebrows. Returns the head object."""
    head_group = body.vertex_groups["head"].index
    me = body.data

    def head_weight(v):
        for g in me.vertices[v].groups:
            if g.group == head_group:
                return g.weight
        return 0.0

    for p in me.polygons:
        p.select = sum(head_weight(v) for v in p.vertices) / len(p.vertices) > 0.5
    for o in bpy.data.objects:
        o.select_set(o == body)
    bpy.context.view_layer.objects.active = body
    bpy.ops.object.mode_set(mode="EDIT")
    bpy.ops.mesh.select_mode(type="FACE")
    bpy.ops.object.mode_set(mode="OBJECT")
    for p in me.polygons:
        p.select = sum(head_weight(v) for v in p.vertices) / len(p.vertices) > 0.5
    bpy.ops.object.mode_set(mode="EDIT")
    bpy.ops.mesh.separate(type="SELECTED")
    bpy.ops.object.mode_set(mode="OBJECT")
    head = [o for o in bpy.context.selected_objects if o != body][0]
    head.name = "body_head"
    head.data.name = "body_head"
    for o in bpy.data.objects:
        o.select_set(o in extras or o == head)
    bpy.context.view_layer.objects.active = head
    bpy.ops.object.join()
    return head


def image(path, name):
    img = bpy.data.images.load(path, check_existing=True)
    img.name = name
    return img


def principled(name, color_img=None, rough=0.5, alpha_clip=False, sss=0.0, color=None):
    mat = bpy.data.materials.new(name)
    mat.use_nodes = True
    nt = mat.node_tree
    bsdf = nt.nodes.get("Principled BSDF")
    bsdf.inputs["Roughness"].default_value = rough
    if color is not None:
        bsdf.inputs["Base Color"].default_value = color
    if color_img is not None:
        tex = nt.nodes.new("ShaderNodeTexImage")
        tex.image = color_img
        nt.links.new(tex.outputs["Color"], bsdf.inputs["Base Color"])
        if alpha_clip:
            # A Round node between the texture's alpha and the shader is how the glTF exporter
            # recognizes alpha clipping (alphaMode MASK, cutoff 0.5); without it the hair and
            # brows export as BLEND, which casts no shadow and sorts badly.
            rnd = nt.nodes.new("ShaderNodeMath")
            rnd.operation = "ROUND"
            nt.links.new(tex.outputs["Alpha"], rnd.inputs[0])
            nt.links.new(rnd.outputs["Value"], bsdf.inputs["Alpha"])
    if alpha_clip:
        mat.surface_render_method = "DITHERED"
    return mat


def dress(rig, body, head, data, who):
    """Plain glTF materials: skin on body and head, a white cotton brief painted onto the hips,
    then eyes, eyebrows and hair on the head by the names MPFB gave their slots."""
    skin_dir = os.path.join(data, os.path.dirname(who["skin"]))
    tex = [f for f in os.listdir(skin_dir) if f.endswith(".png")][0]
    skin = principled("skin", image(os.path.join(skin_dir, tex), "skin_color"), rough=0.55)
    cotton = principled("undergarment", rough=0.9, color=(0.78, 0.76, 0.72, 1.0))
    eyes = principled("eyes", image(os.path.join(data, EYE_COLOR), "eye_color"), rough=0.1)
    brows = principled(
        "brows", image(os.path.join(data, BROWS_TEX), "brow_color"), rough=0.7, alpha_clip=True
    )
    hair_dir = os.path.join(data, os.path.dirname(who["hair"]))
    hair_tex = os.path.basename(who["hair"]).replace(".mhclo", "_diffuse.png")
    hair = principled(
        "hair", image(os.path.join(hair_dir, hair_tex), "hair_color"), rough=0.6,
        alpha_clip=True,
    )
    body.data.materials.clear()
    body.data.materials.append(skin)
    body.data.materials.append(cotton)
    # The brief: from a hand's width above the hip joints to a hand's width below the crotch,
    # inside the hips (the hands hang well outside at rest).
    bones = rig.data.bones
    top = (rig.matrix_world @ bones["pelvis"].head_local).z + 0.08
    hip = (rig.matrix_world @ bones["thigh_l"].head_local).z
    low = hip - 0.2
    half = abs((rig.matrix_world @ bones["thigh_l"].head_local).x) + 0.12
    n_brief = 0
    for p in body.data.polygons:
        c = body.matrix_world @ p.center
        inside = low < c.z < top and abs(c.x) < half
        p.material_index = 1 if inside else 0
        n_brief += inside
    print("brief faces", n_brief)
    # The head's polygons came from four meshes; their old slot names say which.
    old = [m.name.lower() if m else "" for m in head.data.materials]
    kind = []
    for n in old:
        if "eyebrow" in n or "brow" in n:
            kind.append(2)
        elif "short" in n or "hair" in n:
            kind.append(3)
        elif "eye" in n or "low-poly" in n:
            kind.append(1)
        else:
            kind.append(0)
    idx = [kind[p.material_index] if p.material_index < len(kind) else 0 for p in head.data.polygons]
    head.data.materials.clear()
    for m in (skin, eyes, brows, hair):
        head.data.materials.append(m)
    for p, k in zip(head.data.polygons, idx):
        p.material_index = k
    print("head material slots were", old)


def triangulate(ob):
    for o in bpy.data.objects:
        o.select_set(o == ob)
    bpy.context.view_layer.objects.active = ob
    bpy.ops.object.mode_set(mode="EDIT")
    bpy.ops.mesh.select_all(action="SELECT")
    bpy.ops.mesh.quads_convert_to_tris(quad_method="BEAUTY", ngon_method="BEAUTY")
    bpy.ops.object.mode_set(mode="OBJECT")
    return len(ob.data.polygons)


def bone_spheres(rig, body):
    """For each bone, the radius of its flesh at 0, 1/2 and 1 of its length: the median distance
    from the bone's axis of the vertices weighted over half to it, near that point."""
    out = {}
    me = body.data
    names = {g.index: g.name for g in body.vertex_groups}
    by_bone = {}
    for v in me.vertices:
        for g in v.groups:
            if g.weight > 0.5:
                by_bone.setdefault(names[g.group], []).append(body.matrix_world @ v.co)
    for b in rig.data.bones:
        pts = by_bone.get(b.name)
        if not pts:
            continue
        h = rig.matrix_world @ b.head_local
        t = rig.matrix_world @ b.tail_local
        axis = t - h
        length = axis.length
        if length < 1e-4:
            continue
        d = axis / length
        radii = []
        for s in (0.0, 0.5, 1.0):
            near = []
            for p in pts:
                u = (p - h).dot(d) / length
                if abs(u - s) < 0.2:
                    q = p - (h + d * (u * length))
                    near.append(q.length)
            near.sort()
            radii.append(near[len(near) // 2] if near else 0.0)
        out[b.name] = {"length": round(length, 4), "radii": [round(r, 4) for r in radii]}
    return out


def review(out, rig, folder="review"):
    """Front and side renders with a plain three-point light, Eevee."""
    os.makedirs(os.path.join(out, folder), exist_ok=True)
    sc = bpy.context.scene
    sc.render.engine = "BLENDER_EEVEE"
    sc.render.resolution_x = 900
    sc.render.resolution_y = 1200
    world = bpy.data.worlds.new("w")
    world.use_nodes = True
    world.node_tree.nodes["Background"].inputs[0].default_value = (0.5, 0.52, 0.55, 1)
    world.node_tree.nodes["Background"].inputs[1].default_value = 0.6
    sc.world = world
    for rot, energy in (((50, 0, 30), 4.0), ((60, 0, -120), 1.5), ((100, 0, 180), 2.0)):
        ld = bpy.data.lights.new("sun", "SUN")
        ld.energy = energy
        lo = bpy.data.objects.new("sun", ld)
        lo.rotation_euler = [math.radians(a) for a in rot]
        sc.collection.objects.link(lo)
    cd = bpy.data.cameras.new("cam")
    cd.lens = 85
    cam = bpy.data.objects.new("cam", cd)
    sc.collection.objects.link(cam)
    sc.camera = cam
    for name, loc in (("front", (0, -6.2, 0.95)), ("side", (6.2, 0, 0.95))):
        cam.location = loc
        d = Vector((0, 0, 0.9)) - Vector(loc)
        cam.rotation_euler = d.to_track_quat("-Z", "Y").to_euler()
        sc.render.filepath = os.path.join(out, folder, name + ".png")
        bpy.ops.render.render(write_still=True)


def main():
    a = args()
    out = os.path.abspath(a["out"])
    os.makedirs(out, exist_ok=True)
    bpy.ops.wm.read_homefile(use_empty=True)
    who = a["who"]
    name = who["name"]
    rig, body, extras, data = make_human(who)
    for ob in [body] + extras:
        apply_modifiers(ob)
    stature_scale(rig, [body] + extras, who["stature"])
    rename_bones(rig, [body] + extras)
    bones = {b.name for b in rig.data.bones}
    for ob in [body] + extras:
        limit_weights(ob, bones)
    head = split_head(body, extras)
    dress(rig, body, head, data, who)
    tris = {"body": triangulate(body), "body_head": triangulate(head)}
    print("triangles", tris)
    spheres = bone_spheres(rig, body)
    # Bone heads in Bevy's frame (glTF: x, z, -y) for the record.
    joints = {
        b.name: [round(c, 4) for c in ((rig.matrix_world @ b.head_local).x,
                                       (rig.matrix_world @ b.head_local).z,
                                       -(rig.matrix_world @ b.head_local).y)]
        for b in rig.data.bones
    }
    # The eyes' midpoint, at the front of the eyeballs: an empty on the head bone, which the
    # game reads as the point the walker's camera sits at.
    eye_slot = [m.name for m in head.data.materials].index("eyes")
    eye_pts = [
        head.matrix_world @ head.data.vertices[i].co
        for p in head.data.polygons
        if p.material_index == eye_slot
        for i in p.vertices
    ]
    front = min(p.y for p in eye_pts)
    mid = sum(eye_pts, Vector()) / len(eye_pts)
    eyes = bpy.data.objects.new("eyes", None)
    bpy.context.scene.collection.objects.link(eyes)
    eyes.parent = rig
    eyes.parent_type = "BONE"
    eyes.parent_bone = "head"
    bpy.context.view_layer.update()
    eyes.matrix_world = Matrix.Translation(Vector((0.0, front, mid.z)))
    print(f"eyes at height {mid.z:.3f} m, {-front:.3f} m in front of the origin")
    rig.name = "body_rig"
    for o in bpy.data.objects:
        o.select_set(o in (rig, body, head, eyes))
    bpy.context.view_layer.objects.active = rig
    bpy.ops.export_scene.gltf(
        filepath=os.path.join(out, name + ".glb"),
        export_format="GLB",
        use_selection=True,
        export_yup=True,
        export_skins=True,
        export_animations=False,
        export_morph=False,
        export_vertex_color="NONE",
        export_all_influences=False,
        export_image_format="JPEG",
        export_image_quality=88,
        export_apply=False,
    )
    stats = {
        "tris": tris,
        "stature_m": who["stature"],
        "eyes": [0.0, round(mid.z, 4), round(-front, 4)],
        "joints": joints,
        "spheres": spheres,
    }
    stats_name = "stats.json" if name == "body" else name + "_stats.json"
    with open(os.path.join(out, stats_name), "w") as f:
        json.dump(stats, f, indent=1)
    if a["blend"]:
        bpy.ops.wm.save_as_mainfile(filepath=os.path.join(out, name + ".blend"))
    if a["review"]:
        review(out, rig, "review" if name == "body" else "review_" + name)


main()
