"""USD materials as Cycles nodes: UsdPreviewSurface, OpenPBR, Autodesk Standard Surface and simple MaterialX surfaces.

Defaults come from the shader definitions that ship with USD and MaterialX. A setting
that the scene changes and nothing here reads is noted by its name.
"""

import math
import os
import tempfile
from typing import NamedTuple

import bpy
import OpenImageIO
from pxr import Ar, Gf, Sdf, Sdr, UsdShade

from . import rules, steps
from .nodes import Nodes, is_socket

# Two families of layered materials that mean the same things by different names.
OPENPBR = {
    "weight": "base_weight", "color": "base_color", "matte roughness": "base_diffuse_roughness",
    "metal": "base_metalness", "shine": "specular_weight", "shine color": "specular_color",
    "roughness": "specular_roughness", "refraction": "specular_ior",
    "glass": "transmission_weight", "glass color": "transmission_color", "glass depth": "transmission_depth",
    "cloud": "transmission_scatter", "cloud lean": "transmission_scatter_anisotropy", "thin": "geometry_thin_walled",
    "rainbow": "transmission_dispersion_abbe_number", "rainbow share": "transmission_dispersion_scale",
    "inside": "subsurface_weight", "inside color": "subsurface_color", "inside lean": "subsurface_scatter_anisotropy",
    "reach": "subsurface_radius", "reach ratio": "subsurface_radius_scale",
    "fuzz": "fuzz_weight", "fuzz color": "fuzz_color", "fuzz roughness": "fuzz_roughness", "film share": "thin_film_weight",
    "brushed": "specular_roughness_anisotropy", "film": "thin_film_thickness", "film refraction": "thin_film_ior",
    "coat": "coat_weight", "coat color": "coat_color", "coat roughness": "coat_roughness", "coat refraction": "coat_ior",
    "glow": "emission_luminance", "glow color": "emission_color",
    "solid": "geometry_opacity", "normal": "geometry_normal",
}  # fmt: skip
STANDARD = {
    "weight": "base", "color": "base_color", "matte roughness": "diffuse_roughness",
    "metal": "metalness", "shine": "specular", "shine color": "specular_color",
    "roughness": "specular_roughness", "refraction": "specular_IOR",
    "glass": "transmission", "glass color": "transmission_color", "glass depth": "transmission_depth",
    "cloud": "transmission_scatter", "cloud lean": "transmission_scatter_anisotropy", "thin": "thin_walled",
    "rainbow": "transmission_dispersion",
    "inside": "subsurface", "inside color": "subsurface_color", "inside lean": "subsurface_anisotropy",
    "reach": "subsurface_scale", "reach ratio": "subsurface_radius",
    "fuzz": "sheen", "fuzz color": "sheen_color", "fuzz roughness": "sheen_roughness",
    "brushed": "specular_anisotropy", "film": "thin_film_thickness", "film refraction": "thin_film_IOR",
    "coat": "coat", "coat color": "coat_color", "coat roughness": "coat_roughness", "coat refraction": "coat_IOR",
    "glow": "emission", "glow color": "emission_color",
    "solid": "opacity", "normal": "normal",
}  # fmt: skip

EDGES = {  # what a picture shows beyond its edge: USD's and MaterialX's words, and Blender's
    "repeat": "REPEAT", "periodic": "REPEAT", "clamp": "EXTEND", "mirror": "MIRROR",
    "black": "CLIP", "constant": "CLIP", "useMetadata": "CLIP",
}  # fmt: skip
SCREEN_COLORS = ("sRGB", "srgb_texture", "srgb_rec709_scene")


class Surface(NamedTuple):
    material: bpy.types.Material
    solid: object  # 1 where the surface hides what is behind it, 0 where it does not; a number or a socket
    kind: str  # matte, shiny or glass
    fallbacks: dict = {}  # what to use where a shape brings no value of this name


class Materials:
    def __init__(self, scene):
        self.scene, self.made = scene, {}
        self.of_lights = []

    def get(self, bound):
        """The Cycles material for a USD material, or for none: a matte surface in the shape's display color."""
        prim = bound.GetPrim() if bound else None
        if prim and prim.IsInstanceProxy():
            prim = prim.GetPrimInPrototype()
        key = prim.GetPath() if prim else None
        if key not in self.made:
            material = bpy.data.materials.new(prim.GetName() if prim else "display color")
            material.node_tree.nodes.clear()
            self.made[key] = Network(self.scene, material).build(prim)
        return self.made[key]

    def hole(self):
        if "hole" not in self.made:
            material = bpy.data.materials.new("hole")
            material.node_tree.nodes.clear()
            nodes = Nodes(material.node_tree)
            nodes.finish(nodes.add("BsdfTransparent").outputs[0])
            self.made["hole"] = Surface(material, 0.0, "matte")
        return self.made["hole"]

    def all(self):
        return [*self.made.values(), *self.of_lights]


class Network(Nodes):
    """Reads one USD material and builds its nodes."""

    def __init__(self, scene, material):
        super().__init__(material.node_tree)
        self.scene, self.material = scene, material
        self.fallbacks = {}
        self.read = {}  # shader -> names of the settings that were looked at
        self.places = "st"  # the picture places used last; a bump map needs those of its own picture

    def build(self, prim):
        if prim is None:
            return self.plain()
        material = UsdShade.Material(prim)
        source = material.ComputeSurfaceSource("mtlx")[0]  # the MaterialX version wins over the preview
        kind = source.GetIdAttr().Get() if source else None
        surfaces = {
            "UsdPreviewSurface": self.preview,
            "ND_UsdPreviewSurface_surfaceshader": self.preview,
            "ND_open_pbr_surface_surfaceshader": lambda shader: self.layered(shader, OPENPBR),
            "ND_standard_surface_surfaceshader": lambda shader: self.layered(shader, STANDARD),
            "ND_surface_unlit": self.unlit,
            "ND_surface": self.constructor,
        }
        result = surfaces[kind](source) if kind in surfaces else None
        if result is None and kind == "ND_surface":
            preview = material.ComputeSurfaceSource()[0]
            if preview and preview.GetIdAttr().Get() == "UsdPreviewSurface":
                self.scene.note("An unsupported MaterialX surface uses its USD preview.", prim)
                source, result = preview, self.preview(preview)
        if result is None:
            self.scene.note("Some materials cannot be read; their shapes have their plain display color.", prim)
            return self.plain()
        solid, look = result
        self.report_unread()
        for what, other in (("Bumps that move the surface itself", material.ComputeDisplacementSource("mtlx")[0]),
                            ("Fog and other fillings of a shape", material.ComputeVolumeSource("mtlx")[0])):  # fmt: skip
            if other and other.GetPath() != source.GetPath():
                self.scene.note(f"{what} are left out.", prim)
        return Surface(self.material, solid, look, self.fallbacks)

    # ------------------------------------------------------------- surfaces

    def plain(self):
        """The color that a shape has without a material, or white."""
        self.fallbacks["displayColor"] = (1, 1, 1)
        self.finish(self.matte(self.add("Attribute", attribute_name="displayColor").outputs["Color"]))
        return Surface(self.material, 1.0, "matte", self.fallbacks)

    def matte(self, color):
        node = self.add("BsdfDiffuse")
        self.put(color, node.inputs["Color"])
        node.inputs["Roughness"].default_value = 0
        return node.outputs[0]

    def principled(self, **inputs):
        node = self.add("BsdfPrincipled")
        for name, value in inputs.items():
            if value is not None:
                self.put(value, node.inputs[name.replace("_", " ")])
        return node.outputs[0]

    def preview(self, shader):
        """UsdPreviewSurface, the material every USD program knows."""
        value = lambda name: self.value(shader, name)
        value("occlusion")  # made for renderers that do not follow light; the definition tells path tracers to ignore it
        refraction, shine, tint = value("ior"), 0.5, (1, 1, 1)
        if value("useSpecularWorkflow") == 1:
            metal, color = 0.0, value("specularColor")
            value("metallic")  # has no meaning here
            if is_socket(color):
                self.scene.note("A picture that drives the color of the shine is left out.", shader.GetPrim())
            elif max(color) == 0:
                shine = 0.0  # a black shine means a matte surface
            else:
                refraction = rules.refraction_for_shine(max(color))
                tint = tuple(channel / max(color) for channel in color)
        else:
            metal = value("metallic")
            if is_socket(metal) or metal > 0:
                tint = self.mixed(metal, (1, 1, 1), self.edge_of_metal(value("diffuseColor")))
        normal = self.bump(value("normal"))
        solid, cut = value("opacity"), value("opacityThreshold")
        if cut > 0:
            solid = self.math("SUBTRACT", 1.0, self.math("LESS_THAN", solid, cut)) if is_socket(solid) else float(solid >= cut)
        look = "matte" if metal == 0 and value("clearcoat") == 0 and (shine == 0 or refraction == 1) else "shiny"
        if value("opacityMode") in ("transparent", 0) and look == "shiny" and cut == 0 and (is_socket(solid) or solid < 1):
            self.scene.note("See-through parts of a shiny surface lose their shine.", shader.GetPrim())
        self.finish(
            self.principled(
                Base_Color=value("diffuseColor"), Metallic=metal, Roughness=value("roughness"), IOR=refraction,
                Specular_IOR_Level=shine, Specular_Tint=tint, Coat_Weight=value("clearcoat"),
                Coat_Roughness=value("clearcoatRoughness"), Coat_IOR=value("ior"), Alpha=solid,
                Emission_Color=value("emissiveColor"), Emission_Strength=1.0, Normal=normal, Coat_Normal=normal,
            )  # fmt: skip
        )
        return solid, look

    def edge_of_metal(self, color):
        """The tint of a metal whose edge is as dark as its middle, as USD has it. Blender's metal gets white at the very edge,
        and a tint only says how much of that is left at 82 degrees. This one makes the metal as bright as a whole as it has to
        be: averaged over all directions, the white edge adds a 21st of what the middle lacks, and as much is taken away again."""
        left, usual = (self.vector("MULTIPLY_ADD", color, by, plus) for by, plus in ((0.8773, 0.1227), (0.5373, 0.4627)))
        return self.vector("DIVIDE", left, usual)

    def bump(self, direction):
        """A normal in the surface's own space, from -1 to 1. Blender wants it as a color from 0 to 1."""
        if not is_socket(direction):
            return None
        node = self.add("NormalMap", uv_map=self.places)
        self.put(self.vector("MULTIPLY_ADD", direction, 0.5, 0.5), node.inputs["Color"])
        return node.outputs["Normal"]

    def layered(self, shader, names):
        """OpenPBR and Standard Surface."""
        value = lambda name: self.value(shader, names[name])
        color, weight = value("color"), value("weight")
        if weight != 1:
            color = self.scaled(color, weight)
        inside, glass = value("inside"), value("glass")
        if is_socket(inside) or inside > 0:  # Cycles has one color for the matte part and for the light scattered inside
            color = self.mixed(inside, color, value("inside color"))
        thin = bool(value("thin"))
        depth, tint = 0 if thin else value("glass depth"), value("glass color")
        clear = is_socket(glass) or glass > 0
        if clear and thin:  # colored once by the whole pane
            color = tint
        elif clear:  # colored by the way through it, or, without a depth, by each of its surfaces
            color = (1, 1, 1) if depth > 0 else self.vector("MULTIPLY", tint, tint) if is_socket(tint) else rules.glass_color(tint)
        coat = value("coat")
        refraction = value("refraction")
        if names is OPENPBR and (is_socket(coat) or coat > 0):
            refraction = self.refraction_below(coat, value("coat refraction"), refraction)
            if self.value(shader, "coat_darkening") != 0:
                self.scene.note("The darkening under a clear coat is left out.", shader.GetPrim())
        solid = value("solid")
        if isinstance(solid, Gf.Vec3f):  # Standard Surface can be see-through per color, Blender cannot
            solid = sum(solid) / 3
        shine = value("shine")
        roughness, brushed, along = self.brushed(shader, names)
        film = self.film(shader, names)
        rainbow, number = self.rainbow(shader, names) if clear and not thin else (0.0, None)
        self.finish(
            self.principled(
                Base_Color=color, Diffuse_Roughness=value("matte roughness"), Metallic=value("metal"),
                Roughness=roughness, IOR=refraction, Alpha=solid, Anisotropic=brushed, Tangent=along,
                Specular_IOR_Level=self.math("MULTIPLY", shine, 0.5) if is_socket(shine) else shine / 2,
                Specular_Tint=value("shine color"), Transmission_Weight=glass,
                Subsurface_Weight=inside, Subsurface_Radius=value("reach ratio"),
                Subsurface_Scale=self.math("MULTIPLY", value("reach"), self.scene.meters),
                Subsurface_Anisotropy=value("inside lean"), Thin_Wall=thin,
                Sheen_Weight=value("fuzz"), Sheen_Tint=value("fuzz color"), Sheen_Roughness=value("fuzz roughness"),
                Thin_Film_Thickness=film, Thin_Film_IOR=value("film refraction") if film else None,
                Transmission_Dispersion_Scale=rainbow, Transmission_Dispersion_Abbe_Number=number,
                Coat_Weight=coat, Coat_Roughness=value("coat roughness"), Coat_IOR=value("coat refraction"),
                Coat_Tint=value("coat color"), Emission_Color=value("glow color"), Emission_Strength=value("glow"),
                Normal=value("normal"),
            ),  # fmt: skip
            self.filling(tint, depth, value("cloud"), value("cloud lean")) if clear and depth > 0 else None,
        )
        self.read[shader.GetPath()][1].update(names.values())  # whatever has no effect here was not forgotten
        plain = value("metal") == 0 and coat == 0 and value("fuzz") == 0 and (shine == 0 or value("refraction") == 1)
        return solid, "glass" if clear else "matte" if plain else "shiny"

    def brushed(self, shader, names):
        """The roughness, how much of it lies across the brush strokes, and which way they do not run."""
        roughness, brushed = (self.value(shader, names[name]) for name in ("roughness", "brushed"))
        if brushed == 0:
            return roughness, None, None
        if is_socket(brushed):
            self.scene.note("A picture that says how brushed a surface is, is left out.", shader.GetPrim())
            return roughness, None, None
        amount, wider = rules.brushed(brushed)
        if names is OPENPBR:
            roughness = self.math("MULTIPLY", roughness, wider)
        return roughness, amount, self.add("Tangent", direction_type="UV_MAP", uv_map="st").outputs[0]

    def film(self, shader, names):
        """The thickness of a thin film in nanometers."""
        thickness = self.value(shader, names["film"])
        if names is not OPENPBR:
            return thickness
        there = self.value(shader, names["film share"])
        if there not in (0, 1):
            self.scene.note("A thin film that covers a part of a surface is there as a whole.", shader.GetPrim())
        return self.math("MULTIPLY", thickness, 1000.0) if there != 0 else 0

    def rainbow(self, shader, names):
        """How much glass splits light into its colors, and its Abbe number. Zero stands for glass that does not."""
        number = self.value(shader, names["rainbow"])
        share = self.value(shader, names["rainbow share"]) if names is OPENPBR else 1.0
        return share if number > 0 else 0.0, number

    def refraction_below(self, coat, coat_refraction, refraction):
        """The index of refraction to give Blender for what lies below a coat. Blender counts it from the air, OpenPBR from
        the coat, or from something in between where that covers only a part."""
        above = self.math("ADD", 1.0, self.math("MULTIPLY", coat, self.math("SUBTRACT", coat_refraction, 1.0)))
        ratio = self.math("DIVIDE", refraction, above)
        return self.math("MAXIMUM", ratio, self.math("DIVIDE", 1.0, ratio))  # both reflect the same

    def filling(self, tint, depth, cloud, lean):
        """Colored and cloudy glass. After a way of `depth`, in scene units, what is left of white light has the color `tint`,
        and `cloud` says how often light turned on that way."""
        absorbed, scattered = rules.glass_filling(tint, depth * self.scene.meters, cloud)
        node = self.add("VolumeCoefficients", phase="HENYEY_GREENSTEIN")
        self.put(absorbed, node.inputs["Absorption Coefficients"])
        self.put(scattered, node.inputs["Scatter Coefficients"])
        node.inputs["Anisotropy"].default_value = lean
        return node.outputs[0]

    def constructor(self, shader):
        """The simple cases of MaterialX surface. Never keep just one part of a visible mixture."""
        opacity = shader.GetInput("opacity")
        if opacity and not opacity.HasConnectedSource() and opacity.Get(self.scene.time) == 0:
            self.finish(self.add("BsdfTransparent").outputs[0])
            return 0.0, "matte"

        lobes = {}
        for name, kind in (("bsdf", "ND_oren_nayar_diffuse_bsdf"), ("edf", "ND_uniform_edf")):
            port = shader.GetInput(name)
            # Blender also declares empty inputs of the shader.
            if not port or not (port.GetAttr().HasAuthoredConnections() or port.GetAttr().HasValue()):
                continue
            sources = port.GetValueProducingAttributes()
            if len(sources) != 1 or not UsdShade.Output.IsOutput(sources[0]) or sources[0].GetBaseName() != "out":
                return None
            node = UsdShade.Shader(sources[0].GetPrim())
            if not node or node.GetIdAttr().Get() != kind:
                return None
            lobes[name] = node
        if not lobes:
            return None
        diffuse, lamp = lobes.get("bsdf"), lobes.get("edf")
        if diffuse:
            roughness = diffuse.GetInput("roughness")
            if roughness and (roughness.HasConnectedSource() or roughness.Get(self.scene.time) not in (None, 0)):
                return None
            color = self.scaled(self.value(diffuse, "color"), self.value(diffuse, "weight"))
            light = self.matte(color)
            normal = self.value(diffuse, "normal")
            if normal is not None:
                self.put(normal, light.node.inputs["Normal"])
            self.read[diffuse.GetPath()][1].add("roughness")
        if lamp:
            glow = self.add("Emission")
            self.put(self.value(lamp, "color"), glow.inputs["Color"])
            if diffuse:
                both = self.add("AddShader")
                self.put(light, both.inputs[0])
                self.put(glow.outputs[0], both.inputs[1])
                light = both.outputs[0]
            else:
                light = glow.outputs[0]
        solid = self.value(shader, "opacity")
        self.read[shader.GetPath()][1].update(("bsdf", "edf", "thin_walled"))
        self.finish(self.blend(solid, self.add("BsdfTransparent").outputs[0], light))
        return solid, "matte"

    def unlit(self, shader):
        """Seen as it is by the camera, in mirrors and through glass. It gives no light to matte things."""
        value = lambda name: self.value(shader, name)
        direct = self.math("SUBTRACT", 1.0, self.add("LightPath").outputs["Is Diffuse Ray"])
        glow = self.add("Emission")
        self.put(value("emission_color"), glow.inputs["Color"])
        self.put(self.math("MULTIPLY", value("emission"), direct), glow.inputs["Strength"])
        solid = value("opacity")
        self.finish(self.blend(solid, self.add("BsdfTransparent").outputs[0], glow.outputs[0]))
        self.material.cycles.emission_sampling = "NONE"
        return solid, "matte"

    # --------------------------------------------------------------- values

    def value(self, shader, name):
        """A setting: a plain value, or the socket of what is connected to it."""
        self.read.setdefault(shader.GetPath(), (shader, set()))[1].add(name)
        definition = Sdr.Registry().GetShaderNodeByIdentifier(shader.GetIdAttr().Get())
        default = definition.GetShaderInput(name).GetDefaultValue()
        setting = shader.GetInput(name)
        made = setting.GetValueProducingAttributes() if setting else ()  # may sit further up, on the material itself
        if not made:
            return default
        if UsdShade.Output.IsOutput(made[0]):
            found = self.node(UsdShade.Shader(made[0].GetPrim()), made[0].GetBaseName())
            return default if found is None else found
        found = made[0].Get(self.scene.time)
        if isinstance(found, (Gf.Vec3f, Gf.Vec4f)) and "color" in str(made[0].GetTypeName()):
            rgb = self.scene.linear(made[0], [tuple(found)[:3]])[0]
            found = type(found)(*rgb, *tuple(found)[3:])
        return default if found is None else found

    def report_unread(self):
        """Note the settings that the scene changes and nothing looked at."""
        for shader, looked_at in self.read.values():
            definition = Sdr.Registry().GetShaderNodeByIdentifier(shader.GetIdAttr().Get())
            for setting in shader.GetInputs():
                known = definition.GetShaderInput(setting.GetBaseName())
                if known is None or setting.GetBaseName() in looked_at:  # an unknown setting means nothing in USD either
                    continue
                made = setting.GetValueProducingAttributes()
                changed = made and made[0].Get(self.scene.time) not in (None, known.GetDefaultValue())
                if changed or (made and UsdShade.Output.IsOutput(made[0])):
                    words = setting.GetBaseName().replace("_", " ")
                    self.scene.note(f"The material setting “{words}” is left out.", shader.GetPrim())

    # ---------------------------------------------------------------- nodes

    def node(self, shader, output):
        """The socket for one output of a connected node."""
        kind = shader.GetIdAttr().Get() if shader else None
        value = lambda name: self.value(shader, name)
        if kind == "UsdUVTexture":
            picture = self.picture(shader, self.color_space(shader) or "auto", value("wrapS"), value("wrapT"), "st")
            if picture is None:
                return self.channel(tuple(value("fallback")), output)
            value("fallback")
            return self.adjusted(picture, output, value("scale"), value("bias"))
        if kind == "ND_convert_color4_color3":
            # A Blender Color socket already gives RGB. The image's Alpha socket
            # is separate and CHANNEL_PACKED leaves the color unpremultiplied.
            color = value("in")
            return color if is_socket(color) else tuple(color)[:3]
        if kind in ("ND_image_color3", "ND_image_color4", "ND_image_vector3", "ND_image_float"):
            picture = self.picture(shader, self.color_space(shader), value("uaddressmode"), value("vaddressmode"), "texcoord")
            return value("default") if picture is None else picture.outputs["Color"]
        if kind == "ND_normalmap_vector2":
            direction = value("in")
            node = self.add("NormalMap", uv_map=self.places)
            self.put(direction, node.inputs["Color"])
            return node.outputs["Normal"]
        if kind == "UsdPrimvarReader_float3":
            name = str(value("varname"))
            self.fallbacks[name] = tuple(value("fallback"))
            return self.add("Attribute", attribute_name=name).outputs["Color"]
        found = steps.step(self, kind, value)
        if found is not None:
            return found
        words = kind.removeprefix("ND_").replace("_", " ") if kind else "unknown"
        self.scene.note(f"Material steps of the kind “{words}” are left out.", shader.GetPrim())
        return None

    def channel(self, value, output):
        """One output of a picture that is not there: r, g, b, a or rgb."""
        return value[:3] if output == "rgb" else value["rgba".index(output)]

    def adjusted(self, picture, output, scale, bias):
        plain = tuple(scale) == (1, 1, 1, 1) and tuple(bias) == (0, 0, 0, 0)
        if output == "a":
            if not see_through(picture.image):
                return scale[3] + bias[3]
            alpha = picture.outputs["Alpha"]
            return alpha if plain else self.math("ADD", self.math("MULTIPLY", alpha, scale[3]), bias[3])
        color = picture.outputs["Color"]
        if not plain:
            color = self.vector("MULTIPLY_ADD", color, tuple(scale)[:3], tuple(bias)[:3])
        if output == "rgb":
            return color
        parts = self.add("SeparateColor")
        self.put(color, parts.inputs[0])
        return parts.outputs["rgb".index(output)]

    def color_space(self, shader):
        """What a node says about the numbers of its picture, or else what stands beside the name of the file."""
        said = shader.GetInput("sourceColorSpace")
        if said and said.GetValueProducingAttributes():
            return self.value(shader, "sourceColorSpace")
        file = shader.GetInput("file")
        made = file.GetValueProducingAttributes() if file else ()
        return made[0].GetColorSpace() if made else ""

    def picture(self, shader, space, across, along, places):
        """A picture on the surface, or nothing when its file is missing."""
        asset = self.value(shader, "file")
        image = load_picture(self.scene, shader.GetPrim(), asset, space)
        if image is None:
            self.read[shader.GetPath()][1].add(places)
            return None
        if across != along:
            self.scene.note("A picture that ends differently at its sides and at its top ends the same way everywhere.", shader.GetPrim())
        node = self.add("TexImage", image=image, extension=EDGES[across])
        self.place(shader, places, node)
        return node

    def place(self, shader, name, node):
        """Where on the surface the picture lies: the shape's own places, perhaps moved, turned and scaled."""
        self.read.setdefault(shader.GetPath(), (shader, set()))[1].add(name)
        setting = shader.GetInput(name)
        source = setting.GetConnectedSources()[0] if setting else ()
        giver = UsdShade.Shader(source[0].source.GetPrim()) if source else None
        kind = giver.GetIdAttr().Get() if giver else None
        if kind == "UsdTransform2d":
            value = lambda name: self.value(giver, name)
            moved = self.add("Mapping")
            self.put((*value("scale"), 1), moved.inputs["Scale"])
            self.put((0, 0, math.radians(value("rotation"))), moved.inputs["Rotation"])
            self.put((*value("translation"), 0), moved.inputs["Location"])
            self.place(giver, "in", moved)
            return self.put(moved.outputs[0], node.inputs["Vector"])
        names = {"UsdPrimvarReader_float2": "varname", "ND_geompropvalue_vector2": "geomprop"}
        places = str(self.value(giver, names[kind])) if kind in names else "st"  # the name USD uses unless told otherwise
        if kind and kind not in (*names, "ND_texcoord_vector2"):
            self.scene.note("A picture lies differently on its shape than the scene asks.", shader.GetPrim())
        self.places = places
        self.put(self.add("UVMap", uv_map=places).outputs[0], node.inputs["Vector"])


# ------------------------------------------------------------------- pictures


def load_picture(scene, prim, asset, space):
    """A picture file as a Blender image, with its numbers turned into light the way the scene asks."""
    path = (asset.resolvedPath or asset.path) if asset else ""
    if "<UDIM>" in path:  # one picture per square of the surface, numbered in the file name
        layer = prim.GetAttribute("inputs:file").GetPropertyStack()[0].layer
        path = Sdf.ComputeAssetPathRelativeToLayer(layer, asset.path)
        tiles = [n for n in range(1001, 2000) if os.path.exists(path.replace("<UDIM>", str(n)))]
    else:
        tiles = []
    first = unpacked(path.replace("<UDIM>", str(tiles[0])) if tiles else path)
    if not os.path.isfile(first):
        scene.note("A picture file is missing.", prim)
        return None
    image = bpy.data.images.load(first, check_existing=False)
    if tiles:
        image.source = "TILED"
        for tile in tiles[1:]:
            image.tiles.new(tile)
    image.alpha_mode = "CHANNEL_PACKED"  # color and see-through are read as they are, not multiplied
    if space == "auto":
        space = "sRGB" if made_for_screens(first) else "raw"
    if space not in SCREEN_COLORS + rules.PLAIN_NUMBERS:
        scene.note(f"A picture in the color space “{space}” is read as plain numbers.", prim)
    image.colorspace_settings.name = "sRGB" if space in SCREEN_COLORS else "Non-Color"
    return image


def see_through(image):
    """Whether any part of a picture is less than solid. Many files carry such a channel and do not use it."""
    if image.source == "TILED":
        return True  # not looked at; it only costs time
    pixels = OpenImageIO.ImageBuf(bpy.path.abspath(image.filepath))
    return pixels.spec().nchannels in (2, 4) and pixels.get_pixels(OpenImageIO.FLOAT)[..., -1].min() < 1


def made_for_screens(path):
    """USD's rule for a picture whose color space nobody names: what the file says, else 8-bit color pictures are sRGB."""
    spec = OpenImageIO.ImageInput.open(path).spec()
    says = "sRGB" in spec.get_string_attribute("ICCProfile:profile_description") or spec.get_int_attribute("Exif:ColorSpace") == 1
    return says or (spec.format == OpenImageIO.UINT8 and spec.nchannels >= 3)


def unpacked(path):
    """Blender cannot read a picture inside a .usdz package, so it is copied out first."""
    if "[" not in path:
        return path
    data = Ar.GetResolver().OpenAsset(Ar.ResolvedPath(path))
    if not data:
        return ""
    with tempfile.NamedTemporaryFile(dir=bpy.app.tempdir, suffix=os.path.splitext(path.rstrip("]"))[1], delete=False) as file:
        file.write(bytes(data.GetBuffer()))
    return file.name
