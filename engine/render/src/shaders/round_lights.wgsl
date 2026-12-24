// Suns, balls and tubes. The latter two shine outward, so from inside there is nothing to
// see.

// A cone of directions has a size: 1 minus the cosine of its half angle.
//
// A direction in a cone around z. All of them are equally likely.
fn in_cone(size: f32, u: vec2f) -> vec3f {
    let spot = on_disk(u);
    let below_one = dot(spot, spot) * size;
    return vec3f(spot * sqrt(size * (2.0 - below_one)), 1.0 - below_one);
}

fn cone_density(size: f32) -> f32 {
    return 1.0 / (2.0 * PI * size);
}

fn point_on_sun(light: Light, u: vec2f) -> Towards {
    let direction = basis_around(light.center) * in_cone(light.radius, u);
    return Towards(direction, FARTHEST, cone_density(light.radius));
}

fn cross_sun(light: Light, ray: Ray) -> f32 {
    // Half the squared distance of two unit vectors is 1 minus the cosine between them. This
    // way it keeps its digits when they are almost the same.
    let apart = normalize(ray.direction) - light.center;
    let size = min(0.5 * dot(apart, apart), 2.0);
    return select(-1.0, FARTHEST, size <= light.radius);
}

// Where a line enters something round from outside, in units of `way`. Negative when it
// misses, leads away or starts inside. After Haines and others, "Precision Improvements
// for Ray/Sphere Intersection" (Ray Tracing Gems, 2019), which keeps its digits far away.
fn enter(to_center: vec3f, way: vec3f, radius: f32) -> f32 {
    let ahead = dot(to_center, way);
    let outside = dot(to_center, to_center) - radius * radius;
    if ahead <= 0.0 || outside <= 0.0 {
        return -1.0;
    }
    let squared = dot(way, way);
    let miss = to_center - ahead / squared * way;
    let rest = radius * radius - dot(miss, miss);
    if rest <= 0.0 {
        return -1.0;
    }
    return outside / (ahead + sqrt(squared * rest));
}

// The same for a line of which only the angle to the center is known.
fn enter_at(away: f32, radius: f32, sine: f32, cosine: f32) -> f32 {
    let miss = away * sine;
    let rest = max((radius - miss) * (radius + miss), 0.0);
    return (away - radius) * (away + radius) / (away * cosine + sqrt(rest));
}

fn cross_ball(light: Light, ray: Ray) -> f32 {
    return enter(light.center - ray.origin, ray.direction, light.radius);
}

// The size of the cone in which a point sees a ball. Zero from inside.
fn ball_cone(light: Light, position: vec3f) -> f32 {
    let to_center = light.center - position;
    let squared_sine = light.radius * light.radius / dot(to_center, to_center);
    if squared_sine >= 1.0 {
        return 0.0;
    }
    // Subtracting from 1 would leave nothing of a ball that is far away.
    return squared_sine / (1.0 + sqrt(1.0 - squared_sine));
}

fn point_on_ball(light: Light, position: vec3f, u: vec2f) -> Towards {
    let size = ball_cone(light, position);
    if size <= 0.0 {
        return NOT_IN_SIGHT;
    }
    let to_center = light.center - position;
    let away = length(to_center);
    let local = in_cone(size, u);
    let distance = enter_at(away, light.radius, length(local.xy), local.z);
    return Towards(basis_around(to_center / away) * local, distance, cone_density(size));
}

fn ball_density(light: Light, position: vec3f) -> f32 {
    return cone_density(ball_cone(light, position));
}

fn cross_tube(light: Light, ray: Ray) -> f32 {
    let axis = light.right;
    let to_center = light.center - ray.origin;
    let along = dot(to_center, axis);
    let climb = dot(ray.direction, axis);
    // Seen along its axis, the tube is a circle.
    let distance = enter(to_center - along * axis, ray.direction - climb * axis, light.radius);
    let height = distance * climb - along;
    return select(-1.0, distance, abs(height) <= 0.5 * light.width);
}

// A tube as seen from a point.
struct SeenTube {
    // The way straight to the axis, and how far it is.
    ahead: vec3f,
    away: f32,
    // Where the ends are, along the axis and relative to the point.
    low: f32,
    high: f32,
    // How far the tube reaches to each side of `ahead`, as an angle around the point.
    // Zero from inside.
    half_turn: f32,
}

fn tube_from(light: Light, position: vec3f) -> SeenTube {
    var seen: SeenTube;
    let to_center = light.center - position;
    let along = dot(to_center, light.right);
    let ahead = to_center - along * light.right;
    seen.away = length(ahead);
    seen.low = along - 0.5 * light.width;
    seen.high = along + 0.5 * light.width;
    if seen.away > light.radius {
        seen.ahead = ahead / seen.away;
        seen.half_turn = asin(light.radius / seen.away);
    }
    return seen;
}

// Straight up on the tube, at this distance from the point: how much the sine of the
// elevation grows from the lower end to the upper one. The obvious difference would lose
// its digits when the tube is far away.
fn climb_of(seen: SeenTube, distance: f32) -> f32 {
    let covered = atan2(distance * (seen.high - seen.low), distance * distance + seen.low * seen.high);
    return 2.0 * sin(0.5 * covered) * cos(atan2(seen.low, distance) + 0.5 * covered);
}

// Turns evenly from one side of the tube to the other, and climbs evenly in the sine of the
// elevation. On the sphere of directions, equal steps of these cover equal areas.
fn point_on_tube(light: Light, position: vec3f, u: vec2f) -> Towards {
    let seen = tube_from(light, position);
    if seen.half_turn <= 0.0 {
        return NOT_IN_SIGHT;
    }
    let turn = (2.0 * u.x - 1.0) * seen.half_turn;
    let distance = enter_at(seen.away, light.radius, sin(turn), cos(turn));
    let climb = climb_of(seen, distance);
    let sine = seen.low / sqrt(seen.low * seen.low + distance * distance) + u.y * climb;
    let height = clamp(distance * sine / sqrt(max(1.0 - sine * sine, 1e-14)), seen.low, seen.high);
    let aside = cross(light.right, seen.ahead);
    let offset = distance * (cos(turn) * seen.ahead + sin(turn) * aside) + height * light.right;
    return Towards(normalize(offset), length(offset), 1.0 / (2.0 * seen.half_turn * climb));
}

fn tube_density(light: Light, position: vec3f, direction: vec3f, distance: f32) -> f32 {
    let seen = tube_from(light, position);
    let flat_part = direction - dot(direction, light.right) * light.right;
    return 1.0 / (2.0 * seen.half_turn * climb_of(seen, distance * length(flat_part)));
}
