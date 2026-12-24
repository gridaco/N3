"""The USD camera as a Blender camera."""

import math

import bpy
from mathutils import Matrix
from pxr import Gf, UsdGeom

from . import rules


def add(scene, prim, size):
    """Point Blender's camera. Returns how many times as bright the camera's own exposure makes the picture."""
    value = lambda name: scene.value(prim, name)
    unit = scene.meters * own_scale(scene, prim)  # all lengths of a camera are in its own space
    aperture = value("horizontalAperture"), value("verticalAperture")
    offset = value("horizontalApertureOffset"), value("verticalApertureOffset")
    focal, width, shift = rules.lens(value("focalLength"), aperture, offset, size, unit)
    data = bpy.data.cameras.new("camera")
    data.sensor_fit = "HORIZONTAL"
    data.shift_x, data.shift_y = shift
    data.clip_start, data.clip_end = (distance * unit for distance in value("clippingRange"))
    if value("projection") == "orthographic":
        data.type, data.ortho_scale = "ORTHO", rules.flat_view_width(aperture, size, unit)
    else:
        data.lens, data.sensor_width, f_number = rules.lens_blender_takes(focal, width, value("fStop"))
        if value("fStop") > 0 and value("focusDistance") > 0:
            data.dof.use_dof = True
            data.dof.aperture_fstop, data.dof.focus_distance = f_number, value("focusDistance") * unit
    if prim.GetAttribute("clippingPlanes").Get(scene.time):
        scene.note("What the camera cuts away with extra planes is drawn.", prim)
    where, turn, _ = place(scene, prim).decompose()  # Blender ignores the scale of a camera
    made = bpy.data.objects.new("camera", data)
    made.matrix_world = Matrix.Translation(where) @ turn.to_matrix().to_4x4()
    bpy.context.scene.collection.objects.link(made)
    bpy.context.scene.camera = made
    render = bpy.context.scene.render
    render.resolution_x, render.resolution_y, render.resolution_percentage = *size, 100
    for sun, direction, half in scene.suns:
        if in_view(made.matrix_world.inverted().to_3x3() @ direction, data, size, half):
            scene.note("The sun shines but its disc is not drawn in the sky.", sun)
    return UsdGeom.Camera(prim).ComputeLinearExposureScale(scene.time)


def own_scale(scene, prim):
    """How much larger than the scene the camera's own space is."""
    local = UsdGeom.Xformable(prim).ComputeLocalToWorldTransform(scene.time)
    axes = [local.GetRow3(k) for k in range(3)]
    scale = axes[2].GetLength()
    even = all(abs(a * b - (scale**2 if a is b else 0)) < 1e-4 * scale**2 for a in axes for b in axes)
    if not even or local.GetDeterminant3() < 0:
        scene.note("A camera that is mirrored or stretched unevenly is not drawn right.", prim)
    return scale


def place(scene, prim):
    local = UsdGeom.Xformable(prim).ComputeLocalToWorldTransform(scene.time)
    return scene.base @ Matrix([[local[column][row] for column in range(4)] for row in range(4)])


def in_view(direction, data, size, half):
    """Whether a disc in the sky touches the picture. The camera looks along -Z."""
    if data.type == "ORTHO" or direction.z >= 0:
        return False
    across, up = (-v / direction.z * data.lens / data.sensor_width for v in direction.xy)
    margin = math.tan(min(half, 1.5)) * data.lens / data.sensor_width
    return abs(across - data.shift_x) <= 0.5 + margin and abs(up - data.shift_y) <= 0.5 * size[1] / size[0] + margin
