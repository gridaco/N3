---
name: docs-driven-development
description: Develop and review N3 inspector behavior through the user guide, production window replay, assertions and real GPU captures.
---

# N3 docs-driven development

Keep the [inspector guide](../../../docs/inspector.md) and its
[window replay](../../../engine/viewer/src/app/tests/guide.rs) together.
A user should be able to follow the same steps as the test. Put commands for
contributors in [development](../../../docs/development.md).

1. Start at a scene a user can open. Name the action, the resulting visible
   state and the observation that would reveal a regression.
2. Use [TestWindow](../../../engine/viewer/src/testing.rs) with the production
   application. Dispatch input through real controls at explicit times.
   Find targets from the displayed UI. Test intermediate states, cancellation
   and non-interference, especially during playback or resizing.
3. Assert values independently of the UI when possible. For example, inspect
   a known prim path, compare its world transform with the authored scene,
   pick where the object appears and check that its outline follows playback.
   Check [still and film output](../../../engine/viewer/src/app/tests/output.rs)
   separately from the display.
4. Run `just engine capture`. Review the PNGs and MP4, including transitions
   and intermediate frames. Verify text, focus, scroll position, clipping,
   selection, progress and the camera. A passing assertion alone cannot
   establish that the image is readable.
5. Follow the [capture instructions](../../../docs/development.md#documentation-is-executable)
   to update the published stills. Keep local motion and review captures
   out of Git. Run `just verify` and identify anything that needs a physical
   display, trackpad, dialog or platform test.

If a step is difficult to express, extend the narrowest relevant input,
observation or capture helper. Keep the renderer and production interaction
path intact. Do not add a second scene renderer to prepare an illustration.

The [editor guide](../../../docs/guide/README.md), its templates, baseline and
[previous harness design](references/evolving-the-harness.md) are historical
records. Preserve the original bytes of the generated guide and receipt.
