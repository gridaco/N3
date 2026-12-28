# Leaves, hair and ropes

These checks separate the shape described by a file, the scattering of light at
that shape and what survived export. [Issue 14](https://github.com/gridaco/n3/issues/14)
has the comparison images. No downloaded assets or generated pictures live in Git or LFS.

## Reproduce the comparisons

From the repository root on a Mac with Metal, after [setup](../../CONTRIBUTING.md),
download only the inputs you want. The render commands use the verified cache offline.

```sh
just fixtures fern_02 potted_plant_02 dandelion_01 ship_pinnace
just engine strands
just fixtures blend-fur
just engine blend blend-fur
just engine strands blend-fur
```

The first study defaults to the four Poly Haven files. A list of IDs selects
individual cases. The fur study uses the latest measured [Blender export](../blend/README.md)
on disk. It checks the input hash, active camera and strand counts. Both studies
use the same comparison binary, pinned Blender 5.3.1 and OpenUSD Python.
Ordinary tests download nothing.

To reproduce the **Before** column, build the comparison binary from the parent
revision in another checkout. Keep the old and new binaries separate.

```sh
git worktree add --detach ../n3-before-strands 2d6ed63
(cd ../n3-before-strands && just engine setup && just engine compare --help)
before="$PWD/../n3-before-strands/engine/target/release/n3-compare"
just engine strands --before "$before" fern_02 potted_plant_02 dandelion_01 ship_pinnace blend-fur
```

The command prints a fresh directory under `.cache/engine/blend/strands/`.
For each subject, inspect `sheet.png`, `report.json`, `observed.json` and `read-1.json`.
The reports keep the selected materials, omitted features, center hits, linear-light
measurements, timings and memory. Each case keeps its layer, inventory, EXRs,
preview moves and worker logs. A missing input or failed draw makes the command
fail after the remaining subjects run.

Pass that printed directory to `just engine inspect-strands <directory>`.
This opt-in replay opens each prepared stage in the offscreen inspector,
clicks the visible leaves, both ropes and the fur, checks the selected paths
and warnings and writes `inspector-*.png` beside the corresponding USD file.
It also checks the replacement fur material when present. It needs no network.

The [study layer](../../engine/compare/blend/stage.py) adds a camera and lights
over each Poly Haven file. It leaves the original materials and relative texture
paths in place. Within one comparison all renderers use the same USD stage, frame,
camera and path budget. Stills are 512 × 512, 16 bounces, 64 samples per pixel,
with 256 samples for the Chiang control. No denoising or compositor. Measure the
linear Rec. 709 EXRs before converting to display sRGB at zero exposure.

## Known answers

- [Ray tests](../../engine/render/src/trace/tests/curves.rs) use a cylinder, a
  taper and round ends. They check depths, misses, separation between strands,
  mirrored scale, fine widths at a distance and a group larger than a tree block.
- [Stage tests](../../engine/hydra/src/stage/tests/curves.rs) check the authored
  diameter, basis, end conditions, color interpolation and changes over time.
  The independent `just engine proof` reader checks the museum's linear wires
  against USD, including counts, bounds and diameters.
- [Light tests](../../engine/render/src/renderer/tests/curves.rs) cover shadows
  from a strand hidden from the camera, opacity, absorption, a nonabsorbing strand
  and a tuft of 18 under a uniform white sky. Every pixel should return white.
  A [separate integral](../../engine/render/src/renderer/tests/materials.rs)
  checks the response and sampling density from four viewing directions.
- [White fiber](../../engine/hydra/src/stage/tests/white-fiber.usda) gives the
  strand in [brush](../../engine/hydra/src/stage/tests/brush.usda) a Chiang
  material and the ribbon a half-reflecting, half-transmitting surface.
  Both should disappear against a white sky while retaining depth and object IDs.
  Run `just engine test` for N3 and `just engine cycles --test drawing` for Cycles.

## What the file can say

[USD BasisCurves](https://openusd.org/release/api/class_usd_geom_basis_curves.html)
use **diameters**. N3 takes round linear curves and cubic Bézier, B-spline
and Catmull–Rom curves. It supports nonperiodic and periodic curves and pinned
B-spline and Catmull–Rom ends. Widths may be constant, uniform, vertex or varying.
A zero tip is valid. Missing widths, mismatched arrays, unsupported basis or wrap,
and oriented ribbons with normals are reported with the prim path. The renderer
intersects round segments. The adapter approximates each cubic span with up to
32 segments using curvature and radius. The independent Cycles translator uses
Blender's thick curves with 32 linear pieces per Bézier span and four per spline
span. It reports unsupported wraps, including periodic curves.

For [MaterialX](https://github.com/AcademySoftwareFoundation/MaterialX/blob/main/documents/Specification/MaterialX.PBRSpec.md)
`ND_surface`, N3 follows the connections and removes inactive branches. It can
place an isotropic reflective GGX dielectric over a smooth diffuse or subsurface
base, mix in or add diffuse transmission, and mix that sum with a plain diffuse
backing. A mix weights both branches. Addition retains both. Cutout opacity and
uniform emission remain separate. Unrecognized active stacks fall back as a
whole and the inspector names the problem. `ND_chiang_hair_bsdf` uses the
[fiber model](https://github.com/AcademySoftwareFoundation/MaterialX/blob/main/documents/Specification/MaterialX.PBRSpec.md#chiang-hair-model)
with reflection, transmission, internal reflection and the remaining higher
orders. The adapter also handles roughness, pigment and color conversions.

## What changed

The four USD scenes and 43 texture files are [pinned by URL and hash](polyhaven.json)
under [Poly Haven's CC0 terms](https://polyhaven.com/license). The leaf rows below
show the increase in mean crop luminance when the translucent weight is restored
from zero. Opacity, normals, camera and lighting stay fixed.

| Subject and credit                                                                   | Crop (x, y, side) |      N3 |  Cycles |
| ------------------------------------------------------------------------------------ | ----------------- | ------: | ------: |
| [Fern 02](https://polyhaven.com/a/fern_02) by Rob Tuytel and Rico Cilliers           | 38, 172, 182      | 0.01386 | 0.01382 |
| [Potted Plant 02](https://polyhaven.com/a/potted_plant_02) by Rico Cilliers          | 186, 40, 164      | 0.07768 | 0.07760 |
| [Dandelion 01](https://polyhaven.com/a/dandelion_01) by Rob Tuytel and Rico Cilliers | 64, 289, 155      | 0.02262 | 0.02258 |

The fern and dandelion mix reflection and transmission. The potted plant adds
them, then mixes with a white diffuse lobe named “Transparent” in the file.
That label does not turn it into a cutout. The two readers use different
dielectric implementations, normal handling and random samples. On the three
crops their measured gains differ by less than 0.4%.

**Dandelion head.** The flower stays brighter in Cycles. The chosen mesh has
6,132 boundary edges. A subsurface walk expects to leave through a wall of the
same object. On open petals, a path can miss that wall. N3 reports this risk.
[Blender also warns about holes](https://docs.blender.org/manual/en/5.0/render/shader_nodes/shader/principled.html).
Two controls isolate that layer in the flower crop at (208, 74), side 112.
One selects the existing diffuse branch under the shine. The other selects
only the translucent branch. Neither changes the coverage map.

| Mean linear luminance in the flower crop |      N3 |  Cycles |
| ---------------------------------------- | ------: | ------: |
| Authored layers                          | 0.08864 | 0.14265 |
| Diffuse in place of subsurface           | 0.08297 | 0.08349 |
| Translucent only                         | 0.11941 | 0.11895 |

Both controls bring the two means within 1%. The open-edge warning appears
on five plant meshes with the authored material and disappears in both controls.
This localizes the larger difference to subsurface transport. The two renderers
do not give a reliable physical answer for the interior of an open petal.

**[Ship Pinnace](https://polyhaven.com/a/ship_pinnace)** by James Ray Cock,
Rico Cilliers, Nicolò Zubbini and Yann Kervran. Each anchor rope is a four-point
Bézier with varying widths `[2, 2]` at one meter per unit, a 0.698 m chord and
no bound material. Both readers therefore draw large white rounded ends.
The two paths cover 4,826 and 4,819 pixel centers. A separate rigging mesh,
`Cylinder_018`, still reports unreadable bone influences.

At an experimental diameter of 6 cm, the ship meshes hide both strands in this
view. The two width controls hide the same meshes to let the camera see each
strand at both diameters. Only the width changes between the controls.
Each isolated rope covers 8,714 pixel centers at 2 m and 85 at 6 cm.
The full ship retains its authored geometry.

**[Animal Fur Examples](https://www.blender.org/download/demo-files/)** by Simon
Thommes, Blender Studio, CC0. Highland Cattle exports 312,215 pinned Catmull–Rom
strands and 7,180,945 controls. N3 builds 19,707,260 segments. The original
Blender picture has brown fur. The exported MaterialX OpenPBR base color is
literal magenta `(1, 0, 1)`, which both USD readers reproduce. Before this change
only the backing showed. Now 262,140 of 262,144 center rays hit fur. The Cycles
translator reports an unused tangent on the isotropic backing.

The **Chiang control** changes only the fur material. Absorption is
`(0.11, 0.29, 0.5)`, cuticle input 0.515, longitudinal and azimuthal controls
0.32 and 0.31. Both readers receive these values. The Cycles node ties the
three roughness pairs to its two artist controls. N3 accepts separate pairs.
Mean luminance was 0.03819 in N3 and 0.03875 in Cycles. Sampling noise,
centerline approximation and the treatment of rays leaving a fiber affect
individual pixels. This control demonstrates scattering on the full geometry.
It does not recover the original Blender shader. The visible spikes in
[OVERGROWN](https://github.com/gridaco/n3/issues/18#issuecomment-8151796402)
arrive as meshes and have separate export losses.

## Cost of the full fur scene

Release build, Apple M2 Ultra, 128 GiB, macOS 26.5.1. No strand subsampling.
`LivePicture` draws a 256 × 256 quick picture in a 512 × 512 view with 16 bounces.
Pan by 1% of the window for three moves, then return in three. Time includes all
advances through GPU completion and RGB readback for a non-provisional picture.
The median excludes the first view. Scene opening measures the adapter and
renderer setup after the comparison tool has read the camera. Peak footprint
is the preview process's macOS `time -l` measurement in decimal GB. This is
an offscreen timing without the window, temporal processing or denoising.

| Material         | Scene open | Median move | Peak footprint |     Still drawing time |
| ---------------- | ---------: | ----------: | -------------: | ---------------------: |
| Exported OpenPBR |     1.29 s |    169.0 ms |        4.14 GB |   40.9 s at 64 samples |
| Chiang control   |     1.28 s |    170.5 ms |        4.15 GB | 156.4 s at 256 samples |

These are the final run's readings. Across three runs of both materials,
the median move ranged from 168.8 to 170.9 ms and peak footprint from 4.12 to
4.79 GB. The first view took another 369 ms for OpenPBR and 358 ms for Chiang
after scene setup in the final run.

The [segment tree](../../docs/architecture/architecture.md#round-curves-and-layered-materials)
keeps the full data set in reach. At roughly six completed pictures per second
there is still a visible delay during navigation.
