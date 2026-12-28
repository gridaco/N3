// Chiang hair, as defined by the MaterialX PBR specification, "Chiang Hair
// Model". Directions use sin(inclination) and azimuth about the strand. Their
// product measure is solid angle, so these shares already include projection.
// Lanes in order: reflection, crossing once, crossing twice, all further paths.

struct Scattering {
    glow: vec3f,
    normal: vec3f,
    axis: vec3f,
    front: vec3f,
    across: vec3f,
    energy: mat4x3f,
    chances: vec4f,
    inclinations: vec4f,
    azimuths: vec4f,
    variance: vec4f,
    scale: vec3f,
}

fn other_leg(s: f32) -> f32 {
    return sqrt(max(0.0, 1.0 - s * s));
}

fn fiber_reflection(c: f32, eta: f32) -> f32 {
    let t = sqrt(eta * eta - (1.0 - c * c));
    let s = (c - t) / (c + t);
    let p = (eta * eta * c - t) / (eta * eta * c + t);
    return 0.5 * (s * s + p * p);
}

fn scattering_at(surface: Surface, look: Look, matte_normal: vec3f, view: vec3f, carries: vec3f) -> Scattering {
    let hair = look.fiber;
    var axis = basis_around(matte_normal)[0];
    if (surface.triangle & CURVE) != 0u {
        let i = surface.triangle & ~CURVE;
        let along = points[i + 1u].xyz - points[i].xyz;
        axis = usable(to_world_direction(objects[surface.object], along), axis);
    }
    axis = usable(look.tangent, axis);
    let sine = clamp(dot(view, axis), -1.0, 1.0);
    let cosine = other_leg(sine);
    let front = usable(view - sine * axis, basis_around(axis)[0]);
    let across = cross(axis, front);
    let radial = usable(matte_normal - dot(matte_normal, axis) * axis, front);
    let h = clamp(-dot(radial, across), -1.0, 1.0);
    let eta = max(1.00001, hair.ior);
    let cos_t = other_leg(sine / eta);
    let refracted = h * cosine / (eta * cos_t);
    let f = fiber_reflection(cosine * other_leg(h), eta);
    let t = exp(-max(hair.absorption, vec3f(0.0)) * (2.0 * other_leg(refracted) / cos_t));
    let once = (1.0 - f) * (1.0 - f) * t;
    let twice = once * f * t;
    let rest = twice * f * t / max(vec3f(1e-7), vec3f(1.0) - f * t);
    let energy = mat4x3f(f * saturate(hair.tint_r), once * saturate(hair.tint_tt),
        twice * saturate(hair.tint_trt), rest * saturate(hair.tint_trt));
    let weights = vec4f(average(energy[0]), average(energy[1]), average(energy[2]), average(energy[3]));
    let chances = weights / max(dot(weights, vec4f(1.0)), 1e-30);
    let tilt = (saturate(hair.cuticle) - 0.5) * PI;
    let inclinations = sin(vec4f(asin(sine)) + vec4f(2.0, -1.0, -4.0, 0.0) * tilt);
    let azimuths = (2.0 * asin(refracted) + PI) * vec4f(0.0, 1.0, 2.0, 0.0) - 2.0 * asin(h);
    // The remaining paths share TRT's longitudinal spread. Give even
    // perfectly smooth fibers a finite peak resolvable in single precision.
    let variance = clamp(vec4f(hair.roughness_r.x, hair.roughness_tt.x, hair.roughness_trt.x, hair.roughness_trt.x),
        vec4f(1e-6), vec4f(1e4));
    let scale = sqrt(PI / 8.0) * clamp(vec3f(hair.roughness_r.y, hair.roughness_tt.y, hair.roughness_trt.y),
        vec3f(1e-4), vec3f(1e3));
    let glow = max(look.settings.emission_luminance, 0.0) * max(look.settings.emission_color, vec3f(0.0));
    return Scattering(glow, surface.facing, axis, front, across, energy, chances, inclinations, azimuths, variance, scale);
}

fn is_open(look: Look) -> bool {
    return true;
}

fn inside_of(look: Look, scattering: Scattering) -> Inside {
    return Inside();
}

fn traits_of(scattering: Scattering, viewer: vec3f) -> Traits {
    let albedo = scattering.energy * vec4f(1.0);
    return Traits(albedo, vec3f(0.0), scattering.normal, sqrt(scattering.variance.x));
}

// exp(-x) I0(x). Near zero sum its power series, farther out take the
// asymptotic series. Keeping the exponential separate avoids overflow for
// narrow lobes, including those much narrower than the default TT.
fn scaled_bessel(x: vec4f) -> vec4f {
    let small = min(x, vec4f(8.0));
    let square = 0.25 * small * small;
    var power = vec4f(1.0);
    for (var k = 14; k > 0; k--) {
        power = vec4f(1.0) + square * power / f32(k * k);
    }
    let r = 1.0 / max(x, vec4f(8.0));
    let large = sqrt(r / (2.0 * PI)) * (1.0 + r * (0.125 + r * (0.0703125 + r * (0.0732421875 + r * 0.1121521))));
    return select(large, exp(-small) * power, x < vec4f(8.0));
}

fn fiber_lobes(s: Scattering, direction: vec3f) -> vec4f {
    let si = clamp(dot(direction, s.axis), -1.0, 1.0);
    let ci = other_leg(si);
    let so = s.inclinations;
    let co = sqrt(max(vec4f(0.0), 1.0 - so * so));
    let v = s.variance;
    // cos(i + o) - 1 as a squared chord, accurate near the peak.
    let chord = (si + so) * (si + so) + (ci - co) * (ci - co);
    let m = exp(-0.5 * chord / v) * scaled_bessel(ci * co / v) / (v * (1.0 - exp(-2.0 / v)));
    let angle = atan2(dot(direction, s.across), dot(direction, s.front));
    let delta = angle - s.azimuths.xyz;
    let wrapped = delta - (2.0 * PI) * round(delta / (2.0 * PI));
    let x = exp(-abs(wrapped) / s.scale);
    let norm = 2.0 / (1.0 + exp(-PI / s.scale)) - 1.0;
    let n = x / (s.scale * (1.0 + x) * (1.0 + x) * norm);
    return m * vec4f(n, 1.0 / (2.0 * PI));
}

fn share_from(s: Scattering, direction: vec3f) -> vec3f {
    return s.energy * fiber_lobes(s, direction);
}

fn share_and_rays_from(s: Scattering, direction: vec3f, u: f32, rays: ptr<function, u32>) -> vec3f {
    *rays = select(RAYS_GLASS, RAYS_MIRROR, dot(direction, s.normal) > 0.0);
    return share_from(s, direction);
}

fn scatter_density(s: Scattering, direction: vec3f) -> f32 {
    return dot(s.chances, fiber_lobes(s, direction));
}

fn scatter(s: Scattering, u: vec3f) -> Scattered {
    var p = 0u;
    var choice = u.z;
    for (var i = 0u; i < 3u; i++) {
        if choice < s.chances[i] { break; }
        choice -= s.chances[i];
        p++;
    }
    if s.chances[p] <= 0.0 { return Scattered(); }
    let r = clamp(choice / s.chances[p], 1e-7, 0.9999999);
    // Project a spherical exponential sample onto the axis. Integrating
    // over its free rotation gives the longitudinal Bessel density above.
    let v = s.variance[p];
    let z = clamp(1.0 + v * log(max(mix(exp(-2.0 / v), 1.0, u.x), 1e-30)), -1.0, 1.0);
    let so = s.inclinations[p];
    let si = clamp(-z * so + other_leg(z) * other_leg(so) * cos(2.0 * PI * u.y), -1.0, 1.0);
    var phi = 2.0 * PI * r;
    if p < 3u {
        let scale = s.scale[p];
        let high = 1.0 / (1.0 + exp(-PI / scale));
        let x = mix(1.0 - high, high, r);
        phi = s.azimuths[p] + scale * log(x / (1.0 - x));
    }
    let direction = normalize(si * s.axis + other_leg(si) * (cos(phi) * s.front + sin(phi) * s.across));
    let lobes = fiber_lobes(s, direction);
    let density = dot(s.chances, lobes);
    let weight = (s.energy * lobes) / max(1e-30, density);
    let rays = select(RAYS_GLASS, RAYS_MIRROR, dot(direction, s.normal) > 0.0);
    return Scattered(direction, weight, density, rays, false);
}
