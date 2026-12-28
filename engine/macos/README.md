# N3 for Apple silicon

From the repository root on a Mac with Apple silicon, Xcode's command line tools,
[`rustup`](https://rustup.rs) and [`just`](https://just.systems), run

```sh
just engine bundle
just engine verify-bundle
```

The first command builds the pinned plain OpenUSD SDK, gets Intel Open Image Denoise and
builds N3 from the `n3-viewer` target. It creates `build/N3.app`
and `build/N3-0.1.0-macOS-arm64.zip`. Only this app goes into the archive.
The app retains its `dev.n3.viewer` identity and original icon. `just build` invokes the
same recipe. It replaces a previous generated `build/N3.app` as a unit. The former
`build/viewer/` folder is unused.
The version comes from [the engine workspace](../Cargo.toml). The build prints the highest
minimum macOS version in its binaries and records it in the app's `Info.plist`.

To target macOS 15 from a newer Mac, run `MACOSX_DEPLOYMENT_TARGET=15.0 just engine bundle`
in a fresh checkout. An existing OpenUSD build keeps its original deployment target.
Check the printed minimum before sharing a ZIP.

The ZIP includes **Artwork** and **Room Moving** from [our USD scenes](../../fixtures/usd/README.md).
The [inspector](../../docs/inspector.md) starts with Artwork. Opening an explicit file still takes precedence. The viewer
built by Cargo alone still opens an empty window. For a film, the app has the same command
line as the source viewer. Numbered PNGs work offline. Only MP4 needs `ffmpeg` 7.1 or newer
on the caller's PATH.

```sh
app="build/N3.app/Contents"
"$app/MacOS/n3-viewer" --version
"$app/MacOS/n3-viewer" film "$app/Resources/Scenes/room-moves.usda" frames --size 640x360
```

## What the build checks

- The SDK retains its original install name. Only copies in the app get new names.
  The executable links into `Contents/Frameworks`. Each library loads its own neighbors,
  including the two different versions of TBB used by OpenUSD and Intel.
- OpenUSD looks beside its library for `lib/usd` and `plugin/usd`. Relative links lead
  to the real folders in Resources, where macOS signs data. The MaterialX plugin ships
  its own standard library there. The plain SDK omits the compiled-in search path. Even
  checking the original folder can make macOS ask for access to Documents on launch.
  The app needs no shell settings.
- `Contents/Resources/Licenses` holds the notices. The Cargo tree selects the viewer's
  dependencies. When changing a dependency, check licenses and [the MIT notices](MIT.txt)
  for crates that omit them from their archives.
- `verify-bundle` checks the signature after both `unzip` and Apple's `ditto` unpack the ZIP
  in paths with spaces. The ZIP keeps Apple metadata outside the signed app. The check
  covers arm64, deployment targets, links, Intel's device modules and startup. It compares every scene,
  texture, OpenUSD resource, MaterialX file and license with the build inputs.
  A macOS sandbox denies access to the checkout, SDK and network. Read attempts must
  prove that the original files are inaccessible. After renaming the app, a small
  [test program](materialx.cpp) asks its copy of OpenUSD to find the MaterialX library
  and read the definitions of image, OpenPBR and standard surface nodes.
- The source binary renders Artwork and frames 1 and 24 of Room Moving twice each. The
  moved app renders each once. All decoded pixels must agree on that Mac. The room must
  move. The film path requires the Intel cleaner. Stills go to `build/verification/`.
  On a Mac without Metal, `just engine verify-bundle --no-draw` runs the packaging checks only.

[Engine CI](../../.github/workflows/engine.yml) first builds the renderer without OpenUSD.
It then builds the ZIP for macOS 15 or later, checks it without drawing and saves it for
review. It runs the CPU checks, including the long USD and Cycles comparisons, before
asking for a graphics device.

The [Metal probe](../render/examples/metal.rs) reports the adapter and reads back one white pixel.
Only a missing adapter or insufficient limits can skip drawing. The [second probe](../denoise/examples/oidn.rs)
reports MetalFX temporal denoising support and tries to open Intel's cleaner. Film comparisons
and the full suite need Metal and Open Image Denoise.

On [GitHub's macOS 15 virtual Mac](https://github.com/gridaco/n3/actions/runs/52229278421/job/161519564219)
the host drew its poster, Intel rejected the device and Metal failed to compile a material
shader. On Macs with Metal but without Intel's cleaner, `just engine test-metal` runs the host,
artwork, camera, USD, inspection and playback checks in separate processes. A shader failure can no
longer spoil the other tests' devices. Any failed draw or missing library still fails CI.

For review, open a completed Engine run and download the viewer ZIP from **Artifacts**.
Compare its SHA-256 with the one in the run summary. The ZIP is available for seven days.
It has an ad hoc signature. Use the signed and notarized release for distribution.

To check that exact download, build the source viewer at the same commit first with
`just engine bundle`. Leave the ZIP in Downloads, then run

```sh
just engine verify-bundle "$HOME/Downloads/N3-0.1.0-macOS-arm64.zip"
```

The [CPU selection](../checks.py) includes tests in mixed suites. Review a changed group
before adjusting its count. Blender stays out of the app.

## Release checklist

1. Get independent review and a green engine workflow. Run `just engine verify` on a Mac
   that can draw. Leave the experimental hardware ray path off.
2. Local builds and CI artifacts have ad hoc signatures. For distribution, use a
   Developer ID Application identity and a stored `notarytool` keychain profile on the
   signing Mac. The second command below sends the verified ZIP to Apple. It requires
   acceptance, staples the ticket and checks Gatekeeper. It unpacks the new ZIP and
   repeats the picture, identity, ticket and Gatekeeper checks before replacing the
   submitted archive. Distribute that ZIP.

   ```sh
   N3_SIGN_IDENTITY="Developer ID Application: …" just engine bundle
   just engine notarize PROFILE
   shasum -a 256 build/N3-0.1.0-macOS-arm64.zip
   ```

3. Download the candidate on another Mac without a checkout. Open it from Finder.
   Watch Artwork refine, open Room Moving, play and pause it, then open and drop a USD file.
   Record the chip, OS, minimum OS, ZIP checksum, stills, motion and any missing features.
4. Tag the reviewed commit `v0.1.0`, publish the verified ZIP on
   [GitHub Releases](https://github.com/gridaco/n3/releases) and update the front page.
   Check the release asset after download. In a fresh Rust 1.100 project, use
   `n3-render = { git = "https://github.com/gridaco/n3", tag = "v0.1.0" }`.
   Repeat the [host example](../render/examples/host.rs) with its
   [shader](../render/examples/host.wgsl) and confirm the poster retains its colors.
   Record the results with that release.
