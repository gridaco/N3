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

Drag either panel border to resize it. In a small window, use **Stage** and
**Inspector** to switch between panels. Widen the window to return to your
previous layout. The Stage count includes each placed render object.
A mesh split into three materials can count as three. Lights are separate.

Use a disclosure arrow to explore children. Click a surface in the picture to
find it in the tree. Clicking an instance selects the whole instance. Expand
it to inspect an individual child. A numbered point instance shows values for
its instancer. Press **Escape** to clear the selection.

**World transform** uses meters with Y up. **USD properties** use the file’s
units and axes. Hover over a value for its type and source, or over a material
to see its binding. Large arrays are identified by type. A prim can be in the
tree even when hidden or unsupported. Check **Not shown** for rendering
limitations. A scene with no lights or emissive surfaces may use a preview light.

## Compare and isolate objects

Point at a row to outline its visible geometry. Point at the picture to
highlight its row or the closest collapsed parent. Click either way to
select. **Shift-click** adds or removes an item. The last item selected
supplies the properties in the Inspector.

- Choose **Box** above the picture. Drag across the items you want and
  release or press **Enter**. Hold **Shift** when you start to add them.
  **Escape** cancels. You can still orbit with Option or the right button.
  Turn **Box** off to orbit with the left button again.
- With the picture active, **Tab** and **Shift+Tab** step through visible
  items in path order. **Command+A** selects them all. A visible pixel in
  the box is enough. A group picked in the tree includes its children.
- Turn on **X-ray** with **Option+Z** to reach covered objects with Box,
  Tab or Command+A. Their projected bounds count, including empty space
  inside a box. A click keeps picking the first surface. X-ray respects
  Local View and the file’s visibility.
- Press **/** or choose **View → Local View** to fit the selection and
  look past everything else. Other objects still cast shadows and appear
  in reflections. Choose **Exit Local** or press **/** to restore the
  previous view. You can still inspect hidden prims in the tree.
- While dragging the playhead, press **Escape** to restore the starting
  frame. Release to resume the previous playback state.

## Measure a piece

Isolate one pawn, press **2** for Front and **Shift+R** for rulers.
You can also choose **2D rulers** from **View** or the right-click menu.
The strips show stage coordinates from the projected origin. The blue
intervals mark the selection. Each has endpoint labels and a span when
there is room. Read the black pawn’s width at about **42.03 mm**.

Switch to Top with **6** to see the footprint. **View → Display units**
offers millimeters, centimeters, meters, inches and feet. The stage’s
up axis and unit scale are applied automatically. Changing the labels
leaves the geometry, zoom and output size alone. Rulers hide in free 3D.

Object spans use the renderer’s evaluated bounds. They can be wider than
the silhouette on a rotated object. A subdivision surface can also be
smaller than its original control mesh.

## Inspect vertices

Select a mesh or instance. Press **Enter** or choose **Inspect vertices**.
The Stage selection stays with the object. When a piece has several meshes,
choose one from the list. On a chess pawn, pick **Geom_Body/Render** to
inspect the base and **Geom_Top/Render** for the ball.

- Click near a dark point. Hold **Shift** to toggle more points. Drag
  with **Box** to select an area. **Tab** and **Shift+Tab** cycle by
  point index. **Command+A** selects eligible points in the picture.
- Press **Shift+2** to frame the chosen points. A single point moves
  to the center at the same zoom. In 2D the rulers measure the bounds
  of all the chosen points together.
- **Option+Z** or **X-ray** includes covered points. A click still
  prefers the nearest of overlapping points. Turn X-ray off to hide
  rear markers without clearing their selection.
- An orange edge has both ends selected. A gradient means just one.
  A face picks up the tint only when every corner is selected.
- **/** isolates the current mesh. Press **Enter** again to leave
  vertex inspection. **Escape** first cancels a box or clears selected
  points, then leaves vertex inspection.

![Eight selected points on a cube. Only visible corners are marked. Each of the six original faces is a quad.](pictures/vertices.webp)

The active point’s position is in world meters with Y up. The list gives
source indices and local positions in the mesh’s own units. Subdivision
shows the original control cage. Its points can sit off the smooth
surface. **Display triangles** counts the triangles N3 draws after
subdivision and material splitting.

Changing a point’s position over time preserves its number. A different
topology, a different instance ID or a missing mesh clears the component
selection. For a large group choose a specific mesh or copy. Nested
point instancers, deformed skeletons and generated primitives without
source mesh points have no reliable mapping here. N3 explains the
limitation in the Inspector.

## Compare shape and materials

Hold **Z** over the picture. Point in one of three directions and release.
Move back to the center, point to an empty sector or press **Escape** to
cancel. You can also click the current mode above the picture or use
**View → Display**.

| Direction | Mode          | What you see                                                                                              |
| --------- | ------------- | --------------------------------------------------------------------------------------------------------- |
| Down      | **Rendered**  | The live path tracer, with the scene’s materials, lighting and exposure. This is the default.             |
| Right     | **Solid**     | A neutral view of the first surface at each pixel. Light follows the view.                                |
| Left      | **Wireframe** | Original polygon loops. The fainter lines are rear edges. A faint silhouette keeps other objects visible. |

![A six-quad cube in Wireframe with a blue selection outline, fainter rear edges and a grid](pictures/wireframe.webp)

Switching views keeps the camera, time, selection and live samples.
**Rendered** is the material view. It keeps the stage lighting, including
reflections. **Solid** recovers shape from depth, so small details can
disappear at the current pixel size. It shows the first surface of glass.

- **Grid** marks the ground through the stage origin. In a planar view
  it turns to the plane you face. The interval follows zoom and display units.
- **Polygon edges** adds loops to Solid or Rendered. **Active mesh edges**
  controls the cage during vertex inspection. Wireframe always includes
  edges. Only **X-ray** extends selection through surfaces.
- Pause playback to see the scene’s polygon edges. A surface without a
  matching USD mesh keeps its silhouette. Hover over the status message
  for details. For a large stage, use **Local View** to narrow the scope.
  The scene overlay covers up to 512 displayed parts and two million
  source points. You can still inspect one mesh directly.

### Give the picture more room

Choose **View → Clean view** or press **Command+\\**. The live render
fills the window. A piece framed with **Shift+2** stays in view when the
panels disappear. Orbit, pan and zoom as usual. Press the shortcut again
or right-click and choose **Restore interface**. The panels, selection,
display mode and overlays return. Playback continues while the controls
are hidden.

**View → Show FPS** displays the last sample of application frames
submitted per second. The meter includes idle time and never requests
extra frames. It cannot measure how many frames reached the display.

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

| Action | Mouse                                             | Trackpad                         |
| ------ | ------------------------------------------------- | -------------------------------- |
| Orbit  | Drag with the left or right button                | Scroll with two fingers          |
| Pan    | Middle drag, Shift + wheel or hold Space and drag | Shift and two fingers            |
| Zoom   | Wheel                                             | Pinch or Command and two fingers |

Dragging over a selection moves the view. Option and left drag also orbit.
Hold Space before starting a left drag to pan, even with Option held. Let go
of the temporary tool to stop. The rest of that drag does nothing. Zoom
keeps the point under the pointer in place. In 2D, two fingers pan and a
twist does nothing. In 3D a twist rolls the view on supported trackpads.

Navigation leaves the file camera. Choose it from **Camera** to return to
its view at the current time, or select its prim and choose **Look through
camera**. **Show all** fits the scene at the current angle. **Exposure**
changes the displayed brightness in stops. **Fit** estimates it from the
picture.

### Look squarely at a selection

1. In **Room Moving**, pause and select **ShortBox**. Orbit slightly.
   Press **Shift+2** to frame the box without changing your angle.
2. Tap **.** to face the nearest axis. The change starts on release.
   The **2D** tab below the colored axes does the same thing.
3. Click a red X, green Y or blue Z handle. An outline marks the negative
   side. Click the facing handle again to see the opposite side.
   Press **6** to look down from above.
4. Pan or zoom, then tap **.** again. Your previous angle returns in
   perspective with your new framing. Press **Shift+2** to center the box
   again. Dragging the compass or orbiting instead starts from the angle
   on the screen.
5. Choose **Camera** in the camera list to return to the scene camera.

Try the same sequence on one pawn in the Open Chess Set. A click selects
that copy. Frame it to see the whole piece, including both the top and the
body. Other pieces can still block the view.

The **Persp** or **Ortho** button beside the tabs shows the current projection.
Switch it to keep the same angle and scale at the target. In 3D you can
orbit with either projection. Switching to perspective leaves 2D.

### View shortcuts

Choose **View** above the picture or right-click the picture. Hold the
backtick key over the picture for a circular menu. Point at a direction or
**Frame** and release the key to choose. Return to the center or press
**Escape** to cancel.

| Action                             | Keyboard              | Number pad               |
| ---------------------------------- | --------------------- | ------------------------ |
| Change projection                  | 0                     | 5                        |
| Default perspective view           | 1                     | 0                        |
| Front, right, back, left           | 2, 3, 4, 5            | 1 for front, 3 for right |
| Top, bottom                        | 6, 7                  | 7 for top                |
| Orbit left, right, down, up by 15° | **View → Viewpoints** | 4, 6, 2, 8               |
| Fit all at the default angle       | Shift+1               |                          |
| Fit the selection                  | Shift+2               |                          |

Under **View → Navigation**, choose what to restore on return to 3D,
set the transition time (120 ms initially, zero for instant) or use precise
scrolling for zoom in 3D. These choices last for the window session.
Panning and zooming finish an alignment first. Text fields and open menus
keep their keys.

## Make a still or a film

Pause and let the picture load. Under **Render settings**, choose the number
of samples per pixel. The default is 64. Use the view size or, when available,
the stage’s render resolution. **Render PNG…** asks for a new file name. It
renders a sharp, denoised still from the current view and exposure. Selection
lines, rulers, controls and **Show the noise** stay out of the file.
Local View, Grid, Solid, Wireframe, X-ray and vertex feedback affect
only the preview. The render includes the full scene and its materials.
**Cancel** stops the render before saving.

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
