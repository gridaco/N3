# N3

A 3D renderer for creative tools. The goal is pictures that are true to your scene and to
the way light really travels, at a speed you can work at. You can work in the picture while
N3 draws it: it keeps up as you move things and gets sharper as soon as you stop.

![A chess set of stone, wood, metal and glass. A line runs down the middle, and the picture goes on across it without a visible change](docs/pictures/chess-set.webp)

_One view, two renderers: N3 on the left of the line, and on the right Cycles, the renderer
in Blender. Both followed 512 paths of light through each pixel, and no noise was removed.
[The Open Chess Set](https://github.com/usd-wg/assets/tree/091bb5c6f8eb665ad4cf9d6c10025cecc07eda88/full_assets/OpenChessSet)
by Moeen and Mujtaba Sayed, Academy Software Foundation,
[CC BY 4.0](https://creativecommons.org/licenses/by/4.0/)._

N3 is open source and young, and it runs on Macs with Apple silicon.

[What it can do](engine/README.md) · [Download](#try-it) · [Rust library](#use-the-renderer-in-rust) ·
[The viewer and the editor](#the-viewer-and-the-editor) · [Contributing](#contributing)

## What it is

- **True to light.** Where physics gives the answer, N3 is tested against it: a white ball
  under an even white sky has to vanish. For everything else, Cycles gives a second opinion.
  One command draws a scene with both and shows where they differ. In most of our test
  scenes, the whole picture is as bright as in Cycles to within 1%.
  [What decides whether a picture is right](engine/AGENTS.md#what-decides-whether-a-picture-is-right)
- **Quick enough to work in.** On an M4 Pro, most test scenes keep more than 30 pictures a
  second in a 1920×1080 view while something moves. Those are drawn at half the width and
  height. When it stops, about a second is enough for a picture close to the finished one.
- **A part for other programs.** The renderer is a Rust library that draws with your
  program's `wgpu` device into your textures: color, depth, and which object is where. It
  knows nothing about files, windows or undo.
  [A small example](engine/render/examples/host.rs) shows how.
- **USD scenes, live.** Scenes come in through OpenUSD and Hydra, and the renderer follows
  changes while it draws. So it also works inside other USD programs, such as Pixar's
  `usdview`.
- **Things that move.** The viewer plays a scene while N3 draws it, with figures that bones
  and blend shapes move. One command turns the scene into a film, with the blur of fast
  motion.

![On the left a drink in a glass between a candle and a marble. On the right a pyramid in a jungle](docs/pictures/drink-and-jungle.webp)

_Left: glass, a drink, wax and a soft lens. Right: a pyramid among 8.7 million plants and
stones. [Jungle Ruins](https://www.intel.com/content/www/us/en/developer/topic-technology/graphics-processing-research/samples.html)
by Cristiano Siqueira with Charlene Teets, Intel Sample Library,
[CC BY 4.0](https://creativecommons.org/licenses/by/4.0/)._

## What is missing

- **Moving glass.** While something moves, glass looks visibly different from the finished
  picture. It settles when you stop.
- **Some kinds of things:** curves, points, volumes, and parts of MaterialX.
- **Very large scenes.** Everything has to fit into memory. The jungle above takes 22 GB and
  turns at six to seven pictures a second.
- **Other computers.** The engine runs on Macs with Apple silicon. Removing noise while things
  move needs macOS 26 or newer and support from MetalFX. It worked on an M2 Ultra and an M4 Pro.
  Without it the picture still clears up when you stop.

The [renderer's own page](engine/README.md) has the full lists.

## Try it

**N3 0.1.0** is being prepared for [GitHub Releases](https://github.com/gridaco/n3/releases).
The desktop app is an experimental USD inspector built from the viewer.
When it is available, download `N3-0.1.0-macOS-arm64.zip` for Apple silicon. Check the
macOS version in the release notes. Unzip it and double-click **N3**. It opens **Artwork**
and the picture gets sharper as you watch. Click **Room Moving**, then **Play** and **Pause**.
Open your own USD file with **Open…** or drop it on the window.

The two scenes work offline. Only MP4 export needs another program, `ffmpeg` 7.1 or newer.
[Build and check the app](engine/macos/README.md) · [What works and what is missing](engine/README.md)

For testing before the release, sign in to GitHub and open a recent
[Engine run](https://github.com/gridaco/n3/actions?query=workflow%3AEngine).
Download the viewer ZIP under **Artifacts** and check its SHA-256 against the run summary.
These review builds have an ad hoc signature. macOS may block them. Wait for the signed
and notarized release to use the app without that warning.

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
# The standalone viewer and its ZIP in build/viewer/
just engine bundle

# Once, about 20 minutes: builds OpenUSD and gets the rest
just engine setup

# Opens a scene in the viewer
just engine view fixtures/usd/n3/drink.usda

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

## The viewer and the editor

N3 is the renderer. Its desktop app opens a USD scene directly. The view while you move,
the picture that refines when you stop and the finished film all use `n3-render`.

![The viewer. On the left the chess set, with a line around a white knight. On the right a panel with the camera, the exposure and the place of the knight](docs/pictures/viewer.webp)

_The same chess set in the viewer, just after somebody has moved a white knight._

- **The viewer** opens USD files. Look around, play what moves, select things, move them and
  undo it. The file is never changed, and the viewer lists what it cannot show. It also makes
  videos of scenes that move, with the blur of a real camera.
- **The legacy editor** is a mesh experiment that also
  [runs in the browser](https://gridaco.github.io/n3/). It still uses its own renderer.
  It stays outside the 0.1.0 app. In a checkout, `just run` still starts this editor.
  [About the editor](src/README.md) · [Its guide](docs/guide/README.md)

## What is where

| Folder                        | What is in it                                                                                                                   |
| ----------------------------- | ------------------------------------------------------------------------------------------------------------------------------- |
| [`engine/`](engine/README.md) | The renderer and everything around it: reading USD scenes, the comparison with Cycles, the viewer, the plug-in for `usdview`    |
| [`src/`](src/README.md)       | The editor                                                                                                                      |
| `fixtures/`                   | What we test with: [USD scenes](fixtures/usd/README.md), [meshes](fixtures/README.md) and [glTF files](fixtures/gltf/README.md) |
| [`docs/`](docs/README.md)     | The editor's guide and its design notes                                                                                         |

## Contributing

For the renderer, start with [its rules](engine/AGENTS.md); a change has to pass
`just engine verify`. For the editor, start with [contributing](CONTRIBUTING.md); a change
has to pass `just verify`.

## License

[MIT](LICENSE). Some of the renderer's material code comes from others and keeps its
license: [Adobe's OpenPBR code](engine/render/src/openpbr/openpbr.wgsl), and
[noise patterns](engine/render/src/shaders/noise.wgsl) from MaterialX and Open Shading
Language. The [USD scenes](fixtures/usd/README.md#sources-and-licenses),
[meshes](fixtures/README.md) and [glTF files](fixtures/gltf/README.md) for testing keep
theirs, too.
