"""USD's written rules, and Blender's side of them, as plain arithmetic.

Nothing here needs Blender or USD, so every rule can be checked by hand; the tests
do that. Angles are degrees where USD gives degrees and radians where Blender wants
radians. Light is radiance in nits, lengths are meters unless a name says otherwise.
"""

import math

# USD's names for numbers that are linear Rec. 709 already, or that stand for no color at all.
PLAIN_NUMBERS = ("", "raw", "Raw", "data", "identity", "unknown", "lin_rec709_scene", "lin_rec709")


# ---------------------------------------------------------------------- lights


def radiance(color, intensity, exposure, tint=(1.0, 1.0, 1.0)):
    """Light leaving the surface of a light, per color."""
    return tuple(c * t * intensity * 2.0**exposure for c, t in zip(color, tint))


def light_area(kind, *size):
    """Surface that gives off light. Only the round side of a cylinder does, not its ends."""
    if kind == "RectLight":
        width, height = size
        return width * height
    if kind == "DiskLight":
        (radius,) = size
        return math.pi * radius**2
    if kind == "SphereLight":
        (radius,) = size
        return 4 * math.pi * radius**2
    if kind == "CylinderLight":
        radius, length = size
        return 2 * math.pi * radius * length
    raise ValueError(f"no surface rule for {kind}")


def normalized(light, area, meters_per_unit):
    """`inputs:normalize`: the light keeps its power when its size changes. USD measures the size in scene units."""
    return tuple(value * meters_per_unit**2 / area for value in light)


def lamp_watts(area):
    """Power that makes a flat or round Blender lamp give off one nit: a matte emitter sends out pi per nit and area."""
    return math.pi * area


def distant_light(angle):
    """How far a distant light spreads, and how much light one nit of it brings to a surface that faces it.

    `angle` is the full width in degrees. A light without width is a perfectly parallel beam, where USD takes the
    brightness itself as the light that arrives. Past 180 degrees light also comes from behind the surface; the
    second number then counts both sides, because that is what `inputs:normalize` divides by.
    """
    half = min(max(math.radians(angle) / 2, 0.0), math.pi)
    if half == 0:
        return 0.0, 1.0
    sine = math.sin(half) ** 2
    return 2 * half, math.pi * (sine if half <= math.pi / 2 else 2 - sine)


# ------------------------------------------------------------------------- sky

# Blender looks up its sky pictures by another set of axes than USD. This turns a direction in the space of a USD dome
# light into the direction Blender has to look up. Rows of a matrix for column vectors.
SKY_LOOKUP = ((0, 0, 1), (1, 0, 0), (0, 1, 0))


def usd_sky_spot(direction):
    """Where a dome light's picture holds a direction: 0 to 1 from the left, 0 to 1 from the bottom.

    OpenEXR's latitude and longitude map: the top is +Y, the middle faces +Z, the right half turns toward -X.
    """
    x, y, z = direction
    return 0.5 - math.atan2(x, z) / (2 * math.pi), 0.5 + math.atan2(y, math.hypot(x, z)) / math.pi


def blender_sky_spot(direction):
    """The same for Blender's environment picture, whose top is +Z and whose middle faces +X."""
    x, y, z = direction
    return 0.5 - math.atan2(y, x) / (2 * math.pi), 0.5 + math.atan2(z, math.hypot(x, y)) / math.pi


# ---------------------------------------------------------------------- camera


def lens(focal_length, aperture, offset, size, meters_per_unit):
    """Blender's numbers for a USD lens: focal length, sensor width (both in millimeters), and the shift of the picture.

    USD gives lens lengths in tenths of a unit of the camera's own space. When the picture is wider or taller than the
    opening, the opening grows until everything it showed still fits (`expandAperture`, the default of render settings).
    """
    millimeters = 100 * meters_per_unit
    width = max(aperture[0], aperture[1] * size[0] / size[1])
    return focal_length * millimeters, width * millimeters, (offset[0] / width, offset[1] / width)


def lens_blender_takes(focal_length, width, f_number):
    """Blender knows no lens and no opening under a millimeter. With all three larger by the same factor the camera sees
    the same, also out of focus: the hole for the light is as wide as the lens is long, divided by the f-number."""
    larger = max(1, 1 / min(focal_length, width))
    return focal_length * larger, width * larger, f_number * larger


def flat_view_width(aperture, size, meters_per_unit):
    """Width in meters that an orthographic camera shows. Its opening is in tenths of such a unit too."""
    return max(aperture[0], aperture[1] * size[0] / size[1]) * 0.1 * meters_per_unit


# ---------------------------------------------------------------------- shapes


def plane(axis, width, length):
    """The corners of a plane, counterclockwise for whoever its axis points at. Width and length run along Z and Y when
    the axis is X, along X and Z when it is Y, and along X and Y when it is Z."""
    w, h = width / 2, length / 2
    return {
        "X": ((0, -h, -w), (0, h, -w), (0, h, w), (0, -h, w)),
        "Y": ((-w, 0, -h), (-w, 0, h), (w, 0, h), (w, 0, -h)),
        "Z": ((-w, -h, 0), (w, -h, 0), (w, h, 0), (-w, h, 0)),
    }[axis]


def rounds_of_smoothing(corners):
    """How often to cut every face of a cage into four, which makes four times as many corners.

    Up to 400,000 it only gets smoother. A denser cage still needs one round, because the surface lies beside the cage.
    But four million corners take about a gigabyte of memory, and that has to be enough for one shape.
    """
    rounds = 0
    while rounds < 5 and corners * 4 ** (rounds + 1) <= (400_000 if rounds else 4_000_000):
        rounds += 1
    return rounds


# ------------------------------------------------------------------- materials


def refraction_for_shine(shine):
    """Index of refraction whose surface reflects this much light head-on. USD's specular colors are given that way."""
    root = math.sqrt(shine)
    return (1 + root) / (1 - root)


def glass_color(color):
    """The color to give Blender for glass that gives light the color `color` at each surface, as OpenPBR has it.

    Blender takes the root of its own, so that light has the color once it went in and out again.
    """
    return tuple(channel**2 for channel in color)


def brushed(amount):
    """Blender's number for how brushed a surface is, and the factor for its roughness, from OpenPBR's number.

    One way the shine is 1 - `amount` times as wide as the other way, and OpenPBR keeps the mean of the squares of both widths.
    In Blender that ratio is 1 - 0.9 times its own number, and it keeps the product. A width is the square of a roughness.
    """
    ratio = 1 - amount
    return min(amount / 0.9, 1.0), (2 * ratio / (1 + ratio**2)) ** 0.25


def glass_filling(color, depth, cloud):
    """What a meter of glass absorbs and what it scatters, per color, by OpenPBR's rule: `color` is left of white light after
    `depth` meters on a straight line, and `cloud` says how much is scattered on such a way.

    Where more is scattered than is lost altogether, all colors get as much more absorption as it takes to have none below
    zero. Black would need endless absorption, so nothing gets darker than a thousandth.
    """
    scattered = tuple(c / depth for c in cloud)
    absorbed = tuple(-math.log(max(c, 1e-3)) / depth - s for c, s in zip(color, scattered))
    missing = min(0, *absorbed)
    return tuple(a - missing for a in absorbed), scattered
