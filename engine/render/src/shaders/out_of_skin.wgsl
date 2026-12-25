// Where light comes out from below the skin of something, after `walk_below.wgsl`. It goes on as if
// the surface was white and matte there, below the same shine and the same coat as everywhere else:
// what they mirror to the inside comes back until it gets out. What they and the fuzz took away on
// the side of the viewer, `layers.wgsl` has taken away where the light went in.
//
// This has the functions of `layers.wgsl` and of `stop_at_surface.wgsl`.

const IN_CLOUD = false;
const COMES_OUT = true;

struct Scattering {
    // Seen already, where the light went in.
    glow: vec3f,
    prepared: OpenPBR_PreparedBsdf,
    facing: vec3f,
    normal: vec3f,
    // How much of light from all directions gets through the shine.
    passes: f32,
}

struct Stop {
    surface: Surface,
    look: Look,
    viewer: vec3f,
    scattering: Scattering,
}

fn stop_at(ray: Ray, rays: u32, hit: Hit, around: Around, carries: vec3f) -> Stop {
    let surface = surface_at(ray, hit);
    let look = look_at(surface);
    // Nobody looks at this place. But Adobe's code wants to know from where.
    let viewer = surface.facing;
    let inputs = openpbr_inputs(look.settings, axes_around(look.normal, look.tangent), axes_around(look.coat_normal, look.tangent));
    let prepared = openpbr_prepare(inputs, carries, OpenPBR_BaseRgbWavelengths_nm, OpenPBR_VacuumIor, viewer);
    let matte = prepared.fuzz_lobe.coating_lobe.base_lobe.diffuse_lobe;
    let passes = openpbr_clamp_average_energy_complement_above_zero(
        openpbr_look_up_opaque_dielectric_average_energy_complement(matte.specular_eta_t_over_eta_i, matte.specular_alpha));
    return Stop(surface, look, viewer, Scattering(vec3f(0.0), prepared, surface.facing, look.normal, passes));
}

fn object_at(stop: Stop) -> u32 {
    return stop.surface.object;
}

fn asks_from(stop: Stop) -> u32 {
    return packed_receiver(stop.surface.facing, false);
}

fn can_go(surface: Surface, look: Look, direction: vec3f) -> bool {
    return dot(direction, surface.facing) > 0.0;
}

fn is_open(look: Look) -> bool {
    return false;
}

fn inside_of(look: Look, scattering: Scattering) -> Inside {
    return Inside();
}

fn traits_of(scattering: Scattering, viewer: vec3f) -> Traits {
    return Traits(vec3f(1.0), vec3f(0.0), scattering.normal, 1.0);
}

fn share_from(scattering: Scattering, direction: vec3f) -> vec3f {
    if dot(direction, scattering.facing) <= 0.0 {
        return vec3f(0.0);
    }
    return passed(scattering, direction) * scatter_density(scattering, direction);
}

// Like light on matte things, it comes from all sides, and the same rays ask for it.
fn share_and_rays_from(scattering: Scattering, direction: vec3f, u: f32, rays: ptr<function, u32>) -> vec3f {
    *rays = RAYS_FROM_MATTE;
    return share_from(scattering, direction);
}

// How much more or less light gets out in a direction than from something matte.
fn passed(scattering: Scattering, direction: vec3f) -> vec3f {
    let coat = scattering.prepared.fuzz_lobe.coating_lobe;
    let matte = coat.base_lobe.diffuse_lobe;
    let passes = openpbr_look_up_opaque_dielectric_energy_complement(
        matte.specular_eta_t_over_eta_i, matte.specular_alpha, saturate(dot(direction, scattering.normal)));
    var share = vec3f(passes / scattering.passes);
    if EnableSheenAndCoat {
        share *= openpbr_base_layer_scale_outgoing(coat, direction);
    }
    return share;
}

fn scatter_density(scattering: Scattering, direction: vec3f) -> f32 {
    return max(dot(direction, scattering.normal), 0.0) / PI;
}

fn scatter(scattering: Scattering, u: vec3f) -> Scattered {
    let direction = on_matte_hemisphere(u.xy, scattering.normal);
    let density = scatter_density(scattering, direction);
    return Scattered(direction, passed(scattering, direction), density, RAYS_FROM_MATTE, false);
}
