"""Turn Adobe's OpenPBR code into files for the renderer, in engine/render/src/openpbr/.

    python3 engine/openpbr/make.py [--check]

- openpbr.wgsl   the code itself, translated for the graphics card
- tables.bin     its lookup tables, as half floats
- cases.bin      materials, and what Adobe's code finds for them on the processor

The files are in the repository, so nobody needs this to build the renderer. It has to run
again after a change to surface.glsl or truth.cpp, or for a newer version of Adobe's code.
With --check it changes nothing and says whether the files are what it would write.

Needs macOS with Xcode's command line tools. Sources and the translator go to .cache/engine/.
"""

import argparse
import hashlib
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile


HERE = Path(__file__).resolve().parent
DESTINATION = HERE.parent / "render/src/openpbr"
CACHE = HERE.parents[1] / ".cache/engine"

COMMIT = "38f6f0dbb012a09e7778ff133bdafbb38aac127c"
ADOBE = (
    f"https://codeload.github.com/adobe/openpbr-bsdf/tar.gz/{COMMIT}",
    "8049940b4318cb4609823d952f981fabff2412f8aa2f9bb81065b61423b6d721",
    CACHE / f"src/openpbr-bsdf-{COMMIT[:12]}",
)
# Vectors for C++. Only the processor's side needs them.
GLM = (
    "https://github.com/g-truc/glm/archive/refs/tags/1.0.3.tar.gz",
    "6775e47231a446fd086d660ecc18bcd076531cfedd912fbd66e576b118607001",
    CACHE / "src/glm-1.0.3",
)
# The translator. The one inside wgpu has the same version.
NAGA_VERSION = "31.0.1"
NAGA = CACHE / f"tools/naga-{NAGA_VERSION}"

# What N3 does differently: the file, what it says, and what it says here. README.md tells why.
CHANGES = [
    (
        "impl/openpbr_bsdf.h",
        """\
        const vec3 scale_for_metal_reflection = openpbr_square(metal_average_fresnel) * darkened_metal;
""",
        """\
        const float leaving = 1.0f - openpbr_look_up_ideal_metal_average_energy_complement(specular_alpha);
        const vec3 after_all_bounces = leaving / (vec3(1.0f) - metal_average_fresnel * (1.0f - leaving));
        const vec3 scale_for_metal_reflection = openpbr_square(metal_average_fresnel) * after_all_bounces * darkened_metal;
""",
    ),
    (
        "impl/openpbr_fuzz_lobe.h",
        """\
        sampled_type = OpenPBR_BsdfLobeTypeGlossy | OpenPBR_BsdfLobeTypeReflection;
""",
        """\
        sampled_type = OpenPBR_BsdfLobeTypeDiffuse | OpenPBR_BsdfLobeTypeReflection;
""",
    ),
    (
        "impl/openpbr_thin_film_iridescence_utils.h",
        """\
        const openpbr_complex n_and_k = openpbr_compute_gulbrandsen_n_and_k(metal_F0[color_channel], metal_F82_tint[color_channel]);
""",
        """\
        const float without_tint = mix(metal_F0[color_channel], 1.0f, 0.462664f);
        const float metal_F82 = without_tint * metal_F82_tint[color_channel];
        const openpbr_complex n_and_k = openpbr_compute_gulbrandsen_n_and_k(metal_F0[color_channel], metal_F82);
""",
    ),
    (
        "impl/openpbr_bsdf.h",
        """\
        const float window_reflectance = openpbr_thin_wall_fresnel(relative_ior_for_trans_reflection, thin_wall_aware_cos_theta);
        const float window_transmittance = 1.0f - openpbr_thin_wall_fresnel(relative_ior_for_refraction, thin_wall_aware_cos_theta);

        thin_wall_specular_reflection_albedo = thin_wall_specular_transmission_albedo_scale * window_reflectance;
        thin_wall_specular_transmission_albedo = tinted_trans * window_transmittance;
""",
        """\
        const float front = openpbr_fresnel(relative_ior_for_trans_reflection, thin_wall_aware_cos_theta);
        const float back = openpbr_fresnel(relative_ior_for_refraction, thin_wall_aware_cos_theta);
        const vec3 crossed = final_transmission_tint * (1.0f - front) / (vec3(1.0f) - openpbr_square(final_transmission_tint) * front * back);
        const vec3 window_reflectance = vec3(front) + crossed * back * final_transmission_tint * (1.0f - front);
        const vec3 window_transmittance = crossed * (1.0f - back);

        const float kept_in_front = 1.0f - openpbr_look_up_ideal_metal_energy_complement(specular_alpha, thin_wall_aware_cos_theta);
        const float kept_behind = 1.0f - openpbr_look_up_ideal_metal_energy_complement(alpha_through_pane, thin_wall_aware_cos_theta);
        thin_wall_specular_reflection_albedo = thin_wall_specular_transmission_albedo_scale * window_reflectance / kept_in_front;
        thin_wall_specular_transmission_albedo = trans * window_transmittance / kept_behind;
""",
    ),
    (
        "impl/openpbr_bsdf.h",
        """\
    vec3 thin_wall_specular_reflection_albedo = vec3(0.0f);
    vec3 thin_wall_specular_transmission_albedo = vec3(0.0f);
""",
        """\
    const float pane_ior = max(relative_ior_for_refraction, 1.0f / relative_ior_for_refraction);
    const float blur_of_pane = 3.4f * (pane_ior - 1.0f) * openpbr_square(pane_ior - 0.5f) / openpbr_cube(pane_ior);
    const float alpha_through_pane = min(blur_of_pane * specular_alpha, 1.0f);
    const vec2 anisotropic_alpha_through_pane = clamp(blur_of_pane * anisotropic_specular_alpha, vec2(MinMicrofacetAlpha), vec2(1.0f));

    vec3 thin_wall_specular_reflection_albedo = vec3(0.0f);
    vec3 thin_wall_specular_transmission_albedo = vec3(0.0f);
""",
    ),
    (
        "impl/openpbr_bsdf.h",
        """\
                                microfacet_distr,  // TODO: Incorporate IOR so blur reduces as IOR approaches 1.
""",
        """\
                                OPENPBR_MAKE_STRUCT_3(OpenPBR_AnisotropicGGXSmithVNDFMicrofacetDistribution,
                                                      anisotropic_alpha_through_pane,
                                                      specular_anisotropy_basis_ff,
                                                      alpha_through_pane),
""",
    ),
    (
        "impl/openpbr_bsdf.h",
        """\
                                relative_ior_for_refraction,
                                scale_for_trans_reflection,
                                tinted_trans_including_sss);
""",
        """\
                                relative_ior_for_refraction,
                                non_thin_wall_weight * scale_for_trans_reflection,
                                thin_wall_aware_tinted_trans_including_sss);
""",
    ),
    (
        "impl/openpbr_volume_utils.h",
        """\
OPENPBR_CONSTEXPR_GLOBAL float OpenPBR_MinDistance = 1e-3f;
""",
        """\
OPENPBR_CONSTEXPR_GLOBAL float OpenPBR_MinDistance = 1e-9f;
""",
    ),
]

NOTICE = f"""\
// Adobe's OpenPBR BSDF as WGSL. Written by engine/openpbr/make.py; do not edit.
//
// From https://github.com/adobe/openpbr-bsdf, commit {COMMIT[:12]}.
// Copyright 2026 Adobe. Licensed under the Apache License, Version 2.0; the license is in
// the file LICENSE beside this one. Changed: preprocessed, translated from GLSL by naga
// {NAGA_VERSION}, without the functions that the renderer does not call, and with the changes in
// engine/openpbr/make.py.

"""


def run(*command, **options):
    return subprocess.run([str(part) for part in command], check=True, **options)


def fetch(url, expected, folder):
    """Download an archive that holds one folder, check it and unpack it."""
    if folder.exists():
        return
    folder.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=folder.parent, prefix=".unfinished-") as scratch:
        archive = Path(scratch) / "archive.tar.gz"
        run("curl", "--fail", "--silent", "--show-error", "--location", "--output", archive, url)
        found = hashlib.sha256(archive.read_bytes()).hexdigest()
        if found != expected:
            raise ValueError(f"{url} is not the recorded file: its SHA-256 is {found}")
        unpacked = Path(scratch) / "unpacked"
        unpacked.mkdir()
        run("tar", "-xzf", archive, "-C", unpacked)
        (only,) = unpacked.iterdir()
        only.rename(folder)


def install_naga():
    if not (NAGA / "bin/naga").exists():
        environment = {**os.environ, "CARGO_TARGET_DIR": str(CACHE / "build/naga")}
        command = ("cargo", "install", "--locked", "--root", NAGA, f"naga-cli@{NAGA_VERSION}")
        run(*command, cwd=HERE, env=environment)


def change(scratch):
    """Adobe's code with what N3 does differently."""
    folder = scratch / "adobe"
    shutil.copytree(ADOBE[2], folder)
    for name, theirs, ours in CHANGES:
        text = (folder / name).read_text()
        if text.count(theirs) != 1:
            raise ValueError(f"{name} does not say this once any more:\n{theirs}")
        (folder / name).write_text(text.replace(theirs, ours))
    return folder


def translate(scratch, adobe):
    """The functions of surface.glsl in WGSL."""
    # `#version` has to be the first line, and would mean something to the preprocessor.
    glsl = run(
        *("clang", "-E", "-P", "-x", "c", "-undef", "-Wno-everything", "-I", adobe, HERE / "surface.glsl"),
        capture_output=True,
        text=True,
    ).stdout
    before, after = scratch / "surface.comp", scratch / "surface.wgsl"
    before.write_text("#version 460 core\n" + glsl)
    options = ("--input-kind", "glsl", "--shader-stage", "compute", "--compact")
    run(NAGA / "bin/naga", *options, before, after, stdout=subprocess.DEVNULL)
    text = after.read_text()
    # The entry point was only there to call the rest.
    text, found = re.subn(r"fn main_1\(\) \{.*", "", text, flags=re.DOTALL)
    if found != 1:
        raise ValueError("naga writes entry points differently now")
    # Names tell more than numbers when a program chooses its parts.
    text = re.sub(r"^@id\(\d\) override", "override", text, flags=re.MULTILINE)
    return (NOTICE + text.rstrip() + "\n").encode()


def calculate(scratch, adobe):
    """The lookup tables and the cases."""
    program, tables, cases = scratch / "truth", scratch / "tables.bin", scratch / "cases.bin"
    includes = ("-isystem", GLM[2], "-isystem", adobe)
    run("clang++", "-std=c++20", "-O2", "-Wall", "-Wextra", *includes, HERE / "truth.cpp", "-o", program)
    run(program, tables, cases)
    return tables.read_bytes(), cases.read_bytes()


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("--check", action="store_true", help="only compare the files with what this would write")
    arguments = parser.parse_args()
    fetch(*ADOBE)
    fetch(*GLM)
    install_naga()
    with tempfile.TemporaryDirectory() as scratch:
        scratch = Path(scratch)
        adobe = change(scratch)
        tables, cases = calculate(scratch, adobe)
        files = {
            "openpbr.wgsl": translate(scratch, adobe),
            "tables.bin": tables,
            "cases.bin": cases,
            "LICENSE": (ADOBE[2] / "LICENSE").read_bytes(),
        }
    if not arguments.check:
        DESTINATION.mkdir(parents=True, exist_ok=True)
        for name, content in files.items():
            (DESTINATION / name).write_bytes(content)
        return 0
    different = [
        name
        for name, content in files.items()
        if not (DESTINATION / name).exists() or (DESTINATION / name).read_bytes() != content
    ]
    for name in different:
        print(f"{DESTINATION / name} is not what make.py writes", file=sys.stderr)
    return 1 if different else 0


if __name__ == "__main__":
    sys.exit(main())
