// Project the host's original points. Keep visibility separate from selection.
struct Window {
    to_eye: mat4x4f,
    low: vec2f,
    high: vec2f,
    size: vec2u,
    near: f32,
    far: f32,
    parallel: u32,
    count: u32,
    groups: u32,
    pad: u32,
}

@group(0) @binding(0) var<uniform> window: Window;
@group(0) @binding(1) var<storage,read> points: array<vec4f>;
@group(0) @binding(2) var<storage,read> hits: array<FirstHit>;
@group(0) @binding(3) var<storage,read_write> projected: array<vec4f>;

@compute @workgroup_size(64)
fn project(@builtin(global_invocation_id) id: vec3u) {
    let index = id.x + id.y * window.groups * 64u;
    if index >= window.count { return; }
    let eye = window.to_eye * points[index];
    let depth = -eye.z;
    if depth <= window.near || depth > window.far {
        projected[index] = vec4f(0.0, 0.0, -1.0, -1.0);
        return;
    }
    let reach = select(depth, 1.0, window.parallel != 0u);
    let width = window.high - window.low;
    let on_window = (eye.xy / reach - window.low) / width;
    let at = vec2f(on_window.x, 1.0 - on_window.y);
    if any(at < vec2f(0.0)) || any(at > vec2f(1.0)) {
        // Edges with one or both ends outside can still cross the image.
        projected[index] = vec4f(at, depth, -1.0);
        return;
    }
    // At a silhouette the exact center might be on the background. Use
    // the nearest depth of the four surrounding pixel centers, or the
    // back corner of a head-on box could poke through the front one.
    let base = vec2i(floor(at * vec2f(window.size) - 0.5));
    var closest = 3.4028234e38;
    var nearest = vec2u(0);
    for (var i = 0u; i < 4u; i++) {
        let step = vec2i(vec2u(i & 1u, i >> 1u));
        let pixel = vec2u(clamp(base + step, vec2i(0), vec2i(window.size) - 1));
        let z = hits[pixel.y * window.size.x + pixel.x].depth;
        if z < closest {
            closest = z;
            nearest = pixel;
        }
    }
    let pixel = reach * width.x / f32(window.size.x);
    var bias = max(0.000002 * depth, 1.5 * pixel);
    // At a grazing angle one pixel spans several pixels' worth of depth.
    // Estimate that slope on the interior side of the same surface. Never
    // extrapolate across a silhouette or give a distant rear point a pass.
    if depth > closest + bias && depth < closest + 8.0 * pixel {
        let sample = hits[nearest.y * window.size.x + nearest.x];
        let delta = vec2f(nearest) + 0.5 - at * vec2f(window.size);
        var extra = 0.0;
        for (var axis = 0u; axis < 2u; axis++) {
            var step = vec2i(0);
            step[axis] = i32(sign(delta[axis]));
            let q = vec2u(clamp(vec2i(nearest) + step, vec2i(0), vec2i(window.size)-1));
            let other = hits[q.y * window.size.x + q.x];
            if sample.kind == other.kind && sample.index == other.index && sample.serial == other.serial {
                extra += max(0.0, closest - other.depth) * abs(delta[axis]);
            }
        }
        bias += min(extra, 8.0 * pixel);
    }
    projected[index] = vec4f(at, depth, select(0.0, 1.0, depth <= closest + bias));
}
