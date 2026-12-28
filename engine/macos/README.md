# N3 Viewer for Apple silicon

From the repository root on a Mac with Apple silicon, Xcode's command line tools,
[`rustup`](https://rustup.rs) and [`just`](https://just.systems), run

```sh
just engine bundle
just engine verify-bundle
```

The first command builds the pinned plain OpenUSD SDK, gets Intel Open Image Denoise and
builds the release viewer. It creates `build/N3 Viewer.app` and
`build/N3-Viewer-0.1.0-macOS-arm64.zip`. The editor's `build/N3.app` is independent.
The version comes from [the engine workspace](../Cargo.toml). The build prints the highest
minimum macOS version in its binaries and records it in the app's `Info.plist`.

The ZIP includes **Artwork** and **Room Moving** from [our USD scenes](../../fixtures/usd/README.md).
The app starts with Artwork. Opening an explicit file still takes precedence. The viewer
built by Cargo alone still opens an empty window. For a film, the app has the same command
line as the source viewer. Numbered PNGs work offline. Only MP4 needs `ffmpeg` 7.1 or newer
on the caller's PATH.

```sh
app="build/N3 Viewer.app/Contents"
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
- `verify-bundle` unpacks the ZIP in a path with spaces and checks code signatures, arm64,
  deployment targets, links, sample files and startup. A macOS sandbox denies the checkout,
  SDK and network. A read attempt must prove that each original is inaccessible.
- The source binary renders Artwork and frames 1 and 24 of Room Moving twice each. The
  moved app renders each once. All decoded pixels must agree on that Mac. The room must
  move. The film path requires the Intel cleaner. Stills go to `build/verification/`.
  On a Mac without Metal, `just engine verify-bundle --no-draw` runs the packaging checks only.

[Engine CI](../../.github/workflows/engine.yml) builds the renderer without OpenUSD first.
The [Metal probe](../render/examples/metal.rs) reports the adapter and reads back one white pixel.
Only a missing adapter or insufficient limits can skip drawing. GitHub's Apple Paravirtual
device can draw, but [Open Image Denoise](../denoise/examples/oidn.rs) rejects it. On such a
Mac the workflow tests host composition, artwork, camera, USD and playback. Film comparisons
and the full suite require both capabilities. A failed draw or missing library fails CI.

The [CPU selection](../checks.py) includes tests in mixed suites. Review a changed group
before adjusting its count. The long USD and CPU Cycles checks run separately. Blender
stays out of the app.

## Release checklist

1. Get independent review and a green engine workflow. Run `just engine verify` on a Mac
   that can draw. Leave the experimental hardware ray path off.
2. Local builds and CI artifacts have ad hoc signatures. For distribution, use a
   Developer ID Application identity and a stored `notarytool` keychain profile on the
   signing Mac. The second command below sends the verified ZIP to Apple. It requires
   acceptance, staples the ticket, checks Gatekeeper and tests the repacked ZIP before
   replacing the archive. Distribute that ZIP.

   ```sh
   N3_SIGN_IDENTITY="Developer ID Application: …" just engine bundle
   just engine notarize PROFILE
   shasum -a 256 build/N3-Viewer-0.1.0-macOS-arm64.zip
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
   Report the results on [#10](https://github.com/gridaco/n3/issues/10).
