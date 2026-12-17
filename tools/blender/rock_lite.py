"""Writes a light copy of every vendored rock mesh, for stones too small to need the scan's detail.

Run headless:

    blender -b --factory-startup --python tools/blender/rock_lite.py -- assets/vendor/rocks/<rock>/<rock>_1k.gltf ...

For each mesh in each glTF, writes <gltf dir>/lite/<mesh name>.glb: that mesh alone,
decimated (collapse) to about TARGET triangles, in the mesh's own coordinates (the object's
transform is cleared before export), with its UVs, so the game can draw it with the original
material and the original node's scale and centering (`render::spawn_small_rock`). Prints each
mesh's triangle count before and after.
"""

import os
import sys

import bpy

TARGET = 3000


def tris(ob) -> int:
    return sum(len(p.vertices) - 2 for p in ob.data.polygons)


def main() -> None:
    files = sys.argv[sys.argv.index("--") + 1 :]
    for path in files:
        bpy.ops.wm.read_factory_settings(use_empty=True)
        bpy.ops.import_scene.gltf(filepath=path)
        out_dir = os.path.join(os.path.dirname(path), "lite")
        os.makedirs(out_dir, exist_ok=True)
        meshes = [ob for ob in bpy.context.scene.objects if ob.type == "MESH"]
        for ob in meshes:
            before = tris(ob)
            ob.parent = None
            ob.location = (0, 0, 0)
            ob.rotation_mode = "XYZ"
            ob.rotation_euler = (0, 0, 0)
            ob.scale = (1, 1, 1)
            if before > TARGET:
                mod = ob.modifiers.new("lite", "DECIMATE")
                mod.decimate_type = "COLLAPSE"
                mod.ratio = TARGET / before
                mod.use_collapse_triangulate = True
                bpy.ops.object.select_all(action="DESELECT")
                ob.select_set(True)
                bpy.context.view_layer.objects.active = ob
                bpy.ops.object.modifier_apply(modifier=mod.name)
            name = ob.data.name
            bpy.ops.object.select_all(action="DESELECT")
            ob.select_set(True)
            bpy.ops.export_scene.gltf(
                filepath=os.path.join(out_dir, name + ".glb"),
                export_format="GLB",
                use_selection=True,
                export_materials="NONE",
            )
            print(f"ROCK_LITE {name}: {before} -> {tris(ob)} triangles")


main()
