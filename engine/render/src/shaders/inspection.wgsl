// Feedback only. The path tracer supplies all scene depth and visibility.
struct Options {
    extent: vec2u,
    size: vec2u,
    scale: f32,
    pixel: f32,
    parallel: u32,
    hover: u32,
    through: u32,
    rear: u32,
    pad: vec2u,
}

@group(0) @binding(0) var<uniform> options: Options;
@group(0) @binding(1) var<storage, read> projected: array<vec4f>;
@group(0) @binding(2) var<storage, read> hits: array<FirstHit>;
@group(0) @binding(3) var<storage, read> chosen: array<u32>;
@group(0) @binding(4) var<storage, read> indices: array<u32>;

const ORANGE = vec3f(1.0, 0.53, 0.12);
const INK = vec3f(0.055, 0.062, 0.075);
const CORNERS = array<vec2f,6>(
    vec2f(0,0), vec2f(0,1), vec2f(1,0), vec2f(1,0), vec2f(0,1), vec2f(1,1)
);

struct Mark {
    @builtin(position) position: vec4f,
    @location(0) color: vec4f,
    @location(1) place: vec2f,
    @location(2) distance: f32,
    @location(3) @interpolate(flat) kind: u32,
}

fn clip(at: vec2f) -> vec4f {
    return vec4f(at * vec2f(2.0,-2.0) + vec2f(-1.0,1.0),0.0,1.0);
}

fn measure(z: f32) -> f32 {
    return select(1.0/z, z, options.parallel != 0u);
}

fn empty() -> Mark {
    return Mark(vec4f(-3.0,-3.0,0.0,1.0), vec4f(0), vec2f(0), 1.0, 0u);
}

@vertex
fn face(@builtin(vertex_index) i: u32) -> Mark {
    let p = projected[indices[i]];
    let first = i / 3u * 3u;
    if projected[indices[first]].z < 0.0 || projected[indices[first+1u]].z < 0.0 || projected[indices[first+2u]].z < 0.0 {
        return empty();
    }
    return Mark(clip(p.xy),vec4f(ORANGE,0.32),vec2f(0),measure(p.z),0u);
}

@vertex
fn edge(@builtin(instance_index) i: u32, @builtin(vertex_index) j: u32) -> Mark {
    let ia = indices[2u*i];
    let ib = indices[2u*i+1u];
    let a = projected[ia];
    let b = projected[ib];
    let size = vec2f(options.extent);
    let by = (b.xy-a.xy)*size;
    if a.z<0.0 || b.z<0.0 || dot(by,by) < 0.01 { return empty(); }
    let corner = CORNERS[j];
    let normal = normalize(vec2f(-by.y,by.x));
    let marked = chosen[ia] != 0u || chosen[ib] != 0u;
    let side = (2.0*corner.y-1.0);
    let width = select(0.85,1.35,marked)*options.scale;
    let p = mix(a,b,corner.x);
    let at = p.xy + normal * (side*width)/size;
    let selected = select(chosen[ia],chosen[ib],corner.x>0.5) != 0u;
    let color = select(vec4f(0.58,0.64,0.7,0.78),vec4f(ORANGE,1.0),selected);
    return Mark(clip(at),color,vec2f(side,0),measure(p.z),1u);
}

@vertex
fn marker(@builtin(instance_index) i: u32, @builtin(vertex_index) j: u32) -> Mark {
    let p = projected[i];
    let rear = j>=6u;
    if p.w<0.0 || rear != (p.w==0.0) {return empty();}
    let selected = chosen[i]!=0u;
    let hot = options.hover==i;
    let radius = select(select(2.3,3.3,selected),4.4,hot);
    let local = 2.0*CORNERS[j%6u]-1.0;
    let at = p.xy + local * radius * options.scale/vec2f(options.extent);
    let color = select(INK, ORANGE, selected);
    let alpha = select(1.0,0.42,rear);
    return Mark(clip(at),vec4f(color,alpha),local,radius,select(2u,3u,hot));
}

@fragment
fn feedback(mark:Mark) -> @location(0) vec4f {
    var color = mark.color;
    if mark.kind>=2u {
        let distance = length(mark.place);
        let radius = mark.distance;
        let rim = select(vec3f(0.92),vec3f(1.0),mark.kind==3u);
        let width = select(0.45,1.6,mark.kind==3u);
        let border = smoothstep(-0.3,0.3,(distance-1.0)*radius+width);
        let coverage = 1.0-smoothstep(1.0-0.55/radius,1.0,distance);
        return vec4f(mix(color.rgb,rim,border),color.a*coverage);
    }
    let uv = mark.position.xy/vec2f(options.extent);
    let pixel = min(vec2u(uv*vec2f(options.size)),options.size-1u);
    let depth = measure(mark.distance);
    let front = hits[pixel.y*options.size.x + pixel.x].depth;
    let bias = max(0.000002*depth,1.5*options.pixel*select(depth,1.0,options.parallel!=0u));
    if depth>front+bias {
        if mark.kind==0u || (options.rear==0u && options.through==0u) {discard;}
        color.a *= 0.24;
    }
    if mark.kind==1u {color.a *= 1.0-smoothstep(0.32,1.0,abs(mark.place.x));}
    return color;
}
