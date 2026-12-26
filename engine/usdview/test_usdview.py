"""What OpenUSD's own programs make of our plug-in. It draws with the graphics card, and takes a minute:

    python3 usdview/test_usdview.py

Needs `python3 hydra/openusd.py --usdview` once.
"""

import ctypes
import functools
import math
import os
from pathlib import Path
import subprocess
import sys
import sysconfig
import tempfile
import time
import unittest

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parent))

import start  # noqa: E402

if __name__ == "__main__" and "PXR_PLUGINPATH_NAME" not in os.environ:
    # Again, in the Python that knows OpenUSD. There is no noise in these pictures, and what removes it
    # changes even colors by up to half a percent.
    settings = {"N3_REMOVE_NOISE": "0", "N3_SAMPLES": "64"}
    os.execve(start.PYTHON, [str(start.PYTHON), *sys.argv], start.environment(start.build()) | settings)

from PySide6.QtGui import QImage  # noqa: E402
from pxr import Gf, Sdf, Usd, UsdAppUtils, UsdGeom, UsdLux, UsdShade, UsdSkel, UsdUtils, Vt  # noqa: E402

# On things, and in pictures.
RED, GREEN = (1, 0, 0), (0, 1, 0)
ALL_RED, ALL_GREEN, WHITE, NOTHING = (255, 0, 0, 255), (0, 255, 0, 255), (255, 255, 255, 255), (0, 0, 0, 0)


def pixels(file):
    """The rows of a picture, each with red, green, blue and alpha from 0 to 255 for every pixel."""
    picture = QImage(str(file))
    if picture.isNull():
        raise ValueError(f"{file} is no picture")
    size = picture.size()
    return [[picture.pixelColor(x, y).getRgb() for x in range(size.width())] for y in range(size.height())]


@functools.cache
def host_library():
    """test_host.cpp, compiled and loaded."""
    folder = tempfile.TemporaryDirectory()
    unittest.addModuleCleanup(folder.cleanup)
    library = Path(folder.name) / "host.so"
    usd = start.openusd.USDVIEW.destination
    includes = ["-isystem", usd / "include", "-isystem", sysconfig.get_path("include")]
    options = ["-std=c++17", "-O1", "-w", "-shared", "-fPIC", "-L", usd / "lib", "-lusd_ms", "-ltbb"]
    if sys.platform == "darwin":
        # Python itself is not in any library.
        options += ["-undefined", "dynamic_lookup"]
    source = Path(__file__).with_name("test_host.cpp")
    command = [os.environ.get("CXX", "c++"), source, *includes, *options, f"-Wl,-rpath,{usd / 'lib'}", "-o", library]
    subprocess.run(command, check=True)
    host = ctypes.CDLL(str(library))
    pointer, text, number = ctypes.c_void_p, ctypes.c_char_p, ctypes.c_int
    floats = ctypes.POINTER(ctypes.c_float)
    host.host_open.restype, host.host_open.argtypes = pointer, [ctypes.c_long, text]
    host.host_close.argtypes = [pointer]
    host.host_wants.argtypes = [pointer, text, number, number]
    host.host_shows.argtypes = [pointer, floats, ctypes.c_bool]
    host.host_switch.argtypes = [pointer, text, ctypes.c_bool]
    host.host_number.argtypes = [pointer, text, number]
    host.host_draw.restype, host.host_draw.argtypes = ctypes.c_bool, [pointer]
    host.host_read.restype, host.host_read.argtypes = ctypes.c_bool, [pointer, text, floats, ctypes.c_size_t]
    return host


class Scene(unittest.TestCase):
    """A camera that looks along -Z at things under a sky, whose light is as bright as white."""

    def setUp(self):
        self.stage = Usd.Stage.CreateInMemory()
        UsdGeom.SetStageMetersPerUnit(self.stage, 1)
        self.sky = UsdLux.DomeLight.Define(self.stage, "/Sky")
        self.camera = self.camera_above("/Camera", x=0)

    def camera_above(self, path, x):
        """Sees four meters of the width where the things are, and two of the height."""
        camera = UsdGeom.Camera.Define(self.stage, path)
        camera.AddTranslateOp().Set(Gf.Vec3d(x, 0, 5))
        camera.CreateHorizontalApertureAttr(8)
        camera.CreateVerticalApertureAttr(4)
        camera.CreateFocalLengthAttr(10)
        return camera

    def square(self, path, color, x=0.0, y=0.0, size=6.0):
        """Faces the camera, and reflects this share of the light."""
        square = UsdGeom.Mesh.Define(self.stage, path)
        corners = [(-size / 2, -size / 2, 0), (size / 2, -size / 2, 0), (size / 2, size / 2, 0), (-size / 2, size / 2, 0)]
        square.CreatePointsAttr(corners)
        square.CreateFaceVertexCountsAttr([4])
        square.CreateFaceVertexIndicesAttr([0, 1, 2, 3])
        square.CreateSubdivisionSchemeAttr("none")
        square.CreateDisplayColorAttr(Vt.Vec3fArray([color]))
        square.AddTranslateOp().Set(Gf.Vec3d(x, y, 0))
        return square


class Drawn(Scene):
    """The pictures that OpenUSD's programs make."""

    def setUp(self):
        super().setUp()
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.folder = Path(temporary.name)
        self.recorder = UsdAppUtils.FrameRecorder("N3RendererPlugin", False)
        self.recorder.SetCameraLightEnabled(False)
        self.recorder.SetDomeLightVisibility(True)
        self.recorder.SetImageWidth(64)

    def draw(self, time=1):
        file = self.folder / "picture.png"
        self.assertTrue(self.recorder.Record(self.stage, self.camera, time, str(file)))
        return pixels(file)

    def assert_all(self, picture, color, within=1):
        off = [pixel for row in picture for pixel in row if max(abs(a - b) for a, b in zip(pixel, color)) > within]
        self.assertFalse(off, f"{len(off)} pixels are not {color}: {off[:3]}")

    def test_light_has_the_value_it_should_have(self):
        self.square("/Square", (0.5, 0.25, 0.75))
        picture = self.draw()
        self.assertEqual((len(picture[0]), len(picture)), (64, 32))
        self.assert_all(picture, (127, 64, 191, 255), within=2)
        self.camera.CreateExposureAttr(-1)
        self.assert_all(self.draw(), (64, 32, 96, 255), within=1)

    def test_changes_are_followed(self):
        square = self.square("/Square", RED, x=-3)
        self.square("/Other", GREEN, x=3)
        picture = self.draw()
        self.assertEqual((picture[16][8], picture[16][56]), (ALL_RED, ALL_GREEN))
        square.GetOrderedXformOps()[0].Set(Gf.Vec3d(0, 0, 1))
        picture = self.draw()
        self.assertEqual((picture[16][8], picture[16][40]), (ALL_RED, ALL_RED))
        self.stage.RemovePrim("/Square")
        self.recorder.SetImageWidth(32)
        picture = self.draw()
        self.assertEqual(len(picture[0]), 32)
        self.assertEqual((picture[8][4], picture[8][28]), (WHITE, ALL_GREEN))

    def test_copies_are_followed(self):
        copies = UsdGeom.PointInstancer.Define(self.stage, "/Copies")
        self.square("/Copies/Square", RED)
        copies.CreatePrototypesRel().AddTarget("/Copies/Square")
        copies.CreateProtoIndicesAttr([0, 0])
        places = copies.CreatePositionsAttr([(-9, 0, 0), (9, 0, 0)])
        self.assert_all(self.draw(), WHITE)
        places.Set([(-3, 0, 0), (3, 0, 0)])
        self.assert_all(self.draw(), ALL_RED)
        self.stage.RemovePrim("/Copies")
        self.assert_all(self.draw(), WHITE)

    def test_parts_of_a_mesh_have_their_own_materials(self):
        both = UsdGeom.Mesh.Define(self.stage, "/Both")
        both.CreatePointsAttr([(x, y, 0) for y in (-3, 3) for x in (-6, 0, 6)])
        both.CreateFaceVertexCountsAttr([4, 4])
        both.CreateFaceVertexIndicesAttr([0, 1, 4, 3, 1, 2, 5, 4])
        parts = [UsdGeom.Subset.CreateGeomSubset(both, name, "face", [face], "materialBind") for face, name in enumerate("AB")]
        for part, color in zip(parts, (RED, GREEN)):
            material = UsdShade.Material.Define(self.stage, f"/Material{part.GetPath().name}")
            shader = UsdShade.Shader.Define(self.stage, material.GetPath().AppendChild("Shader"))
            shader.CreateIdAttr("UsdPreviewSurface")
            shader.CreateInput("diffuseColor", Sdf.ValueTypeNames.Color3f).Set(color)
            material.CreateSurfaceOutput().ConnectToSource(shader.ConnectableAPI(), "surface")
            UsdShade.MaterialBindingAPI.Apply(part.GetPrim()).Bind(material)

        def colors():
            row = self.draw()[16]
            return ["red" if red > 2 * green else "green" if green > 2 * red else "none" for red, green, *_ in (row[16], row[48])]

        self.assertEqual(colors(), ["red", "green"])
        for part, face in zip(parts, (1, 0)):
            part.GetIndicesAttr().Set([face])
        self.assertEqual(colors(), ["green", "red"])
        self.stage.RemovePrim(parts[0].GetPath())
        self.assertEqual(colors(), ["green", "none"])

    def test_time_passes(self):
        square = self.square("/Square", RED)
        place = square.GetOrderedXformOps()[0]
        place.Set(Gf.Vec3d(-9, 0, 0), 1)
        place.Set(Gf.Vec3d(0, 0, 0), 11)
        self.assert_all(self.draw(1), WHITE)
        self.assert_all(self.draw(11), ALL_RED)

    def test_bones_move_a_mesh(self):
        """One bone pushes a square into the picture."""
        UsdSkel.Root.Define(self.stage, "/Body")
        bones = UsdSkel.Skeleton.Define(self.stage, "/Body/Bones")
        bones.CreateJointsAttr(["Bone"])
        bones.CreateBindTransformsAttr([Gf.Matrix4d(1)])
        bones.CreateRestTransformsAttr([Gf.Matrix4d(1)])
        motion = UsdSkel.Animation.Define(self.stage, "/Body/Bones/Push")
        motion.CreateJointsAttr(["Bone"])
        motion.CreateRotationsAttr([Gf.Quatf(1)])
        motion.CreateScalesAttr([Gf.Vec3h(1)])
        places = motion.CreateTranslationsAttr()
        places.Set([Gf.Vec3f(-9, 0, 0)], 1)
        places.Set([Gf.Vec3f(0, 0, 0)], 11)
        UsdSkel.BindingAPI.Apply(bones.GetPrim()).CreateAnimationSourceRel().SetTargets([motion.GetPath()])
        skin = UsdSkel.BindingAPI.Apply(self.square("/Body/Skin", RED).GetPrim())
        skin.CreateSkeletonRel().SetTargets([bones.GetPath()])
        skin.CreateJointIndicesPrimvar(True, 1).Set([0])
        skin.CreateJointWeightsPrimvar(True, 1).Set([1.0])
        self.assert_all(self.draw(1), WHITE)
        self.assert_all(self.draw(11), ALL_RED)

    def test_another_camera_sees_something_else(self):
        self.square("/Square", RED)
        aside = self.camera_above("/Aside", x=9)
        self.assert_all(self.draw(), ALL_RED)
        self.camera = aside
        self.assert_all(self.draw(), WHITE)

    def test_only_what_is_asked_for_is_shown(self):
        proxy = self.square("/Proxy", GREEN)
        proxy.CreatePurposeAttr("proxy")
        self.recorder.SetIncludedPurposes(["render"])
        self.assert_all(self.draw(), WHITE)
        self.recorder.SetIncludedPurposes(["proxy"])
        self.assert_all(self.draw(), ALL_GREEN)

    def test_a_hidden_sky_still_gives_light(self):
        self.square("/Square", GREEN, y=3)
        self.recorder.SetDomeLightVisibility(False)
        picture = self.draw()
        self.assertEqual((picture[4][32], picture[28][32]), (ALL_GREEN, NOTHING))


class Hosted(Scene):
    """What a program gets that has buffers of its own, and asks for one thing after the other."""

    # Of the square, for a camera that begins to see after one meter.
    DEPTH = 0.8

    def setUp(self):
        super().setUp()
        self.thing = self.square("/Square", RED, size=20)
        self.library = host_library()
        number = UsdUtils.StageCache.Get().Insert(self.stage).ToLongInt()
        self.addCleanup(UsdUtils.StageCache.Get().Erase, self.stage)
        self.host = self.library.host_open(number, b"/Camera")
        self.addCleanup(self.library.host_close, self.host)
        self.wants("color,depth", 32, 16)
        self.library.host_number(self.host, b"convergedSamplesPerPixel", 16)
        self.library.host_switch(self.host, b"n3:removeNoise", False)

    def wants(self, outputs, width, height):
        self.size = width, height
        self.library.host_wants(self.host, outputs.encode(), width, height)

    def shows(self, background=NOTHING, guides=False):
        self.library.host_shows(self.host, (ctypes.c_float * 4)(*background), guides)

    def draw(self):
        until = time.monotonic() + 60
        while not self.library.host_draw(self.host):
            self.assertLess(time.monotonic(), until, "the picture is never finished")
            time.sleep(0.001)

    def read(self, output):
        """All pixels, the lowest row first."""
        parts = {"color": 4, "depth": 1}[output]
        numbers = (ctypes.c_float * (parts * self.size[0] * self.size[1]))()
        self.assertTrue(self.library.host_read(self.host, output.encode(), numbers, len(numbers)))
        return [tuple(numbers[i : i + parts]) for i in range(0, len(numbers), parts)]

    def assert_all(self, output, right):
        for i, found in enumerate(self.read(output)):
            off = max(abs(a - b) for a, b in zip(found, right))
            self.assertLess(off, 0.001, f"{output} of pixel {i}: {found}, not {right}")

    def test_pictures_of_every_size_arrive(self):
        for size in (33, 17), (34, 17), (3, 3), (1, 1):
            with self.subTest(size=size):
                self.wants("color,depth", *size)
                self.draw()
                self.assert_all("color", (*RED, 1))
                self.assert_all("depth", (self.DEPTH,))

    def test_new_buffers_get_the_picture_again(self):
        self.draw()
        self.wants("color,depth", 33, 16)
        self.wants("color,depth", 32, 16)
        self.draw()
        self.assert_all("color", (*RED, 1))
        self.assert_all("depth", (self.DEPTH,))

    def test_some_only_want_depth(self):
        self.wants("depth", 32, 16)
        self.draw()
        self.assert_all("depth", (self.DEPTH,))
        self.wants("color", 32, 16)
        self.draw()
        self.assert_all("color", (*RED, 1))

    def test_cameras_may_see_everything_ahead(self):
        ends = self.camera.CreateClippingRangeAttr()
        for near, far in (0, 1000), (1, math.inf), (0, math.inf), (0.0001, 1e30):
            with self.subTest(near=near, far=far):
                ends.Set(Gf.Vec2f(near, far))
                self.draw()
                self.assert_all("color", (*RED, 1))

    def test_where_nothing_is_seen_is_the_background(self):
        blue = (0.25, 0.5, 0.75, 1)
        self.shows(background=blue)
        self.draw()
        self.assert_all("color", (*RED, 1))
        with self.subTest("a camera without a width"):
            width = self.camera.GetHorizontalApertureAttr()
            width.Set(0)
            self.draw()
            self.assert_all("color", blue)
            self.assert_all("depth", (1,))
            width.Set(8)
            self.draw()
            self.assert_all("color", (*RED, 1))
        with self.subTest("a picture that no graphics card can make"):
            self.wants("color,depth", 100_000, 1)
            self.draw()
            self.assert_all("color", blue)
            self.wants("color,depth", 32, 16)
            self.draw()
            self.assert_all("color", (*RED, 1))
        with self.subTest("nothing there"):
            self.library.host_switch(self.host, b"domeLightCameraVisibility", False)
            self.stage.RemovePrim("/Square")
            self.draw()
            self.assert_all("color", blue)
            self.assert_all("depth", (1,))

    def test_guides_are_shown_if_the_program_wants_them(self):
        self.thing.CreatePurposeAttr("guide")
        self.draw()
        self.assert_all("color", (1, 1, 1, 1))
        self.shows(guides=True)
        self.draw()
        self.assert_all("color", (*RED, 1))

    def test_noise_can_be_removed(self):
        # Under it, some of the sky is hidden, and few samples do not find out how much.
        self.square("/Roof", GREEN, x=3.5).GetOrderedXformOps()[0].Set(Gf.Vec3d(3.5, 0, 1))
        self.library.host_number(self.host, b"convergedSamplesPerPixel", 4)
        rough = {}
        for is_removed in False, True:
            self.library.host_switch(self.host, b"n3:removeNoise", is_removed)
            self.draw()
            reds = [color[0] for color in self.read("color")]
            rows = [reds[i : i + 14] for i in range(0, len(reds), 32)]
            steps = [abs(a - b) for row in rows for a, b in zip(row, row[1:])]
            rough[is_removed] = sum(steps) / len(steps)
        self.assertLess(rough[True], 0.5 * rough[False])


class Programs(unittest.TestCase):
    def test_usdrecord_draws_with_it(self):
        scene = start.ENGINE.parent / "fixtures/usd/n3/white-ball.usda"
        with tempfile.TemporaryDirectory() as folder:
            file = Path(folder) / "ball.png"
            options = ["--renderer", "N3", "--disableGpu", "--disableCameraLight", "--imageWidth", "64"]
            command = [sys.executable, start.PROGRAMS / "usdrecord", *options, scene, file]
            done = subprocess.run(command, check=True, capture_output=True, text=True)
            picture = pixels(file)
        self.assertNotIn("N3: ", done.stdout + done.stderr, "everything in the scene is shown")
        colors = {pixel for row in picture for pixel in row}
        self.assertEqual({len(set(color[:3])) for color in colors}, {1}, "a white ball is gray at most")
        middle, corner = picture[len(picture) // 2][len(picture[0]) // 2], picture[0][0]
        self.assertTrue(middle[0] > 0 and middle[3] == 255 and corner == NOTHING, (middle, corner))

    def test_programs_say_what_is_not_shown_right(self):
        stage = Usd.Stage.CreateInMemory()
        light = UsdLux.SphereLight.Define(stage, "/Light")
        UsdLux.ShadowAPI.Apply(light.GetPrim()).CreateShadowEnableAttr(False)
        with tempfile.TemporaryDirectory() as folder:
            scene, file = Path(folder) / "scene.usda", Path(folder) / "picture.png"
            stage.Export(str(scene))
            options = ["--renderer", "N3", "--disableGpu", "--disableCameraLight", "--imageWidth", "8"]
            command = [sys.executable, start.PROGRAMS / "usdrecord", *options, scene, file]
            done = subprocess.run(command, check=True, capture_output=True, text=True)
        said = (done.stdout + done.stderr).count("N3: /Light: It should cast no shadows, but does.")
        self.assertEqual(said, 1, done.stdout + done.stderr)


if __name__ == "__main__":
    unittest.main()
