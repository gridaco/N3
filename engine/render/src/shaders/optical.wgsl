// Extra observations for a moving picture. These helpers run in the ordinary shade
// passes. The path still makes its own choices, including those behind a window.

// Divide the angular footprint between a sampled direction and the
// analytic lamp footprint below. Far from focus the post-filter already
// spreads light across the first surface.
fn sampled_aperture(depth: f32) -> f32 {
    let width = f32(view.size.x) * view.lens_radius / (view.window_high.x - view.window_low.x);
    let blur = abs(width * (1.0 / depth - view.one_by_focus));
    return 0.5 * (1.0 - smoothstep(2.5, 7.5, blur));
}

// The pinhole intersection fixes the foreground, its depth and its motion. Near focus
// it matters which part of the lens a ray reached from there. Change the viewing angle
// around that fixed point.
fn sight_from_lens(ray: Ray, distance: f32, pixel: u32) -> Ray {
    let aperture = sampled_aperture(distance);
    // One scrambled set of sixteen directions per square of four by four.
    let x = pixel % view.size.x;
    let y = pixel / view.size.x;
    let cell = x / 4u + (y / 4u) * 16384u;
    let number = (x & 1u) | ((y & 1u) << 1u) | ((x & 2u) << 1u) | ((y & 2u) << 2u);
    let dice = Dice(16u * slice.sample + number, view.seed ^ mix_bits(cell));
    let place = aperture * view.lens_radius * on_disk(roll(dice, ROLL_SPOT_ON_LENS));
    let offset = camera_to_world(vec4f(place, 0.0, 0.0));
    return Ray(ray.origin + offset, ray.t_min, ray.direction - offset / distance, ray.t_max);
}

// For small round lamps, evaluate the rest of the aperture at the
// lamp instead of hoping one ray lands on it. A uniform disc has
// variance proportional to its squared radius. Sampling half the radius
// above leaves sqrt(1 - 0.5^2) here. This approximates the angular
// footprint, not the changes in curvature and visibility across it.
fn angle_at_lens(depth: f32, through: bool) -> f32 {
    if view.lens_radius <= 0.0 || view.parallel != 0u || depth <= 0.0 {
        return 0.0;
    }
    let taken = select(0.0, sampled_aperture(depth), through);
    let rest = sqrt(1.0 - taken * taken);
    return min(0.125, rest * view.lens_radius / depth);
}

// With only one sample, let neighbors cover different parts of the unit square.
// At each level permute the four quadrants of a square of pixels, independently
// for each use of the numbers. For choosing one number, use four equal intervals.
fn draw_for_stop(dice: Dice, first: u32, kind: u32, pixel: u32) -> vec2f {
    let purpose = first + kind;
    let jitter = roll(dice, purpose);
    if view.optical_guides == 0u || view.lens_radius > 0.0 {
        return jitter;
    }
    let seed = mix_bits(purpose ^ view.seed ^ mix_bits(dice.sample));
    let shift = mix_bits(seed ^ 0xf53d2e14u);
    var x = (pixel % view.size.x) + (shift & 255u);
    var y = (pixel / view.size.x) + ((shift >> 8u) & 255u);
    var value = vec2u(0u);
    let scalar = kind == ROLL_WAY_THROUGH || kind == ROLL_LIGHT_AND_END;
    for (var i = 0u; i < 3u; i++) {
        var d = (x & 1u) + 2u * (y & 1u);
        x >>= 1u;
        y >>= 1u;
        let rand = mix_bits((x | (y << 16u)) ^ (seed + 0xad2305abu * i));
        // Each of these operations is invertible.
        if (rand & 4u) != 0u { d ^= (d & 1u) << 1u; }
        if (rand & 8u) != 0u { d ^= d >> 1u; }
        if (rand & 16u) != 0u { d ^= (d & 1u) << 1u; }
        d ^= rand & 3u;
        value = select(value * 2u + vec2u(d & 1u, d >> 1u), value * 4u + d, scalar);
    }
    let pair = (vec2f(value) + jitter) / 8.0;
    let single = vec2f((f32(value.x) + jitter.x) / 64.0, jitter.y);
    return select(pair, single, scalar);
}

// The reflected branch of ordinary glass is unusual enough that it makes a
// poor guide for the transmission. Total internal reflection really is what
// one sees, so leave it alone.
fn can_refract(stop: Stop) -> bool {
    let p = stop.look.settings;
    if p.transmission_weight < 0.95 || p.base_metalness > 0.0 || p.specular_ior <= 0.0 {
        return false;
    }
    let eta = select(1.0 / p.specular_ior, p.specular_ior, stop.surface.side > 0.0);
    let c = dot(stop.viewer, stop.look.normal);
    return p.geometry_thin_walled == 1.0 || c * c + eta * eta > 1.0;
}

// A polished surface finds lamps very well along the path itself. There is no
// second estimate of their light to weigh against it.
fn follows_light(look: Look) -> bool {
    let p = look.settings;
    return view.optical_guides == 1u && !IN_CLOUD && !COMES_OUT && look.diffuse.weight == 1.0
        && (p.transmission_weight == 1.0 || p.base_metalness == 1.0)
        && p.specular_roughness <= 0.01 && p.coat_weight == 0.0 && p.fuzz_weight == 0.0;
}

// Of the polished surfaces, only a plain glass front facing the camera in
// empty space has a simple, known reflection.
fn has_clear_front(stop: Stop, around: Around) -> bool {
    let p = stop.look.settings;
    return stop.surface.side > 0.0 && all(around.objects == vec4u(NOBODY))
        && p.specular_roughness == 0.0 && p.transmission_weight == 1.0
        && p.base_metalness == 0.0 && p.specular_ior > 1.0
        && p.specular_weight == 1.0 && all(p.specular_color == vec3f(1.0))
        && p.thin_film_weight == 0.0 && p.transmission_dispersion_scale == 0.0
        && p.emission_luminance == 0.0 && p.geometry_thin_walled == 0.0;
}

// Spend the unused shadow ray on the exact mirror direction. The Fresnel
// factor for unpolarized light is the mean of the squares of the two
// amplitudes. Light is added only when the ray reaches infinity. If anything
// is in the way, the ordinary path still finds both nearby lamps and objects.
fn in_window(stop: Stop, spread: f32) -> ShadowRay {
    let normal = stop.look.normal;
    let direction = reflect(-stop.viewer, normal);
    // A shading normal can bend a ray into the actual surface. Match the
    // ordinary path's visibility test at a smooth silhouette.
    if !can_go(stop.surface, stop.look, direction) {
        return ShadowRay();
    }
    let eta = stop.look.settings.specular_ior;
    let c = saturate(dot(stop.viewer, normal));
    let t = sqrt(eta * eta - (1.0 - c * c));
    let s = (c - t) / (c + t);
    let p = (eta * eta * c - t) / (eta * eta * c + t);
    let reflectance = 0.5 * (s * s + p * p);
    let origin = leave(stop.surface, direction);
    let ray = Ray(origin, 0.0, direction, FARTHEST);
    let light = light_on_the_way(ray, 0.0, FARTHEST, -1.0, 0u, Medium(), vec3f(0.0), spread);
    var shadow: ShadowRay;
    shadow.origin = origin;
    shadow.direction = direction;
    shadow.distance = FARTHEST;
    shadow.light = reflectance * (surroundings.sky + light);
    shadow.goal = RAYS_MIRROR << 24u;
    return shadow;
}
