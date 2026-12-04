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

# Install the build dependencies and the test tools (Xorg dummy driver, picom, i3, bats, ...)
deps-dev:
    scripts/install-deps.sh --dev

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
    shellcheck scripts/*.sh scripts/glimmer-themes tools/*.sh

# Check Cargo.lock against the RustSec advisory database (needs cargo-audit)
audit:
    cargo audit

# Install glimmer into ~/.cargo/bin, link its man page and glimmer-themes, write the completions
install: deps
    #!/usr/bin/env bash
    set -euo pipefail
    cargo install --locked --path .
    # Links into the checkout, never over a real file.
    link() {
      if [[ -e $2 && ! -L $2 ]]; then
        echo "install: $2 exists and is not a symlink; remove it first" >&2
        exit 1
      fi
      mkdir -p "${2%/*}"
      ln -sfn "$(pwd -P)/$1" "$2"
      echo "$2 -> $(pwd -P)/$1"
    }
    link share/man/man1/glimmer.1 "${XDG_DATA_HOME:-$HOME/.local/share}/man/man1/glimmer.1"
    link scripts/glimmer-themes "$HOME/.local/bin/glimmer-themes"
    just completions

# Write the completion scripts where zsh, bash and fish look for them
completions:
    #!/usr/bin/env bash
    set -euo pipefail
    cargo build --locked --quiet
    data="${XDG_DATA_HOME:-$HOME/.local/share}"
    fish="${XDG_CONFIG_HOME:-$HOME/.config}/fish"
    write() { mkdir -p "${2%/*}"; target/debug/glimmer completions "$1" > "$2"; echo "$2"; }
    write zsh "$data/zsh/site-functions/_glimmer"
    write bash "$data/bash-completion/completions/glimmer"
    if [[ -d $fish ]]; then
      write fish "$fish/completions/glimmer.fish"
    fi

# Show the man page from the checkout
man:
    man share/man/man1/glimmer.1

# Headless check of overlay placement on two monitors in each layout (NAME@SCALE sets GDK_SCALE), and across an i3 restart
probe *layouts="side left stacked offset offset@2": deps
    #!/usr/bin/env bash
    set -euo pipefail
    cargo build --locked
    dir=$(mktemp -d)
    failed=0
    for spec in {{ layouts }}; do
      layout=${spec%@*}
      scale=1
      [[ $spec == *@* ]] && scale=${spec#*@}
      echo "== layout: $layout, GDK_SCALE=$scale"
      run="$dir/$layout-$scale"
      trap 'tools/nested-i3.sh stop "$run"' EXIT
      ( eval "$(LAYOUT=$layout tools/nested-i3.sh start "$run")"
        GDK_SCALE=$scale tools/probe-overlay.sh target/debug/glimmer themes/example.css ) || failed=1
      tools/nested-i3.sh stop "$run"
    done
    if ((failed)); then
      echo "probe failed; harness logs are in $dir" >&2
    else
      rm -rf "$dir"
    fi
    exit "$failed"

# Leak check: COUNT focus changes in the headless harness; compares glimmer's memory and X windows (not in `just test`)
soak count="2000": deps
    #!/usr/bin/env bash
    set -euo pipefail
    cargo build --locked
    run=$(mktemp -d)
    trap 'tools/nested-i3.sh stop "$run"' EXIT
    eval "$(LAYOUT=side tools/nested-i3.sh start "$run")"
    tools/soak.sh target/debug/glimmer themes/example.css {{ count }}
