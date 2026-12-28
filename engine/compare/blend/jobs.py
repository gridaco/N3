"""Pinned subjects and budgets for the developer comparison, independent of Blender."""

from pathlib import Path

ENGINE = Path(__file__).resolve().parents[2]
ROOT = ENGINE.parent
OUTPUT = ROOT / ".cache/engine/blend"
SCRIPTS = Path(__file__).resolve().parent

CONTROLS = {
    "control": "Still life",
    "control-tiles": "Still life with a packed texture",
    "control-materials": "Separate outputs on the ring and unused slots on the block",
}
THREE_WAY = (*CONTROLS, "blend-classroom", "blend-fur")

# On the splash the visible fur is mesh. Keep the hidden node example as a
# separate subject, so absence at export is never assigned to the renderer.
SUBJECTS = {
    "blend-classroom": ["windows", "blackBoard", "wall.001", "drawing.001", "woodWindow"],
    "blend-flowers": ["EN-ground_plane_NEW"],
    "blend-fur": ["Fur - Highland Cattle", "highland_cattle.surface"],
    "blend-pudding": ["Pudding"],
    "blend-overgrown": ["GEO-hhog-fur_spikes-test1", "GEO-hhog-fur_spikes", "GEO-hhog-fur_body", "GEO-hhog-hat",
                        "GEO-bridge-cap_stones.002", "LGT-shadow_outline"],
    "blend-charge": ["GEO-einar_head", "GEO-einar_hat"],
    "blend-dogwalk": ["GEO-pinda-head", "GEO-pinda-torso", "GEO-snoman-head.001", "GEO-snowman-body.001"],
}
SIZES = {
    "blend-classroom": (640, 360), "blend-flowers": (640, 360), "blend-fur": (512, 512),
    "blend-pudding": (480, 480), "blend-overgrown": (2000, 1000),
    "blend-charge": (640, 320), "blend-dogwalk": (1000, 500),
}


def job_for(name, pointer):
    if name in CONTROLS:
        pointer = dict(title=CONTROLS[name], credit="N3", license="MIT", scene="Still life", camera="Camera",
                       frames=[1], member=None, generated_by="engine/compare/blend/control.py")
        watch = ["Floor", "Plinth", "Ring", "Block", "Copper", "Ball"]
    else:
        watch = SUBJECTS[name]
    # Charge measures time through the first complete, one-sample RGB readback.
    samples = 64 if name in THREE_WAY else {"blend-charge": 1, "blend-overgrown": 32}.get(name, 16)
    return dict(pointer, id=name, size=SIZES.get(name, (640, 360)), samples=samples, bounces=16, watch=watch,
                three_way=name in THREE_WAY)
