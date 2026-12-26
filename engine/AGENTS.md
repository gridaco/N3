# Working on the engine

The engine is a standalone path tracing renderer, with the tools that prove it. It
has its own workspace, versions and rules. From the root `AGENTS.md` only the last
section, about the repository's boundaries, applies here.

## Parts, and what each must not know

| Folder     | Owns                                                                                 | Must not know                                           |
| ---------- | ------------------------------------------------------------------------------------ | ------------------------------------------------------- |
| `render/`  | Shapes, objects, materials, lights, cameras, textures, following light, color, depth | USD, Hydra, files, windows, time, undo, who is calling  |
| `hydra/`   | Reading a Hydra scene and its changes, units and axes, a list of what it cannot show | How light is computed, the viewer                       |
| `compare/` | Drawing the same USD file with Cycles, measuring the difference, making the sheets   | Anything inside `render/`; it uses the public door only |
| `denoise/` | Taking the noise out of pictures, with a library of Intel's and one of Apple's       | How light is computed, whose picture it is              |
| `live/`    | Pictures for a window: what draws when, whose noise is taken out by whom             | How either of the two does it, windows, USD             |
| `viewer/`  | A window: looking around, selecting, moving things, how bright the picture is shown  | How light is computed; it uses the public doors only    |
| `usdview/` | A plug-in with which other programs that use Hydra can draw, such as Pixar's usdview | How light is computed; it uses the public doors only    |

`openpbr/` is no part of any program. It turns Adobe's code for materials into files of
`render/`.

## Conventions

- Lengths are meters, coordinates are right-handed, Y is up. `hydra/` converts.
- Colors are linear with Rec. 709 primaries. Light is radiance in nits.
- USD's written rules decide what a scene means. OpenPBR decides what a material
  setting means. Cycles is the reference for how light travels.

## Code

- Clear names, small modules, plain words in comments. A comment says why, not what.
- Tests sit beside the code. Known answers come first, comparisons with Cycles second.
- No dead code, no options nobody uses, no silent fallback. What cannot be shown is
  reported, not skipped.
- Never loosen a check to make it pass. A new tolerance needs a reason next to it.
- Every library is the newest release at the time it is added, pinned exactly in the
  workspace's `Cargo.toml`. When something forces an older one, say why at the pin.
- Check the license before copying code. Copied files keep their own notice.
- Keep each piece of work on the graphics card short: tens of milliseconds at most.
  A long one freezes every program on the computer.
- Every loop in a shader has a fixed bound, also when the data are wrong. One whose
  length depends on the scene asks `may_do` from `work.wgsl` before each step. So the card
  notices when something takes too long, gives it up, and gets it again in smaller pieces.
- A new pass is tried on a tiny picture first.
- The ray hardware is not safe yet: it has hung a computer. Tests leave it out unless
  `N3_TEST_RAY_HARDWARE=1` asks for it.

## Commands

`just engine verify` runs what a commit has to pass; `just engine` lists the rest.
Downloads, builds and rendered pictures go to `.cache/engine/`, which Git ignores.
