// What the paths of a slice find out besides light, until `finish` and `sort` add it up. Every path
// has the rows of the guides first, and `guides.wgsl` says what is in them. Behind those of all
// paths there is one more for each, when the picture keeps layers: what the artwork gave off that
// the path has seen first.

struct GuideSettings {
    // For each pixel: none, two or four.
    rows: u32,
    // 1: the light of artwork goes into a film of its own.
    has_layers: u32,
    // From the world to the picture. x and y are in pixels, and have to be divided by z. When
    // there is no picture before, both are zero: then everything is nowhere, and nothing moves.
    to_picture: array<vec4f, 3>,
    // The same for the picture before, whose coordinates had another zero.
    to_picture_before: array<vec4f, 3>,
    // Where the zero of now was in the coordinates before.
    zero_before: vec3f,
}

@group(2) @binding(0) var<uniform> guide_settings: GuideSettings;
@group(2) @binding(1) var<storage, read_write> notes: array<vec4f>;

fn place_of_artwork(index: u32) -> u32 {
    return guide_settings.rows * slice.count + index;
}

// What the path has seen first belongs to the scene. No light is negative.
const NO_ARTWORK = vec4f(-1.0, 0.0, 0.0, 0.0);
