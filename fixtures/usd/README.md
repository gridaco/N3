# USD scenes

Scenes for testing the renderer N3 is getting. Most are tiny and check one thing.
Two medium scenes and one large scene are [downloads](#downloads), because they
are too big for the repository. A scene being here does not mean N3 can draw it.

A picture is judged in one of four ways:

- **Known answer.** Physics or arithmetic gives the right picture, so nothing
  else is needed.
- **Cycles.** Blender's path tracer draws the same scene and the two pictures are
  compared. Build the Cycles scene from the USD rules. Blender 5.3's own USD
  importer reads several of these scenes differently (display colors, copies
  inside copies, reset transforms), so it cannot serve as the reference.
- **Written rule.** The scene says what to look for.
- **Reference picture.** The publisher supplies one.

## N3's own scenes

In the order a renderer can learn them. Each one explains itself in its `doc`
text, and `/Render/Settings` names its camera and size. One unit is one meter.

| Scene                                             | Checks                                                  | Right when                                                          |
| ------------------------------------------------- | ------------------------------------------------------- | ------------------------------------------------------------------- |
| [White ball](n3/white-ball.usda)                  | No light is lost or made up                             | Every pixel is 0.5 and the ball cannot be seen                      |
| [Room](n3/room.usda)                              | Soft shadows, light between surfaces, display colors    | It matches Cycles                                                   |
| [Room, moving](n3/room-moves.usda)                | How fast a picture follows when one box moves           | Box, shadow and red light are in their new place at once            |
| [Ball chart](n3/ball-chart.usda)                  | Plastic, metal and coat, from mirror to matte           | It matches Cycles                                                   |
| [Ball chart, OpenPBR](n3/ball-chart-openpbr.usda) | The same materials through MaterialX                    | It matches the ball chart                                           |
| [Ball chart, white](n3/ball-chart-white.usda)     | Rough surfaces keep their light                         | Every pixel is 0.5                                                  |
| [Rare looks](n3/rare-looks.usda)                  | Velvet, skin, films of oil, brushed metal, a prism      | It matches Cycles                                                   |
| [Artwork](n3/artwork.usda)                        | Lit, unlit and see-through flat pictures in a 3D scene  | The unlit poster keeps its exact colors and the rest matches Cycles |
| [Many lights](n3/many-lights.usda)                | A hundred lights that are mostly hidden                 | Its noise fades as fast as in Cycles                                |
| [Rooms](n3/rooms.usda)                            | Three hundred lamps, and walls that hide most of them   | Its noise fades as fast as in Cycles                                |
| [Neon](n3/neon.usda)                              | Nothing gives light but meshes that glow                | Its noise fades as fast as in Cycles                                |
| [Glass](n3/glass.usda)                            | Clear, frosted, colored and thin glass                  | It matches Cycles                                                   |
| [Glass, white](n3/glass-white.usda)               | Glass keeps its light                                   | Every pixel is 0.5                                                  |
| [Inside](n3/inside.usda)                          | A drink, cloudy glass, wax and a frosted pane           | It matches Cycles, but for wax and clouds, as its text explains     |
| [Inside, white](n3/inside-white.usda)             | Things that light goes into give all of it back         | Every pixel is 0.5                                                  |
| [Skin](n3/skin.usda)                              | Light that gets below a surface, and how far            | Shadows get softer from left to right, red the most                 |
| [Lens blur](n3/lens-blur.usda)                    | Depth of field                                          | The discs have the sizes given in the file                          |
| [Drink](n3/drink.usda)                            | Glass and lens blur in their real size                  | It matches Cycles, but for wax and clouds, as its text explains     |
| [Chess set](n3/chess-set.usda)                    | A product picture with full materials; needs a download | It matches Cycles                                                   |
| [A million shapes](n3/million.usda)               | Copies of copies of copies                              | Every block is complete; time and memory are measured               |

Cycles itself loses up to 3% of the light on rough coats, 1.6% in half-frosted glass,
more on metal that is rough and brushed, 4 to 7% in white clouds and up to 6% below
white wax. The white scenes are therefore judged by their known answer, not by Cycles.
Nor is it the truth for skin and wax: where light hardly gets below a surface it should
look matte, but in Cycles it is up to 10% darker, and more light gets through thin things.
Through holes in a shell of skin or marble, Cycles loses the light that walks around below
the surface, up to a quarter of it. Ours goes on into the open.

[`shapes.usda`](n3/shapes.usda) holds the ball, box and card the scenes share. The
scenes, shapes and pictures in `n3/` were made for N3 and use its MIT license.

## Public scenes

Unchanged copies in their publishers' own folder structure.

| Folder                                          | What it checks                                                                                                                                                               | Judged by                                |
| ----------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------- |
| [`usd-wg`](usd-wg/)                             | Meshes, normals, subdivision, shapes, transforms, extents, up axis, units, purpose, texture coordinates, transforms and file formats, roughness, how values spread on a mesh | Cycles                                   |
| [`museum`](museum/)                             | Fifteen exhibits: shapes, meshes, subdivision, transforms, both kinds of copies, materials, textures, MaterialX, material binding, color spaces, sky, lenses, exposure       | The rule in `customData.museum.look_for` |
| [`openusd`](openusd/)                           | Copies inside copies in four orders, transforms that ignore their parents, cut-out opacity                                                                                   | Cycles                                   |
| [`light-comparison`](light-comparison/luxtest/) | Distant, rectangle, disk, sphere and cylinder lights: size, normalized power, color temperature, cone and focus                                                              | Pictures in `luxtest/embree/`            |
| [`skies`](skies/)                               | Two skies the other scenes use: a photo studio, and a cloudy day with a tiny, very bright sun                                                                                |                                          |

Things to know before trusting a difference:

- Most scenes in `usd-wg`, `museum` and `openusd` bring no camera and no light. The
  tool that draws them has to add both.
- The fourth jar in the museum's `binding` exhibit has one material for previews and
  one for final pictures. The rule expects the yellow preview. A final-quality
  renderer, like Cycles, is right to draw the pink one.
- The light scenes are animated and every frame is another setting. The pictures
  show light that arrives directly, without bounces, from lights the camera cannot
  see. They were made in October 2023, and OpenUSD has changed soft cones and round
  lights since. The twelve kept here still follow today's rules: Cycles, set up from
  those rules, gives the same total light within 0.25%. Frames 31 to 40 need a light
  profile whose license forbids changes, so it is not included.

## Downloads

```sh
just fixtures                         # what is available, and what is here
just fixtures chess-set shader-ball
just fixtures jungle-ruins            # 4.3 GB
```

They go to `.cache/fixtures/`, which Git ignores.

| Name           | What it is                                                                                                                     | Open                                     |
| -------------- | ------------------------------------------------------------------------------------------------------------------------------ | ---------------------------------------- |
| `chess-set`    | Stone, wood, metal and glass pieces with full MaterialX materials. No camera or light, so open [N3's scene](n3/chess-set.usda) | `chess_set.usda`                         |
| `shader-ball`  | The Academy Software Foundation's ball for judging materials, with plastic, metal, glass and bubblegum to choose from          | `standard_shader_ball_scene.usda`        |
| `jungle-ruins` | The one large scene, for last: 8.7 million copies of plants around a pyramid, 134 materials                                    | `JungleRuins/USD/JungleRuins_Karma.usda` |

## Sources and licenses

[`provenance.json`](provenance.json) records the source, commit, size and SHA-256 of
every copied file. `just tools-test` fails when a file is missing, changed or not
recorded. Do not format or edit the copies; replace them from the source and update
the record.

- [USD Working Group assets](https://github.com/usd-wg/assets):
  [Apache-2.0](usd-wg/LICENSE), by its contributors. Three carry their own
  terms: [Texture Coordinate Test](usd-wg/test_assets/TextureCoordinateTest/README.md)
  is CC-BY-4.0, Copyright 2017–2018 Analytical Graphics, Inc., model and textures by
  Ed Mackey; [Texture Transform Test](usd-wg/test_assets/TextureTransformTest/Readme.md)
  and [Roughness Test](usd-wg/test_assets/RoughnessTest/readme.md) are CC0.
- [USD Museum](https://github.com/beersandrew/usd-museum): [CC0-1.0](museum/LICENSE).
- [OpenUSD](https://github.com/PixarAnimationStudios/OpenUSD): test scenes under the
  [Tomorrow Open Source Technology License 1.0](openusd/LICENSE.txt), Copyright Pixar.
- [Light comparison](https://github.com/anderslanglands/light_comparison) by Anders
  Langlands: [CC-BY-4.0](light-comparison/LICENSE.md).
- Skies from Poly Haven, CC0: [Studio Small 09](https://polyhaven.com/a/studio_small_09)
  by Sergej Majboroda and
  [Kloofendal 48d Partly Cloudy](https://polyhaven.com/a/kloofendal_48d_partly_cloudy_puresky)
  by Greg Zaal, sky edits by Jarod Guest.
- Downloads, all [CC-BY-4.0](https://creativecommons.org/licenses/by/4.0/):
  [The Open Chess Set](https://github.com/usd-wg/assets/tree/091bb5c6f8eb665ad4cf9d6c10025cecc07eda88/full_assets/OpenChessSet)
  by Moeen and Mujtaba Sayed, Academy Software Foundation;
  [Standard Shader Ball](https://github.com/usd-wg/assets/tree/091bb5c6f8eb665ad4cf9d6c10025cecc07eda88/full_assets/StandardShaderBall),
  by Chris Rydalch and André Mazzone after Thomas Anagnostou's original, Academy
  Software Foundation;
  [Jungle Ruins](https://www.intel.com/content/www/us/en/developer/topic-technology/graphics-processing-research/samples.html)
  by Cristiano Siqueira with Charlene Teets, Intel Sample Library.
