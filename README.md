# glimmer

## What

A tool for decorating i3 windows when they get focused, written in Rust.

https://user-images.githubusercontent.com/4857535/124782646-61e90a80-df12-11eb-8930-a321ecffbee1.mp4

## Why

When using i3-gaps I ran into the following problems.

- Glitches when using regular borders and titlebars that showed up in the background (as described [here](https://github.com/Airblader/i3/issues/190)), which as far as I know haven't been solved yet.
- The above meant usually relying on transparency or dimming to have a 'highlighted' state, which for me at least beats the purpose of having all your windows in a tiled fashion. To get the highlighted effect you have to lower the opacity or dim it to the point it's too hard to read.
- Even if borders and titlebars _did_ work properly. They just don't gel very well with the `a e s t h e t i c` anyway.

Eventually I gave up and continued using vanilla i3 instead, but had this idea floating around. It focuses on those shortcomings. Does it solve them? Not too sure myself, but it was a fun experiment.

## Requirements

- i3 (Note that Sway is not currently supported)
- A compositor, since it literally draws windows on top of your windows.
- To build it: a Rust toolchain ([rustup](https://rustup.rs)), the GTK 3 development files, pkg-config and a C compiler.

`scripts/install-deps.sh` installs the system packages on Debian/Ubuntu (apt), Fedora (dnf), Arch (pacman) and openSUSE (zypper). It does nothing if they are already present, and uses `sudo` only when something is missing. Every [just](https://github.com/casey/just) recipe below that builds runs it first.

```
just deps        # install the build dependencies only (just deps-check to list what's missing)
just build       # cargo build --locked
just run         # run with themes/example.css (just run path/to/theme.css for another)
just test        # Rust and shell tests
just install     # cargo install --locked --path .
```

Without just, run `scripts/install-deps.sh` once, then use cargo as usual.

## Installation

#### Pre built binaries

You can download a pre built-binary from the [releases page](https://github.com/moustacheful/glimmer/releases)

#### From source

```
just install
```

#### Cargo

Remember to read the requirements above! This installs upstream's crate from crates.io, not this fork.

```
cargo install glimmer
```

## Running and customizing

```
glimmer --styles=./path/to/your/theme.css
```

`glimmer --help` lists the options, commands, examples and environment variables, and `man glimmer` (or `just man` in a checkout) has the full manual, including theming. `glimmer completions bash|zsh|fish` prints a shell completion script; `just install` writes them, along with linking the man page.

The css file dictates how the window decorations look like, and they have 2 elements to customize, `#box` which represents the boundaries of the window and `#label`, which has the window title. Additionally, there's an `.animate` class applied to the parent which can help triggering animations for both the box and label.

There are some examples of this in the `themes` directory. Feel free to contribute more!

#### Note that the CSS is not full spec, and you can see the supported properties by GTK [here](https://docs.gtk.org/gtk3/css-properties.html)

A simple example for this, animated using transitions:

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

This will produce the following

https://user-images.githubusercontent.com/4857535/124782792-8349f680-df12-11eb-8231-4a356d33f066.mp4
