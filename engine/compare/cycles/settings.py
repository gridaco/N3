"""How Cycles draws: without the shortcuts that bend the light, or the way an artist finds it."""

import bpy


def fair(samples, seed, bounces, pixel_filter):
    """Nothing is clamped, blurred, skipped or cleaned up, so the picture comes closer to the truth with every sample."""
    cycles = common(samples, seed, pixel_filter)
    cycles.use_adaptive_sampling = False
    cycles.use_denoising = False
    cycles.sample_clamp_direct = cycles.sample_clamp_indirect = 0
    cycles.blur_glossy = 0
    cycles.light_sampling_threshold = 0
    cycles.max_bounces = bounces
    cycles.diffuse_bounces = cycles.glossy_bounces = cycles.transmission_bounces = bounces
    cycles.transparent_max_bounces = 64  # cut-outs in front of each other are no bounces
    cycles.volume_bounces = 0
    cycles.caustics_reflective = cycles.caustics_refractive = True


def artist(samples, seed, pixel_filter):
    """Blender's defaults: noise is removed, rare bright light is clamped, and light stops after a few bounces."""
    common(samples, seed, pixel_filter)


def common(samples, seed, pixel_filter):
    scene = bpy.context.scene
    scene.render.engine = "CYCLES"
    cycles = scene.cycles
    cycles.device, cycles.samples, cycles.seed = "CPU", samples, seed
    # Blender's default. A pixel also gathers a little light from its neighbors, which keeps edges smooth.
    cycles.pixel_filter_type, cycles.filter_width = "BLACKMAN_HARRIS", 1.5
    if pixel_filter == "box":
        cycles.pixel_filter_type = "BOX"
    return cycles


def numbers():
    """For the second picture, which writes down object numbers: one look through the middle of every pixel, no light."""
    cycles = common(1, 0, "blackman-harris")
    cycles.filter_width = 0.01  # the narrowest Blender allows
    cycles.use_adaptive_sampling = False
    cycles.use_denoising = False
    cycles.max_bounces = 0
    cycles.transparent_max_bounces = 64
    bpy.context.scene.camera.data.dof.use_dof = False
