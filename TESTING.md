# Testing N3

Run `just verify` on Apple silicon with the [contributor setup](CONTRIBUTING.md).
Keep `N3_TEST_RAY_HARDWARE` unset. The experimental hardware path has hung a Mac.

| Check                                                      | What it establishes                                                                                                                                                                                  |
| ---------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `just tools-test`                                          | The [workspace, host shaders and generated site](tools/tests/test_product.py), frozen guide digest, fixture fetches, hook, formatter and archive preview.                                            |
| `just engine verify`                                       | Rust format, Clippy, dependency direction, documentation, the complete default CPU and GPU test suites and Python packaging tests.                                                                   |
| `just engine test-cpu`                                     | CPU cases from every crate, including [composed USD inspection](engine/hydra/src/stage/tests/inspect.rs). [The inventory](engine/checks.py) fails when a reviewed device group changes size.         |
| `just engine test-metal`                                   | Isolated Metal host, artwork, camera, Hydra, playback and inspector checks, also on a device without the still cleaner.                                                                              |
| `just engine capture`                                      | [Input replay](engine/viewer/src/app/tests/guide.rs) with the app's GPU renderer. Review the stills and motion. Physical trackpad feel and Finder launch need separate checks.                       |
| `just build` and `just engine verify-bundle`               | [App identity, contents, relocation, offline launch and pixel comparison](engine/macos/README.md). `--no-draw` covers packaging alone.                                                               |
| `just engine proof`                                        | Compare the Hydra scene with an independent OpenUSD reader across the USD fixtures.                                                                                                                  |
| `just engine setup-usdview` and `just engine usdview-test` | Exercise the actual N3 Hydra delegate against a compatible OpenUSD installation.                                                                                                                     |
| `just engine openpbr --check`, `just engine cycles`        | Reproduce the translated material code and run the optional external comparison tests.                                                                                                               |
| `just engine blend [ID…]`                                  | [Qualify cached Blender demos](fixtures/blend/README.md) through the built-in USD exporter. The offline runner is opt-in. CI tests its failure paths with tiny local inputs.                         |
| `just engine strands [ID…]`                                | [Check the plants, ropes and fur](fixtures/usd/strands.md) with verified external files. Render the same stage with N3 and Cycles, measure live camera moves and isolate individual material layers. |
| `just pages`                                               | Inspect `build/pages/` at phone and desktop widths. After deployment, compare the served files and check that `demo.js`, `n3.js`, `pkg/n3.js` and `pkg/n3_bg.wasm` are gone.                         |

## Inspect a chess piece

The regular viewer suite replays framing, navigation and cancellation in
small scenes. For the downloaded chessboard, run from the repository root
on a Mac with Metal. The replay follows the black pawn at index 0 through
the camera changes in [the guide](docs/inspector.md#look-squarely-at-a-selection).

```sh
just fixtures chess-set
N3_CHESS_CAPTURE="$PWD/build/chess" just cargo test --locked -p n3-viewer -- \
  --ignored --exact app::tests::guide::inspect_a_chess_piece --nocapture
ffmpeg -v error -f rawvideo -pixel_format rgb24 -video_size 1280x760 \
  -framerate 60 -i build/chess/turn.rgb -an -vf fps=30 -c:v libx264 \
  -pix_fmt yuv420p -crf 16 build/chess/turn.mp4
```

Omit `N3_CHESS_CAPTURE` to skip writing images. Review-only captures stay
in `build/`. Check a physical trackpad, mouse and separate number pad on
the native window as well. Offscreen input cannot verify hardware delivery.

The chess replay also checks the isolated pawn, its evaluated width,
the body’s 21,354 source points, a box around the base and the separate
1,106-point top. `just engine capture` writes `three.png`, `four.png`,
`orbit.png` and `cube.mp4` in `build/inspector/`. The six-quad cube
tests the original polygons, front and rear picks, topology change and
the absence of a diagonal. The same command writes `solid.png`,
`grid.png`, `wire.png` and `display.mp4`. Check the pie’s highlight before
release, the difference between front and rear lines, and that the grid
and edge choices survive a return to Rendered. The chess replay also
captures both diagnostic views on one isolated copy and the complete
wireframe after restoring the authored camera. Check `clean.png` in the
chess captures. The entire pawn must stay in frame when the panels go
away. Its selected base points return with the interface.

Time the same hover and orbit with point inspection off and on. Run
this separately with an idle GPU after fetching the chessboard.

```sh
just cargo test --locked -p n3-viewer -- --ignored --exact \
  app::tests::guide::time_chess_inspection --nocapture --test-threads=1
```

Each trial waits for GPU completion after every window update. Compare
the reported frames per second within that session. The first two trials
warm the two modes. Repeated runs alternate order and report stale and
missing pictures as well as the sample counts before and after hover.

## Comparing performance

Use any supported machine with the features the workload needs. To check
for a regression, run the baseline and the change on the **same physical
machine**. Keep the scenes, camera path, resolution, quality settings, build
profile, backend, cache state and power mode the same. Record both revisions,
the hardware and OS. Run one build at a time, alternate the order and report
the individual rates, their spread and any missing or stale pictures. Check
image quality separately. If the direction changes with run order, report
the uncertainty.

N3's reference workstation is a Mac Studio (Mac14,14) with an Apple M2 Ultra,
24 CPU cores, 76 GPU cores and 128 GB of memory. Use it for a consistent
series of published measurements. Other machines can establish the same
before-and-after comparison against their own baseline. Start a new series
when the hardware or workload changes. A recorded frame rate describes
that run. Keep any product target separate from those observations.

## Glass in motion

[Repeat the nine turns](docs/research/clear-glass-in-motion.md) with
`just engine turns FOLDER` after `just fixtures chess-set`. Compare each moving
view with the finished one at the scene time in `on_the_way_frame`. To check
just the speed on Glass and Drink, run `just engine turns FOLDER --speed` in
a new folder. It needs no downloaded scene. Use `just engine compare play` with
`--finished` to keep both sides of a film. The window replay also captures
Glass and Drink in motion and after pausing.

## A scene through every path

[Room Moving](fixtures/usd/n3/room-moves.usda) composes [the room](fixtures/usd/n3/room.usda)
and [its shapes](fixtures/usd/n3/shapes.usda). Use `/Room/Camera` and
`/Room/ShortBox`. At times 1 and 24, its world translations in meters are
(0.6, 0.3, 0.35) and (−0.2, 0.3, 0.4). The box moves left in the image.

- [Inspection](engine/viewer/src/app/tests/inspection.rs) exercises the tree, hits,
  visibility, outlines, light and group selection, instance proxies, material
  subsets, unsupported content, keyboard focus and display scale.
- [Output](engine/viewer/src/app/tests/output.rs) compares every live primary hit
  and depth with the frozen view and verifies the selected box’s mask. It compares
  all RGB pixels of the 64-sample view, PNG and zero-shutter film frame at each
  time and checks that all source layers are byte-identical afterwards.
  A live preview has a variable budget. Its sample counter alone cannot establish
  equality with a finished render.
- [Film tests](engine/viewer/src/film/tests.rs) separately cover shutter intervals,
  motion, frame counts, partial output and encoding failures. The renderer's
  [known answers](engine/AGENTS.md#what-decides-whether-a-picture-is-right)
  take precedence over another renderer's output.

Keep source revisions, licenses and provenance with [USD inputs](fixtures/usd/README.md).
The [archive](docs/history.md) preserves the previous editor tests, guide and workloads.
