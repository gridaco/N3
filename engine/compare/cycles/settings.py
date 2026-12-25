"""How the picture is drawn: by Cycles without the shortcuts that bend the light, by Cycles the way an artist finds it, or by
Blender's fast renderer."""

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
    cycles.volume_bounces = bounces
    cycles.caustics_reflective = cycles.caustics_refractive = True


def artist(samples, seed, pixel_filter):
    """Blender's defaults: noise is removed, rare bright light is clamped, and light stops after a few bounces."""
    common(samples, seed, pixel_filter)


def draft(samples):
    """EEVEE, which guesses light instead of following it, set up for its best look. Artists work with it while Cycles is
    too slow. It has no choice of random numbers."""
    scene = bpy.context.scene
    scene.render.engine = "BLENDER_EEVEE"
    scene.eevee.taa_render_samples = samples
    scene.eevee.use_raytracing = True  # reflections, and light from one surface to the next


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
