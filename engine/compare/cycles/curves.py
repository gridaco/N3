"""Independent reference conversion from USD BasisCurves to Cycles 3D hair.

Use the polynomial basis directly, with a fixed step, so this does not share
the renderer's subdivision decisions. Keep the full animal, including tips.
"""

import bpy
import numpy as np
from pxr import UsdGeom


def evaluate(points, basis, pinned, parts):
    """Rows are equal-sized strands. The last dimension holds position and, for vertex widths, radius."""
    if basis == "linear":
        return points
    if pinned:
        start = 2 * points[:, :1] - points[:, 1:2]
        end = 2 * points[:, -1:] - points[:, -2:-1]
        points = np.concatenate((start, points, end), axis=1)
    stride = 3 if basis == "bezier" else 1
    a, b, c, d = [points[:, i:points.shape[1] - 3 + i:stride] for i in range(4)]
    n, segments, size = a.shape
    result = np.empty((n, segments * parts + 1, size), "f4")
    for step in range(parts + 1):
        t = step / parts
        s = 1 - t
        if basis == "bezier":
            sample = s**3 * a + 3 * s*s*t * b + 3 * s*t*t * c + t**3 * d
        elif basis == "catmullRom":
            sample = (1 + t*t*(2*t-3))*b + t*t*(3-2*t)*c + (t*s*s*(c-a) - t*t*s*(d-b)) / 2
        else:
            sample = (s**3*a + (4 - 6*t*t + 3*t**3)*b + (4 - 6*s*s + 3*s**3)*c + t**3*d) / 6
        if step < parts:
            result[:, step:-1:parts] = sample
        else:
            result[:, -1] = sample[:, -1]
    return result


def strands(scene, prim):
    geom = UsdGeom.BasisCurves(prim)
    attributes = UsdGeom.PrimvarsAPI(prim)
    widths = attributes.FindPrimvarWithInheritance("widths")
    if widths and widths.HasValue():
        values = widths.ComputeFlattened(scene.time)
        spread = widths.GetInterpolation()
    else:
        values = geom.GetWidthsAttr().Get(scene.time)
        spread = geom.GetWidthsInterpolation()
    if not values or geom.GetNormalsAttr().Get(scene.time) or attributes.HasPrimvar("normals"):
        raise ValueError("Only round curves with authored widths are drawn.")
    kind, wrap = scene.value(prim, "type"), scene.value(prim, "wrap")
    basis = "linear" if kind == "linear" else scene.value(prim, "basis")
    pinned = wrap == "pinned"
    if (basis not in ("linear", "bezier", "bspline", "catmullRom") or wrap not in ("nonperiodic", "pinned")
            or (pinned and basis in ("linear", "bezier"))):
        raise ValueError("Cycles translation does not cover this curve basis or wrap.")
    counts = np.asarray(geom.GetCurveVertexCountsAttr().Get(scene.time), "i8")
    points = np.asarray(geom.GetPointsAttr().Get(scene.time), "f4")
    if not len(counts) or counts.sum() != len(points) or not np.isfinite(points).all():
        raise ValueError("The curve points do not match the strand counts.")
    if basis == "bezier" and np.any((counts-1) % 3):
        raise ValueError("The Bezier curves have incomplete spans.")
    spans = ((counts-1)//3 if basis == "bezier" else counts-1 if basis == "linear" or pinned else counts-3)
    if np.any(spans <= 0):
        raise ValueError("A curve has too few points.")
    # Four pieces per span on the dense fur sample. The long Beziers get a
    # finer step. Never allocate a second set of all the polynomial coefficients.
    parts = {"linear": 1, "bezier": 32}.get(basis, 4)
    sizes = spans * parts + 1
    radii = np.asarray(values, "f4") * .5
    expected = {"uniform": len(counts), "constant": 1, "vertex": len(points), "varying": int(spans.sum()) + len(spans)}
    if len(radii) != expected.get(spread) or not np.isfinite(radii).all() or radii.min() < 0:
        raise ValueError("The widths do not match the curves.")
    positions = np.empty((sizes.sum(), 3), "f4")
    widths = np.empty(len(positions), "f4")
    first = pos = width = out = 0
    while first < len(counts):
        n = counts[first]
        stop = min(first + max(1, 100000 // n), len(counts))
        changes = np.flatnonzero(counts[first:stop] != n)
        if len(changes):
            stop = first + changes[0]
        count = stop - first
        after = pos + n * count
        end = out + sizes[first] * count
        batch = points[pos:after]
        if spread == "vertex":
            batch = np.column_stack((batch, radii[pos:after]))
        samples = evaluate(batch.reshape(count, n, -1), basis, pinned, parts)
        positions[out:end] = samples[:, :, :3].reshape(-1, 3)
        if spread == "vertex":
            widths[out:end] = np.maximum(0, samples[:, :, 3].ravel())
        elif spread == "varying":
            m = spans[first] + 1
            edges = radii[width:width + m*count].reshape(count, m)
            across = widths[out:end].reshape(count, -1)
            for j in range(parts):
                across[:, j:-1:parts] = (1-j/parts)*edges[:, :-1] + (j/parts)*edges[:, 1:]
            across[:, -1] = edges[:, -1]
            width += m*count
        else:
            widths[out:end] = radii[0] if spread == "constant" else np.repeat(radii[first:stop], sizes[first])
        first, pos, out = stop, after, end
    return sizes, positions, widths


def build(scene, prim, surface, color):
    try:
        sizes, positions, radii = strands(scene, prim)
    except ValueError as error:
        scene.note(str(error), prim)
        return None
    bpy.context.scene.cycles_curves.shape = "THICK_LINEAR"
    data = bpy.data.hair_curves.new(prim.GetName())
    data.add_curves(sizes.tolist())
    data.set_types(type="POLY")
    data.attributes["position"].data.foreach_set("vector", positions.ravel())
    data.attributes.new("radius", "FLOAT", "POINT").data.foreach_set("value", radii)
    data.materials.append(surface.material)
    for name, fallback in surface.fallbacks.items():
        own = UsdGeom.PrimvarsAPI(prim).FindPrimvarWithInheritance(name)
        values = None
        if own and own.HasValue():
            values = own.ComputeFlattened(scene.time)
            if own.GetInterpolation() not in ("constant", "uniform") or len(values) not in (1, len(sizes)):
                scene.note("Only constant and uniform curve colors reach Cycles.", prim)
                values = None
        if values is None:
            values = [color if color is not None and name == "displayColor" else fallback]
        rgba = np.ones((len(sizes), 4), "f4")
        rgba[:, :3] = values
        data.attributes.new(name, "FLOAT_COLOR", "CURVE").data.foreach_set("color", rgba.ravel())
    return data
