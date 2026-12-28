---
name: egui
description: Apply N3-specific egui layout, theme, icon, overlay, and guide-capture practices when editing its Rust UI. Not a general egui reference.
---

# N3 egui UI

Inspect the [panels](../../../engine/viewer/src/panel.rs),
[window input](../../../engine/viewer/src/app.rs),
[theme](../../../engine/viewer/src/theme.rs) and
[inspector replay](../../../engine/viewer/src/app/tests/guide.rs).
Test reusable components in the production window and inspect captures from
`just engine capture`.

## Interpreting HTML/CSS references

Treat HTML/CSS examples and vocabulary as descriptions of visual intent: density,
hierarchy, alignment, spacing, contrast, and interaction feedback. Translate that
intent into egui's native layout and styling APIs (`Ui`, `Layout`, `Frame`,
`Spacing`, and `WidgetVisuals`) and N3's existing theme values. For example, `sm`
or `xs` means compact, readable typography; it does not require copying a CSS
utility's exact pixel value. Do not introduce CSS abstractions or recreate browser
component behavior to match an analogy.

Check the pinned egui APIs and existing code before deciding an effect is costly.
If it needs substantial custom painting, shaders, repeated layout workarounds, or
widget replacement, flag that specific mismatch early and explain the cost.
Prefer a simple native equivalent, or defer the effect while completing the
feasible styling. For example, a blurred CSS text shadow should not trigger a
custom text renderer; improve contrast or use a supported frame treatment where
appropriate. Native frame shadows are a separate supported feature. Unless the
user explicitly requests the custom implementation, keep the native approach;
an analogy alone is not a reason to stop the whole task or ask for approval.

Explain material caveats when translating the intent: frames and strokes can
affect layout size, clipping differs from browser overflow, and overlay layers
can affect pointer ownership. Preserve focus, hover, selected, disabled, and
accessible interaction states when simplifying the appearance. Consult the
[observed pitfalls](references/pitfalls.md) for the concrete egui behavior rather
than assuming CSS box-model rules apply.

## Implementation practices

- Start with egui's built-in widgets and light/dark styles. Keep the small shared overrides in `engine/viewer/src/theme.rs`; avoid a parallel component or CSS-like system. Apply style changes when the resolved theme or accent changes, rather than rebuilding them every frame.
- Keep layout geometry distinct: a scrollable window's outer frame and scrollbar should reach the window content edge, while spacing around controls belongs inside the scroll area. Do not globally alter window margins to repair one dialog.
- Derive neutral overlay text and surfaces from the active theme. Preserve semantic error, selection, and X/Y/Z axis colors where their identity matters.
- Check egui layer order, clipping, and pointer ownership when changing viewport overlays. A readable overlay must not hide a menu or intercept an unrelated viewport gesture.
- Give icon-only controls clear labels. Verify that the stage, controls, disclosure arrows and selected values are readable and reachable after actual scrolling.
- Verify the shared panel on narrow windows, the two panels on wide windows and pointer alignment at high display scale. Keep text, popup and modal ownership ahead of viewport input.

Read [observed pitfalls](references/pitfalls.md) when adjusting scrollable dialogs, overlays, or executable UI documentation. Follow the repository's `AGENTS.md` for documentation generation and verification.
