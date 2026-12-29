# Inspect and render a USD scene

Open **N3** on a Mac with Apple silicon. The app opens **Artwork**. Choose
**Open…** or drop a USD file into the window to inspect your own stage. If a
file fails to open, the previous stage stays available. The inspector never
saves changes to your stage.

![Artwork in N3, with a hierarchy on the left and picture controls on the right](pictures/artwork.webp)

## Follow an animated prim

1. Choose **Room Moving**. Under **Room**, select **ShortBox**. A blue line
   surrounds the box in the picture. Its path is `/Room/ShortBox`.
2. Check **World transform**. At frame 1, X is **0.6000 m**. Press **Play**
   to watch the box move left, then **Pause**.
3. Drag the playhead to frame 24. X is now **−0.2000 m**. Drag back to
   frame 1. The same box remains selected throughout.

![ShortBox at frame 1. The tree, outline and properties all refer to the same instance.](pictures/inspector.webp)

In a small window, use **Stage** and **Inspector** to switch between panels.
Use a disclosure arrow to explore children. Click a surface in the picture to
find it in the tree. Clicking an instance selects the whole instance. Expand
it to inspect an individual child. A numbered point instance shows values for
its instancer. Press **Escape** to clear the selection.

**World transform** uses meters with Y up. **USD properties** use the file’s
units and axes. Hover over a value for its type and source, or over a material
to see its binding. Large arrays are identified by type. A prim can be in the
tree even when hidden or unsupported. Check **Not shown** for rendering
limitations. A scene with no lights or emissive surfaces may use a preview light.

## Follow the light through glass

Open [Drink, moving](../fixtures/usd/n3/drink-moves.usda) from the checkout with its
neighboring scene files. Leave **Camera** on `/World/Camera`. Press **Play**.
Watch the lights behind the tumbler. They stay round and out of focus as the
camera turns. The rim is closer to focus. Press **Pause** near frame 12. The
same view gains detail as more light paths arrive.

In [Glass, moving](../fixtures/usd/n3/glass-moves.usda), watch the checkerboard
through the clear sphere. The squares bend around it. The adjacent frosted
sphere blurs them.

## Inspect a strand

In a stage with round **BasisCurves**, click a rope or strand in the picture.
The inspector selects its curves prim, which can contain many strands.
Look for `widths` or `primvars:widths` in **USD properties**. Each width is
a diameter in the shape’s local units. A taper can end at zero.

If you can’t see the strand, try **Show all** and check **Not shown** for its
path. Missing widths, invalid counts and ribbons with authored normals are
reported there. Select the prim in **Stage hierarchy** to inspect its
properties even when it can’t be drawn.

## Look around

| Action | Mouse                              | Trackpad                         |
| ------ | ---------------------------------- | -------------------------------- |
| Orbit  | Drag with the left or right button | Scroll with two fingers          |
| Pan    | Middle drag or hold Space and drag | Shift and two fingers            |
| Zoom   | Wheel                              | Pinch or Command and two fingers |

Dragging over a selection moves the view. Choose a stage camera from **Camera**
to return to its view, or select a camera prim and choose **Look through camera**.
**Show all** frames the scene. **Exposure** changes the displayed brightness in
stops. **Fit** estimates it from the picture.

## Make a still or a film

Pause and let the picture load. Under **Render settings**, choose the number
of samples per pixel. The default is 64. Use the view size or, when available,
the stage’s render resolution. **Render PNG…** asks for a new file name. It
renders a sharp, denoised still from the current view and exposure. Selection
lines, controls and **Show the noise** stay out of the file. **Cancel** stops
the render before saving.

For a film, run the same app from Terminal. Adjust the first line if you keep
N3 elsewhere. This command writes 24 numbered PNGs into a new or empty folder.

```sh
app="/Applications/N3.app/Contents"
"$app/MacOS/n3-viewer" film "$app/Resources/Scenes/room-moves.usda" frames \
  --camera /Room/Camera --size 960x540 --samples 64
```

Use `--shutter 0` for sharp frames. For a video, replace `frames` with a new
name ending in `.mp4`. Video requires FFmpeg 7.1 or newer on your PATH. An
existing MP4 at that path will be replaced when the film finishes.
