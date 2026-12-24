"""Finds out what a drawing of a USD scene depends on, before Blender starts.

    python3.13 inputs.py '{"scene": "...", "camera": null, "size": null, "frame": null, "view": "corner", "folder": "..."}'

Runs with the Python inside Blender, which brings USD, and takes half a second. Prints
the scene to draw, its camera, size and frame, every file that has a say in the picture,
and the files that are named but missing.

Many public scenes bring no camera or no light. Then a small scene that adds them is
written to `folder` and named in the answer, so that every renderer draws the same view
in the same light. A scene with render settings is finished; nothing is added to it.
"""

import hashlib
import json
import math
import os
import sys

from pxr import Gf, Sdf, Usd, UsdGeom, UsdLux, UsdRender, UsdUtils

HALF_ANGLE = math.radians(15)  # of the camera we add, from the middle to the top


def look(scene, camera, size, frame, view, folder):
    stage = Usd.Stage.Open(scene)
    frame = stage.GetStartTimeCode() if frame is None else frame  # 0 when the scene names no first frame
    time = Usd.TimeCode(frame)
    settings = UsdRender.Settings.GetStageRenderSettings(stage)
    if settings and not camera:
        camera = next(iter(settings.GetCameraRel().GetTargets()), None)
    if settings and not size:
        size = settings.GetResolutionAttr().Get()
    if not camera:  # with several to choose from, none is clearly meant
        cameras = [prim.GetPath() for prim in stage.Traverse(Usd.TraverseInstanceProxies()) if prim.IsA(UsdGeom.Camera)]
        camera = cameras[0] if len(cameras) == 1 else None
    lit = any(prim.HasAPI(UsdLux.LightAPI) for prim in stage.Traverse(Usd.TraverseInstanceProxies()))
    if not settings and not (camera and lit):
        scene, added = completed(stage, scene, time, view, camera, lit, folder)
        camera = camera or added
    if not camera:
        raise ValueError("the scene names no camera, so say which one to use")
    whole = Usd.Stage.Open(scene)
    chosen = UsdGeom.Camera(whole.GetPrimAtPath(camera))
    if not chosen:
        raise ValueError(f"the scene has no camera {camera}")
    if not size:
        wide, high = chosen.GetHorizontalApertureAttr().Get(time), chosen.GetVerticalApertureAttr().Get(time)
        size = 960, round(960 * high / wide)
    layers, assets, missing = UsdUtils.ComputeAllDependencies(Sdf.AssetPath(scene))
    files = {layer.realPath for layer in layers} | {os.path.realpath(asset) for asset in assets}
    # What sits inside a package changes with the package.
    files = {file.split("[")[0] for file in files if file}
    return {
        "scene": scene,
        "camera": str(camera),
        "size": list(size),
        "frame": frame,
        "files": sorted(files),
        "missing": sorted(set(missing)),
    }


def completed(stage, scene, time, view, camera, lit, folder):
    """Write a scene that shows this one and adds what it lacks. Returns its path and the path of its camera."""
    layer = Sdf.Layer.CreateAnonymous(".usda")
    layer.subLayerPaths = [os.path.realpath(scene)]
    whole = Usd.Stage.Open(layer)
    UsdGeom.SetStageUpAxis(whole, UsdGeom.GetStageUpAxis(stage))
    UsdGeom.SetStageMetersPerUnit(whole, UsdGeom.GetStageMetersPerUnit(stage))
    if stage.HasAuthoredTimeCodeRange():
        whole.SetStartTimeCode(stage.GetStartTimeCode())
        whole.SetEndTimeCode(stage.GetEndTimeCode())
    added = "/AddedCamera"
    if not camera:
        add_camera(whole, time, view, added)
    if not lit:
        add_lights(whole, "/AddedLights")
    text = layer.ExportToString()
    name = f"{os.path.splitext(os.path.basename(scene))[0]}-{hashlib.sha256(text.encode()).hexdigest()[:12]}.usda"
    os.makedirs(folder, exist_ok=True)
    path = os.path.join(folder, name)
    if not os.path.exists(path):
        with open(f"{path}.{os.getpid()}", "w") as file:
            file.write(text)
        os.rename(file.name, path)
    return path, added


def frame_of(stage):
    """Right, up and toward the viewer, for a scene that stands upright and faces its front."""
    if UsdGeom.GetStageUpAxis(stage) == UsdGeom.Tokens.y:
        return Gf.Vec3d(1, 0, 0), Gf.Vec3d(0, 1, 0), Gf.Vec3d(0, 0, 1)
    return Gf.Vec3d(1, 0, 0), Gf.Vec3d(0, 0, 1), Gf.Vec3d(0, -1, 0)


def add_camera(stage, time, view, path):
    """A camera that sees everything, straight from the front or from above one corner."""
    right, up, front = frame_of(stage)
    box = UsdGeom.BBoxCache(time, ["default", "render"], True).ComputeWorldBound(stage.GetPseudoRoot())
    box = box.ComputeAlignedRange()
    middle, size = (box.GetMidpoint(), box.GetSize()) if not box.IsEmpty() else (Gf.Vec3d(0), Gf.Vec3d(2))
    aspect, slope = 1.5, math.tan(HALF_ANGLE)
    if view == "front":
        wide, high, deep = (abs(Gf.Dot(size, axis)) for axis in (right, up, front))
        toward, distance = front, max(wide / aspect, high) / 2 * 1.06 / slope + deep / 2
    else:
        toward = (front + right * 0.75 + up * 0.55).GetNormalized()
        distance = (size.GetLength() / 2 or 1) * 1.05 / math.sin(HALF_ANGLE)
    camera = UsdGeom.Camera.Define(stage, path)
    camera.AddTransformOp().Set(Gf.Matrix4d().SetLookAt(middle + toward * distance, middle, up).GetInverse())
    camera.CreateFocalLengthAttr(50.0)
    camera.CreateVerticalApertureAttr(100 * slope)
    camera.CreateHorizontalApertureAttr(100 * slope * aspect)
    camera.CreateClippingRangeAttr(Gf.Vec2f(distance * 0.01, distance * 20))


def add_lights(stage, path):
    """A warm light from the left, a weak cool one from the right, and an even sky so that no side stays black."""
    right, up, front = frame_of(stage)
    for name, strength, color, tilt, turn in (("Key", 3.0, (1, 0.96, 0.9), -40, 35), ("Fill", 1.2, (0.9, 0.95, 1), -15, -50)):
        light = UsdLux.DistantLight.Define(stage, f"{path}/{name}")
        light.CreateIntensityAttr(strength)
        light.CreateColorAttr(color)
        light.CreateAngleAttr(4.0)
        light.CreateNormalizeAttr(True)
        tilted = Gf.Matrix4d().SetRotate(Gf.Rotation(Gf.Vec3d(1, 0, 0), tilt) * Gf.Rotation(Gf.Vec3d(0, 1, 0), turn))
        upright = Gf.Matrix4d(*right, 0, *up, 0, *front, 0, 0, 0, 0, 1)
        UsdGeom.Xformable(light).AddTransformOp().Set(tilted * upright)
    UsdLux.DomeLight.Define(stage, f"{path}/Sky").CreateIntensityAttr(0.35)


if __name__ == "__main__":
    print(json.dumps(look(**json.loads(sys.argv[1]))))
