// What all samples of a pixel add up to. Matches `Exposed` in `picture/mod.rs`.

struct Exposed {
    light: vec3f,
    // How many samples there are, in the lower 16 bits. And in the upper ones, how many of them
    // have seen something. The others found nothing at all, not even a backdrop.
    counts: u32,
}

const ONE_SAMPLE = 1u;
const ONE_SOLID_SAMPLE = 0x10001u;

fn samples_in(pixel: Exposed) -> f32 {
    return f32(pixel.counts & 0xffffu);
}

fn solid_samples_in(pixel: Exposed) -> f32 {
    return f32(pixel.counts >> 16u);
}
