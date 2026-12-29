# The N3 engine 0.1.0

A 3D renderer for creative tools and an experimental USD inspector. It follows light
the way it travels, and its finished pictures should be true to the file and to how light
behaves. We check them against known answers first. Cycles, the renderer in Blender, gives us a
second opinion. The picture follows the camera and gets sharper when you stop.

The [Mac app](macos/README.md) and [Rust renderer](../README.md#use-the-renderer-in-rust)
live in this workspace. The renderer takes evaluated scenes. OpenUSD belongs to the adapter.

![The same room twice: a red wall, two white boxes and a lamp in the ceiling](docs/room.webp)

_Left: this engine. Right: Cycles. Both followed 2,048 paths of light through each pixel. Every
wall and box is as bright as in Cycles to within a tenth of a percent._

## What it can do

- **Light.** It bounces from surface to surface, as often as you like. Lamps are rectangles,
  disks, balls, tubes, suns and whole skies with a picture, and they can shine in a beam. Things
  can glow, too. There may be thousands of both: surfaces ask those that matter most to them.
- **Materials.** Metal, plastic, glass, coats and cloth, as [OpenPBR](https://academysoftwarefoundation.github.io/OpenPBR/)
  describes them, with textures, patterns, fine relief and holes. Light also goes into things and
  comes out somewhere else: colored and cloudy glass, milk, wax and skin.
- **USD files.** It opens them through Hydra, the way other programs show USD scenes, and follows
  changes while it draws: meshes, the smooth surfaces that coarse meshes stand for, figures that
  bones move, copies, cameras, lamps, skies, and what moves over time. Materials can come as
  UsdPreviewSurface or from MaterialX, with their pictures and networks.
- **Ropes, fur and leaves.** A round strand has a centerline and a radius at each point.
  It can taper to zero. N3 reads USD BasisCurves and MaterialX Chiang hair. A leaf can
  reflect and transmit different colors, with separate cutout opacity.
  [Known answers and comparisons](../fixtures/usd/strands.md) cover both stills and moving views.
- **Live pictures.** While something moves, the renderer draws half the width and height with one
  path of light through each pixel, and Apple's noise remover makes a clean, large picture of it. As
  soon as it stands still, more and more light comes in, and Intel's noise remover takes over. A
  window works without either of them. For [clear glass in motion](../docs/research/clear-glass-in-motion.md)
  the small picture follows reflections and refractions for color. The first surface still
  decides depth, motion and picking. A perspective lens is applied after noise removal.
- **Films.** One command makes a video of a scene that moves. Every path of light has a moment of
  its own while the shutter is open, so what is fast gets as blurred as in a real camera. Films need
  Intel's noise remover.
- **Large scenes.** Things that look alike share one shape, and a change costs as much as what has
  changed, also among a million things.
  [Jungle Ruins](https://www.intel.com/content/www/us/en/developer/topic-technology/graphics-processing-research/samples.html),
  a pyramid among 8.7 million plants and stones, opens in about two minutes on an M4 Pro, takes
  22 GB of memory and turns at six to seven pictures a second.
- **The [USD inspector](../docs/inspector.md).** Follow the composed hierarchy and inspect values
  at any frame, select a prim, switch cameras, adjust exposure and render a PNG. The input
  stage stays read-only.
- **For other programs.** The renderer is a Rust library that works with your `wgpu` device. It
  gives color, depth, and which object is where, also the normals, surface colors and motion that
  noise removers ask for, and paints all of it into your textures.
- **Drawings among solid things.** A picture can be see-through where nothing is, so your program
  can lay it over something of its own. A drawing that it has on the graphics card can stand in the
  scene or lie on something without a gap, keeps its exact colors, and lights nothing. Smooth masks
  say how much of each pixel a thing covers. [A small example](render/examples/host.rs) does all of
  it.
- **Inside other USD programs.** Whatever draws through Hydra can use it instead of its own
  renderer. Pixar's `usdview` and `usdrecord` do: `just engine setup-usdview` builds them once, and
  `just engine usdview FILE` opens a file. Nothing can be selected by clicking in the picture there.

## What is missing

- MaterialX flakes, cells, displacement and arbitrary shader stacks. For `ND_surface`,
  N3 handles cutouts, emission, Chiang hair and [specific combinations of layers](../fixtures/usd/strands.md#what-the-file-can-say).
  Other combinations can use a USD preview if present.
- Oriented ribbons, curves without widths, points and volumes. The experimental
  hardware ray search only takes meshes. The inspector uses software ray search on the GPU.
- Some of what moves figures. Balls, boxes and other solids stay where they are when bones should
  move them. Normals that belong to whole faces do not turn with the bones, and those that a file
  has for its blend shapes are not used.
- The blur of fast motion in the viewer and in other USD programs. Only films have it. There it is
  the mean of 64 moments, unless you ask for more. Something thin that is so fast that it never
  touches where it just was shows 64 times.
- Pictures that somebody paints anew while the scene is open. They are read once.
- Scenes that do not fit into memory. Pictures are compressed when there are too many, but nothing
  is left out or brought in later.
- Glass that touches a drink. Light bends there as if a thin layer of air was between them.
- The last turns of light in deep milk or fog. It turns there as often as it may bounce, 16 times if
  nobody says anything else, and then leaves straight. So a cloud that is 60 turns wide and swallows
  some of the light is up to a third too bright.
- Moving glass can lose fine detail and reflected light. A preview lens spreads light up to
  48 small pixels from its source and cannot see behind an out-of-focus silhouette. The
  finished picture traces the actual aperture. Some films flicker from frame to frame.
- MetalFX makes the moving picture opaque. If a host needs a transparent background while
  the camera moves, use `LivePicture` and `Renderer::paint_layer` before noise removal.
- Everything but Macs with Apple silicon. Removing noise in motion needs macOS 26 or newer
  and a device that supports MetalFX temporal denoising. We have used it on an M2 Ultra and
  an M4 Pro. On other Macs [ask the device](denoise/src/moving.rs) with `Moving::is_supported`.

The viewer lists what it cannot show of a file, and so does each comparison with Cycles.

## Try it

You need a Mac with Apple silicon, Xcode's command line tools, [`rustup`](https://rustup.rs) and
[`just`](https://just.systems). From the root of the repository:

```sh
just engine bundle                                  # build the inspector app and ZIP
just engine setup                                   # builds OpenUSD, gets the rest; once
just engine view fixtures/usd/n3/room.usda          # opens a window
just engine film fixtures/usd/n3/room-moves.usda    # makes a video, with `ffmpeg` 7.1 or newer

# Draws it with Cycles too.
just engine compare sheet fixtures/usd/n3/room.usda --size 640x360 --samples 64
```

[Blender export checks](../fixtures/blend/README.md) trace named objects in seven
pinned scenes from Blender evaluation to the exported USD and N3. The reports show
where a feature first changed or went missing. Only the developer tools use Blender.

Setup takes about 20 minutes, the comparison command about two. Without its two options the
comparison is larger and has less noise, but takes many times as long. `just engine` lists all
commands. How the parts fit together, the rules for changing them, and
[what decides whether a picture is right](AGENTS.md#what-decides-whether-a-picture-is-right) are
in [AGENTS.md](AGENTS.md).
