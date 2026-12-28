"""Compose a local camera, lights or one labeled control over a verified USD.
Run with the pinned USD Python. No source layer or referenced image is edited.
"""

import json
import os
from pathlib import Path
import sys

from pxr import Gf, Sdf, Usd, UsdGeom, UsdLux, UsdShade

# Target, direction to camera, width at the target. These files are Z-up and in meters.
VIEWS = {
    "fern_02": ((-.03, -.02, .14), (0, -1, .68), 1.04),
    "potted_plant_02": ((-.03, .03, .435), (-.18, -1, .32), 1.02),
    "dandelion_01": ((-.014, 0, .072), (.22, -1, .58), .295),
    "ship_pinnace": ((0, -10.75, 5.), (0, -1, .265), 11.8),
}


def place(node, eye, target):
    matrix = Gf.Matrix4d().SetLookAt(eye, target, Gf.Vec3d(0, 0, 1)).GetInverse()
    node.AddTransformOp().Set(matrix)


def illuminate(stage, name):
    center, view, width = VIEWS[name]
    target = Gf.Vec3d(*center)
    eye = target + Gf.Vec3d(*view).GetNormalized() * width * 1.6
    cam = UsdGeom.Camera.Define(stage, "/Camera")
    cam.CreateHorizontalApertureAttr(.36)
    cam.CreateVerticalApertureAttr(.36)
    cam.CreateFocalLengthAttr(.576)
    cam.CreateClippingRangeAttr(Gf.Vec2f(.001, 200))
    place(cam, eye, target)
    sky = UsdLux.DomeLight.Define(stage, "/Sky")
    sky.CreateIntensityAttr(.04 if name != "ship_pinnace" else .28)
    sun = UsdLux.DistantLight.Define(stage, "/Sun")
    key = {"ship_pinnace": (.38, -.88, .75), "potted_plant_02": (.38, .9, .75)}
    place(sun, target + Gf.Vec3d(*key.get(name, (.58, .85, -.78))), target)
    sun.CreateAngleAttr(7.)
    sun.CreateNormalizeAttr(True)
    sun.CreateIntensityAttr({"ship_pinnace": 2.5, "potted_plant_02": 6.}.get(name, 13.))
    if name != "ship_pinnace":
        fill = UsdLux.DistantLight.Define(stage, "/Fill")
        place(fill, target + Gf.Vec3d(-.7, -.45, .92), target)
        fill.CreateAngleAttr(25.)
        fill.CreateNormalizeAttr(True)
        fill.CreateIntensityAttr(1.2)


def set_amount(shader, name, amount):
    value = shader.CreateInput(name, Sdf.ValueTypeNames.Float)
    if value.HasConnectedSource():
        value.DisconnectSource()
    value.Set(amount)


def leaf_control(stage, control):
    # Leave opacity, normals and the light rig untouched. The dandelion
    # already contains the alternative diffuse branch under its shine.
    count = 0
    for prim in stage.Traverse():
        if not prim.IsA(UsdShade.Shader):
            continue
        shader = UsdShade.Shader(prim)
        kind = shader.GetIdAttr().Get()
        if control == "no-through" and kind == "ND_translucent_bsdf":
            set_amount(shader, "weight", 0.)
            count += 1
        if kind != "ND_mix_bsdf" or control == "no-through":
            continue
        inputs = shader.GetInput("fg").GetValueProducingAttributes()
        if len(inputs) != 1:
            continue
        front = UsdShade.Shader(inputs[0].GetPrim()).GetIdAttr().Get()
        if control == "diffuse" and front == "ND_subsurface_bsdf":
            set_amount(shader, "mix", 0.)
            count += 1
        if control == "through-only" and front == "ND_translucent_bsdf":
            set_amount(shader, "mix", 1.)
            count += 1
    if not count or (control != "no-through" and count != 1):
        raise ValueError(f"{count} matching layers for {control}")


def observed(stage, name):
    if name == "ship_pinnace":
        result = {}
        for prim in stage.Traverse():
            if prim.IsA(UsdGeom.BasisCurves):
                curves = UsdGeom.BasisCurves(prim)
                points = curves.GetPointsAttr().Get()
                material, _ = UsdShade.MaterialBindingAPI(prim).ComputeBoundMaterial()
                result[str(prim.GetPath())] = dict(widths=list(curves.GetWidthsAttr().Get()),
                    interpolation=curves.GetWidthsInterpolation(), basis=curves.GetBasisAttr().Get(),
                    meters_per_unit=UsdGeom.GetStageMetersPerUnit(stage),
                    chord=(points[-1] - points[0]).GetLength(), material=str(material.GetPath()) if material else None)
        return result
    if name == "blend-fur":
        curves = UsdGeom.BasisCurves.Get(stage, "/root/highland_cattle_surface/Fur___Highland_Cattle/Curves")
        counts = curves.GetCurveVertexCountsAttr().Get()
        if (len(counts), sum(counts)) != (312215, 7180945):
            raise ValueError("the fur export changed")
        return dict(strands=len(counts), control_points=sum(counts), basis=curves.GetBasisAttr().Get(),
                    wrap=curves.GetWrapAttr().Get())
    if name == "dandelion_01":
        # A subsurface walk assumes closed geometry. Count unpaired edges
        # on the plant in frame, without relying on either renderer.
        mesh = UsdGeom.Mesh.Get(stage, "/dandelion_01/dandelion_01_a_LOD0/Plane_023")
        indices = mesh.GetFaceVertexIndicesAttr().Get()
        edges, start = {}, 0
        for count in mesh.GetFaceVertexCountsAttr().Get():
            face = indices[start:start+count]
            for i, a in enumerate(face):
                b = face[(i + 1) % count]
                edge = min(a, b), max(a, b)
                edges[edge] = edges.get(edge, 0) + 1
            start += count
        return dict(mesh=str(mesh.GetPath()), boundary_edges=sum(v == 1 for v in edges.values()))
    return {}


def fiber(stage):
    # Keep the full export and selectively replace the fur material. This is
    # a test of scattering, not a reconstruction of the original Blender file.
    prim = stage.GetPrimAtPath("/root/highland_cattle_surface/Fur___Highland_Cattle/Curves")
    material = UsdShade.Material.Define(stage, "/Fiber")
    surface = UsdShade.Shader.Define(stage, "/Fiber/Surface")
    surface.CreateIdAttr("ND_surface")
    hair = UsdShade.Shader.Define(stage, "/Fiber/Hair")
    hair.CreateIdAttr("ND_chiang_hair_bsdf")
    hair.CreateInput("absorption_coefficient", Sdf.ValueTypeNames.Vector3f).Set(Gf.Vec3f(.11, .29, .5))
    hair.CreateInput("cuticle_angle", Sdf.ValueTypeNames.Float).Set(.515)
    spread = UsdShade.Shader.Define(stage, "/Fiber/Spread")
    spread.CreateIdAttr("ND_chiang_hair_roughness")
    spread.CreateInput("longitudinal", Sdf.ValueTypeNames.Float).Set(.32)
    spread.CreateInput("azimuthal", Sdf.ValueTypeNames.Float).Set(.31)
    for name in ("roughness_R", "roughness_TT", "roughness_TRT"):
        pair = Sdf.ValueTypeNames.Float2
        hair.CreateInput(name, pair).ConnectToSource(spread.CreateOutput(name, pair))
    token = Sdf.ValueTypeNames.Token
    surface.CreateInput("bsdf", token).ConnectToSource(hair.CreateOutput("out", token))
    material.CreateSurfaceOutput("mtlx").ConnectToSource(surface.CreateOutput("out", token))
    UsdShade.MaterialBindingAPI.Apply(prim).Bind(material)


def main(folder):
    job = json.loads((folder / "job.json").read_text())
    source = Path(job["source"])
    stage = Usd.Stage.CreateNew(str(folder / "scene.usdc"))
    stage.GetRootLayer().subLayerPaths = [os.path.relpath(source, folder)]
    original = Usd.Stage.Open(str(source))
    UsdGeom.SetStageUpAxis(stage, UsdGeom.GetStageUpAxis(original))
    UsdGeom.SetStageMetersPerUnit(stage, UsdGeom.GetStageMetersPerUnit(original))
    if not job["control"]:
        (folder / "observed.json").write_text(json.dumps(observed(stage, job["id"]), indent=2))
    if job["id"] == "blend-fur":
        if job["control"] == "fiber":
            fiber(stage)
    else:
        illuminate(stage, job["id"])
        if job["control"] in ("isolated", "thin"):
            # The rail and anchor line meshes can completely obscure a thin
            # line at this angle. Hide the same meshes in both width controls.
            for prim in stage.Traverse():
                if prim.IsA(UsdGeom.Mesh):
                    UsdGeom.Imageable(prim).MakeInvisible()
                if prim.IsA(UsdGeom.BasisCurves) and job["control"] == "thin":
                    UsdGeom.BasisCurves(prim).GetWidthsAttr().Set([.06, .06])
        elif job["control"]:
            leaf_control(stage, job["control"])
    stage.GetRootLayer().Save()


if __name__ == "__main__":
    main(Path(sys.argv[1]))
