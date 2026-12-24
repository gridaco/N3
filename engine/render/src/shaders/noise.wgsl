// Noise that every renderer draws the same way. It comes from MaterialX (`mx_noise.glsl`,
// Apache License 2.0), which took it from Open Shading Language (`oslnoise.h`):
//
// Copyright (c) 2009-2010 Sony Pictures Imageworks Inc., et al.
// All Rights Reserved.
//
// Redistribution and use in source and binary forms, with or without
// modification, are permitted provided that the following conditions are
// met:
// * Redistributions of source code must retain the above copyright
//   notice, this list of conditions and the following disclaimer.
// * Redistributions in binary form must reproduce the above copyright
//   notice, this list of conditions and the following disclaimer in the
//   documentation and/or other materials provided with the distribution.
// * Neither the name of Sony Pictures Imageworks nor the names of its
//   contributors may be used to endorse or promote products derived from
//   this software without specific prior written permission.
// THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS
// "AS IS" AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT
// LIMITED TO, THE IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR
// A PARTICULAR PURPOSE ARE DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT
// OWNER OR CONTRIBUTORS BE LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL,
// SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT
// LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES; LOSS OF USE,
// DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON ANY
// THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
// (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE
// OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.

// Noise on top of noise. Every octave is `lacunarity` times as fine as the one before, and
// counts `diminish` times as much.
fn fractal_noise(position: vec3f, octaves: u32, lacunarity: f32, diminish: f32) -> f32 {
    var place = position;
    var share = 1.0;
    var sum = 0.0;
    for (var i = 0u; i < octaves && may_do(1u, WORK_PER_OCTAVE); i++) {
        sum += share * noise(place);
        share *= diminish;
        place *= lacunarity;
    }
    return sum;
}

// Perlin's noise, from about -1 to 1. It is 0 at all whole numbers.
fn noise(place: vec3f) -> f32 {
    let low = floor(place);
    let at = place - low;
    let share = at * at * at * (at * (at * 6.0 - 15.0) + 10.0);
    let corner = vec3i(low);
    var sums: array<f32, 2>;
    for (var z = 0; z < 2; z++) {
        let near = mix(slope(corner, vec3i(0, 0, z), at), slope(corner, vec3i(1, 0, z), at), share.x);
        let far = mix(slope(corner, vec3i(0, 1, z), at), slope(corner, vec3i(1, 1, z), at), share.x);
        sums[z] = mix(near, far, share.y);
    }
    return 0.982 * mix(sums[0], sums[1], share.z);
}

// Each corner has a direction by chance, one of those from the middle of a cube to its
// edges. The noise grows along it.
fn slope(corner: vec3i, step: vec3i, at: vec3f) -> f32 {
    let way = at - vec3f(step);
    let h = scattered_bits(vec3u(corner + step)) & 15u;
    let u = select(way.y, way.x, h < 8u);
    let v = select(select(way.z, way.x, h == 12u || h == 14u), way.y, h < 4u);
    return select(u, -u, (h & 1u) != 0u) + select(v, -v, (h & 2u) != 0u);
}

// Bob Jenkins' hash "lookup3" of three words, from "Hash functions for hash table lookup"
// (2006). It starts from 0xdeadbeef + (3 << 2) + 13.
fn scattered_bits(place: vec3u) -> u32 {
    var a = place.x + 0xdeadbf08u;
    var b = place.y + 0xdeadbf08u;
    var c = place.z + 0xdeadbf08u;
    c = (c ^ b) - turned_bits(b, 14u);
    a = (a ^ c) - turned_bits(c, 11u);
    b = (b ^ a) - turned_bits(a, 25u);
    c = (c ^ b) - turned_bits(b, 16u);
    a = (a ^ c) - turned_bits(c, 4u);
    b = (b ^ a) - turned_bits(a, 14u);
    c = (c ^ b) - turned_bits(b, 24u);
    return c;
}

fn turned_bits(bits: u32, by: u32) -> u32 {
    return (bits << by) | (bits >> (32u - by));
}
