# Developing N3

Start at the repository root on Apple silicon. See [contributing](../CONTRIBUTING.md)
for prerequisites and [the engine workspace](../engine/AGENTS.md) for crate ownership.

## Local commands

| Command                            | Purpose                                                                                                             |
| ---------------------------------- | ------------------------------------------------------------------------------------------------------------------- |
| `just run [FILE]`                  | Build the one Mac app and launch it with Artwork or your USD file. Relative paths start at the caller.              |
| `just build`                       | Build `build/N3.app` and the versioned ZIP using `just engine bundle`.                                              |
| `just engine view FILE`            | Run the inspector executable directly. Without a bundle it starts empty when no file is given.                      |
| `just film --help`                 | List the film options. `just engine film` uses the same command.                                                    |
| `just fixtures`                    | List the pinned optional downloads.                                                                                 |
| `just cargo tree --locked -i wgpu` | Inspect the GPU dependency shared by all workspace members.                                                         |
| `just engine capture`              | Exercise the [guide](inspector.md) in the real offscreen window and write review captures under `build/inspector/`. |
| `just pages`                       | Assemble only the static introduction, stylesheet, icon and app capture in `build/pages/`.                          |
| `just archive-guide`               | Browse the retired editor's frozen guide locally.                                                                   |

The engine workspace owns the only toolchain and lockfile. For Cargo directly,
run commands in `engine/`. `just engine` lists the SDK, comparison and plug-in commands.

## Verification and Git hooks

`just setup` prepares the engine dependencies and development tools. The optional
hook in [tools/git_hooks.py](../tools/git_hooks.py) runs `just verify` on a clean
current HEAD before a push. The complete [test matrix](../TESTING.md) includes
the GPU-independent checks and separate signing checks.

## Documentation is executable

The [inspector replay](../engine/viewer/src/app/tests/guide.rs) uses the real controls,
the bundled scene inputs, a 60 Hz clock and a 1280 × 760 offscreen window. It checks
the selected path, time, movement and displayed values. For a UI change, review
the PNGs and MP4 produced by `just engine capture`. The command encodes the 60 Hz replay
at 30 frames per second, then discards the temporary RGB stream. Encode the reviewed stills with lossless WebP for the guide and site.

```sh
cwebp -lossless -m 5 build/inspector/artwork.png -o docs/pictures/artwork.webp
cwebp -lossless -m 5 build/inspector/inspector.png -o docs/pictures/inspector.webp
```

GPU scheduling changes the instantaneous sample count. The tests check the
scene, input and output invariants at matched conditions. The historic exact
editor receipts remain frozen under [their own rules](history.md).

## Browser build

The [public site](https://gridaco.github.io/n3/) now points to the desktop
inspector. The CI workflow deploys a fresh allowlisted artifact from main.
No app, script or WASM is served. For the previous embedding API, commands,
workloads and document formats, see the [editor archive](history.md).
