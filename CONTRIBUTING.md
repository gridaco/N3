# Contributing to N3

Start with the [project rules](AGENTS.md), [engine rules](engine/AGENTS.md)
and [client boundaries](docs/architecture/architecture.md).

Use a Mac with Apple silicon, Xcode command-line tools, Rust via rustup, Python
3, `just` and Node.js 24 with npm. Use FFmpeg 7.1 or newer for video and guide
capture. `just setup` installs the repository-local pre-push hook, warms the
pinned Oxfmt cache and prepares the engine SDKs and comparison tools. App-only
builds can start with `just build`.

Keep changes focused. Add behavioral tests beside the code. Update the
[guide](docs/inspector.md) and its [replay](engine/viewer/src/app/tests/guide.rs)
when the visible experience changes. Run `just fmt`, then `just verify`.
Describe the behavior, attach relevant stills or motion for review and identify
any device checks that remain. Keep review-only media out of Git.

The pre-push hook requires a clean checkout with every pushed ref pointing
to the checked-out commit. It runs `just verify` and checks the checkout again.
It never stages, formats, commits or pushes changes.

[Development](docs/development.md) · [Testing](TESTING.md) ·
[Packaging](engine/macos/README.md) · [Proposals](rfcs/README.md) ·
[Editor archive](docs/history.md)
