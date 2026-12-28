# Working on N3

N3 is a renderer. The only N3 app is its experimental read-only USD inspector.
The [engine workspace](engine/AGENTS.md) owns the Rust crates, OpenUSD bridge,
GPU contracts and distribution. Read its instructions for work there. See the
[architecture](docs/architecture/architecture.md) for the supported clients and
[history](docs/history.md) for the retired editor.

## Product boundaries

- Route every live view, refinement, still and film through `n3-render`.
  An overlay may consume its color, depth and masks. Keep scene rendering,
  visibility and picking out of the overlay. Keep one workspace version of
  `wgpu`. Use the public renderer entry points and the host's device and queue.
- Keep USD canonical in the app. The adapter owns composition, prim paths,
  instance context, units and diagnostics. The renderer accepts evaluated
  scenes without any knowledge of USD, the window or a particular host.
- Keep user state transient. Source files and stage opinions remain untouched.
  Defer authoring, undo and features that would need a second scene renderer.
  Explicitly report what cannot be rendered.
- Preserve input ownership. Text entry, popups and active gestures take precedence
  over viewport commands. Test press, hold, release, focus, display scale and
  empty selection when relevant. Keep selection feedback independent of geometry.
  Avoid new shortcuts without an explicit request.
- The [egui skill](.agents/skills/egui/SKILL.md) covers native UI work.
  For interaction design consult the [hotkey skill](.agents/skills/ux-design-hotkeys/SKILL.md).

## Documentation and verification

1. For a visible change, update the [inspector guide](docs/inspector.md) and
   [window replay](engine/viewer/src/app/tests/guide.rs) together. Follow the
   [docs-driven development skill](.agents/skills/docs-driven-development/SKILL.md).
   Use production inputs, explicit time and real GPU output. Assert useful intermediate
   and final states. Review the actual stills and motion.
2. Preserve the archived editor's generated `docs/guide/`, templates, receipts
   and fixture provenance. Never rewrite a baseline to make a test pass.
3. Use `just fmt`, then `just verify`. The native checks require a Mac with
   Metal and the full engine setup. Keep hardware ray tests off. Report which
   checks ran and distinguish offscreen replay from physical device checks.
4. Check packaging changes with `just build` and `just engine verify-bundle`.
   Check Pages changes with `just pages`. See [testing](TESTING.md) for coverage
   and [contributing](CONTRIBUTING.md) for the clean-HEAD pre-push check.

## Repository and documentation boundaries

- Keep the README focused on the product, actual capabilities, and getting started.
  Put durable contributor instructions here, engineering rationale in
  `docs/architecture/`, concrete proposals in [rfcs/](rfcs/README.md), and
  exploratory or historical research in `docs/research/`. Link detailed contracts
  instead of copying them into each file.
- Keep larger deferred work and ideas in [TODO.md](TODO.md). Keep entries brief,
  link dedicated proposals or research when they exist, and narrow or remove
  items as they land. Use an RFC when a short item would lose meaningful
  rationale, alternatives, or open questions; self-explanatory keywords can stay
  in TODO. Record proposal status explicitly and do not infer implementation
  approval from its existence. See the RFC index for lightweight conventions.
- Repository-owned documentation (GitHub-hosted docs) includes `TODO.md`, the root
  README, contributor instructions, RFCs, and engineering/research documents.
  These may reference user-facing docs. User-facing guides and their navigation
  must never reference repository-owned docs. Audience determines this boundary;
  a path under `docs/` does not automatically make a document user-facing.
- Keep canonical fixtures and their provenance in `fixtures/`, and native sample
  documents in `examples/`. Preserve upstream attribution when adding assets.
- Disposable experiments belong in ignored `spikes/`. Promote reviewed work into
  the main source tree; maintained code must not depend on ignored experiments.
- Keep dependency caches, build output, bundles, and local review captures ignored
  (`.cache/`, `target/`, `build/`). Generated user-guide media belongs in the repository.
- Source promotion is separate from committing, publishing, or releasing. Do not
  infer authorization for those actions from a request to promote an experiment.
