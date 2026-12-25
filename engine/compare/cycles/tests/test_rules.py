"""The written rules against numbers worked out by hand. Runs with any Python 3:

    python3 -m unittest discover engine/compare/cycles/tests
"""

import math
from pathlib import Path
import sys
import unittest

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parents[3]))

from compare.cycles import rules  # noqa: E402


class Close(unittest.TestCase):
    def close(self, found, expected, places=9):
        found, expected = (value if isinstance(value, (tuple, list)) else (value,) for value in (found, expected))
        self.assertEqual(len(found), len(expected))
        for f, e in zip(found, expected):
            self.assertAlmostEqual(f, e, places)


class Light(Close):
    def test_one_step_of_exposure_doubles_the_light(self):
        self.close(rules.radiance((1, 0.5, 0.25), 3, 0), (3, 1.5, 0.75))
        self.close(rules.radiance((1, 0.5, 0.25), 3, 1), (6, 3, 1.5))
        self.close(rules.radiance((1, 1, 1), 8, -3, (1, 0.5, 0.1)), (1, 0.5, 0.1))

    def test_the_surface_of_each_light(self):
        self.close(rules.light_area("RectLight", 2, 3), 6)
        self.close(rules.light_area("DiskLight", 2), 12.566370614)
        self.close(rules.light_area("SphereLight", 0.5), 3.141592654)
        self.close(rules.light_area("CylinderLight", 0.5, 2), 6.283185307)  # without its ends

    def test_a_normalized_light_keeps_its_power_when_it_grows(self):
        small, large = rules.light_area("RectLight", 1, 1), rules.light_area("RectLight", 4, 2)
        self.close(rules.normalized((8, 8, 8), large, 1), (1, 1, 1))
        power = [rules.normalized((5, 5, 5), area, 1)[0] * rules.lamp_watts(area) for area in (small, large)]
        self.close(power[0], power[1])

    def test_a_normalized_light_counts_its_size_in_scene_units(self):
        # 2 by 3 units of a centimeter each. USD divides by 6, not by 0.0006 square meters.
        self.close(rules.normalized((12, 12, 12), rules.light_area("RectLight", 0.02, 0.03), 0.01), (2, 2, 2))

    def test_the_power_of_a_lamp_of_one_nit(self):
        # A matte emitter of one nit and one square meter sends out pi. Half a meter of radius is pi square meters of ball.
        self.close(rules.lamp_watts(1), math.pi)
        self.close(rules.lamp_watts(rules.light_area("SphereLight", 0.5)), math.pi**2)


class DistantLight(Close):
    def test_a_light_without_width_brings_its_brightness_as_it_is(self):
        self.close(rules.distant_light(0), (0, 1))

    def test_the_sun(self):
        # Half of 0.53 degrees: sin(0.265 degrees) squared, times pi.
        self.close(rules.distant_light(0.53), (0.009250245, 6.7203e-05), 8)

    def test_wide_lights(self):
        self.close(rules.distant_light(90), (math.pi / 2, math.pi / 2))
        self.close(rules.distant_light(180), (math.pi, math.pi))  # half the sky brings pi, like a plain dome light

    def test_past_half_the_sky_both_sides_count(self):
        self.close(rules.distant_light(270), (1.5 * math.pi, 1.5 * math.pi))
        self.close(rules.distant_light(360), (2 * math.pi, 2 * math.pi))
        self.close(rules.distant_light(400), rules.distant_light(360))


class Sky(Close):
    def test_where_usd_looks(self):
        for direction, spot in {
            (0, 0, 1): (0.5, 0.5),  # the middle of the picture
            (1, 0, 0): (0.25, 0.5),  # +X is a quarter in from the left
            (-1, 0, 0): (0.75, 0.5),
            (0, 1, 0): (0.5, 1.0),  # the top
            (0, -1, 0): (0.5, 0.0),
        }.items():
            self.close(rules.usd_sky_spot(direction), spot)

    def test_behind_is_where_the_edges_of_the_picture_meet(self):
        self.close(rules.usd_sky_spot((1e-12, 0, -1)), (0.0, 0.5))
        self.close(rules.usd_sky_spot((-1e-12, 0, -1)), (1.0, 0.5))

    def test_blender_finds_the_same_spot_after_the_turn(self):
        for x in (-0.9, -0.2, 0.4, 1.0):
            for y in (-0.8, 0.1, 0.7):
                for z in (-1.0, -0.3, 0.5):
                    turned = tuple(sum(a * b for a, b in zip(row, (x, y, z))) for row in rules.SKY_LOOKUP)
                    self.close(rules.blender_sky_spot(turned), rules.usd_sky_spot((x, y, z)))


class Camera(Close):
    def test_a_camera_in_a_scene_measured_in_centimeters(self):
        # The usual case: tenths of a centimeter are millimeters, so a 50 mm lens stays a 50 mm lens.
        self.close(rules.lens(50, (36, 24), (0, 0), (1500, 1000), 0.01)[:2], (50, 36))

    def test_a_camera_in_a_scene_measured_in_meters(self):
        # 0.5 tenths of a meter are 50 mm.
        self.close(rules.lens(0.5, (0.36, 0.2025), (0, 0), (960, 540), 1)[:2], (50, 36))

    def test_the_opening_grows_until_everything_fits(self):
        # A square picture through a 36 by 24 opening keeps the width and gets taller; a wide one keeps the height.
        self.close(rules.lens(50, (36, 24), (0, 0), (500, 500), 0.01)[1], 36)
        self.close(rules.lens(50, (36, 24), (0, 0), (3000, 1000), 0.01)[1], 72)

    def test_a_moved_opening(self):
        # Blender counts the shift in widths of the opening, also upward.
        self.close(rules.lens(50, (36, 24), (9, 3), (1500, 1000), 0.01)[2], (0.25, 1 / 12))

    def test_a_lens_that_is_too_small_for_blender(self):
        # The hole for the light stays 50 / 2.8 mm wide, and 0.5 / 2.8 mm for the small camera.
        self.close(rules.lens_blender_takes(50, 36, 2.8), (50, 36, 2.8))
        self.close(rules.lens_blender_takes(0.5, 0.36, 2.8), (0.5 / 0.36, 1, 2.8 / 0.36))

    def test_a_flat_view(self):
        # An opening of 30 tenths of a meter shows three meters.
        self.close(rules.flat_view_width((30, 16.875), (1600, 900), 1), 3)
        self.close(rules.flat_view_width((30, 30), (200, 100), 1), 6)


class Plane(Close):
    def test_where_width_and_length_run(self):
        # The table in UsdGeomPlane, for a width of 4 and a length of 2.
        for axis, reach in {"X": (0, 1, 2), "Y": (2, 0, 1), "Z": (2, 1, 0)}.items():
            corners = rules.plane(axis, 4, 2)
            self.close(tuple(max(corner[k] for corner in corners) for k in range(3)), reach)
            self.close(tuple(min(corner[k] for corner in corners) for k in range(3)), tuple(-r for r in reach))

    def test_the_front_faces_along_the_axis(self):
        for axis, front in {"X": (1, 0, 0), "Y": (0, 1, 0), "Z": (0, 0, 1)}.items():
            first, second, third, _ = rules.plane(axis, 1, 1)
            a, b = ([q - p for p, q in zip(first, other)] for other in (second, third))
            normal = tuple(a[k - 2] * b[k - 1] - a[k - 1] * b[k - 2] for k in range(3))
            self.close(normal, front)


class Smoothing(unittest.TestCase):
    def test_small_cages_get_smooth_and_large_ones_at_least_one_round(self):
        # A box, the king and a bishop of the chess set, and what a gigabyte can hold.
        rounds = {24: 5, 391: 4, 81_056: 1, 150_112: 1, 1_000_000: 1, 1_000_001: 0}
        self.assertEqual({corners: rules.rounds_of_smoothing(corners) for corners in rounds}, rounds)


class Shine(Close):
    def test_window_glass_reflects_four_percent(self):
        self.close(rules.refraction_for_shine(0.04), 1.5)
        self.close(rules.refraction_for_shine(0.0), 1.0)


class Glass(Close):
    def test_a_color_counts_at_each_surface(self):
        # Blender takes the root. In and out again makes a half a quarter.
        given = rules.glass_color((0.5, 1, 0))
        self.close(tuple(math.sqrt(channel) for channel in given), (0.5, 1, 0))

    def test_a_brushed_surface_shines_as_wide_both_ways_as_openpbr_has_it(self):
        self.close(rules.brushed(0), (0, 1))
        # Half as wide one way, and a mean of the squares of one: the roots of 1.6 and 0.4.
        amount, wider = rules.brushed(0.5)
        stretched = math.sqrt(1 - 0.9 * amount)  # by Blender's rule
        self.close((wider**2 / stretched, wider**2 * stretched), (1.264911064, 0.632455532))

    def test_what_is_in_glass(self):
        absorbed, scattered = rules.glass_filling((0.5, 0.8, 1), 2, (0.2, 0, 0))
        self.close(scattered, (0.1, 0, 0))
        self.close(absorbed, (0.246573590, 0.111571776, 0))  # half of 0.693147181 without 0.1, and half of 0.223143551
        # More is scattered than lost altogether. So all colors lose more, and none gets light out of nothing.
        absorbed, scattered = rules.glass_filling((1, 1, 0.5), 1, (0.3, 0, 0))
        self.close(scattered, (0.3, 0, 0))
        self.close(absorbed, (0, 0.3, 0.993147181))


if __name__ == "__main__":
    unittest.main()
