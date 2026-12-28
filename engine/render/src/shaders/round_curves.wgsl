// A segment is the union of balls with centers a + u v and radii r + u dr.
// Two neighboring segments share exactly the ball at the joint. The side is
// tangent to the balls, even when the end is a point.

// For a point p relative to a, the ball whose boundary reaches furthest past
// it minimizes |p - u v|² - (r + u dr)². At the ends that minimum is one-sided.
fn round_end(
    best: vec2f, first: f32, x: vec3f, d: vec3f, radius: f32,
    v: vec3f, dr: f32, end: f32, contains_other: bool,
) -> vec2f {
    let middle = -dot(x, d);
    let off = x + middle * d;
    let square = radius * radius - dot(off, off);
    if square < 0.0 || radius <= 0.0 {
        return best;
    }
    let half = sqrt(square);
    let sign = end * 2.0 - 1.0;
    for (var i = 0u; i < 2u; i++) {
        let t = middle + select(-half, half, i == 1u);
        if t >= first && t < best.x {
            if contains_other || sign * (dot(x + t * d, v) + radius * dr) >= 0.0 {
                return vec2f(t, end);
            }
        }
    }
    return best;
}

// Returns a ray distance, the center's fraction along the segment and the
// direction from that center. Work close to the wire: subtracting two squared
// distances from the camera can lose the whole width of a hair.
fn meet_segment(a: vec4f, b: vec4f, origin: vec3f, direction: vec3f, start: f32) -> vec3f {
    let speed = length(direction);
    let d = direction / speed;
    let along = dot(a.xyz - origin, d);
    let x = (origin - a.xyz) + along * d;
    let first = start * speed - along;
    let v = b.xyz - a.xyz;
    let dr = b.w - a.w;
    let c = dot(v, v) - dr * dr;
    let h = dot(v, d);
    let w = v - h * d;
    let radius_bound = max(a.w, b.w);
    let u_near = clamp(dot(x, w) / max(dot(w, w), 1e-30), 0.0, 1.0);
    let separation = x - u_near * w;
    if dot(separation, separation) > radius_bound * radius_bound {
        return vec3f(-1.0, 0.0, 0.0);
    }
    var best = vec2f(FARTHEST, 0.0);
    if c > 0.0 && max(a.w, b.w) > 0.0 {
        // On the side the minimum is at u = (g + t h) / c. Substitution
        // leaves a quadratic in t. Use its product of roots for the small
        // root, and the projected cross product for the discriminant.
        let g = dot(x, v) + a.w * dr;
        let aa = dot(w, w) - dr * dr;
        let bb = h * g;
        // The equivalent c * (dot(x,x) - a.w²) - g² loses a thin
        // radius even when the ray is aimed right at the midpoint.
        let side = cross(x, v);
        let spread = a.w * v + dr * x;
        let cc = dot(side, side) - dot(spread, spread);
        let radius = a.w * w + dr * x;
        let off = cross(x, w);
        let disc = c * (dot(radius, radius) - dot(off, off));
        if disc >= 0.0 {
            let q = bb + select(-sqrt(disc), sqrt(disc), bb >= 0.0);
            var roots = vec2f(FARTHEST);
            if aa != 0.0 {
                roots.x = q / aa;
            }
            if q != 0.0 {
                roots.y = cc / q;
            }
            for (var i = 0u; i < 2u; i++) {
                let t = roots[i];
                let u = (g + t * h) / c;
                if t >= first && t < best.x && u >= 0.0 && u <= 1.0 {
                    best = vec2f(t, u);
                }
            }
        }
    }
    // A ball that contains the other contains the whole segment.
    if c > 0.0 || a.w >= b.w {
        best = round_end(best, first, x, d, a.w, v, dr, 0.0, c <= 0.0);
    }
    if c > 0.0 || b.w > a.w {
        best = round_end(best, first, x - v, d, b.w, v, dr, 1.0, c <= 0.0);
    }
    if best.x == FARTHEST {
        return vec3f(-1.0, 0.0, 0.0);
    }
    let outside = x + best.x * d - best.y * v;
    let normal = select(-d, outside, dot(outside, outside) > 0.0);
    return vec3f((along + best.x) / speed, best.y, f32(packed_facing(normal)));
}
