# N3 follow-up work

The [issue tracker](https://github.com/gridaco/n3/issues) records active work.
Keep the [inspector](docs/inspector.md) read-only. Scene authoring, mesh modeling,
persistent transforms, undo, keyframe editing and a browser client are deferred.

The [inspection recovery](https://github.com/gridaco/n3/issues/23) leaves
these questions open for separate decisions.

- How should a read-only timeline distinguish samples authored in different
  layers from composed times, clips and interpolated values? Keep sample
  selection separate from seeking. Leave playback speed and range controls
  for that work.
- Consider a persistent preferences model, keyboard menu navigation and
  shortcut hints together. The editor’s custom focus, theme and hint
  systems belonged to its retired shell.
- Extend point inspection only with a reliable correspondence through
  nested instances and deformation. Keep the source and the displayed
  surface distinct.

The [previous editor backlog](https://github.com/gridaco/n3/blob/aed8ff0979b535813088a13c51488d118512c30b/TODO.md)
and [proposals](rfcs/README.md) preserve ideas for future consideration. Earlier
priorities apply to that experiment.
