# One renderer, one desktop application

The only Cargo workspace is [engine/](../../engine/Cargo.toml). The only N3 app is
`n3-viewer`, packaged as **N3**. The comparison command and Hydra delegate are
additional clients of the renderer. The [editor archive](../history.md) records the cutover.

## Who draws the scene

| Client                                                         | Scene input                                                                                                  | Live and finished pictures                                                                                                                                                                              |
| -------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| [Inspector](../../engine/viewer/src/app.rs)                    | [World](../../engine/viewer/src/world.rs) opens USD, keeps one `Follower` and updates the same render scene. | [Canvas](../../engine/viewer/src/canvas.rs) uses `LivePicture` and `n3-live`. A [PNG](../../engine/viewer/src/app/still.rs) uses `Renderer::finish` on that scene with the current camera and exposure. |
| [Film](../../engine/viewer/src/film.rs) in the same executable | The same `World` evaluates the chosen times, including shutter samples.                                      | `Renderer::expose` accumulates a frame. Stills and films share the high-quality cleaner and [screen conversion](../../engine/viewer/src/film/print.rs).                                                 |
| [Hydra delegate](../../engine/usdview/src/drawing.rs)          | A host supplies a Hydra scene index. `HostFollower` updates the evaluated scene.                             | The same progressive N3 picture feeds both interactive views and converged renders such as `usdrecord`. The handover copies color and depth to host buffers.                                            |
| [Comparisons](../../engine/compare/src/ours.rs)                | The USD bridge or an evaluated test scene                                                                    | [Live trials](../../engine/compare/src/window.rs) and finished images use the public renderer. Blender runs separately as an external reference.                                                        |
| [Embedded host](../../engine/render/examples/host.rs)          | Evaluated geometry, materials, lights and cameras with a host texture                                        | The host owns its device, queue, texture and background. `n3-render` supplies scene color, depth, coverage and surface identity.                                                                        |

Keep [the renderer](../../engine/render/src/lib.rs) independent of formats, time,
editing and UI. A host can pass an evaluated scene directly. Use the same
`wgpu` and combine the device requirements in `Needs` with those of the host.
The host's render budget, resolution and denoiser may vary. Geometry, visibility,
lighting, material evaluation and scene picking always belong to N3.

## Round curves and layered materials

The [USD adapter](../../engine/hydra/src/surfaces/curves.rs) resolves BasisCurves
topology, width interpolation, primvars and material bindings. It turns polynomial spans
into centerline samples. The [renderer](../../engine/render/src/scene/shape.rs)
accepts borrowed points, radii, strand lengths and named values through `Curves`.
Hosts use `Scene::add_curves` and `set_curves` with ordinary shape and object handles.
Neither file formats nor client identities enter the renderer.

Each pair of successive points in a strand describes a ball moving in a straight
line with linearly changing radius. An [analytic intersection](../../engine/render/src/shaders/round_curves.wgsl)
covers the taper, spherical ends and shared joints. The point buffer stores radius
in its fourth component. The [box tree](../../engine/render/src/trace/forks.rs)
names a segment by its first point. The builder sorts centers in Morton order and
splits at spatial cell boundaries to build subtrees in parallel. This bounds the
temporary trees and avoids a second GPU copy of the segment endpoints. A curve
emitter contributes when a ray hits it. The light picker samples triangles directly.

The [MaterialX adapter](../../engine/hydra/src/material/surface/constructor.rs) recognizes
the [supported arrangements](../../fixtures/usd/strands.md#what-the-file-can-say) and
converts colors, weights and directions into renderer inputs. In a moving or still
picture, a strand uses the same [fiber scattering](../../engine/render/src/shaders/hair.wgsl).
The [leaf model](../../engine/render/src/shaders/layers.wgsl) evaluates the weighted
surface, extra reflection and transmission together. Both path sampling and light
sampling use the mixture density. Only the comparison tool knows how to express
these cases using Cycles nodes.

## The inspector

- The composed [stage](../../engine/hydra/src/stage.rs) owns the hierarchy and
  properties, including inactive prims, native instance proxies, connections,
  values at the current time and material bindings. Reading a row never authors an
  opinion. The app receives a shared reference for queries. The adapter advances
  time independently of the app's view state.
- A selection is a path in the open stage. A viewport hit resolves through
  `Follower`. The tree expands its ancestors. A group or split mesh can refer to
  many object or light IDs. Point instancer picks retain the copy number.
  Re-evaluation refreshes those IDs. A hidden prim stays selected, with no stale
  outline. A successful open replaces stage state. A failed open keeps it.
- The inspector draws text and controls, applies display exposure and outlines
  the renderer's selection mask. The app never re-draws scene geometry. The
  comparison with a sharp film frame excludes those overlays. Playback and
  partial frames are unsuitable for finished output.
- Authoring, mesh tools, layer overrides, save, history and a browser renderer
  are outside this application. A missing feature goes in the report or stays
  deferred. Keep the public adapter's placement APIs available to other users.

[Verification](../../TESTING.md) combines Cargo metadata, host shader inventory,
known-answer tests, interaction replay, ZIP isolation and rendered comparisons.
