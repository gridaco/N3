"""Describe the labeled sheets. The existing comparison compositor reads linear EXRs."""

def row(title, *cells, crop=None):
    return {"title": title, "cells": cells, "crop": crop}


def layout(job):
    name = job["id"]
    width, height = job["size"]
    before = ("raw.exr", "Blender   /   Before compositing")
    original = ("original.exr", "Blender   /   Composited")
    n3 = (f'n3-{job["frames"][0]}.exr', f'N3   /   USD    ·    {job["samples"]} spp')
    exposure = "Linear Rec. 709 to sRGB   /   0 EV   /   clipped to display range"
    detail = f'{job["camera"] or "Comparison camera"}    ·    {width} × {height}    ·    {exposure}'
    if job["three_way"]:
        rows = [row("64 samples per pixel    /    16 bounces    /    No compositor or denoising",
                    ("original.exr", "A     Blender file   →   Cycles"),
                    ("reference.exr", "B     USD   →   Cycles comparison translator"),
                    (n3[0], "C     USD   →   N3"))]
    elif name == "blend-overgrown":
        stages = [("raw.exr", "Combined"), ("passes.exr", "Pass Kuwahara"), ("character.exr", "Character filter"),
                  ("outline.exr", "Eye outlines"), ("defocus.exr", "Depth defocus"), ("vignette.exr", "Glare + vignette"),
                  ("tone.exr", "Tone mapping"), (n3[0], "N3")]
        rows = [
            row("One Blender render with compositor taps    /    Same camera in N3", before, original, n3),
            row("Hedgehog    ·    224 px at (514, 389)", *stages, crop=[514, 389, 224]),
            row("Background foliage    ·    224 px at (230, 50)", *stages, crop=[230, 50, 224]),
            row("Bridge    ·    224 px at (795, 776)", *stages, crop=[795, 776, 224]),
            row("LGT-shadow_outline    /    Isolated Cycles control at 640 × 320    ·    32 spp    ·    No compositor",
                ("caster.exr", "Shadow rays on"), ("disabled.exr", "Shadow rays off"),
                ("difference.exr", "Absolute difference")),
            row("Camera visibility    /    The rim lights still illuminate the scene in both N3 pictures",
                before, n3, ("camera-only.exr", "N3   /   Rims hidden from camera")),
        ]
    elif name == "blend-dogwalk":
        rows = [row("EEVEE and the USD export", before, original, n3)]
        for who, crop in (("Pinda", [719, 207, 160]), ("Snowman", [557, 107, 200])):
            rows.append(row(f"{who}    ·    Crop at ({crop[0]}, {crop[1]})    /    Silhouette · white in both, amber in Blender, blue in N3",
                            before, original, n3, (f"{who.lower()}-overlap.exr", "Before compositing"), crop=crop))
    elif name == "blend-pudding":
        rows = [row("One camera, USD stage and renderer scene for both samples",
                    *((f"n3-{f}.exr", f"N3   /   Frame {f}") for f in job["frames"]))]
    else:
        rows = [row("Source and exported scene", ("original.exr", "Blender   /   Source"), n3)]
    frames = "  +  ".join(map(str, job["frames"]))
    source = "Generated in Blender" if job.get("generated_by") else "blender.org/download/demo-files"
    return {
        "title": f'{job["title"]}     /     Frame {frames}', "subtitle": detail, "rows": rows,
        "credit": f'{job["credit"]}    ·    {job["license"]}    ·    {source}    /    Comparison renders    ·    Blender 5.3.1',
    }
