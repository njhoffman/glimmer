# TODO

Open work for this fork of glimmer (origin `njhoffman/glimmer`, upstream
`moustacheful/glimmer`). Sources: a read of `src/`, the CI workflows, the README,
and upstream issues #2, #5, #8, #10, #13 and draft PR #7. Rescanned
2026-12-04: an independent read of `src/` and `scripts/`, the workflows, and
upstream (no activity since 2022-11; #13 is the missing-compositor case, covered).

Reviewed: 2026-12-04

No open items.

## Completed

### Bugs (completed 2026-12-04)

- [x] **`pkill -USR1 glimmer` also kills glimmer-themes.** (p2) [bug] (done 2026-12-04 05:31) pkill matches part of the process name, so the command the README and man page suggest also hits the `glimmer-themes` bash script, which SIGUSR1 ends. Document `pkill -USR1 -x glimmer`.
      Done: the man page and README say `pkill -USR1 -x glimmer`, and why.
- [x] **Resizes and layout changes leave the overlay on the old rect.** (p2) [bug] (done 2026-12-04 05:47) i3 sends no window event for a resize (mouse or keyboard), a split/tabbed layout change or a sibling closing, so the overlay stays put until it expires. Options: re-read the tree while an overlay is shown, refetch on i3 `binding` events, or watch the window's X geometry (foreign GDK window, reparented by i3).
      Done (polling, as decided): while overlays are up, the i3 task re-reads the tree every 100 ms beside the event stream; the manager sends `Update` when a rect changed, without extending the lifetime. Unit tests, and a probe resize that failed before.
- [x] **Nothing stops a second daemon.** (p2) [bug] (done 2026-12-04 05:35) `exec_always glimmer` starts another one on every i3 reload, and each draws its own overlay. Take a lock per display in `$XDG_RUNTIME_DIR`; a second instance exits, or replaces the first with `--replace`.
      Done: `src/instance.rs` flocks `$XDG_RUNTIME_DIR/glimmer-<display>.lock`; a second daemon exits 1 naming the first, `--replace` takes over. Unit tests and a probe round.
- [x] **Fullscreen windows get an overlay too.** (p3) [bug] (done 2026-12-04 05:56) It is drawn over a fullscreen video or game for its lifetime. Make it a choice (an option, or a rule).
      Done: rules match `fullscreen = true|false`, and fullscreen overlays get the class `fullscreen`; `[[rule]] fullscreen = true, skip = true` leaves them out (in themes/rules.toml). Leaving fullscreen redraws the overlay.

### Features (completed 2026-12-04)

- [x] **A rule to skip windows.** (p3) [feature] (done 2026-12-04 05:56) Rules only add classes; `skip = true` would keep rofi, games or mpv from getting an overlay at all, rather than hiding one with CSS.
      Done: `skip = true` (with or without `add`); focusing a skipped window clears the others, a window becoming skipped loses its overlay. Unit tests and a probe round.
- [x] **Somewhere for logs to go.** (p3) [feature] (done 2026-12-04 05:59) A daemon started from i3 has nowhere useful for its warnings (a theme that doesn't parse, say). Add `--log FILE`, or document a redirect in the i3 `exec` line.
      Done: `--log FILE` appends timestamped messages (env_logger's humantime feature, file only); errors that stop glimmer go there too.

### Tests and chores (completed 2026-12-04)

- [x] **A long-running test.** (p3) [test] (done 2026-12-04 06:05) Thousands of focus changes in the harness, checking that memory and the X window count stay flat: every focus creates and destroys a GTK window, so a slow leak would only show over days.
      Done: `just soak [COUNT]` (tools/soak.sh): 3000 focus changes moved RSS by +68 kB of 101 MB and left no overlay windows; it fails past 8 MB growth, leftover windows or logged warnings. Not in CI (90 s).
- [x] **Checksums on releases.** (p3) [chore] (done 2026-12-04 05:48) Publish `glimmer.sha256` beside the binary.
      Done: the release job publishes `glimmer.sha256`; the README checks it.
- [x] **Move to edition 2021.** (p3) [chore] (done 2026-12-04 05:51) The crate is on 2018 (array `into_iter` by reference, among others); `cargo fix --edition`.
      Done: `cargo fix --edition` changed nothing; `edition = "2021"` (and its feature resolver) builds and passes as before.

### Bugs (completed 2026-12-04)

- [x] **A window refocused while its overlay lingers gets a second overlay.** (p2) [bug] (done 2026-12-04 05:09) `Overlays::leaving` (`src/gtk_utils.rs`) is keyed by a serial, not the window id. With `--linger`, focusing A, B, then A again draws a new A overlay over the old one, which still has `.leaving`; closing A doesn't remove a lingering A either (`destroy` only looks in `windows`), against the man page. Key `leaving` by window id, close (or revive) it in `create`, close it in `destroy`; add a probe check.
      Done: lingering overlays are keyed by window id (with a serial for their timers); `create` and `destroy` close the window's lingering overlay. Probe checks both.
- [x] **Toggling floating leaves the overlay on the old rect.** (p2) [bug] (done 2026-12-04 05:09) `overlay::needs` maps `WindowChange::Floating` to `Nothing`, so after mod+shift+space the overlay stays on the tiled rect until it expires. Treat it like `Move` (`Tree` then `Update`); add a probe check.
      Done: `Floating` fetches the tree and sends `Update`. Probe toggles floating on and off.
- [x] **glimmer-themes leaves no theme.css while its rofi message is open.** (p2) [bug] (done 2026-12-04 05:09) When `theme.css` is a regular file, `activate` moves it into `styles/` and shows the rofi message before linking the new one, so the daemon sees it missing (a failed reload), and a killed script leaves no theme at all. Swap the link in first, then say what moved.
      Done: the old theme.css is copied aside, the link is swapped in, then the message shows; bats checks theme.css is a link while it does.
- [x] **SIGUSR1 kills `glimmer preview`, and the daemon before its handler is up.** (p2) [bug] (done 2026-12-04 05:09) The handler is installed in the actix thread after GTK and the theme load; preview never installs one, so `pkill -USR1 glimmer` (as the README says) ends any running preview. Ignore SIGUSR1 at the top of `main` (and in preview), and say `pkill -USR1 -x glimmer`.
      Done: SIGUSR1 is ignored from the start of `main`; the daemon's handler replaces that once it runs. Probe signals a preview, which keeps running.
- [x] **A symlinked rules file isn't reloaded when its target changes.** (p3) [bug] (done 2026-12-04 05:15) `reload::targets` resolves only the theme's symlink. Dotfile managers link `rules.toml`; resolve it the same way.
      Done: `targets` resolves both the theme's and the rules file's links (and a dangling link's target from the link text).
- [x] **Config directories created after start are never watched.** (p3) [bug] (done 2026-12-04 05:15) `Reloader::watch` skips missing directories and only runs again after a reload, so a `~/.config/glimmer` (or a re-created dotfiles directory) made later needs SIGUSR1. Watch the nearest existing ancestor, or document it.
      Done: a missing directory is watched through its nearest existing ancestor and re-watched when it appears; an event on a watched directory itself (deleted) re-plans the watches. Probe deletes and re-creates the theme's directory.
- [x] **A restarted compositor doesn't bring the focused overlay back.** (p3) [bug] (done 2026-12-04 05:17) `compositor_changed(false)` drops the overlays without keeping the focused one in `waiting`, so after picom restarts nothing shows until the next focus. Keep it.
      Done: `Overlay` keeps its `WindowShim`; when the compositor stops, the focused one goes to `waiting` and is drawn again when one starts (within its lifetime). Probe restarts picom under a shown overlay.
- [x] **`install-deps.sh --check` exits on missing cargo before listing anything.** (p3) [bug] (done 2026-12-04 05:12) The cargo check exits 1 first; add it to `missing` instead.
      Done: cargo is listed with the other missing items (with the rustup hint); a full run installs the system packages, then fails on cargo.

### Theming (completed 2026-12-04)

- [x] **Theme CSS is added at fallback priority.** (p3) [bug] (done 2026-12-04 05:18) `add_provider_for_screen(.., 1)` (upstream's value) is `GTK_STYLE_PROVIDER_PRIORITY_FALLBACK`, so the GTK theme and `~/.config/gtk-3.0/gtk.css` win over `#box`/`#label` rules on the same properties. Verify with a gtk.css that styles `label`, then use `STYLE_PROVIDER_PRIORITY_APPLICATION` (or `USER`).
      Done: verified with PyGObject on the harness display: a user gtk.css `label { color }` beat `#label` at priorities 1 and 600 (APPLICATION, the suggested fix) and lost at 800; the GTK theme (Yaru) didn't override it even at 1. The theme now loads at `STYLE_PROVIDER_PRIORITY_USER`.

### Docs (completed 2026-12-04)

- [x] **Alt+Return and reload docs assume the default theme.** (p3) [docs] (done 2026-12-04 05:19) glimmer-themes' header and the man page say a running glimmer picks up the new `theme.css`; one started with `--styles X` doesn't. `glimmer --help`'s usage line leaves out `--linger`.
      Done: the man page, glimmer-themes' header and the README say it applies to a glimmer started without `--styles`; the usage line shows `--linger`.
- [x] **CLAUDE.md is out of date.** (p3) [docs] (done 2026-12-04 05:19) Its `Messages` list lacks `Retitle` and `Reload`, and its line references in gtk_utils.rs (57-71, 134) no longer match.
      Done: `Messages` lists `Retitle` and `Reload`; line references replaced by names; theme priority and lifecycle updated.

### CI and release (completed 2026-12-04)

- [x] **Check the minimum Rust version in CI.** (p3) [chore] (done 2026-12-04 05:21) `rust-version = "1.92"` is never built; add a job on 1.92 (`dtolnay/rust-toolchain@1.92`, `cargo check --locked`).
      Done: a `minimum` job builds and tests with Rust 1.92 on ubuntu-22.04 (checked locally with `cargo +1.92 check`).
- [x] **The release binary needs a recent glibc.** (p3) [chore] (done 2026-12-04 05:21) It is built on `ubuntu-latest` (24.04, glibc 2.39), so it won't start on older distros. Build on the oldest supported runner (ubuntu-22.04), or say which distros it runs on in the README.
      Done: releases build on ubuntu-22.04 (glibc 2.35); the README says which distros the binary runs on.
- [x] **Scripts assume bash 4.4 and GNU coreutils.** (p3) [chore] (done 2026-12-04 05:12) Empty `"${arr[@]}"` under `set -u` (glimmer-themes' preview options, install-deps' `as_root`) fails on older bash; `mv -T` is GNU. Fine on current Linux; guard the arrays or note the requirement.
      Done: possibly-empty arrays expand as `${a[@]+"${a[@]}"}`; glimmer-themes notes it needs GNU coreutils.

### Fork housekeeping and release (completed 2026-12-04)

- [x] **Decide the fork's version line.** (p1) [chore] (done 2026-12-04 00:07) Cargo.toml said `0.0.6-alpha.1`, but upstream already published 0.0.5 and 0.0.6 to crates.io.
      Decided: the fork starts its own line at 0.1.0 (Cargo.toml and Cargo.lock).
- [x] **Land the multi-monitor positioning work.** (p1) [bug] (done 2026-12-04 00:25) Uncommitted change in `src/gtk_utils.rs`: realize the window and move it through the GDK window, positioning it once before `show_all` and once after.
      Done in 0.2.0. `just probe` checks it on two i3 outputs at different offsets in a headless session. GTK sees one monitor there, so GTK's own per-monitor handling was not reproduced.
      Check it on two or more monitors with different offsets, then commit it with a CHANGELOG entry.
      The second `update_window_position` call after `show_all` may be redundant once the first one realizes the window; check whether it causes a visible jump.
- [x] **Disable the upstream bump/publish workflow.** (p2) [chore] (done 2026-12-04 00:07) `.github/workflows/bump.yaml` runs `cargo release patch` and publishes to crates.io using upstream secrets (`COMMIT_KEY`, `PUBLISH_KEY`).
      It only triggers on `master` and this fork uses `main`, so it never runs here. It is dead code that would publish under upstream's crate name if it ever triggered. Remove it, or replace it with a no-publish flow.
- [x] **Modernize the release workflow.** (p2) [chore] (done 2026-12-04 00:07) `build-and-release.yaml` uses the archived `actions-rs/toolchain@v1` and `softprops/action-gh-release@v1`, and runs `apt-get install` without `apt-get update`.
      Done in 0.1.0: maintained actions, `apt-get update`, and release notes taken from the tag's CHANGELOG section, so a release made here matches one made with `gh release create`.
- [x] **Add a CI check workflow.** (p2) [chore] (done 2026-12-04 02:45) Nothing builds pull requests or pushes to `main`. Add a job that runs `cargo fmt --check`, `cargo clippy -- -D warnings`, `cargo test` and `cargo build --locked` with `libgtk-3-dev` installed.
      Done in 0.4.0: `.github/workflows/check.yaml` runs fmt, clippy, shellcheck, the Rust and bats tests and `just probe`.
- [x] **Install system build dependencies from the project's recipes.** (p1) [chore] (done 2026-12-04 00:09) Building needs the GTK 3 headers, pkg-config and a C compiler, and nothing installs them. A fresh clone fails in `pango-sys`'s build script.
      Add `scripts/install-deps.sh` (apt/dnf/pacman/zypper, installs only what is missing) and a justfile whose `build`/`run`/`test`/`lint`/`install` run it first. CI and the README use the same script.
- [x] **Fix the package metadata.** (p3) [docs] (done 2026-12-04 04:45) In `Cargo.toml`, `description` says "i3/Sway" but Sway is unsupported, and `repository` points at upstream. Decide whether the fork keeps the crate name `glimmer` (which it can't publish to crates.io) or gets renamed.
      Done: description without Sway, `repository` set to the fork, and `publish = false`; the crate keeps the name `glimmer` (the binary, man page and completions all use it), and is installed from git or the releases.
- [x] **Ignore local tool state.** (p3) [chore] (done 2026-12-04 04:45) `.gitignore` only lists `/target`, so `.claude/settings.local.json` shows up as untracked. Add `.claude/settings.local.json`.
      Done: `/.claude/settings.local.json` is in `.gitignore`.

### Robustness (completed 2026-12-04)

- [x] **Survive i3 IPC errors instead of silently dying.** (p1) [bug] (done 2026-12-04 00:25) `src/actors/i3_ipc.rs:74` calls `i3_subscribe().await.unwrap()` inside `actix::spawn`.
      Any deserialization error (upstream #5 `unknown variant none`, #10 `unknown variant machine`) or a dropped socket (an `i3-msg restart`) panics that task. The GTK thread keeps running, so glimmer stays alive but never draws again.
      Skipping a bad event is not possible with the stock listener. `tokio_i3ipc::codec::EventCodec::decode` (0.15 and 0.16, the latest) runs `decode_event(..)?` before `src.advance(..)`, so a payload that fails to parse stays in the buffer.
      On top of that, tokio-util's `FramedRead` goes into its `Errored` state and yields nothing more. One unknown field therefore ends the event stream for good.
      Done in 0.2.0: `src/i3_event_codec.rs` skips past each frame before parsing it, and the listener reconnects with a backoff capped at 5 s. `just probe` covers an i3 restart.
- [x] **Warn or exit when no compositor is running.** (p2) [bug] (done 2026-12-04 03:27) Without a compositor, overlays render as opaque black windows for a second or two (upstream #13).
      Done: glimmer warns, draws nothing while no compositor runs, and draws the focused overlay when one starts (`composited-changed`); the probe stops and restarts picom.
      Check `gdk::Screen::is_composited()` in `gtk_utils::setup` and fail with a clear message, or at least warn, before the first overlay is drawn.
- [x] **Clear the overlay on workspace switches.** (p2) [bug] (done 2026-12-04 03:29) Only `Subscribe::Window` is used. Switching to an empty workspace emits no window focus event, so the previous overlay lingers on the new workspace until its 2 s timer fires (the rest of upstream #2).
      Done: glimmer subscribes to workspace events and clears overlays when the focused workspace has no windows; covered by the probe.
      Subscribe to `Workspace` events and send `Destroy` on `focus` (or keep it if the focused workspace still holds the window).
- [x] **Handle HiDPI scaling.** (p2) [bug] (done 2026-12-04 03:32) i3 rects are in device pixels, but GTK window coordinates and sizes are in logical pixels when `GDK_SCALE` > 1, so overlays would be misplaced and twice as large.
      Done: `Geometry::to_logical` divides by the window's scale factor (rounding outward); `just probe` runs the offset layout at `GDK_SCALE=2`.
      Not verified yet. Divide by `window.scale_factor()` in `update_window_position` and test with `GDK_SCALE=2`.
- [x] **Avoid a full `get_tree` per window event.** (p2) [perf] (done 2026-12-04 03:25) `i3_subscribe` fetches and deserializes the whole i3 tree on every window event (including `title` and `mark`, which are then dropped as `Messages::None`).
      Done: only focus, move and fullscreen fetch the tree; close uses the event, and other events are skipped (`overlay::needs`).
      Filter out ignored `WindowChange` kinds before `get_tree`. For `focus`, try the event's own `container.rect` first, since the event already carries it.
- [x] **Stop panicking when the GTK channel is closed.** (p3) [bug] (done 2026-12-04 03:24) `glimmer_instance.rs:42` and `:98` call `sender.send(...).unwrap()`. During shutdown the receiver is gone and every live instance panics in `stopped`. Ignore or log the error instead.
      Done in 0.4.0: the instance actor is gone and the manager logs a closed channel instead of panicking.
- [x] **Hold widget references instead of re-walking children.** (p3) [refactor] (done 2026-12-04 04:08) `update_window_position` reaches the `Box` with `children().first().unwrap().downcast_ref().unwrap()` twice.
      Done in 0.7.0: an `Overlay` struct holds the window and its widgets.
      Store a small struct (`Window`, `Fixed`, `Box`, `Label`) in the `windows` map instead. This also lets `Update` refresh the label when a `title` change arrives.

### Features (completed 2026-12-04)

- [x] **Try themes from a rofi menu.** (p2) [feature] (done 2026-12-04 04:12) Preview stylesheets on the last focused window, reading each file fresh.
      Done in 0.8.0: `glimmer preview THEME` and `scripts/glimmer-themes` (rofi).
- [x] **Make a previewed theme the active one.** (p3) [feature] (done 2026-12-04 04:30) A rofi key in `glimmer-themes` to switch the running glimmer to the picked theme. Needs live reload (below) so the daemon picks it up without a restart.
      Done: Alt+Return in `glimmer-themes` relinks `~/.config/glimmer/theme.css` to the pick; a regular theme.css moves to `styles/previous-theme.css` first.
- [x] **Per-window styles by class or title.** (p2) [feature] (done 2026-12-04 04:08) Let themes style windows differently by WM_CLASS, instance or title.
      Done in 0.7.0: automatic `.class-*`/`.instance-*` classes and a TOML rules file (`--rules`) whose regex rules add classes; they follow title changes.
- [x] **State classes instead of destroying other overlays.** (p3) [feature] (done 2026-12-04 04:22) `gtk_utils.rs:133` notes the plan: rather than `destroy_other_windows`, add classes such as `.focused`/`.leaving` so themes can animate an outgoing decoration, and destroy the window only after the transition ends.
      Done: with `--linger MS` the outgoing overlay gets `.leaving` and is closed when the linger ends (GTK 3 has no transition-end signal, so the duration is given); the default 0 keeps the immediate removal.
- [x] **Default styles path.** (p3) [feature] (done 2026-12-04 04:15) `--styles` is required. Fall back to `$XDG_CONFIG_HOME/glimmer/style.css` when it's not given, and print a clear error if neither exists.
      Done: `--styles` falls back to `~/.config/glimmer/theme.css` (the name already in use here and in the man page, rather than `style.css`), with an error naming it when missing.
- [x] **Reload CSS without restarting.** (p3) [feature] (done 2026-12-04 04:18) Reload the stylesheet on SIGUSR1 or when the file changes, so theme work doesn't need a restart.
      Done: the theme and rules reload on file changes (directory watches, following a theme symlink) and on SIGUSR1; invalid edits keep the previous version.

- [x] **Colored help with version, shell completions and a man page.** (p2) [feature] (done 2026-12-04 00:34) `src/cli.rs`: notifyd-style help (version line, examples, environment), `glimmer completions SHELL` via clap_complete, `share/man/man1/glimmer.1` kept in step with the parser by a unit test. Done in 0.3.0.

### Dependencies (completed 2026-12-04)

- [x] **Upgrade gtk-rs and the actor stack.** (p2) [refactor] (done 2026-12-04 03:58) Pinned to gtk/gdk/glib/cairo 0.14 (2021), actix 0.12 and tokio-i3ipc 0.15. gtk3-rs ends at 0.18. Clears the last two `cargo audit` warnings.
      Done in 0.6.0: gtk/gdk 0.19, glib/cairo 0.22, actix 0.13, tokio-i3ipc 0.16. The GTK channel is now futures-channel (glib dropped `MainContext::channel`); `cargo audit` reports nothing.
      `glib::MainContext::channel` is gone in newer glib, and `*Builder::new()` became `::builder()`, so the upgrade needs code changes in `gtk_utils.rs` and `main.rs`. Also move from edition 2018 to 2021.
- [x] **Audit dependencies.** (p2) [chore] (done 2026-12-04 03:52) Run `cargo audit` against the 2021-era lockfile and fix or document any advisories (the gtk3-rs crates themselves are flagged as unmaintained).
      Done in 0.5.1: fixed RUSTSEC-2026-0007 (`bytes`) and three unsoundness advisories by updating crates; `cargo audit` runs in CI and weekly. Left: `instant` (through actix 0.12's parking_lot 0.11) and `proc-macro-error` (through glib-macros 0.14), both unmaintained; the upgrade below removes them.

### Tests and docs (completed 2026-12-04)

- [x] **Find the case the GDK positioning change fixes.** (p3) [test] (done 2026-12-04 04:53) With the 0.2.0 change reverted (plain `gtk::Window::move_`), overlays were still placed correctly in all four `just probe` layouts (24/24 on reruns). The one failure seen, in the `left` layout, was most likely the lost-event race fixed in 0.4.0.
      Done: not reproducible. With the change reverted, `just probe` passed every check twice in side, left, stacked and offset at GDK_SCALE 1, and offset, left and stacked at 2, including a new hot-plug round (DUMMY1 off and back on while glimmer runs). Mixed per-monitor scales can't occur: GTK 3 on X11 has one scale per process. The GDK move stays, as it costs nothing.
      Try what the probe doesn't cover yet: mixed scales (`GDK_SCALE`), a monitor hot-plugged while glimmer runs (`xrandr --output DUMMY1 --off/--auto`), and the exact setup that showed the bug, then add it as a probe layout.
- [x] **Multi-monitor tests where GTK sees several monitors.** (p1) [test] (done 2026-12-04 02:45) `just probe` splits outputs only inside i3 (`fake-outputs`), so GTK sees one wide monitor. Xvfb and Xephyr here can't expose RandR monitors (`xrandr --setmonitor` is a no-op) and Xvfb's Xinerama drops the second screen.
      Done in 0.4.0: `tools/nested-i3.sh` runs an unprivileged Xorg with the dummy driver (DUMMY0, DUMMY1) in four layouts, and the probe checks that glimmer's GTK logs two monitors.
- [x] **Add unit tests.** (p2) [test] (done 2026-12-04 03:24) There are no tests. Cover `Find::find_node` (match at the root, deep match, missing id), `From<Rect> for Geometry`, and the `WindowChange` to `Messages` mapping.
      Done: tests in `src/overlay.rs` and `src/actors/i3_ipc.rs`; they found that `find_node` skipped floating windows.
      To test the mapping, move it out of `GlimmerInstance::handle` into a pure function.
- [x] **Refresh the README.** (p3) [docs] (done 2026-12-04 04:45) It claims Rust 1.53 is the tested version, says "i3-gaps" (merged into i3 since 4.22, see upstream #10), and links the releases page and `cargo install glimmer` to upstream.
      Done: compositor requirement up front, the fork's releases and `cargo install --git`, i3-gaps noted as merged, and the features since 0.5 (default theme, reload, preview and glimmer-themes, rules, --linger), plus a development section.
      Put the compositor requirement up front (upstream #13), and document the fork's install path.
