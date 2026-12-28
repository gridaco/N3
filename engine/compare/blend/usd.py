"""Read the exported file with Blender's bundled OpenUSD, before either translator."""

from collections import Counter
import hashlib
import json
from pathlib import Path
import sys

import numpy as np
from pxr import Sdf, Usd, UsdGeom, UsdLux, UsdShade, UsdUtils


def origin(prim):
    """The exporter writes the original Blender name on the transform."""
    while prim and not prim.IsPseudoRoot():
        name = prim.GetAttribute("userProperties:blender:object_name").Get()
        if name:
            return name
        prim = prim.GetParent()


def material(prim):
    bound = UsdShade.MaterialBindingAPI(prim).ComputeBoundMaterial()[0]
    return str(bound.GetPath()) if bound else None


def network(prim, time):
    surface = UsdShade.Material(prim)
    outputs, textures, nodes, mixes = {}, [], Counter(), {}
    colors, opacity = {}, {}
    for context in ("mtlx", ""):
        port = surface.GetSurfaceOutput(context)
        if port and port.HasConnectedSource():
            source, _, _ = surface.ComputeSurfaceSource(context)
            if source:
                key = context or "universal"
                outputs[key] = source.GetIdAttr().Get(time)
                mask = source.GetInput("opacity")
                if mask and not mask.HasConnectedSource() and isinstance(mask.Get(time), (int, float)):
                    opacity[key] = float(mask.Get(time))
                port = source.GetInput("base_color" if context else "diffuseColor")
                if port and not port.HasConnectedSource() and port.Get(time) is not None:
                    colors[key] = list(port.Get(time))
    for child in Usd.PrimRange(prim):
        if child.IsA(UsdShade.Shader):
            shader = UsdShade.Shader(child)
            kind = shader.GetIdAttr().Get(time) or "unknown"
            nodes[kind] += 1
            if kind == "ND_mix_color3":
                # DOGWALK's texture exists on disk. Is the node still using it?
                mixes[child.GetName()] = {
                    attr.GetBaseName(): str(attr.Get(time)) if not attr.GetConnections()
                    else str(attr.GetConnections()[0]) for attr in child.GetAuthoredAttributes()
                    if attr.GetName().startswith("inputs:")
                }
            for attr in child.GetAuthoredAttributes():
                if attr.GetTypeName() == Sdf.ValueTypeNames.Asset:
                    asset = attr.Get(time)
                    if asset:
                        textures.append({"input": str(attr.GetPath()), "asset": asset.path,
                                         "resolved": bool(asset.resolvedPath)})
    return {"outputs": outputs, "nodes": nodes, "textures": textures, "color_mixes": mixes,
            "blender_name": prim.GetAttribute("userProperties:blender:data_name").Get(), "constant_colors": colors,
            "constant_opacity": opacity}


def point_instances(prim, time):
    """A prototype index alone is not a placement. Keep incomplete tails visible."""
    fields = {k: prim.GetAttribute(k).Get(time) or [] for k in
              ("positions", "protoIndices", "orientations", "scales", "ids")}
    indices = list(fields["protoIndices"])
    count = len(fields["positions"])
    targets = prim.GetRelationship("prototypes").GetTargets()
    instances, missing = Counter(indices[:count]), Counter(indices[count:])
    prototypes = []
    for i, target in enumerate(targets):
        proto = prim.GetStage().GetPrimAtPath(target)
        refs = proto.GetMetadata("references") if proto else None
        prototypes.append({
            "path": str(target), "references": [str(r.primPath) for r in refs.GetAppliedItems()] if refs else [],
            "positioned": instances[i], "without_position": missing[i],
        })
    return {"lengths": {k: len(v) for k, v in fields.items()}, "prototypes": prototypes}


def geometry(prim, frames):
    points = prim.GetAttribute("points")
    time = Usd.TimeCode(frames[0])
    subsets = {child.GetName(): material(child) for child in prim.GetChildren()
               if child.IsA(UsdGeom.Subset)}
    data = {"type": prim.GetTypeName(), "material": material(prim), "subsets": subsets,
            "normals": len(prim.GetAttribute("normals").Get(time) or ()),
            "visibility": UsdGeom.Imageable(prim).ComputeVisibility(time),
            "strands": len(prim.GetAttribute("curveVertexCounts").Get(time) or ())}
    if points:
        data["point_samples"] = points.GetTimeSamples()
        data["frames"] = {}
        for frame in frames:
            positions = np.asarray(points.Get(Usd.TimeCode(frame)), dtype=np.float32)
            if positions.size and positions.ndim == 2:
                data["frames"][frame] = {
                    "points": len(positions), "positions_sha256": hashlib.sha256(positions.tobytes()).hexdigest(),
                    "local_extent": np.ptp(positions, axis=0).tolist(),
                }
    return data


def inspect(folder, job):
    path = folder / "scene.usdc"
    stage = Usd.Stage.Open(str(path))
    time = Usd.TimeCode(job["frames"][0])
    types, subjects, cameras, lights, materials, instancers = Counter(), {}, {}, {}, {}, {}
    masks = {name: [] for name in job.get("masks", {})}
    # USD lens and aperture are measured in tenths of a scene unit.
    scale = 100 * UsdGeom.GetStageMetersPerUnit(stage)
    for prim in stage.Traverse(Usd.TraverseInstanceProxies()):
        kind, key = prim.GetTypeName(), str(prim.GetPath())
        types[kind] += 1
        if prim.IsA(UsdGeom.Camera):
            camera = UsdGeom.Camera(prim)
            cameras[key] = {"name": origin(prim), "lens_mm": scale * camera.GetFocalLengthAttr().Get(time),
                            "sensor_mm": scale * camera.GetHorizontalApertureAttr().Get(time),
                            "position": list(UsdGeom.Xformable(prim).ComputeLocalToWorldTransform(time).ExtractTranslation())}
        elif prim.HasAPI(UsdLux.LightAPI):
            lights[key] = {"type": kind, "name": origin(prim),
                           "intensity": prim.GetAttribute("inputs:intensity").Get(time),
                           "visibility": UsdGeom.Imageable(prim).ComputeVisibility(time),
                           "authored": [a.GetName() for a in prim.GetAuthoredAttributes()]}
        elif kind == "Material" and not prim.IsInstanceProxy():
            materials[key] = network(prim, time)
        elif kind == "PointInstancer":
            instancers[key] = point_instances(prim, time)
        elif prim.IsA(UsdGeom.Gprim):
            who = origin(prim)
            for name, objects in job.get("masks", {}).items():
                if who in objects:
                    masks[name].append(key)
            if who in job["watch"]:
                subjects.setdefault(who, {})[key] = geometry(prim, job["frames"])
    _, assets, unresolved = UsdUtils.ComputeAllDependencies(Sdf.AssetPath(str(path)))
    camera = next((p for p, value in cameras.items() if value["name"] == job["camera"]), None)
    result = {
        "version": Usd.GetVersion(), "usdc_bytes": path.stat().st_size,
        "texture_bytes": sum(p.stat().st_size for p in (folder / "textures").rglob("*") if p.is_file()),
        "types": types, "meters_per_unit": UsdGeom.GetStageMetersPerUnit(stage),
        "up": UsdGeom.GetStageUpAxis(stage), "time_range": [stage.GetStartTimeCode(), stage.GetEndTimeCode()],
        "subjects": subjects, "masks": masks, "materials": materials, "lights": lights,
        "cameras": cameras, "camera": camera, "point_instancers": instancers,
        "resolved_assets": len(assets), "unresolved_assets": sorted(set(unresolved)),
        "outside_export": sorted(str(a) for a in assets if not Path(a).resolve().is_relative_to(folder)),
    }
    if (folder / "instanced.usdc").is_file():
        control = Usd.Stage.Open(str(folder / "instanced.usdc"))
        result["instanced_control_types"] = Counter(p.GetTypeName() for p in control.Traverse())
    (folder / "usd.json").write_text(json.dumps(result, indent=2))
    if job["camera"] and not camera:
        raise ValueError(f'active camera {job["camera"]} missing from USD')


if __name__ == "__main__":
    folder = Path(sys.argv[-1])
    inspect(folder, json.loads((folder / "job.json").read_text()))
