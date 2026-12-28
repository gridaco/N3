# One application, built by the engine workspace. Forward user paths as arguments.
set shell := ["bash", "-euo", "pipefail", "-c"]
set positional-arguments := true

root := justfile_directory()
export N3_ROOT := root
export N3_INVOCATION_DIR := invocation_directory()
export CARGO_HOME := env("CARGO_HOME", root / ".cache/cargo")
export CARGO_TARGET_DIR := env("CARGO_TARGET_DIR", root / "engine/target")

# List available commands.
default:
    @just --list

# The renderer, inspector, film output and comparison tools.
mod engine

# Build the inspector and its ZIP in build/. No Blender or Node needed.
build:
    just engine bundle

# Launch the N3 inspector with Artwork or a USD file, relative to the caller.
run scene="": build
    #!/usr/bin/env bash
    set -euo pipefail
    case "$1" in
        "") exec open -n "$N3_ROOT/build/N3.app" ;;
        /*) ;;
        *) set -- "$N3_INVOCATION_DIR/$1" ;;
    esac
    open -n "$N3_ROOT/build/N3.app" --args "$@"

# Export a film or numbered PNGs. Use --help for options.
film *args:
    cd "$N3_INVOCATION_DIR" && just engine film "$@"

# Set up the full contributor workspace, formatter and pre-push hook.
setup: tools-install hooks-install
    just engine setup

tools-install:
    python3 -B tools/format_docs.py --prepare

hooks-install:
    python3 -B tools/git_hooks.py install

# Regenerate the existing macOS icon from the N3 logo.
tools task:
    test "$1" = icon && swift tools/macos_icon.swift assets/logo/n3-logo-01-crisp.svg assets/logo/N3.icns

# List or download the large test scenes.
fixtures *names:
    python3 -B tools/fixtures.py "$@"

# Run Cargo with the engine's workspace, toolchain and cache.
cargo +args:
    cd engine && cargo "$@"

check *args:
    cd engine && cargo check --locked --workspace "$@"

fmt:
    just engine format
    python3 -B tools/format_docs.py --write

fmt-check:
    just engine format-check
    python3 -B tools/format_docs.py --check

lint:
    just engine lint

test *args:
    just engine test "$@"

# Preview the frozen mesh editor guide locally.
archive-guide *args:
    python3 -B tools/docs_preview.py "$@"

# Assemble the static GitHub Pages site.
pages:
    python3 -B tools/pages.py

tools-test:
    python3 -B -m unittest discover -s tools/tests -p 'test_*.py'

# Check the current app and renderer, distribution tooling, and archive.
verify: tools-test
    python3 -B tools/format_docs.py --check
    just engine verify
