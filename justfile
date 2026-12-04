set shell := ["bash", "-euo", "pipefail", "-c"]

# List the recipes
default:
    @just --list --unsorted

# Install the system packages needed to build (GTK 3 headers, pkg-config, a C compiler)
deps:
    scripts/install-deps.sh

# Report missing build dependencies without installing anything
deps-check:
    scripts/install-deps.sh --check

# Build glimmer; pass cargo flags such as --release
build *args: deps
    cargo build --locked {{ args }}

# Run glimmer with a theme from themes/ or anywhere else
run styles="themes/example.css": deps
    cargo run --locked -- --styles {{ quote(styles) }}

# Run the Rust unit tests and the shell script tests (needs bats)
test: deps
    cargo test --locked
    bats tests/

# Check formatting, clippy and the shell scripts (needs shellcheck)
lint: deps
    cargo fmt --check
    cargo clippy --locked --all-targets -- -D warnings
    shellcheck scripts/*.sh

# Install glimmer into ~/.cargo/bin
install: deps
    cargo install --locked --path .

# Check overlay placement on two i3 outputs and across an i3 restart, headless
# (needs Xvfb, picom, i3, xterm and xwininfo)
probe: deps
    #!/usr/bin/env bash
    set -euo pipefail
    cargo build --locked
    dir=$(mktemp -d)
    trap 'tools/nested-i3.sh stop "$dir"; rm -rf "$dir"' EXIT
    eval "$(tools/nested-i3.sh start "$dir")"
    tools/probe-overlay.sh target/debug/glimmer themes/example.css
