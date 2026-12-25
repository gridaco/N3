// What each roll of the dice decides. Goes behind `paths.wgsl` and `sampling.wgsl`.

const ROLL_PLACE_IN_PIXEL = 0u;
// Far behind the last number that any surface uses.
const ROLL_SPOT_ON_LENS = 0x10000u;

// The others start again at every surface that a path meets.
const ROLL_DIRECTION = 1u;
const ROLL_PLACE_ON_LIGHT = 2u;
const ROLL_LIGHT_AND_END = 3u;
// The first number is for the way through the surface. The second one was needed before that:
// it decides which surfaces the path goes through as if they were not there.
const ROLL_WAY_THROUGH = 4u;
const ROLL_TRIANGLE = 5u;
const ROLLS_PER_SURFACE = 5u;

// Mixing the pixel first makes seeds that follow each other as different as any others.
fn dice_of(pixel: u32) -> Dice {
    return Dice(slice.sample, mix_bits(mix_bits(pixel) ^ view.seed));
}
