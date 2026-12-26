"""What OpenUSD's own programs make of our plug-in. It draws with the graphics card, and takes a minute:

    python3 usdview/test_usdview.py

Needs `python3 hydra/openusd.py --usdview` once.
"""

import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parent))

import start  # noqa: E402

if __name__ == "__main__" and "PXR_PLUGINPATH_NAME" not in os.environ:
    # Again, in the Python that knows OpenUSD.
    os.execve(start.PYTHON, [str(start.PYTHON), *sys.argv], start.environment(start.build()))

from PySide6.QtGui import QImage  # noqa: E402
from pxr import Gf, Usd, UsdAppUtils, UsdGeom, UsdLux, Vt  # noqa: E402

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


class Drawn(unittest.TestCase):
    """A camera that looks along -Z at things under a sky, whose light is as bright as white."""

    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.folder = Path(temporary.name)
        self.stage = Usd.Stage.CreateInMemory()
        UsdGeom.SetStageMetersPerUnit(self.stage, 1)
        self.sky = UsdLux.DomeLight.Define(self.stage, "/Sky")
        self.camera = self.camera_above("/Camera", x=0)
        self.recorder = UsdAppUtils.FrameRecorder("N3RendererPlugin", False)
        self.recorder.SetCameraLightEnabled(False)
        self.recorder.SetDomeLightVisibility(True)
        self.recorder.SetImageWidth(64)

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

    def test_time_passes(self):
        square = self.square("/Square", RED)
        place = square.GetOrderedXformOps()[0]
        place.Set(Gf.Vec3d(-9, 0, 0), 1)
        place.Set(Gf.Vec3d(0, 0, 0), 11)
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


if __name__ == "__main__":
    unittest.main()
