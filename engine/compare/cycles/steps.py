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


def power(nodes, value):
    base, exponent = value("in1"), value("in2")
    return nodes.join(*(nodes.math("POWER", nodes.part(base, i), nodes.part(exponent, i)) for i in range(3)))


def rotate(nodes, value):
    moved = nodes.add("VectorRotate", rotation_type="AXIS_ANGLE")
    nodes.put(value("in"), moved.inputs["Vector"])
    nodes.put(value("axis"), moved.inputs["Axis"])
    nodes.put(nodes.math("RADIANS", value("amount")), moved.inputs["Angle"])
    return moved.outputs[0]


def hsv(nodes, value):
    amount = value("amount")
    change = nodes.add("HueSaturation")
    nodes.put(value("in"), change.inputs["Color"])
    nodes.put(nodes.math("ADD", .5, nodes.part(amount, 0)), change.inputs["Hue"])
    nodes.put(nodes.part(amount, 1), change.inputs["Saturation"])
    nodes.put(nodes.part(amount, 2), change.inputs["Value"])
    return change.outputs[0]


def mix_float(nodes, value):
    a, b, t = value("bg"), value("fg"), value("mix")
    return nodes.math("ADD", a, nodes.math("MULTIPLY", t, nodes.math("SUBTRACT", b, a)))


STEPS = {
    "ND_mix_float": mix_float,
    "ND_constant_vector3": lambda nodes, value: value("value"),
    "ND_convert_vector2_vector3": lambda nodes, value: value("in"),
    "ND_convert_float_color3": lambda nodes, value: nodes.join(*([value("in")] * 3)),
    "ND_extract_color3": lambda nodes, value: nodes.part(value("in"), value("index")),
    "ND_add_vector3": lambda nodes, value: nodes.vector("ADD", value("in1"), value("in2")),
    "ND_multiply_vector3": lambda nodes, value: nodes.vector("MULTIPLY", value("in1"), value("in2")),
    "ND_multiply_color3": lambda nodes, value: nodes.vector("MULTIPLY", value("in1"), value("in2")),
    "ND_subtract_float": lambda nodes, value: nodes.math("SUBTRACT", value("in1"), value("in2")),
    "ND_combine3_vector3": lambda nodes, value: nodes.join(value("in1"), value("in2"), value("in3")),
    "ND_clamp_float": lambda n, v: n.math("MINIMUM", n.math("MAXIMUM", v("in"), v("low")), v("high")),
    "ND_clamp_color3FA": lambda n, v: n.vector("MINIMUM", n.vector("MAXIMUM", v("in"), v("low")), v("high")),
    "ND_max_color3": lambda n, v: n.vector("MAXIMUM", v("in1"), v("in2")),
    "ND_power_color3": power,
    "ND_rotate3d_vector3": rotate,
    "ND_hsvadjust_color3": hsv,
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
