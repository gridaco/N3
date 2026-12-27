"""Check what we read from USD files against a second reader.

    python3 engine/hydra/proof/compare.py [--moments NUMBER] [FILE...]

Every scene is read twice: by `examples/list.rs`, which shows what a renderer gets, and by
`list_usd.py`, which asks USD's own classes and knows nothing of Hydra. Both must name the same
objects, lights, cameras and missing things with the same numbers. An animated scene is
compared at every frame where something changes. What skeletons move, USD's own code moves for
the second reader.

These are the scenes in fixtures/usd, those in `scenes/` for the rules that they leave out, and one
with skeletons.

Fails when there is a difference that KNOWN does not explain. The lists stay in
.cache/engine/hydra-proof/. Needs the Blender that `engine/compare/get_blender.py` puts there.
"""

import argparse
from collections import Counter, defaultdict
import json
from pathlib import Path
import shutil
import subprocess
import sys


HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[2]
SCENES = (ROOT / "fixtures/usd", HERE / "scenes")
SKELETONS = HERE.parent / "src/follow/tests/skeletons.usda"
CACHE = ROOT / ".cache/engine"
BLENDER = CACHE / "blender-5.3.1/Blender.app/Contents/MacOS/Blender"
OUT = CACHE / "hydra-proof"

# Files store points, colors and places of copies in single precision, which is good for seven
# digits. Both readers add and multiply a few of these numbers, in a different order.
ROUNDING = 1e-6
# Each point that a skeleton moves is a sum of several such products.
MOVED = 1e-5
# Our solids are made of flat triangles, and the promise is a thousandth of the radius. The
# second reader measures the exact, round surface. Volume loses in all three directions.
FLATNESS = {"box": 1e-3, "area": 1e-3, "volume": 2e-3}

# Differences that are understood: which scene, which things in it, and why.
KNOWN = (
    (
        "scenes/copies.usda",
        "/World/InClass",
        "Hydra leaves out prototypes that are kept in a `class`, although USD's documentation "
        "recommends that place. We cannot show them, but say so.",
    ),
    (
        "scenes/copies.usda",
        "/World/Fence",
        "Hydra cannot copy something from elsewhere into a native instance. We say so.",
    ),
)


def build():
    """Compile the example and return where it is."""
    command = ["cargo", "build", "--release", "-p", "n3-hydra", "--example", "list", "--message-format=json"]
    lines = subprocess.run(command, cwd=ROOT / "engine", check=True, stdout=subprocess.PIPE, text=True).stdout.splitlines()
    (program,) = (m["executable"] for m in map(json.loads, lines) if m.get("executable") and m["target"]["name"] == "list")
    return program


def second_opinion(files, moments):
    shutil.rmtree(OUT, ignore_errors=True)
    for folder in ("usd", "hydra"):
        (OUT / folder).mkdir(parents=True)
    blender = [BLENDER, "-b", "--factory-startup", "--disable-autoexec", "--python-exit-code", "1", "-t", "1"]
    with (OUT / "blender.txt").open("w") as log:
        command = [*blender, "-P", HERE / "list_usd.py", "--", OUT / "usd", str(moments), *files]
        subprocess.run(command, cwd=ROOT, check=True, stdout=log)
    return sorted((OUT / "usd").glob("*.txt"))


def our_list(program, name):
    file, frame = name.removesuffix(".txt").rsplit("@", 1)
    command = [program, file.replace("~", "/"), *([] if frame == "first" else ["--frame", frame])]
    path = OUT / "hydra" / name
    with path.open("w") as out:
        subprocess.run(command, cwd=ROOT, check=True, stdout=out)
    return path


# ------------------------------------------------------------------------------ comparing


class Scene:
    """Everything that differs in one scene at one frame."""

    def __init__(self, ours, theirs):
        self.differences = []  # (path, what)
        self.counts = Counter()
        self.triangles = 0
        # A mesh whose faces have different materials is several objects, which come in the same order.
        lines, missing = defaultdict(list), Counter()
        for kind, path, rest in entries(ours):
            if kind == "missing":
                missing[path] += 1
            else:
                lines[kind, path].append(rest)

        self.materials = []  # (path, ours, theirs) where the names differ
        names, expected = defaultdict(set), defaultdict(Counter)
        for kind, key, rest in entries(theirs):
            if kind == "missing":
                name, what = rest.split("\t")
                expected[key][name] += 1
            elif kind == "material":
                names[key].add(rest)
            elif not lines[kind, key]:
                self.differ(key, f"we do not have this {kind}")
            elif kind == "object":
                self.compare_object(key, lines[kind, key].pop(0), rest)
            else:
                self.counts[kind] += 1
                self.compare_columns(key, lines[kind, key].pop(0), rest)
        for (kind, path), rest in lines.items():
            if rest:
                self.differ(path, f"only we have this {kind}")
        # Copies share a material. We name it by the first copy, the other reader by what it is a copy of.
        for path, ours, theirs in self.materials:
            if ours not in names[theirs]:
                self.differ(path, f"material: we have {ours}, not {theirs}")
        self.compare_missing(missing, expected, {name for all_names in names.values() for name in all_names})

    def differ(self, path, what):
        self.differences.append((path, what))

    def compare_object(self, path, ours, theirs):
        ours, theirs = ours.split("\t"), theirs.split("\t")
        columns = ("triangles", "low", "high", "mirrored", "area", "volume", "normals", "colors", "material")
        mine, other = dict(zip([*columns, "distinct normals"], ours)), dict(zip([*columns, "moved"], theirs))
        self.counts["object"] += 1
        self.triangles += int(mine["triangles"])
        solid = not other["triangles"].isdigit()
        if solid:
            # How many triangles a round shape gets is our business. Its normals have tests in the crate.
            other["triangles"], other["normals"] = mine["triangles"], mine["normals"]
        rounding = ROUNDING
        if other["moved"] == "moved":
            rounding = MOVED
            # The same normal of a point can come out a little different at two corners. Both count it once.
            mine["normals"] = mine["distinct normals"]
        slack = FLATNESS if solid else dict.fromkeys(FLATNESS, rounding)

        box = [abs(float(x)) for name in ("low", "high") for x in other[name].split()]
        size = float(other["area"])
        self.close(path, "low", mine, other, slack["box"] * max(box))
        self.close(path, "high", mine, other, slack["box"] * max(box))
        self.close(path, "area", mine, other, slack["area"] * size)
        self.close(path, "volume", mine, other, slack["volume"] * size**1.5)
        for name in ("normals", "colors"):
            count = 1 if other[name].startswith("all") or other[name] == "-" else int(other[name].split()[0])
            self.close(path, name, mine, other, rounding * count)
        for name in ("triangles", "mirrored"):
            if mine[name] != other[name]:
                self.differ(path, f"{name}: we have {mine[name]}, not {other[name]}")
        if mine["material"] != other["material"]:
            self.materials.append((path, mine["material"], other["material"]))

    def close(self, path, column, mine, other, slack):
        self.close_numbers(path, column, mine[column], other[column], slack)

    def compare_columns(self, path, ours, theirs):
        for column, (mine, other) in enumerate(zip(ours.split("\t"), theirs.split("\t")), 2):
            largest = max((abs(x) for x in map(to_number, other.split()) if x is not None), default=0)
            self.close_numbers(path, f"column {column}", mine, other, ROUNDING * largest)

    def close_numbers(self, path, column, mine, other, slack):
        if mine == other:
            return
        pairs = list(zip(map(to_number, mine.split()), map(to_number, other.split())))
        same_words = [w for w in mine.split() if to_number(w) is None] == [w for w in other.split() if to_number(w) is None]
        if len(mine.split()) != len(other.split()) or not same_words or any((a is None) != (b is None) for a, b in pairs):
            return self.differ(path, f"{column}: we have {mine}, not {other}")
        off = [abs(a - b) for a, b in pairs if a is not None]
        # What is not a number is not close to anything.
        if not all(by <= slack for by in off):
            self.differ(path, f"{column}: we have {mine}, not {other} (off by {max(off):.2g}, allowed {slack:.2g})")

    def compare_missing(self, ours, expected, materials):
        """What a thing is missing is said once for all its copies, by the name of one of them.

        Lights have a second key, for copies that are stretched out of their true form. Both
        can be said of the same copy.

        The other reader only knows which materials have no surface. What else we say about
        `materials` has tests in the crate.
        """
        together = Counter()
        for names in expected.values():
            together += names
        for key, names in expected.items():
            (count,) = set(names.values())
            here = [name for name in names if name in ours]
            if not here:
                self.differ(min(names), f"we do not say that {count} things about it are missing")
            for name in here:
                if ours[name] % count and ours[name] != together[name]:
                    self.differ(name, f"we say {ours[name]} times that something is missing, not {count}")
        known = materials.union(*expected.values())
        for name in ours.keys() - known:
            self.differ(name, "only we say that something is missing")


def entries(path):
    with path.open() as lines:
        for line in lines:
            if not line.startswith("#"):
                kind, name, rest = line.rstrip("\n").split("\t", 2)
                yield kind, name, rest


def to_number(word):
    try:
        return float(word)
    except ValueError:
        return None


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("files", nargs="*", help="scenes, as paths from the repository's top; all of them without this")
    parser.add_argument("--moments", type=int, default=0, help="only so many frames of each scene, evenly spread")
    options = parser.parse_args()
    scenes = [path for folder in SCENES for path in folder.rglob("*.usd*")]
    files = options.files or sorted(str(path.relative_to(ROOT)) for path in [*scenes, SKELETONS])

    program = build()
    counts, triangles, explained, unexplained = Counter(), 0, Counter(), 0
    lists = second_opinion(files, options.moments)
    for theirs in lists:
        scene = Scene(our_list(program, theirs.name), theirs)
        counts += scene.counts
        triangles += scene.triangles
        name = theirs.stem.replace("~", "/")
        for path, what in scene.differences:
            reason = next((why for scene_name, part, why in KNOWN if scene_name in name and path.startswith(part)), None)
            explained[reason] += reason is not None
            if reason is None:
                unexplained += 1
                print(f"{name}  {path}\n    {what}")

    print(f"{len(files)} files, {len(lists)} moments, {triangles} triangles, " + ", ".join(f"{n} {k}" for k, n in counts.items()))
    for reason, count in explained.items():
        if reason:
            print(f"{count} known differences: {reason}")
    print(f"{unexplained} differences without an explanation")
    return 1 if unexplained else 0


if __name__ == "__main__":
    sys.exit(main())
