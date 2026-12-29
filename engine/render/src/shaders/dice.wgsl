// What each roll of the dice decides. Goes behind `paths.wgsl` and `sampling.wgsl`.

const ROLL_PLACE_IN_PIXEL = 0u;
// Far behind the last number that any surface uses.
const ROLL_SPOT_ON_LENS = 0x10000u;
// How far the path gets until it turns in a cloud: one for every stretch, from here on.
const ROLL_WAY_TO_TURN = 0x20000u;
// A separate draw for choosing between candidates when light leaves the skin.
const ROLL_REPLACE = 0x30000u;

// The others start again wherever a path stops, at a surface or in a cloud.
const ROLL_DIRECTION = 1u;
const ROLL_PLACE_ON_LIGHT = 2u;
const ROLL_LIGHT_AND_END = 3u;
// The first number is for the way through the surface. The second one was needed before that:
// it decides which surfaces the path goes through as if they were not there.
const ROLL_WAY_THROUGH = 4u;
// The second number is for the kind of the ray that asks whether the triangle can be seen.
const ROLL_TRIANGLE = 5u;
const ROLLS_PER_STOP = 5u;
// Light that comes out of the skin of something has not stopped a second time, but needs numbers of
// its own. These are added, behind the last of any stop.
const ROLLS_OUT_OF_SKIN = 0x8000u;

// Mixing the pixel first makes seeds that follow each other as different as any others.
fn dice_of(pixel: u32) -> Dice {
    return Dice(slice.sample, mix_bits(mix_bits(pixel) ^ view.seed));
}
