# Working on the engine

The engine is a standalone path tracing renderer, with the tools that prove it. It
has its own workspace, versions and rules. From the root `AGENTS.md` only the last
section, about the repository's boundaries, applies here.

## What decides whether a picture is right

A picture has to be true to two things: what the file says, and how light behaves. No other
renderer is the goal. When something may be wrong, go down this list. The first that has an
answer decides:

1. **Known answers.** Where physics or arithmetic gives the result, nobody outranks it. A
   white ball under an even white sky has to vanish.
2. **Written rules.** USD decides what a scene means, MaterialX what its networks mean, and
   OpenPBR what the settings of a material mean.
3. **Other renderers, as a second opinion.** Cycles is one of them, and one of our tests. We
   use it, but we do not trust it: it is [wrong in places](../fixtures/usd/README.md#where-cycles-is-wrong).
4. **People's eyes**, for noise, for motion, and for what looks good.

So a difference from Cycles is a question, not a verdict, and it stays open until it has an
answer. A match is no proof either: we translate each scene for it, so both pictures can share
a misunderstanding.

- To find the answer, make a scene with nothing in it but that case, and go down the list.
  Write it where the next one will look: in a test, or in the scene's `doc`.
- Never change the renderer only to get closer to Cycles. Its methods are welcome when they
  hold up without it.
- Where physics and the rules leave something open, say in the code that it is a choice.

## Parts, and what each must not know

| Folder     | Owns                                                                                                | Must not know                                           |
| ---------- | --------------------------------------------------------------------------------------------------- | ------------------------------------------------------- |
| `render/`  | Shapes, objects, materials, lights, cameras, textures, following light, color, depth                | USD, Hydra, files, windows, time, undo, who is calling  |
| `hydra/`   | Reading a Hydra scene and its changes, units and axes, a list of what it cannot show                | How light is computed, the viewer                       |
| `compare/` | Drawing the same USD file with Cycles, measuring the difference, making the sheets                  | Anything inside `render/`; it uses the public door only |
| `denoise/` | Taking the noise out of pictures, with a library of Intel's and one of Apple's                      | How light is computed, whose picture it is              |
| `live/`    | Pictures without noise: what draws when for a window, whose noise is taken out by whom              | How either of the two does it, windows, USD             |
| `viewer/`  | A window: looking around, playing, selecting, moving things, how bright the picture is shown. Films | How light is computed; it uses the public doors only    |
| `usdview/` | A plug-in with which other programs that use Hydra can draw, such as Pixar's usdview                | How light is computed; it uses the public doors only    |

`openpbr/` is no part of any program. It turns Adobe's code for materials into files of
`render/`.

## Conventions

- Lengths are meters, coordinates are right-handed, Y is up. `hydra/` converts.
- Colors are linear with Rec. 709 primaries. Light is radiance in nits.

## Code

- Clear names, small modules, plain words in comments. A comment says why, not what.
- Tests sit beside the code. What has a known answer is tested against that answer. A
  comparison with another renderer does not replace it.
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
