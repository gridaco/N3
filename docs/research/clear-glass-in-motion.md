# Clear glass in motion

[Issue 12](https://github.com/gridaco/n3/issues/12) asks how close a moving
preview gets to N3's own finished picture. The hard cases are the changing
checkerboard behind the glass, a small bright lamp and the depth of field of
a camera focused on a tumbler. This comparison measures the preview.
A scene can still differ from Cycles even at the end.

## What changed

These measurements compare [db68b92](https://github.com/gridaco/n3/commit/db68b9206fc96d02bdb0ee4e987a5c4f4e1f83a1)
with [dbab161](https://github.com/gridaco/n3/commit/dbab161dba9f3492a5e66dfcd79c6a27e75165df)
on the same [reference Mac Studio](../../TESTING.md#comparing-performance)
with an Apple M2 Ultra and 128 GB, macOS 26.5.1 (25F80), plugged in with
Low Power Mode off. MetalFX was available. All runs used software ray
search, 16 bounces and a 1920 × 1080 window. A moving picture starts
at 960 × 540. In this table each finished reference has 1,024 samples per pixel.

Glass and Drink both met the 0.10 goal in the timed turn. Both also got
faster on this workstation. The original 31 and 19 fps were observations
on an M4 Pro. We used the baseline on the same machine to judge speed.

### Timed turn

| Scene       | FLIP before | FLIP after | fps before | fps after | Sampled frame after |
| ----------- | ----------- | ---------- | ---------- | --------- | ------------------- |
| Glass       | 0.15891     | 0.09594    | 30.49      | 39.00     | 11.971              |
| Drink       | 0.23960     | 0.09910    | 9.84       | 29.07     | 11.868              |
| Artwork†    | 0.14103     | 0.10940    | 33.26      | 54.09     | 11.754              |
| Neon        | 0.09656     | 0.09571    | 35.21      | 35.22     | 12.000              |
| Many lights | 0.09274     | 0.09203    | 57.98      | 56.97     | 10.673              |
| Rooms       | 0.11182     | 0.11018    | 54.99      | 45.12     | 11.215              |
| Rare looks† | 0.10351     | 0.07416    | 28.47      | 54.00     | 11.891              |
| Ball chart† | 0.10031     | 0.07193    | 41.66      | 58.04     | 11.975              |
| Chess set†  | 0.24341     | 0.08497    | 34.30      | 40.08     | 11.464              |

† The old window sometimes showed the previous picture even though the
scene had moved. In these four cases the new pose had zero samples. Every
new row had a sample in every pixel. The fixed comparisons below avoid
giving the filter credit for correcting this scheduling problem.

The picture of the clear sphere keeps the bent checkerboard. Some fine
squares are still lost below the equator. The frosted sphere is patchier
than the reference. The lamps in Drink keep their round shapes. The rim
and base have noise and occasionally a bright speck.

The usual window test also asks about opening and settling, objects within
the image, and 30 pictures a second in every scene. It still returned 1.
In this run Drink fell just short of 30. One second after a jump, Glass
scored 0.076 and Drink 0.120 against a separate 0.05 goal. The moving
scores of Artwork and Rooms are still above 0.10. In Rooms the darkest
outlier was 17% below the reference on one wall.

### Speed over repeated turns

A single two-second run is short. Repeat it twelve times per version on
the two optical examples and on the three scenes with unchanged input
to the filter. Give each scene 1.25 seconds to settle before a turn.
Alternate between builds in groups of three turns, in the order ABBA
then BAAB, with A at the old revision. Here are the arithmetic means
and the ranges of all the individual rates.

| Scene       | Before (fps) | After (fps) | Before range | After range |
| ----------- | ------------ | ----------- | ------------ | ----------- |
| Glass       | 31.10        | 39.32       | 29.32–34.15  | 38.38–39.98 |
| Drink       | 12.15        | 30.27       | 10.49–16.11  | 25.77–31.96 |
| Rooms       | 51.34        | 50.14       | 42.83–56.98  | 46.22–53.57 |
| Many lights | 57.52        | 55.87       | 54.92–58.98  | 53.08–58.62 |
| Neon        | 34.41        | 35.91       | 33.00–36.93  | 34.03–37.37 |

Glass averaged 26% more new pictures per second and Drink 149% more.
Both improved in all four adjacent pairs of blocks, whichever build ran
first. For each, the slowest new turn was faster than the fastest old one.
Rooms averaged 1.20 fewer pictures a second and Many lights 1.65 fewer.
Their ranges overlap and the direction varied by pair. The new enlargement
pass does extra work even in those scenes to keep small bright lights.
In 9 of the 60 old pictures sampled during these turns, the window had
yet to draw the requested pose. In the new set it had drawn all 60.

### Matching the inputs

A timed turn can reach a different scene time in each run. Even at a fixed
time, the window rotates through 32 positions inside a pixel. A different
number of pictures before the measurement changes the rays that arrive
there. To compare like with like, start a fresh window and take 12, 14 or
16 steps to frame 12 on the same cosine curve. Wait for the GPU to finish
each step. Use the display exposure from the end of the timed comparison.

The recorded times, subpixel offsets and sample counts matched at every
step in all 27 pairs. The last three columns show the new individual scores.

| Scene       | Mean FLIP before | Mean FLIP after | 12 steps | 14 steps | 16 steps |
| ----------- | ---------------- | --------------- | -------- | -------- | -------- |
| Glass       | 0.16407          | 0.09736         | 0.09908  | 0.09760  | 0.09541  |
| Drink       | 0.23117          | 0.09864         | 0.09956  | 0.09775  | 0.09862  |
| Artwork     | 0.11323          | 0.10926         | 0.10949  | 0.10879  | 0.10949  |
| Neon        | 0.09834          | 0.09826         | 0.09911  | 0.09864  | 0.09702  |
| Many lights | 0.09890          | 0.09755         | 0.09864  | 0.09829  | 0.09573  |
| Rooms       | 0.11933          | 0.11785         | 0.11776  | 0.12130  | 0.11449  |
| Rare looks  | 0.10296          | 0.07729         | 0.07842  | 0.07734  | 0.07610  |
| Ball chart  | 0.09575          | 0.07416         | 0.07474  | 0.07409  | 0.07364  |
| Chess set   | 0.11112          | 0.08767         | 0.08882  | 0.08762  | 0.08656  |

The averages improved across the set. Treat the tiny change in Neon as
a tie. Its input, like the inputs for Rooms and Many lights, was bit for
bit the same before filtering. Even at the same final pose individual
pictures can score worse. A faster turn with nine steps reached 0.10273
on Glass and 0.10120 on Drink.

In another run, the clock set the speed again. Each version took three
two-second turns per scene. After each timed turn a separate 14-step
move ended at the original camera. At that camera's own exposure, Glass
averaged 0.16339 before and 0.09770 after. Drink averaged 0.22684 and
0.09530. Over those three pairs the mean linear luminance of Glass went
from 6.11% below the reference to 2.10% below it. Drink went from 55.45%
below to 0.93% below. Those percentages include very bright lamps,
before the display clips them. They describe this run, with this camera
and chip. They can differ markedly from a comparison of individual
objects or the original measurements in the issue.

### What improved inside each picture

The same 27 comparisons also let us look inside the mean. Compute FLIP
over the full window first, then average just the values in each box.
Use pixel coordinates from the top left, excluding the right and bottom
edges. These boxes stay fixed at frame 12. They include some background.

| Detail                | Left, top to right, bottom | Before  | After   |
| --------------------- | -------------------------- | ------- | ------- |
| Glass, clear sphere   | 4, 265 to 524, 796         | 0.25613 | 0.14078 |
| Glass, frosted sphere | 528, 367 to 970, 831       | 0.18457 | 0.15944 |
| Glass, green block    | 1060, 260 to 1440, 800     | 0.34314 | 0.14168 |
| Glass, pane           | 1490, 140 to 1920, 974     | 0.23678 | 0.11980 |
| Drink, tumbler        | 688, 240 to 1232, 880      | 0.25364 | 0.20737 |
| Drink, upper lights   | 0, 0 to 1920, 230          | 0.21408 | 0.02086 |
| Drink, marble         | 158, 655 to 499, 1007      | 0.24059 | 0.14687 |
| Drink, candle         | 1250, 255 to 1680, 681     | 0.35345 | 0.13861 |

The largest improvement in Drink is in the out-of-focus lights. Look at
the tumbler separately to see what a whole-picture score can hide.

### Finished pictures

The finished 1,024-sample EXR at frame 12 matched its original byte for byte
in **all nine scenes**. The check also compared the bits of every floating-point
channel before display conversion.

The reference itself has noise. At frame 12, the difference between
1,024 samples and 8,192 samples was 0.03319 for Glass and 0.04668 for Drink.
With the end exposure and the same three live pictures from a separate
12, 14 and 16-step run, the differences from the longer render were
0.09195–0.09569 and 0.08988–0.09229 respectively. FLIP is nonlinear.
Subtracting the difference between references from the preview score
would give a misleading answer.

### The Drink film

The live recording drew 28.125 new pictures per second during a 1.6-second
turn. We compared the first 1.4 seconds of motion, all 42 consecutive
pictures numbered 31–72. Five repeat an earlier pose. The excerpt ends at
the last reference that had finished when we stopped the offline pass.
It excludes the holds and the final six display slots of motion. Each
reference has 1,024 samples per pixel at the displayed camera time.
The measurements use the original 1920 × 1080 PNGs before video encoding.

| Pictures                    | Count | Mean FLIP | 95th percentile | Maximum | At or below 0.10 |
| --------------------------- | ----- | --------- | --------------- | ------- | ---------------- |
| First showing of each pose  | 37    | 0.09874   | 0.10186         | 0.10212 | 24               |
| All displays in the excerpt | 42    | 0.09872   | 0.10184         | 0.10212 | 28               |

The mean meets the goal. **Individual poses can exceed it.** The maximum
was picture 61. From there through picture 72 each new pose scored above
0.10. Over the 37 distinct poses the tumbler box averaged 0.20733 and
the upper lights 0.02217. The rim and foot remain noisy. A single bright
path can also put a brief colored disc on the marble.

These are additional checks on a different move from the timed turn.
The [playback command](#watch-the-same-poses-side-by-side) below finishes
every reference if left to run. The exact times depend on the machine.

## Repeat the comparison

After [setup](../../CONTRIBUTING.md), use a Mac with MetalFX temporal denoising
and run one job at a time from the root. Keep other GPU work out of a timing
run. Record the commit, Mac, OS and power mode. Run the same commands before
and after a change. Keep each set of files in its own directory.

The two glass examples use files in this repository. To run all nine,
[fetch the Open Chess Set](../../fixtures/usd/README.md#downloads) once in
the checkout with the script. The comparison does not download anything.
It checks for the stage before starting, then writes `summary.json` plus a
sheet and measurements for each scene. A failing comparison still leaves
the other scenes to run.

```sh
just fixtures chess-set
just engine turns .cache/engine/glass-study
```

For the baseline, keep a separate checkout of this revision for its stages
and script. From the older checkout, set `study` to that newer checkout's
absolute path. This runs the older binary on the same inputs.

```sh
export CARGO_TARGET_DIR="$PWD/engine/target"
just cargo build --locked --release -p n3-compare
python3 -B "$study/engine/compare/turns.py" --out .cache/engine/before
```

For just one scene, use the same options as the [nine runs](../../engine/compare/turns.py).

```sh
just engine compare live fixtures/usd/n3/glass-moves.usda \
    --frame 0 --to 24 --size 1920x1080 --samples 1024 --out .cache/engine/glass-only
```

The [two inspector examples](../inspector.md) and the other seven small
overlays preserve the stage camera's transform and add a turn about Y,
from −15° to +15°. Frame 12 gives the original camera. Run `python3 engine/compare/turns.py`
without arguments to list the paths. The script writes the seven overlays
to the cache and leaves the source scenes alone.

The [two readers](../../engine/hydra/proof/compare.py) agreed on all
45 snapshots of these 18 stages. For each reader the camera at frame 12
matched the still exactly. The end poses rotated the center and both
camera axes by the expected angles. The lens and other settings stayed
the same. To check both readers, include the nine stills and the nine
turns.

```sh
python3 -B engine/compare/turns.py | xargs just engine proof --moments 3 \
    fixtures/usd/n3/{glass,drink,artwork,neon,many-lights,rooms,rare-looks,ball-chart,chess-set}.usda
```

[The window test](../../engine/compare/src/live.rs) takes two seconds to
turn there and back. The speed counts new quick pictures. A screen refresh
that repeats one does not count. At about half a second, near the fastest
part of the turn, it takes a picture. Only after timing does it trace the
finished view at that exact scene time. The last pose sets the display
exposure for both. The full-size `moving.png` and `finished.png` are the
exact inputs to FLIP. The matching row of `sheet.png` includes a close-up.
Use these fields of `numbers.json` to check the run.

- `pictures_a_second` measures the rate over the turn.
- `on_the_way_frame` is the sampled time. It can differ between runs.
- `on_the_way.visible` is mean [FLIP](../../engine/compare/src/visible.rs)
  of the two displayed images. Compare the unrounded number with 0.10.
- Check `on_the_way.samples` and `on_the_way.drawn` for an older picture
  or a different resolution. Check `on_the_way.worst_object` for a local
  brightness error and `problems` and `leaves_out` for missing effects.

The command can exit with status 1 even when the motion comparison passes.
It also checks how the view opens, the time after a jump, individual objects
and a general 30 pictures per second. A status of 2 means it could not run.
EEVEE appears separately on the sheet. Its picture never enters this score.

### Check just the speed

Use the [same machine for both builds](../../TESTING.md#comparing-performance).
After setup, this check needs no downloads. Run it in a new folder.

```sh
just engine turns .cache/engine/glass-speed --speed
```

The command alternates Glass and Drink three times. It uses four samples
**only for the finished views**. The window runs before any of them are
traced, so the live work and timing are the same. Four samples leave too
much noise in the reference. Use the full run for image quality.

Keep `summary.json` with the commit and power mode. It records the chip and
macOS version where available, each unrounded rate, the sampled frame,
its resolution, sample count and any reported problems or omissions.
Each `exit` still belongs to the full comparison of that scene, including
its noisy four-sample references. In speed mode the command itself returns
1 for a stale or unexpected preview, missing effects or reported problems,
and 2 for a missing comparison. A zero status means six valid measurements.
To time an older build, follow the [baseline instructions](#repeat-the-comparison)
above and add `--speed` to the Python command. Alternate builds and compare
each scene with its own earlier rate. A single run cannot establish a speedup.

## Watch the same poses side by side

```sh
film=.cache/engine/glass-study/turn
just engine compare play fixtures/usd/n3/drink-moves.usda \
    --frame 0 --to 24 --seconds 1.6 --size 1920x1080 --samples 1024 \
    --finished --out "$film"
```

[Playback](../../engine/compare/src/live/play.rs) keeps 30 pictures per
second including a second at rest on each end. `shown_frames` records the
scene time on screen for every numbered PNG. A held frame can occur several
times. Before the first picture the value is null. With `--finished` the
second pass traces the poses in that list into `finished/`, reusing
consecutive repeats. A camera with changing exposure keeps the setting that
belonged to each displayed pose. Both sides use one display exposure.

In `finished/numbers.json`, each entry of `pairs` gives the PNG number,
scene time and mean FLIP of those two PNGs. The pictures at rest can get
better even while their scene time stays the same. The comparison is null
before the first picture. This record covers the entire film, separately from
the timed turn above. The offline pass takes much longer than playback.

Use a fresh output directory for each run. With FFmpeg including `drawtext`,
make a side-by-side copy at half size.

```sh
ffmpeg -v error -framerate 30 -start_number 1 -i "$film/%04d.png" \
    -framerate 30 -start_number 1 -i "$film/finished/%04d.png" \
    -filter_complex "[0:v][1:v]hstack,scale=1920:540:flags=lanczos,pad=1920:600:0:60:color=0x161719,drawtext=font='Arial':text='N3   /   Live':x=24:y=16:fontsize=24:fontcolor=white,drawtext=font='Arial':text='N3   /   Finished':x=984:y=16:fontsize=24:fontcolor=white" \
    -shortest -c:v libx264 -crf 15 -pix_fmt yuv420p -movflags +faststart "$film/pair.mp4"
```

## How the preview works

[Apple's MetalFX guidance](https://developer.apple.com/videos/play/wwdc2026/359/)
and [NVIDIA's discussion of reflected surfaces](https://developer.nvidia.com/blog/?p=19536)
suggest following light beyond a mirror. N3 needs the front surface too.
The inspector can select a window even when it shows a room behind it.

1. [The live client](../../engine/live/src/clean.rs) asks the shared renderer
   for optical guides on the small picture when MetalFX is available.
   Matte scenes without a lens keep the cheaper surface guides. `LivePicture`
   defaults to the original guides. If the moving filter is unavailable,
   the live path traces the camera lens. Showing the noise of an active
   filter shows its actual input.
2. [The renderer](../../engine/render/src/shaders/guides.wgsl) keeps the
   location, picking, motion, depth and normal at the front. The colors
   follow a nearly pure polished reflection or refraction up to the first
   rough surface or the sky. Glass can still reflect instead of transmitting.
   The guide flags a reflection when refraction was also possible.
   It reports how far the light traveled beyond the front. This is
   useful when the front is in focus and its contents are far behind it.
3. [A sharp path](../../engine/render/src/shaders/optical.wgsl) finds lights
   along the ray itself. For a plain glass front, the spare shadow ray checks
   the reflected direction. The renderer adds the known Fresnel reflection
   only when unobstructed and counts it once. For a small round light in
   empty space, the overlap of two discs estimates the fraction of the lens
   opening that sees it. This is a first-order approximation. A curved glass
   can distort the footprint, and one ray cannot tell how visibility varies
   across it.
4. [The spatial filter](../../engine/denoise/src/moving/calm.metal)
   separates known highlights, checks a short history against color and
   depth, and fits light locally against the guide colors. A reflection
   adds light even over a black square. Dividing everything by the color of
   that square would make a halo. The fit allows an offset in each channel.
   A single bright path can be either noise or much of the light on a
   rough surface. At a wide blur the lens spreads that light across many
   pixels. The filter allows more through in proportion to the disc's area.
   It can still miss a narrow caustic or let a bright spot survive.
   At a cut the filter forgets both its small history and the scaler's.
   A moving mirror can show detail with very different motion from its
   front, so the [reactive mask](https://developer.apple.com/documentation/metalfx/mtlfxtemporaldenoisedscalerbase/reactivemasktexture)
   asks MetalFX to rely less on its previous picture there. [The final pass](../../engine/denoise/src/moving/programs.rs)
   combines that result with the current light, undoing the shift of the
   camera sample within the pixel before it blends.
5. For a perspective lens, first visibility is through the pinhole.
   [The lens filter](../../engine/denoise/src/moving/lens.metal) averages
   linear light after noise removal. A point at depth `z` covers a radius
   proportional to `abs(1/z − 1/focus)`. Nearer objects can spread over
   sharp ones. In a group of four by four pixels, a small lamp and its
   background can need very different radii. Keep two layers across such
   an edge and count each pixel separately at the rim. The preview
   caps the radius at 48 input pixels. The pinhole cannot reveal a background
   hidden behind an out-of-focus object.

The quick picture also has limited time to follow light through a cloudy
solid or below the skin of a surface. It allows up to four turns in a cloud.
In scenes with either effect it shares twelve rounds of work between these
events and surface bounces. A path still unfinished at that point contributes
the light collected so far. When light leaves the skin, the renderer can
choose among four lamp samples before spending one shadow ray. The
probability of the choice enters its weight. Each decision to replace a
candidate uses a separate random dimension. Taking consecutive points of
one Sobol sequence for these decisions biases the choice. With equal
weights the third candidate could win a third of the time. [The sampling
test](../../engine/render/src/renderer/sampling.rs) checks the fraction
for each candidate with both equal and unequal weights.

The large picture and film renderer keep their usual sampling, visibility
and lens. [Known answers](../../engine/render/src/renderer/tests/guides.rs)
cover the sharp input, a bent or reflected guide, the brightness of a glass
reflection, and a lamp partially covered by the aperture. [Filter
tests](../../engine/denoise/src/moving/tests.rs) check light, disc extent,
occlusion and cuts.

For example, on a wall lit by a small lamp, let one sample in each
ten-by-ten square return 101 units of light and the other 99 return one
each. A wide lens should show two units on average. Clipping rare paths
before applying the lens gave 1.70 on this test. The test measures an
interior region so that the result does not depend on guessing what the
camera saw outside the picture.

A small, directly visible lamp gives a second check. Put 128 units in one
pixel on a wall of 0.25 units, then double both dimensions. The lamp should
add four times the input surplus above the wall, summed across its image.
Interpolating compressed values and then undoing the compression returned
only 0.55% of that light. The last pass now interpolates the current
picture in linear light. For bright highlights this estimate gradually
takes over from the scaler, even in scenes without glass. With lamps one,
two and four input pixels wide the result is within 2% of the expected sum.

A bright point on the rim shows the limit of this test. In one frame a
single path returned 93 units of red while its eight neighbors each returned
less than one. Clipping such peaks more aggressively can hide the specks.
In a separate test on the three matching Drink poses, asking for a bright
neighbor removed the spots but lost 8% of the light in a crop around the
glass, compared with 2.7% here. Mean FLIP rose from 0.09864 to 0.10269.
The preview keeps the light in this case.

## When the next picture can start

A previous picture can leave room for only a few thousand paths. Starting
with that small remainder can cost another full set of passes. For optical
previews [the scheduler](../../engine/render/src/picture/pace.rs) waits for
room to finish the sample or to submit as large a slice as it could on an
idle card. An idle card always makes progress. When a single sample takes more than
half the usual 25 ms, [the window budget](../../engine/render/src/live.rs)
allows two pictures to queue within the existing 60 ms limit. This changes
neither the limit per slice nor a budget set by the caller.

A pose is ready to change again only after all its pixels are at least on
their way. A pose that could not yet submit any work keeps its place.
Previously it could be skipped and the window could show the last picture
while measuring the next one.
