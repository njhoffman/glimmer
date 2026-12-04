# Changelog

All notable changes to this project are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the project uses
[Semantic Versioning](https://semver.org/).

Upstream (`moustacheful/glimmer`) also published 0.0.5 and 0.0.6 to crates.io
from its own release automation. Those versions have no git tags in this
repository and are not described here.

## [Unreleased]

## [0.13.0] - 2026-12-04

### Added

- `just soak [COUNT]` checks for leaks: glimmer's memory and X windows over thousands of focus changes in the headless harness.
- `--log FILE` appends log messages to FILE, with timestamps, instead of stderr, which a glimmer started from i3 can't show; errors that stop glimmer go there too.
- Rules can say `skip = true`: matching windows get no overlay, and focusing one lets the other overlays go. Rules can also match `fullscreen = true` (or `false`), so `[[rule]] fullscreen = true, skip = true` keeps overlays off fullscreen games and video; `themes/rules.toml` has it.
- Overlays of fullscreen windows have the class `fullscreen`.
- Releases include `glimmer.sha256`; the README's install steps check the download with it.

### Changed

- The focused window going into or out of fullscreen is drawn afresh (with its animation) instead of only moving its overlay, so leaving fullscreen brings back an overlay a skip rule took down.
- The crate uses Rust edition 2021.

## [0.12.0] - 2026-12-04

### Added

- One glimmer per display: a second one exits with an error naming the running one, so `exec_always glimmer` no longer starts a duplicate (and a second overlay) on every i3 reload. `--replace` takes over from the running one instead.

### Changed

- Releases pushed together no longer leave an older one marked Latest on GitHub.

### Fixed

- Resizing a window, or changing its layout (split, tabbed, a sibling opening or closing), left the overlay on the old rect until it expired: i3 sends no event for these. While an overlay is up, glimmer re-reads the window's rect every 100 ms and follows it.
- The man page's SYNOPSIS showed `--styles` as required and left out `--rules` and `--linger`; a test now checks it lists every option.
- The docs suggested `pkill -USR1 glimmer` to reload, which also ends a running `glimmer-themes`; they now say `pkill -USR1 -x glimmer`.

## [0.11.0] - 2026-12-04

### Changed

- The release binary is built on Ubuntu 22.04, so it runs with glibc 2.35 or newer (Ubuntu 22.04, Debian 12 and later) instead of needing 2.39. CI also builds and tests with Rust 1.92, the minimum in `Cargo.toml`.
- `glimmer --help` shows `--linger` in its usage line, and the docs say Alt+Return in `glimmer-themes` switches a glimmer started without `--styles` (one given a theme keeps it).
- The theme is applied at the priority of `~/.config/gtk-3.0/gtk.css` instead of GTK's lowest, so what a glimmer theme sets on `#box` and `#label` wins over a user gtk.css (or GTK theme) styling `box` or `label`. Properties the theme leaves out still come from them.

### Fixed

- Restarting the compositor (to reload picom's config, say) hid the focused overlay until the next focus change; it is drawn again as soon as the compositor is back, if it hasn't expired.
- A rules file that is a symlink (as dotfile managers leave it) is now reloaded when its target changes.
- A theme or rules directory that doesn't exist when glimmer starts, or is deleted and re-created, is watched again once it appears, instead of needing SIGUSR1.
- `install-deps.sh --check` listed nothing when cargo was missing; it now lists cargo (with where to get it) beside the other missing items, and a full run installs the system packages before failing on cargo.
- `install-deps.sh` and `glimmer-themes` no longer fail on bash older than 4.4 when an option list is empty.

## [0.10.2] - 2026-12-04

### Fixed

- With `--linger`, a window focused again while its overlay was lingering got a second overlay over the leaving one, and a window closed while lingering kept its overlay until the linger ended. Both now close the lingering overlay at once.
- Toggling a window floating (or back) left its overlay on the old position; it now follows the window.
- `pkill -USR1 glimmer` ended any running `glimmer preview` (and a daemon still starting up). Both now ignore SIGUSR1 until the daemon's reload handler is in place.
- `glimmer-themes`: making a theme active when `theme.css` was a regular file left no `theme.css` while its message was open. The file is now copied aside and the link swapped in before the message shows.

## [0.10.1] - 2026-12-04

### Added

- `just probe` unplugs a monitor and plugs it back while glimmer runs, and checks the overlay lands on the focused window both times.

### Changed

- The README covers the fork: the compositor requirement first, installing from this fork's releases or git, and the features added since 0.5.
- Package metadata: the description no longer mentions Sway, `repository` points at this fork, and the crate is marked `publish = false` (the `glimmer` name on crates.io is upstream's).

## [0.10.0] - 2026-12-04

### Added

- Alt+Return in `glimmer-themes` makes the picked theme the active one: `~/.config/glimmer/theme.css` becomes a symlink to it, which a running glimmer reloads at once. A `theme.css` that is a regular file is moved to `styles/previous-theme.css` first (numbered if taken), so it isn't lost. The menu marks the active theme.

## [0.9.0] - 2026-12-04

### Added

- `--linger MS` keeps the previous window's overlay for MS milliseconds when focus moves, with the class `.leaving`, so a theme can animate it out (for example `.leaving #box { opacity: 0; transition: opacity 300ms; }`). The default, 0, removes it at once as before. `themes/per-window.css` has an example.
- The theme and the rules file reload when they change on disk, and on `SIGUSR1`, without restarting glimmer. Saves that replace the file (as vim does) are caught, and a theme that is a symlink is followed to its target. An edit that doesn't parse keeps the previous theme or rules and logs why.

### Changed

- `--styles` is optional: without it glimmer uses `~/.config/glimmer/theme.css` (under `$XDG_CONFIG_HOME` if set), and exits with an error naming that file when it doesn't exist. `exec --no-startup-id glimmer` is enough in the i3 config.

## [0.8.1] - 2026-12-04

### Fixed

- `glimmer-themes` also lists the themes in `~/.config/glimmer/styles/`.

## [0.8.0] - 2026-12-04

### Added

- `glimmer preview THEME` draws one overlay over the focused window with a theme, then exits. The theme is read from disk on every run, so edits show up on the next preview. It runs beside a running glimmer without changing it, honors the rules file, and `--duration MS` sets how long the overlay stays (default 2000).
- `glimmer-themes`, a rofi menu of the themes in `~/.config/glimmer`, `~/.config/glimmer/themes` and a checkout's `themes/`. Picking one previews it on the window that was focused before rofi opened; the menu reopens on the same theme until Esc, so themes can be compared one after another. Errors, such as a CSS mistake with its line number, show in rofi. `just install` links it into `~/.local/bin`.

### Changed

- A theme that can't be read or parsed ends glimmer with a one-line error naming the file and the CSS line, instead of a panic.

## [0.7.0] - 2026-12-04

### Added

- Per-window styles. Every overlay carries the CSS classes `class-<WM_CLASS>` and `instance-<instance>`, so a theme can style windows by class with `.class-firefox #box { ... }`. A rules file (`--rules FILE`, or `~/.config/glimmer/rules.toml` when it exists) adds your own classes when a window's class, instance or title matches regular expressions, for example `title = "YouTube|Netflix"` with `add = "video"`. Invalid rules stop glimmer at startup with a message naming the rule. See glimmer(1), RULES.
- The classes follow title changes. When a focused window's title changes, the rules are checked again and classes are added and removed on the live overlay, so CSS transitions animate the change. The label shows the new title too.
- `themes/per-window.css` and `themes/rules.toml`, an example of styling windows by class and title.
- The probe checks the automatic classes and the classes a rule adds and removes when a title changes.

### Changed

- Overlay widgets are held in an `Overlay` struct instead of being found again by walking the window's children.

## [0.6.0] - 2026-12-04

### Changed

- Upgraded to gtk-rs 0.19 (gtk, gdk) and 0.22 (glib, cairo), actix 0.13 and tokio-i3ipc 0.16, from the 2021 releases. Building now needs Rust 1.92 or newer and GTK 3.22 or newer. Overlays look and behave the same.
- Overlay messages reach the GTK main loop over a `futures-channel` channel, since glib no longer has `MainContext::channel`.

### Removed

- The last two `cargo audit` warnings: the unmaintained `instant` and `proc-macro-error` crates came in through actix 0.12 and glib 0.14. The dependency tree is down from 148 to 132 crates.

## [0.5.1] - 2026-12-04

### Added

- `just audit` checks Cargo.lock against the RustSec advisory database. The Check workflow runs it on every push and pull request, and weekly.

### Fixed

- Updated `bytes` to 1.12.2 for RUSTSEC-2026-0007, an integer overflow in `BytesMut::reserve`, which glimmer's i3 event decoder calls. Also updated `tokio` (1.54.1), `anyhow` (1.0.105) and `rustix` (1.1.6) for unsoundness advisories, and `futures-util` (0.3.34), which drops the unmaintained `pin-utils`.

## [0.5.0] - 2026-12-04

### Added

- `tools/nested-i3.sh picom-stop` and `picom-start`, and probe rounds that stop and restart the compositor and switch to an empty workspace. A layout written as `NAME@SCALE` runs under that `GDK_SCALE`; the defaults include `offset@2`.

### Changed

- With no compositor running, glimmer no longer draws opaque black overlays (upstream #13). It warns at startup, draws nothing, and draws the focused window's overlay as soon as a compositor starts; if the compositor stops, the overlays are removed. Starting glimmer before picom in the i3 config now just works.
- glimmer fetches the i3 tree only for window events that draw or move an overlay (focus, move, fullscreen). Title changes, marks and urgency hints, which a busy terminal sends constantly, no longer fetch the whole tree.

### Fixed

- Overlays line up on HiDPI setups with `GDK_SCALE` set. They were twice as large and offset by twice the distance at `GDK_SCALE=2`, since i3 reports device pixels and GTK places windows in logical pixels.
- Switching to an empty workspace removes the overlay right away (upstream #2). It used to stay over the previous workspace's window, now hidden, until its two seconds ran out.
- Floating windows are looked up in the i3 tree too. glimmer used to fall back to the focus event's own copy of a floating window, whose position can be stale.

## [0.4.0] - 2026-12-04

### Added

- `just probe` tests on real multiple monitors: an unprivileged Xorg with the dummy video driver and two RandR outputs of different sizes, which GTK sees as two monitors. It checks that overlays cover the focused window on each monitor in four layouts (side by side, primary on the right, stacked, vertically offset) and after an i3 restart. When the dummy driver isn't installed, it is downloaded into `~/.cache/glimmer/xorg-dummy` without sudo.
- glimmer logs the monitors GTK reports at startup (`RUST_LOG=glimmer=info`), and each overlay it creates, moves and removes (`RUST_LOG=glimmer=debug`).
- `just deps-dev` (`scripts/install-deps.sh --dev`) installs the test tools with apt: Xorg and its dummy driver, picom, i3, xterm, the X utilities, bats, shellcheck and just, skipping any already present.
- A Check workflow for pushes and pull requests: rustfmt, clippy, shellcheck, the Rust and shell tests, and the multi-monitor probe.

### Changed

- `just lint` also checks the scripts in `tools/`.

### Fixed

- Switching back to a window about two seconds after its last event no longer loses its overlay, or removes it right after it is drawn. Each window had an actor that stopped itself two seconds after its last event, and an event arriving while it stopped was dropped. The manager now converts every event and sends every overlay message itself, in order, and owns the two-second removal.
- glimmer no longer panics if a window event arrives before the GTK side is ready.
- Cargo.lock no longer pins the yanked `pin-project-lite` 0.2.16 (now 0.2.19).

### Removed

- The Xvfb harness with i3 `fake-outputs`, in which GTK saw a single monitor.

## [0.3.0] - 2026-12-04

### Added

- `glimmer completions SHELL` prints a completion script for bash, zsh, fish, elvish or PowerShell, generated from the same definition as the parser.
- A man page, `glimmer(1)`, covering the options, commands, theming selectors, environment variables and examples. `just install` links it into `~/.local/share/man` and writes the bash, zsh and fish completions; `just man` shows it from a checkout.
- `glimmer help [COMMAND]`.

### Changed

- `--help` now shows the version and has examples and environment sections, with colored headings, flags and commands. It is plain when the output is not a terminal or `NO_COLOR` is set.
- `--styles` is required only when no command is given.

### Fixed

- `just probe` waits for glimmer to connect to i3 and polls for each overlay, instead of fixed sleeps that failed on a busy machine.

## [0.2.0] - 2026-12-04

### Added

- glimmer reconnects to i3 when the IPC connection drops (i3 restarting, or exiting and starting again), retrying with a backoff of up to 5 s. Before, overlays stopped for good until glimmer was restarted.
- Log messages on stderr, controlled with `RUST_LOG` (default `warn`; `RUST_LOG=glimmer=debug` traces each i3 event).
- `just probe`: a headless check (Xvfb, picom and an i3 with two outputs, from `tools/nested-i3.sh`) that overlays land on the focused window on both outputs and keep working across an i3 restart.

### Fixed

- An i3 event glimmer can't parse, such as one with a field from a newer i3 (upstream issues #5 and #10), is logged and skipped. Before, one such event ended glimmer's i3 subscription and no overlay was drawn again.
- Overlays are positioned through the GDK window once it is realized, for placement on multi-monitor setups.

### Changed

- Dependencies refreshed within their version ranges (clap 4.5, tokio 1.48).

## [0.1.1] - 2026-12-04

### Added

- `scripts/install-deps.sh` installs the system packages needed to build glimmer (GTK 3 development files, pkg-config, a C compiler) with apt, dnf, pacman or zypper. It does nothing when they are already present, and `--check` only lists what is missing.
- A justfile: `just build`, `just run`, `just test`, `just lint` and `just install` install the build dependencies first, and `just deps` / `just deps-check` run the script on its own.

### Changed

- The release workflow installs its build dependencies with the same script.
- The README documents building from source with the new recipes.

## [0.1.0] - 2026-12-03

### Added

- `CHANGELOG.md` and `TODO.md` for tracking this fork's changes and open work.

### Changed

- This fork starts its own version line at 0.1.0, separate from the 0.0.x versions upstream published to crates.io.
- Release builds use maintained GitHub Actions (`dtolnay/rust-toolchain`, `softprops/action-gh-release@v2`), and each GitHub release takes its notes from that version's section of this changelog.

### Fixed

- The README link to the CSS properties GTK supports now points at the current GTK 3 docs.

### Removed

- The upstream workflow that bumped the version and published to crates.io on every push to `master`.

## [0.0.4] - 2022-11-21

### Changed

- Command-line parsing upgraded to clap v4.
- Bumped `tokio-i3ipc` so glimmer parses the IPC replies of current i3 releases.

### Fixed

- No more crash on newer i3 versions whose window properties include fields the old IPC types didn't know (such as `machine`).
- `cargo install glimmer` builds again with current dependency versions.

## [0.0.2] - 2021-07-11

### Added

- A `themes/` directory with example themes (`example.css`, `flash.css`).
- README sections on theming with `#box`, `#label` and the `.animate` class.

## [0.0.1] - 2021-07-11

### Added

- Animated overlay decorations drawn over the focused i3 window, styled with a GTK CSS file passed via `--styles`.
- The window title shown as a label (`#label`) inside the overlay.
- Click-through, transparent overlay windows (requires a compositor).
- Overlays follow window moves and fullscreen changes, and are removed when the window closes.
- Prebuilt release binaries built by GitHub Actions.

### Changed

- The project was renamed from "glint" to "glimmer".
- The previous window's decoration disappears as soon as focus moves to another window.

[Unreleased]: https://github.com/njhoffman/glimmer/compare/v0.13.0...HEAD
[0.13.0]: https://github.com/njhoffman/glimmer/compare/v0.12.0...v0.13.0
[0.12.0]: https://github.com/njhoffman/glimmer/compare/v0.11.0...v0.12.0
[0.11.0]: https://github.com/njhoffman/glimmer/compare/v0.10.2...v0.11.0
[0.10.2]: https://github.com/njhoffman/glimmer/compare/v0.10.1...v0.10.2
[0.10.1]: https://github.com/njhoffman/glimmer/compare/v0.10.0...v0.10.1
[0.10.0]: https://github.com/njhoffman/glimmer/compare/v0.9.0...v0.10.0
[0.9.0]: https://github.com/njhoffman/glimmer/compare/v0.8.1...v0.9.0
[0.8.1]: https://github.com/njhoffman/glimmer/compare/v0.8.0...v0.8.1
[0.8.0]: https://github.com/njhoffman/glimmer/compare/v0.7.0...v0.8.0
[0.7.0]: https://github.com/njhoffman/glimmer/compare/v0.6.0...v0.7.0
[0.6.0]: https://github.com/njhoffman/glimmer/compare/v0.5.1...v0.6.0
[0.5.1]: https://github.com/njhoffman/glimmer/compare/v0.5.0...v0.5.1
[0.5.0]: https://github.com/njhoffman/glimmer/compare/v0.4.0...v0.5.0
[0.4.0]: https://github.com/njhoffman/glimmer/compare/v0.3.0...v0.4.0
[0.3.0]: https://github.com/njhoffman/glimmer/compare/v0.2.0...v0.3.0
[0.2.0]: https://github.com/njhoffman/glimmer/compare/v0.1.1...v0.2.0
[0.1.1]: https://github.com/njhoffman/glimmer/compare/v0.1.0...v0.1.1
[0.1.0]: https://github.com/njhoffman/glimmer/compare/v0.0.4...v0.1.0
[0.0.4]: https://github.com/njhoffman/glimmer/compare/v0.0.2...v0.0.4
[0.0.2]: https://github.com/njhoffman/glimmer/compare/v0.0.1...v0.0.2
[0.0.1]: https://github.com/njhoffman/glimmer/releases/tag/v0.0.1
