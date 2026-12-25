"""Steps of MaterialX networks for which Blender has a node with the same result.

Even the noise is the same: both have it from Open Shading Language.
"""


def step(nodes, kind, value):
    """What a step makes of its inputs: a number, a color or a socket. Nothing when it is not known here.

    `value` gives an input by its name.
    """
    known = STEPS.get(kind)
    return known(nodes, value) if known else None


def noise(nodes, value):
    """Patterns on top of each other, each finer and weaker than the one before."""
    node = nodes.add("TexNoise", noise_dimensions="3D", noise_type="FBM", normalize=False)
    place = value("position")
    inputs = {
        "Vector": own_place(nodes) if place is None else place, "Scale": 1.0, "Detail": value("octaves") - 1,
        "Roughness": value("diminish"), "Lacunarity": value("lacunarity"), "Distortion": 0.0,
    }  # fmt: skip
    for name, given in inputs.items():
        nodes.put(given, node.inputs[name])
    return nodes.math("MULTIPLY", node.outputs[0], value("amplitude"))


def own_place(nodes):
    """Where on the shape, in its own units."""
    return nodes.add("TexCoord").outputs["Object"]


STEPS = {
    "ND_constant_color3": lambda nodes, value: value("value"),
    "ND_convert_vector3_color3": lambda nodes, value: value("in"),
    "ND_extract_vector3": lambda nodes, value: nodes.part(value("in"), value("index")),
    "ND_position_vector3": lambda nodes, value: own_place(nodes) if value("space") in ("object", "model") else None,
    "ND_dotproduct_vector3": lambda nodes, value: nodes.vector("DOT_PRODUCT", value("in1"), value("in2")),
    "ND_multiply_vector3FA": lambda nodes, value: nodes.scaled(value("in1"), value("in2")),
    "ND_add_float": lambda nodes, value: nodes.math("ADD", value("in1"), value("in2")),
    "ND_multiply_float": lambda nodes, value: nodes.math("MULTIPLY", value("in1"), value("in2")),
    "ND_power_float": lambda nodes, value: nodes.math("POWER", value("in1"), value("in2")),
    "ND_sin_float": lambda nodes, value: nodes.math("SINE", value("in")),
    "ND_mix_color3": lambda nodes, value: nodes.mixed(value("mix"), value("bg"), value("fg")),
    "ND_fractal3d_float": noise,
}
