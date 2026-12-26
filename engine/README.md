# The N3 engine

A 3D renderer for creative tools, and a viewer that shows what it can do. It follows light
the way it travels, so its finished pictures should look like those of Cycles, the renderer in
Blender. The first picture is there at once and gets sharper while you look, also while you move
things around.

It is young, and the N3 editor does not use it yet.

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
  changes while it draws: meshes, the smooth surfaces that coarse meshes stand for, copies,
  cameras, lamps, skies, and what moves over time. Materials can come as UsdPreviewSurface or
  from MaterialX, with their pictures and networks.
- **Live pictures.** While something moves, the renderer draws half the width and height with one
  path of light through each pixel, and Apple's noise remover makes a clean, large picture of it. As
  soon as it stands still, more and more light comes in, and Intel's noise remover takes over. Both
  are optional.
- **The viewer.** Look around, select things, move them and undo it. The file is never changed.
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

- Some of MaterialX: hair, flakes, cells, materials put together from single layers, and bumps
  that move the surface itself.
- Curves, points and volumes.
- Glass that touches a drink. Light bends at every surface as if there was air on its other side.
- The last turns of light in deep milk or fog. It turns there as often as it may bounce, 16 times if
  nobody says anything else, and then leaves straight. So a cloud that is 60 turns wide and swallows
  some of the light is up to a third too bright.
- Everything but Macs with Apple silicon. Nobody has tried it on an M1, M2 or M3 yet. On the first
  two, pictures keep their noise while something moves.

The viewer lists what it cannot show of a file, and so does each comparison with Cycles.

## Try it

You need a Mac with Apple silicon, Xcode's command line tools, [`rustup`](https://rustup.rs) and
[`just`](https://just.systems). From the root of the repository:

```sh
just engine setup                                      # builds OpenUSD, gets the rest; once
just engine view fixtures/usd/n3/room.usda             # opens a window
just engine compare sheet fixtures/usd/n3/room.usda    # draws it with Cycles too
```

The first one takes about 20 minutes. `just engine` lists all commands. How the parts fit
together, and the rules for changing them, are in [AGENTS.md](AGENTS.md).
