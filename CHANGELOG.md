# Changelog

All notable changes to this project are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the project uses
[Semantic Versioning](https://semver.org/).

Upstream (`moustacheful/glimmer`) also published 0.0.5 and 0.0.6 to crates.io
from its own release automation. Those versions have no git tags in this
repository and are not described here.

## [Unreleased]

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

[Unreleased]: https://github.com/njhoffman/glimmer/compare/v0.1.1...HEAD
[0.1.1]: https://github.com/njhoffman/glimmer/compare/v0.1.0...v0.1.1
[0.1.0]: https://github.com/njhoffman/glimmer/compare/v0.0.4...v0.1.0
[0.0.4]: https://github.com/njhoffman/glimmer/compare/v0.0.2...v0.0.4
[0.0.2]: https://github.com/njhoffman/glimmer/compare/v0.0.1...v0.0.2
[0.0.1]: https://github.com/njhoffman/glimmer/releases/tag/v0.0.1
