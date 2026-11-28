"""Assemble cooked Warp body panels and a Sideways wheel set in background Blender.

blender -b --python-exit-code 1 -P assemble_rally_car.py -- BODY.gltf WHEEL_DONOR.glb OUTPUT.glb [LEFT_WHEEL.gltf RIGHT_WHEEL.gltf]
Both inputs must use the same axle geometry. Carry the donors' credits into the game.
"""
from pathlib import Path
import sys

import bpy


def import_meshes(path):
    before = set(bpy.data.objects)
    bpy.ops.import_scene.gltf(filepath=str(path))
    return [obj for obj in bpy.data.objects if obj not in before and obj.type == "MESH"]


def assemble(shell, donor, output, *wheel_meshes):
    if output in (shell, donor, *wheel_meshes) or output.suffix.lower() != ".glb":
        raise ValueError("choose a separate output GLB")
    bpy.ops.wm.read_factory_settings(use_empty=True)
    panels = import_meshes(shell)
    if not panels:
        raise ValueError("the coachwork contains no mesh panels")
    bpy.ops.object.select_all(action="DESELECT")
    for panel in panels:
        panel.select_set(True)
    bpy.context.view_layer.objects.active = panels[0]
    if len(panels) > 1:
        bpy.ops.object.join()
    body = bpy.context.view_layer.objects.active
    body.name = "body"

    wheels = []
    donor_meshes = import_meshes(donor)
    for axle in ("FL", "FR", "RL", "RR"):
        name = "wheel_" + axle
        matches = [obj for obj in donor_meshes if obj.name.split(".")[0] == name]
        if len(matches) != 1:
            raise ValueError(f"{donor.name} must contain exactly one {name} mesh")
        wheels.append(matches[0])

    # Cooked street wheel meshes are centred on the hub in axle coordinates.
    # Keep the rally node's pivot, sharing one replacement mesh on each side.
    for side, path in zip(("L", "R"), wheel_meshes):
        replacement = import_meshes(path)
        if len(replacement) != 1:
            raise ValueError(f"{path.name} must contain one axle-centred wheel")
        mesh = replacement[0].data.copy()
        mesh.transform(replacement[0].matrix_world)
        for wheel in wheels:
            if wheel.name.split(".")[0].endswith(side):
                wheel.data = mesh

    # Sideways reads node-local transforms directly. Bake any donor parent's
    # transform into its wheel while preserving the axle-centred origin.
    bpy.ops.object.select_all(action="DESELECT")
    for obj in [body, *wheels]:
        pose = obj.matrix_world.copy()
        obj.parent = None
        obj.matrix_world = pose
        obj.select_set(True)
    output.parent.mkdir(parents=True, exist_ok=True)
    result = bpy.ops.export_scene.gltf(filepath=str(output), export_format="GLB",
                                        use_selection=True, export_animations=False)
    if "FINISHED" not in result:
        raise RuntimeError(f"could not export {output}")


if __name__ == "__main__":
    args = sys.argv[sys.argv.index("--") + 1:]
    if len(args) not in (3, 5):
        raise SystemExit(__doc__)
    assemble(*(Path(arg).resolve() for arg in args))
