# N3

A 3D renderer for creative tools. The goal is pictures that are true to your scene and to
the way light really travels, at a speed you can work at. The same path tracer draws a live
view, refines it while you pause and renders finished stills and films.

![A chess set of stone, wood, metal and glass. A line runs down the middle, and the picture goes on across it without a visible change](docs/pictures/chess-set.webp)

_One view, two renderers: N3 on the left of the line, and on the right Cycles, the renderer
in Blender. Both followed 512 paths of light through each pixel, and no noise was removed.
[The Open Chess Set](https://github.com/usd-wg/assets/tree/091bb5c6f8eb665ad4cf9d6c10025cecc07eda88/full_assets/OpenChessSet)
by Moeen and Mujtaba Sayed, Academy Software Foundation,
[CC BY 4.0](https://creativecommons.org/licenses/by/4.0/)._

N3 is open source and young, and it runs on Macs with Apple silicon.

[What it can do](engine/README.md) · [Try N3](#try-it) · [Rust library](#use-the-renderer-in-rust) ·
[USD inspector](docs/inspector.md) · [Contributing](#contributing)

## What it is

- **True to light.** Where physics gives the answer, N3 is tested against it: a white ball
  under an even white sky has to vanish. For everything else, Cycles gives a second opinion.
  One command draws a scene with both and shows where they differ. In most of our test
  scenes, the whole picture is as bright as in Cycles to within 1%.
  [What decides whether a picture is right](engine/AGENTS.md#what-decides-whether-a-picture-is-right)
- **Quick enough to work in.** In a [test of nine scenes](docs/research/clear-glass-in-motion.md#timed-turn)
  on our [reference Mac Studio](TESTING.md#comparing-performance), eight drew more than
  30 new pictures a second at 1920×1080 during a camera move. The preview starts at half
  the width and height and refines at full resolution when you stop.
- **A part for other programs.** The renderer is a Rust library that draws with your
  program's `wgpu` device into your textures: color, depth, and which object is where. It
  knows nothing about files, windows or undo.
  [A small example](engine/render/examples/host.rs) shows how.
- **USD scenes, live.** Scenes come in through OpenUSD and Hydra, and the renderer follows
  changes while it draws. So it also works inside other USD programs, such as Pixar's
  `usdview`.
- **Thin surfaces.** Round USD curves carry tapered ropes and fur. MaterialX can describe
  how light scatters along a strand or shines through a leaf.
- **Things that move.** The inspector plays a scene while N3 draws it, with figures that bones
  and blend shapes move. One command turns the scene into a film, with the blur of fast
  motion.

![On the left a drink in a glass between a candle and a marble. On the right a pyramid in a jungle](docs/pictures/drink-and-jungle.webp)

_Left: glass, a drink, wax and a soft lens. Right: a pyramid among 8.7 million plants and
stones. [Jungle Ruins](https://www.intel.com/content/www/us/en/developer/topic-technology/graphics-processing-research/samples.html)
by Cristiano Siqueira with Charlene Teets, Intel Sample Library,
[CC BY 4.0](https://creativecommons.org/licenses/by/4.0/)._

## What is missing

- **Moving glass.** The preview can still lose fine detail through glass. Bright spots
  and noise on the rim settle when you stop.
- **Other geometry and materials.** Oriented ribbons, points, volumes and some MaterialX
  networks are still missing.
- **Very large scenes.** Everything has to fit into memory. The jungle above takes 22 GB and
  turns at six to seven pictures a second.
- **Other computers.** The engine runs on Macs with Apple silicon. Removing noise while things
  move needs macOS 26 or newer and support from MetalFX. It worked on an M2 Ultra and an M4 Pro.
  Without it the picture still clears up when you stop.

The [renderer's own page](engine/README.md) has the full lists.

## Try it

**N3** is the experimental, read-only USD inspector for Apple silicon. [Build it from source](#build-from-source)
or check a review build from an [Engine run](https://github.com/gridaco/n3/actions?query=workflow%3AEngine).
Review ZIPs are ad hoc signed. macOS may block them. [How to check a build](engine/macos/README.md).

Open **N3** to explore **Artwork**. Choose **Room Moving**, select **ShortBox** in the stage
and press **Play**. Pause, drag the playhead and watch the prim's transform change.
Choose **Render PNG…** to render a clean picture. Both scenes work offline.

![The N3 inspector with ShortBox selected in the stage and the rendered room, with its USD values on the right](docs/pictures/inspector.webp)

[Inspector guide](docs/inspector.md) · [Supported scenes and limitations](engine/README.md)
· [About the retired mesh editor](docs/history.md)

## Use the renderer in Rust

With Rust **1.100 or newer**, add this under `[dependencies]` in `Cargo.toml`:

```toml
n3-render = { git = "https://github.com/gridaco/n3" }
```

Commit your `Cargo.lock` to keep the revision you tested. The [host example](engine/render/examples/host.rs)
uses `n3_render::wgpu` and `n3_render::glam` to draw a 3D picture over its own background.
Use `Renderer::finish` for a finished picture. In a window, keep one `LivePicture`, update its
camera and call `advance` each frame. The library needs no OpenUSD, viewer or Blender.

## Build from source

You need a Mac with Apple silicon, Xcode's command line tools, [`rustup`](https://rustup.rs)
and [`just`](https://just.systems). From the root of the repository:

```sh
# Start the inspector. The first build also prepares OpenUSD and Open Image Denoise.
just run
just run fixtures/usd/n3/drink.usda

# Build N3.app and its ZIP in build/ without launching
just build

# Install the remaining tools for comparison and testing
just engine setup

# Makes a video of a scene that moves. Needs ffmpeg 7.1 or newer
just engine film fixtures/usd/n3/room-moves.usda

# Draws a scene with Cycles too, and shows where the two differ. About two minutes
just engine compare sheet fixtures/usd/n3/room.usda --size 640x360 --samples 64
```

The chess set is a download of about 40 MB:

```sh
just fixtures chess-set
just engine view fixtures/usd/n3/chess-set.usda
```

There are [many more scenes](fixtures/usd/README.md), and `just engine` lists all commands.

## What is where

- [Engine workspace](engine/README.md) — renderer, USD adapter, live pictures, noise removal,
  inspector, comparison tools and the Hydra plug-in.
- [Scenes](fixtures/usd/README.md) — fixtures, expected behavior and provenance.
- [Documentation](docs/README.md) — the current app, engineering contracts and historical records.

## Contributing

Read the [contributor guide](CONTRIBUTING.md) and [engine rules](engine/AGENTS.md).
Run `just verify` from the repository root.

## License

[MIT](LICENSE). Some of the renderer's material code comes from others and keeps its
license: [Adobe's OpenPBR code](engine/render/src/openpbr/openpbr.wgsl), and
[noise patterns](engine/render/src/shaders/noise.wgsl) from MaterialX and Open Shading
Language. The [USD scenes](fixtures/usd/README.md#sources-and-licenses),
[meshes](fixtures/README.md) and [glTF files](fixtures/gltf/README.md) for testing keep
theirs, too.
