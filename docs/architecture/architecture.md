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
