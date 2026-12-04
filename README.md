# glimmer

Animated decorations for the focused i3 window, written in Rust: a click-through GTK overlay drawn over the window and styled with a CSS theme.

> **A compositor is required** (picom, for example). glimmer draws transparent windows on top of your windows; without a compositor they would be opaque, so glimmer draws nothing until one runs.

This is a maintained fork of [moustacheful/glimmer](https://github.com/moustacheful/glimmer). See [CHANGELOG.md](CHANGELOG.md) for what it adds.

https://user-images.githubusercontent.com/4857535/124782646-61e90a80-df12-11eb-8930-a321ecffbee1.mp4

## Why

From the original author, written when i3-gaps was still separate from i3 (it was merged in i3 4.22):

> When using i3-gaps I ran into the following problems.
>
> - Glitches when using regular borders and titlebars that showed up in the background (as described [here](https://github.com/Airblader/i3/issues/190)), which as far as I know haven't been solved yet.
> - The above meant usually relying on transparency or dimming to have a 'highlighted' state, which for me at least beats the purpose of having all your windows in a tiled fashion. To get the highlighted effect you have to lower the opacity or dim it to the point it's too hard to read.
> - Even if borders and titlebars _did_ work properly. They just don't gel very well with the `a e s t h e t i c` anyway.
>
> Eventually I gave up and continued using vanilla i3 instead, but had this idea floating around. It focuses on those shortcomings. Does it solve them? Not too sure myself, but it was a fun experiment.

## Requirements

- i3. Sway and other Wayland compositors are not supported.
- A running compositor (see above).
- To build: Rust 1.92 or newer ([rustup](https://rustup.rs)), the GTK 3 development files (3.22 or newer), pkg-config and a C compiler.

## Installation

#### Prebuilt binary

Each [release](https://github.com/njhoffman/glimmer/releases) has a `glimmer` binary for x86_64 Linux, built on Ubuntu 22.04: it needs GTK 3 and glibc 2.35 or newer (Ubuntu 22.04, Debian 12 and later):

```
cd ~/.local/bin
curl -fLO https://github.com/njhoffman/glimmer/releases/latest/download/glimmer
curl -fLO https://github.com/njhoffman/glimmer/releases/latest/download/glimmer.sha256
sha256sum -c glimmer.sha256 && chmod +x glimmer
```

#### From source

```
git clone https://github.com/njhoffman/glimmer && cd glimmer
just install
```

`just install` installs the build dependencies if any are missing (`scripts/install-deps.sh`: apt, dnf, pacman or zypper, using `sudo` only when something is missing), runs `cargo install --locked --path .`, writes the shell completions, and links the man page and `glimmer-themes` into `~/.local`.

Without [just](https://github.com/casey/just): run `scripts/install-deps.sh` once, then `cargo install --locked --path .`.

#### Cargo

```
cargo install --locked --git https://github.com/njhoffman/glimmer
```

`cargo install glimmer` installs upstream's crate from crates.io, not this fork.

## Running

Put a theme at `~/.config/glimmer/theme.css` (start from one in [`themes/`](themes)) and start glimmer from your i3 config:

```
exec --no-startup-id glimmer
```

Started from i3, glimmer has nowhere to show warnings (a theme that doesn't parse, say): add `--log ~/.cache/glimmer.log` to append them to a file, with timestamps. `RUST_LOG=glimmer=info` logs more, such as reloads.

Only one glimmer runs per display: a second one exits with an error, so `exec_always glimmer` doesn't start one per i3 reload. Use `exec_always glimmer --replace` to restart it on every reload instead (it picks up changed options).

`glimmer --styles FILE` uses another theme. `glimmer --help` lists the options, commands and examples, and `man glimmer` has the full manual.

- **Live reload.** Edits to the theme or the rules file apply at once, without a restart, as does `pkill -USR1 -x glimmer` (`-x`, or pkill also ends `glimmer-themes`). If the theme is a symlink, its target is watched too. An edit that doesn't parse keeps the previous version and logs why.
- **Trying themes.** `glimmer preview THEME` draws THEME once on the focused window, beside the running glimmer. `glimmer-themes` lists the themes in `~/.config/glimmer` (and its `themes/` and `styles/`) in rofi and previews each pick on the window you were in. Alt+Return makes the pick the active theme by pointing `theme.css` at it, which a glimmer started without `--styles` picks up at once.
- **Per-window styles.** Every overlay gets the classes `.class-<WM_CLASS>` and `.instance-<instance>`, plus any added by rules in `~/.config/glimmer/rules.toml` that match a window's class, instance or title (regexes) or whether it is fullscreen. Title rules follow title changes, and a rule with `skip = true` gives matching windows no overlay at all (say, fullscreen games and video). See [`themes/rules.toml`](themes/rules.toml) and [`themes/per-window.css`](themes/per-window.css).
- **Animating out.** With `--linger MS`, the previous window's overlay stays for MS milliseconds with the class `.leaving` when focus moves, so a theme can fade it out.

## Theming

A theme styles two elements: `#box`, the window's boundary, and `#label`, the window title. The `.animate` class is added to their parent right after the overlay is shown, so CSS transitions from the base style to `.animate` play on every focus.

The CSS is GTK's, not the full web spec; see the [properties GTK 3 supports](https://docs.gtk.org/gtk3/css-properties.html).

A simple example, animated with transitions:

```css
#box {
  background: rgba(255, 200, 0, 0.2);
  transition: background 2s ease, margin 0.2s ease;
  margin: 10px;
}

.animate #box {
  background: transparent;
  margin: 0px;
}

#label {
  opacity: 0; /* Hide the label */
}
```

This produces:

https://user-images.githubusercontent.com/4857535/124782792-8349f680-df12-11eb-8231-4a356d33f066.mp4

## Development

```
just build       # cargo build --locked
just run         # run with themes/example.css (just run path/to/theme.css for another)
just test        # Rust and shell (bats) tests
just lint        # rustfmt, clippy and shellcheck
just probe       # end-to-end: glimmer under i3 on a headless two-monitor Xorg (just deps-dev first)
```

`just probe` starts an unprivileged Xorg with the dummy driver, picom, i3 and xterms, in several monitor layouts and scales. It checks that overlays cover the focused window through focus changes, i3 restarts, rules, reloads, monitor hot-plug and the compositor stopping.
