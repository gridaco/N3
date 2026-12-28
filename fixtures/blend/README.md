# Find where a Blender scene changes on the way to N3

Use these seven cases to track a specific feature across an export. A successful
run means there is evidence to inspect. It makes no general claim about importing
Blender scenes or matching their finished pictures.

Start with the named object or material in `subjects`. Compare Blender's render
evaluation with the authored USD. Then compare that file with what N3 read and
drew. The [existing USD comparison](../../engine/README.md) can test a USD file
on its own. The Blender step adds the source evidence needed to tell a missing
export from an unsupported N3 feature.

| Question                                | Evidence to check                                                  | Example                                                |
| --------------------------------------- | ------------------------------------------------------------------ | ------------------------------------------------------ |
| Did Blender evaluate the feature?       | Objects, modifiers, driver warnings and frames                     | Pudding changes shape as the simulation advances.      |
| Is that result in USD?                  | Prim type, points, transforms, material bindings and shader inputs | The flower indices outnumber the positions on disk.    |
| Did N3 consume it?                      | Imported geometry, selected shader and diagnostics                 | N3 now reads all 312,215 cattle strands from USD.      |
| Which rendering step changed the image? | Source render, compositor taps, translator notes and N3 result     | OVERGROWN's paint filtering happens in the compositor. |

A pixel difference alone cannot assign responsibility. Use the small controls
below to isolate a cause, or leave the difference unresolved. Preserve a tiny
regression case for a confirmed defect.

[The manifest](provenance.json) pins seven [Blender demos](https://www.blender.org/download/demo-files/),
including the exact upstream file, credit, license, ZIP member, scene, camera and frames.
Only the developer tools need Blender. N3 opens the exported USD.

## Run a comparison

On an Apple silicon Mac, run these from the top of the checkout. Setup installs the
[pinned Blender](../../engine/compare/get_blender.py) in the ignored cache and prepares
the engine. Only setup and the explicit fixture downloads need the network.

```sh
just engine setup
just fixtures blend-classroom blend-flowers blend-fur blend-pudding
just engine blend blend-classroom blend-flowers blend-fur blend-pudding

# Repeat a single comparison with the same verified file.
just engine blend blend-classroom
```

With no IDs, `just engine blend` runs the four above. The larger files require a name
for both steps. Allow several GB for each run with its textures and captures. Charge
alone reached a 39 GB process footprint on an M2 Ultra.

```sh
just fixtures blend-overgrown
just engine blend blend-overgrown

just fixtures blend-charge blend-dogwalk
just engine blend blend-charge blend-dogwalk
```

The [downloader](../../tools/fixtures.py) checks the size and SHA-256 of each input,
including on reuse. A ZIP stays intact in `.cache/fixtures/<id>/`. The runner checks
each digest again, lists unavailable files, continues through the remaining scenes
and exits unsuccessfully if any run is incomplete. It builds the comparison tool
with Cargo offline. Each Blender process starts with factory settings, no automatic
script execution and offline mode. An original file is never saved.

## Read a run

Open `.cache/engine/blend/<id>/report.json`. Its `evidence` field names a new directory
for that run. Earlier runs stay available, including partial runs. Keep downloads,
exports, caches and pictures out of Git and LFS.

- `measured` means the requested steps finished. A missing feature is a result.
  For `incomplete`, check `errors` and the step logs. The sheet labels missing images.
- `source` records the Blender version, evaluation, camera, warnings and exporter settings.
  `blender.json` has the source objects, graph summaries and render dependency graph.
  An unresolved path can be dormant. A missing linked library and a driver blocked by
  script restrictions are separate findings.
- `scene.usdc` and its neighboring assets are the handoff. Blender writes both
  MaterialX and USD Preview Surface networks where possible. `usd.json` comes from
  OpenUSD in Blender's Python, before either renderer reads the file.
- `subjects` joins the named Blender objects to USD paths, bindings, N3 geometry,
  selected surface identifiers, diagnostics and center hits. Point hashes compare
  local float32 coordinates in order. They do not test transforms or topology.
  `read-<frame>.json` is the full N3 inventory. `picture-<frame>.json` records
  the draw and camera visibility. `findings` separates the stages of loss.
- `sheet.png` applies the same clipped linear Rec. 709 to sRGB conversion at 0 EV
  to all the linear EXRs. `measurements` gives scene-linear luminance and mean
  absolute RGB differences, before display clipping. Crops use original pixels
  measured from the top left. Where available, `finished.png` separately preserves
  Blender's own display settings.
- Timings in `steps` are wall time per process. RSS and peak footprint are separate
  byte counts from macOS `time -l`. `n3.first_rgb_seconds` starts after request
  resolution and includes device creation, loading and the first complete RGB readback.
  The inventory may have warmed the file cache.

## What the seven scenes showed

The linked sheets and measurements are from qualification with Blender 5.3.1.
They record the initial behavior of those builds. Follow the
[engine's evidence rules](../../engine/AGENTS.md#what-decides-whether-a-picture-is-right)
when attributing a difference.

| Demo and evidence                                                                      | What to look for                                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| -------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| [Classroom](https://github.com/gridaco/n3/issues/18#issuecomment-8151631701)           | A renders the original in Cycles. B uses our Cycles translator on the USD. C uses N3 on that same file. All use the active camera, frame 1, 640 × 360, 64 samples, 16 bounces, no compositor or denoiser. Follow the sky warning, ceiling lights, window portal and blackboard. A→B includes the translator.                                                                                                                                                                                  |
| [Flower Scattering](https://github.com/gridaco/n3/issues/18#issuecomment-8151631701)   | Compare evaluated copies against prototype indices **and** positions. The first export had 325 flower indices beyond the 113,841 positions. Look for separate meshes before concluding that copies vanished.                                                                                                                                                                                                                                                                                  |
| [Animal Fur Examples](https://github.com/gridaco/n3/issues/18#issuecomment-8151631701) | The original run found 312,215 Highland Cattle strands in USD that N3 could not draw. N3 now draws them. Both USD readers show the exported magenta base color. See the [hair study](../usd/strands.md) for a separate MaterialX control.                                                                                                                                                                                                                                                     |
| [Jiggly Pudding](https://github.com/gridaco/n3/issues/18#issuecomment-8151631701)      | Step from 0 through 5 in order. The first and last shapes differ in one open N3 scene. Compare the plate instance with the repeated pudding mesh and the separate instancing-on export.                                                                                                                                                                                                                                                                                                       |
| [OVERGROWN](https://github.com/gridaco/n3/issues/18#issuecomment-8151796402)           | The [artist's study](https://studio.blender.org/blog/blender-5-3-splash-screen-study/) guides the inspection at 396. Separate the hidden curve example from the visible fur meshes. Check the spike binding, hat, gouache and brush. Compare the same render at each compositor tap. The pass merge includes denoising. The shadow control changes only brush shadow visibility. A separate N3 picture hides camera-excluded rim lights from primary rays while retaining their illumination. |
| [Charge](https://github.com/gridaco/n3/issues/18#issuecomment-8152089960)              | Follow the archived shot's libraries, lens, skin texture and chosen shader. The one-sample image measures time to a first picture.                                                                                                                                                                                                                                                                                                                                                            |
| [DOGWALK](https://github.com/gridaco/n3/issues/18#issuecomment-8152098532)             | Compare Pinda and the snowman with EEVEE before and after compositing. For each, compare Cryptomatte coverage above 0.5 with N3 center hits. Color means use their intersection. Both silhouettes overlap by over 99%, while the exported color mixes select white.                                                                                                                                                                                                                           |

Run `just engine blend blend-fur` to render all three paths on the same frame at
512 × 512, 64 samples and 16 bounces. The report separates the color exported
by Blender from the strand count and visibility in N3. The controlled material
in `just engine strands blend-fur` leaves these original renders intact.

The first seven runs had unsupported BasisCurves in five scenes, unsupported
`ND_surface` networks in five, USD reference cycles in three, camera-hidden lamps
visible in three, and unsupported height-to-normal nodes in two. A scene counts once
per finding. Blender tracks [mix modes](https://projects.blender.org/blender/blender/issues/167587)
and [MaterialX coverage](https://projects.blender.org/blender/blender/issues/112864).
For [#16](https://github.com/gridaco/n3/issues/16), check whether the delegate receives
the flower transforms, the plate reference and light exclusions before file export.
MaterialX conversion can be shared by both paths.

## Small cases without demo downloads

```sh
just engine blend control control-tiles control-materials
```

These build their own `.blend` files in the run directory. The first checks six
visible meshes, exact exported point arrays, material assignments, camera, area
light, dome and N3 diagnostics. The second adds a packed checker and verifies
the exported texture. The last changes the ring to separate Cycles and EEVEE
outputs and assigns every face of the block to a later slot. Compare against
the first control. In 5.3.1 the ring's MaterialX base color becomes magenta and
the first slot wins on the block. Both changes are present in USD.

The [surface test](../../engine/compare/tests/constructor.usda) isolates the
Classroom window's zero MaterialX opacity, even when another input uses an
unsupported shader. It also checks simple diffuse and emissive surfaces under
a known sky. Run `just engine cycles --lib` to check the Cycles reference.

Ordinary tests use [tiny local inputs](../../tools/tests/test_blend.py) and
[a strand beside a ribbon](../../engine/hydra/src/stage/tests/brush.usda).
They cover bad checksums, unavailable scenes, failed workers, geometry omissions,
unsupported primitives and material fallback without downloading a demo.
[White fiber](../../engine/hydra/src/stage/tests/white-fiber.usda) binds a hair
and a leaf over the same tiny scene for a known light return.
