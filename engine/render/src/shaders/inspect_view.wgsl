// Everything here comes from the path tracer's first hit at each pixel center.
struct View {
    to_world: mat4x4f,
    low: vec2f,
    high: vec2f,
    image: vec2u,
    extent: vec2u,
    parallel: u32,
    shading: u32,
    near: f32,
    far: f32,
    first: vec3f,
    spacing: f32,
    second: vec3f,
    scale: f32,
}

@group(0) @binding(0) var<uniform> view: View;
@group(0) @binding(1) var<storage,read> hits: array<FirstHit>;

@vertex
fn cover(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
    let p = vec2f(f32(i&1u), f32(i>>1u)) * 4.0 - 1.0;
    return vec4f(p,0,1);
}

fn read_hit(p: vec2i) -> FirstHit {
    let at = vec2u(clamp(p, vec2i(0), vec2i(view.image)-1));
    return hits[at.y * view.image.x + at.x];
}

fn window(uv: vec2f) -> vec2f {
    return mix(view.low, view.high, vec2f(uv.x, 1.0-uv.y));
}

fn eye(p: vec2i, z: f32) -> vec3f {
    let w = window((vec2f(p)+0.5)/vec2f(view.image));
    return vec3f(w * select(z,1.0,view.parallel!=0u), -z);
}

fn delta(hit: FirstHit, p: vec2i) -> f32 {
    let q = read_hit(p);
    if any(p<vec2i(0)) || any(p>=vec2i(view.image)) ||
        q.kind!=hit.kind || q.index!=hit.index || q.serial!=hit.serial {
        return 1e32;
    }
    return q.depth-hit.depth;
}

// Prefer the shallower slope at a crease. Never differentiate across
// foreground and background, or from one object to its neighbor.
fn tangent(p: vec2i, step: vec2i, hit: FirstHit) -> vec3f {
    let a = delta(hit,p+step);
    let b = delta(hit,p-step);
    let origin = eye(p,hit.depth);
    if abs(b)<abs(a) { return origin-eye(p-step,hit.depth+b); }
    return eye(p+step,hit.depth+select(a,0.0,a>=1e32))-origin;
}

fn neutral(p: vec2i, hit: FirstHit) -> vec3f {
    let dx = tangent(p,vec2i(1,0),hit);
    let dy = tangent(p,vec2i(0,-1),hit);
    let n = normalize(cross(dx,dy));
    let key = normalize(vec3f(-0.48,0.72,0.65));
    let fill = normalize(vec3f(0.68,0.08,0.35));
    let diffuse = 0.24 + 0.52*max(dot(n,key),0.0) + 0.17*max(dot(n,fill),0.0);
    return vec3f(diffuse);
}

fn line(at: vec2f, pixel: vec2f) -> f32 {
    let d = abs(at) / pixel;
    return 1.0 - smoothstep(0.08,0.8,min(d.x,d.y)/view.scale);
}

fn ruled(base: vec4f, uv: vec2f, depth: f32) -> vec4f {
    let w = window(uv);
    let parallel = view.parallel!=0u;
    let origin = (view.to_world * vec4f(select(vec2f(0),w,parallel),0,1)).xyz;
    let ray = (view.to_world * vec4f(select(w,vec2f(0),parallel),-1,0)).xyz;
    let normal = cross(view.first,view.second);
    let slope = dot(normal,ray);
    let z = -dot(normal,origin)/select(slope,1.0,abs(slope)<1e-6);
    let at = origin + z * ray;
    let cell = vec2f(dot(at,view.first), dot(at,view.second))/view.spacing;
    let pixel = max(fwidth(cell),vec2f(1e-7));
    let width = (view.high.x-view.low.x) * select(z,1.0,parallel) / f32(view.image.x);
    // A parallel view has no vanishing point. Extend its orientation
    // grid across the frame even when the eye sits just outside the model.
    let clipped = !parallel && (z<=view.near || z>view.far);
    if abs(slope)<1e-6 || clipped || z>depth+1.5*abs(width) {return base;}
    let minor = line(cell*5.0-round(cell*5.0), pixel*5.0);
    let major = line(cell-round(cell), pixel);
    let axes = line(cell,pixel*1.5);
    let lod = max(pixel.x,pixel.y);
    let alpha = max(0.76*axes, max(0.24*minor*(1.0-smoothstep(0.02,0.07,lod)),
        0.50*major*(1.0-smoothstep(0.10,0.35,lod))));
    let color = mix(vec3f(0.56,0.63,0.71),vec3f(0.51,0.73,0.99),axes);
    return base*(1.0-alpha) + vec4f(color,1.0)*alpha;
}

@fragment
fn show(@builtin(position) at: vec4f) -> @location(0) vec4f {
    let uv = at.xy/vec2f(view.extent);
    let p = vec2i(uv*vec2f(view.image));
    let hit = read_hit(p);
    var base = vec4f(0);
    if view.shading != 0u {
        base = vec4f(0.112,0.122,0.14,1.0);
        if hit.kind != SEEN_NOTHING {
            if view.shading==1u {
                base = vec4f(neutral(p,hit),1.0);
            } else {
                base = vec4f(0.17,0.19,0.22,1.0);
            }
        }
    }
    if view.spacing > 0.0 { return ruled(base,uv,hit.depth); }
    return base;
}
