"""MaterialX surface closures as Cycles nodes, independently of the renderer."""

import math

from pxr import UsdShade

from .nodes import is_socket


class Unsupported(Exception):
    """This stack needs the material's next render context."""


def kind(shader):
    return shader.GetIdAttr().Get() if shader else None


def child(shader, name):
    if not shader:
        raise Unsupported
    port = shader.GetInput(name)
    if not port or not (port.GetAttr().HasAuthoredConnections() or port.GetAttr().HasValue()):
        return None
    sources = port.GetValueProducingAttributes()
    if len(sources) != 1 or not UsdShade.Output.IsOutput(sources[0]) or sources[0].GetBaseName() != "out":
        raise Unsupported
    return UsdShade.Shader(sources[0].GetPrim())


def literal(nodes, shader, name, default=None):
    port = shader.GetInput(name)
    if port and port.HasConnectedSource():
        raise Unsupported
    value = port.Get(nodes.scene.time) if port else None
    return default if value is None else value


def add(nodes, a, b):
    if a is None:
        return b
    both = nodes.add("AddShader")
    nodes.put(a, both.inputs[0])
    nodes.put(b, both.inputs[1])
    return both.outputs[0]


def active(nodes, shader):
    for _ in range(32):
        if kind(shader) == "ND_layer_bsdf":
            top = child(shader, "top")
            if top and (kind(top) not in ("ND_sheen_bsdf", "ND_dielectric_bsdf") or literal(nodes, top, "weight", 1) != 0):
                return shader
            shader = child(shader, "base")
        elif kind(shader) == "ND_mix_bsdf":
            mix = shader.GetInput("mix")
            if mix and mix.HasConnectedSource():
                return shader
            amount = literal(nodes, shader, "mix", 0)
            if amount not in (0, 1):
                return shader
            shader = child(shader, "fg" if amount else "bg")
        elif kind(shader) == "ND_multiply_bsdfC" and tuple(literal(nodes, shader, "in2", ())) == (1, 1, 1):
            shader = child(shader, "in1")
        else:
            return shader
    raise Unsupported


def base(nodes, shader):
    """Build one Principled node from a reflective dielectric and what lies under it."""
    shader = active(nodes, shader)
    shine = None
    if kind(shader) == "ND_layer_bsdf":
        shine, shader = child(shader, "top"), active(nodes, child(shader, "base"))
        if kind(shine) != "ND_dielectric_bsdf" or literal(nodes, shine, "scatter_mode", "R") != "R":
            raise Unsupported
    skin = kind(shader) == "ND_subsurface_bsdf"
    if not skin and (kind(shader) != "ND_oren_nayar_diffuse_bsdf" or literal(nodes, shader, "roughness", 0)):
        raise Unsupported
    color = nodes.scaled(nodes.value(shader, "color"), nodes.value(shader, "weight"))
    normal = nodes.value(shader, "normal")
    if not skin:
        nodes.read[shader.GetPath()][1].add("roughness")
    if not shine and not skin:
        result = nodes.matte(color)
        if normal is not None:
            nodes.put(normal, result.node.inputs["Normal"])
        return result
    params = dict(Base_Color=color, Normal=normal, Specular_IOR_Level=0.)
    if shine:
        port = shine.GetInput("roughness")
        pair = child(shine, "roughness") if port and port.HasConnectedSource() else None
        if pair:
            if kind(pair) != "ND_roughness_anisotropy" or literal(nodes, pair, "anisotropy", 0):
                raise Unsupported
            roughness = nodes.value(pair, "roughness")
        else:
            a, b = nodes.value(shine, "roughness")
            if a != b:
                raise Unsupported
            roughness = math.sqrt(a)
        params.update(IOR=nodes.value(shine, "ior"), Roughness=roughness, Specular_Tint=nodes.value(shine, "tint"),
                      Specular_IOR_Level=nodes.math("MULTIPLY", .5, nodes.value(shine, "weight")))
        nodes.read[shine.GetPath()][1].update(("roughness", "scatter_mode", "normal"))
    if skin:
        params.update(Subsurface_Weight=1., Subsurface_Radius=nodes.value(shader, "radius"),
                      Subsurface_Scale=nodes.scene.meters, Subsurface_Anisotropy=nodes.value(shader, "anisotropy"))
    return nodes.principled(**params)


def translucent(nodes, shader):
    if kind(shader) != "ND_translucent_bsdf":
        raise Unsupported
    node = nodes.add("BsdfTranslucent")
    color = nodes.scaled(nodes.value(shader, "color"), nodes.value(shader, "weight"))
    nodes.put(color, node.inputs["Color"])
    normal = nodes.value(shader, "normal")
    if normal is not None:
        nodes.put(normal, node.inputs["Normal"])
    return node.outputs[0]


def scattering(nodes, shader):
    shader = active(nodes, shader)
    if kind(shader) == "ND_chiang_hair_bsdf":
        return hair(nodes, shader)
    if kind(shader) == "ND_translucent_bsdf":
        return translucent(nodes, shader)
    if kind(shader) == "ND_mix_bsdf":
        under, over = child(shader, "bg"), child(shader, "fg")
        if kind(over) not in ("ND_add_bsdf", "ND_translucent_bsdf"):
            raise Unsupported
        second = scattering(nodes, over)
        amount = nodes.value(shader, "mix")
        nodes.read[shader.GetPath()][1].update(("bg", "fg"))
        return nodes.blend(amount, base(nodes, under), second)
    if kind(shader) == "ND_add_bsdf":
        first, second = child(shader, "in1"), child(shader, "in2")
        if kind(first) == "ND_translucent_bsdf":
            first, second = second, first
        return add(nodes, base(nodes, first), translucent(nodes, second))
    return base(nodes, shader)


def inverse_fit(value, fit):
    low, high = 0., 1.
    for _ in range(24):
        middle = (low + high) * .5
        if fit(middle) < value:
            low = middle
        else:
            high = middle
    return (low + high) * .5


def hair_roughness(nodes, shader):
    ports = ("roughness_R", "roughness_TT", "roughness_TRT")
    spread = None
    for name in ports:
        port = shader.GetInput(name)
        if not port or not port.HasConnectedSource():
            break
        sources = port.GetValueProducingAttributes()
        if len(sources) != 1 or sources[0].GetBaseName() != name:
            raise Unsupported
        source = UsdShade.Shader(sources[0].GetPrim())
        if kind(source) != "ND_chiang_hair_roughness" or (spread and source.GetPath() != spread.GetPath()):
            raise Unsupported
        spread = source
    else:
        if nodes.value(spread, "scale_TT") != .5 or nodes.value(spread, "scale_TRT") != 2:
            raise Unsupported
        nodes.read[shader.GetPath()][1].update(ports)
        return nodes.value(spread, "longitudinal"), nodes.value(spread, "azimuthal")
    if spread:
        raise Unsupported
    pair = nodes.value(shader, "roughness_R")
    if is_socket(pair):
        raise Unsupported
    nodes.scene.note("Cycles derives all hair lobes from the reflection roughness.", shader.GetPrim())
    width = inverse_fit(pair[0], lambda t: (.726*t + .812*t*t + 3.7*t**20)**2)
    radial = inverse_fit(pair[1], lambda t: .265*t + 1.194*t*t + 5.372*t**22)
    return width, radial


def hair(nodes, shader):
    """Cycles exposes a pair of artist controls for all lobes together."""
    strand = nodes.add("BsdfHairPrincipled", model="CHIANG", parametrization="ABSORPTION")
    for name, socket in [("absorption_coefficient", "Absorption Coefficient"), ("ior", "IOR")]:
        nodes.put(nodes.value(shader, name), strand.inputs[socket])
    tilt = nodes.value(shader, "cuticle_angle")
    nodes.put(nodes.math("MULTIPLY", nodes.math("SUBTRACT", tilt, .5), math.pi), strand.inputs["Offset"])
    width, radial = hair_roughness(nodes, shader)
    nodes.put(width, strand.inputs["Roughness"])
    nodes.put(radial, strand.inputs["Radial Roughness"])
    strand.inputs["Random Roughness"].default_value = 0.
    return strand.outputs[0]


def read(nodes, shader):
    opacity = shader.GetInput("opacity")
    if opacity and not opacity.HasConnectedSource() and opacity.Get(nodes.scene.time) == 0:
        nodes.finish(nodes.add("BsdfTransparent").outputs[0])
        return 0., "matte"
    try:
        bsdf, edf = child(shader, "bsdf"), child(shader, "edf")
        if not bsdf and not edf:
            return None
        light = scattering(nodes, bsdf) if bsdf else None
        if edf:
            factor = 1.
            if kind(edf) == "ND_multiply_edfF":
                factor = nodes.value(edf, "in2")
                nodes.read[edf.GetPath()][1].add("in1")
                edf = child(edf, "in1")
            if kind(edf) != "ND_uniform_edf":
                raise Unsupported
            glow = nodes.add("Emission")
            nodes.put(nodes.value(edf, "color"), glow.inputs["Color"])
            nodes.put(factor, glow.inputs["Strength"])
            light = add(nodes, light, glow.outputs[0])
    except Unsupported:
        return None
    solid = nodes.value(shader, "opacity")
    nodes.read[shader.GetPath()][1].update(("bsdf", "edf", "thin_walled"))
    nodes.finish(nodes.blend(solid, nodes.add("BsdfTransparent").outputs[0], light))
    return solid, "matte" if kind(bsdf) in (None, "ND_oren_nayar_diffuse_bsdf", "ND_translucent_bsdf") else "shiny"
