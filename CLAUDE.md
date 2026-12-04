# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Project Overview

Glimmer is a visual window decoration tool for i3 window manager written in Rust. It draws animated overlay windows on top of focused i3 windows using GTK, providing visual feedback without relying on i3's built-in borders or transparency.

**Key requirement**: This project requires GTK 3.22 or newer (headers: `just deps`) and Rust 1.92 or newer (gtk-rs 0.19). It does NOT support Sway, only i3.

## Build and Development Commands

```bash
# Build the project
cargo build

# Build and run
cargo build && cargo run

# Run with custom theme
cargo run -- --styles=./themes/your-theme.css

# Install locally
cargo install --path .

# End-to-end checks in a headless two-monitor Xorg
just probe
just soak 3000   # leak check: memory and X windows over many focus changes
```

## Architecture

### Threading Model

The application uses a dual-threaded architecture:

1. **GTK Main Thread**: Handles all GTK UI operations and window rendering
2. **Actix Actor Thread**: Manages i3 IPC communication and actor system

Communication between threads happens over an unbounded `futures-channel` mpsc channel: GlimmerManager holds the sender (`gtk_utils::Sender`), and `gtk_utils::handle_messages` reads it in a `glib::spawn_future_local` task on the GTK main loop. (glib 0.19+ has no `MainContext::channel`.)

### Actor System (Actix)

The codebase uses the Actix actor framework with two actors:

#### 1. I3Ipc Actor (src/actors/i3_ipc.rs)
- Subscribes to i3 window events via tokio-i3ipc, decoding them with its own tolerant codec (src/i3_event_codec.rs) so one unparseable event doesn't end the stream
- Listens for window changes (focus, move, close, fullscreen)
- Fetches window tree data and forwards to GlimmerManager
- Reconnects with backoff (250 ms to 5 s) when i3 restarts or the connection drops
- While overlays are up, re-reads the tree every 100 ms (`poll_shown`, in a `tokio::select!` with the event stream) and sends `PolledMsg`: i3 sends no event for resizes or layout changes. The manager moves the overlay if the rect changed, without extending its lifetime (`ShownMsg` gives the windows to poll)
- Note: Uses two i3 IPC clients, one subscribed to events and one for get_tree requests

#### 2. GlimmerManager Actor (src/actors/glimmer_manager.rs)
- SystemService singleton holding the GTK sender (attached by main via AttachSenderMsg)
- Converts each event to a GTK message (src/overlay.rs) and sends it
- Removes a window's overlay 2 s after its last event: one timer per window, reset by each event, each with a serial so a timer actix ran after it was cancelled does nothing
- Sends every GTK message itself, so they reach GTK in event order. This replaces the old per-window GlimmerInstance actors, which stopped themselves and could lose events that arrived meanwhile (see the manager's tests)

### Rules (src/rules.rs)

- Every overlay gets CSS classes `class-<WM_CLASS>` and `instance-<instance>` (sanitized by `css_name`), plus the classes of matching rules from a TOML rules file (`--rules FILE`, default `~/.config/glimmer/rules.toml` if present)
- Rules match `class`, `instance` and `title` regexes and `fullscreen` (all given must match), and `add` one or more classes and/or `skip = true`; invalid files stop startup with an error naming the rule. Fullscreen windows also get the class `fullscreen`
- `overlay::message_for` turns a focus on a skipped window into `Clear` and other changes into `Destroy`; a fullscreen change on the focused window is a `Create`, so leaving fullscreen redraws it
- The manager gets the rules with the GTK sender (`AttachSenderMsg`) and computes classes in `overlay::message_for`; title events become `Messages::Retitle`, which restyles a shown overlay without extending its 2 s lifetime
- Examples: `themes/rules.toml` (parsed by a unit test) and `themes/per-window.css`

### Preview (src/preview.rs, scripts/glimmer-themes)

- `glimmer preview THEME` is one-shot: it gets the focused window from i3 (`get_tree`), loads THEME fresh with `gtk_utils::setup`, draws one overlay through `handle_messages`, and quits after `--duration` (2 s). It runs beside the daemon and needs a compositor
- `scripts/glimmer-themes` is a rofi menu over `*.css` in `~/.config/glimmer`, its `themes/` and `styles/`, and the checkout's `themes/` (`GLIMMER_THEME_DIRS` overrides; Alt+Return (rofi kb-custom-1, exit 10) relinks `theme.css` to the pick, copying a regular file to `styles/previous-theme.css` and swapping the link in with a rename; `GLIMMER`/`ROFI` name the commands, which `tests/glimmer-themes.bats` stubs)

### One daemon per display (src/instance.rs)

- The daemon takes an exclusive `flock` on `$XDG_RUNTIME_DIR/glimmer-<DISPLAY>.lock` (pid inside) before GTK starts; a second exits 1 naming the first, `--replace` SIGTERMs it and waits up to 3 s. Preview takes no lock. The probe points `XDG_RUNTIME_DIR` at its temp dir

### Reloading (src/reload.rs)

- `Reloader` (GTK thread) watches the directories of the theme (and its symlink target) and the rules file with GIO monitors, coalesces events for 150 ms, then reloads. `Theme::reload` parses into a new CssProvider and swaps it in only on success; rules are swapped in `SharedRules` (`Arc<RwLock<Arc<Rules>>>`), which the manager reads per event
- SIGUSR1 is caught by a tokio signal task in the actix thread, which sends `Messages::Reload` to the GTK loop

### GTK Layer (src/gtk_utils.rs)

Manages visual overlay windows with these responsibilities:

- **Window Creation**: Creates popup windows with RGBA transparency, positioned above all windows
- **Input Passthrough**: Uses `input_shape_combine_region` in a draw handler (`Overlay::new`) to make windows click-through
- **CSS Styling**: `Theme` loads the CSS (at `STYLE_PROVIDER_PRIORITY_USER`) that styles `#box` and `#label`; `Theme::reload` swaps it only if the new CSS parses
- **Animation**: Adds `.animate` class to container for CSS transition effects
- **Overlay struct**: holds the window and its `#container`, `#box` and `#label` widgets plus the current classes; `retitle` swaps only the classes that changed
- **Window Lifecycle**: Only one overlay is focused at a time; creating one lets the others go (`Overlays::close_others`: closed, or lingering with `.leaving` under `--linger`)

### Message Flow

```
i3 Window Event
  → I3Ipc Actor (subscribes to i3)
  → GlimmerManager Actor (converts to Messages enum, schedules removal)
  → futures-channel mpsc (gtk_utils::Sender)
  → GTK Thread (creates/updates/destroys overlay windows)
```

### Key Data Structures

**WindowDataMsg**: Contains i3 window change type and full Node data (container info, geometry, name)

**Messages enum** (src/gtk_utils.rs):
- `Create(WindowShim)`: Build new overlay window (held back while no compositor runs)
- `Update(WindowShim)`: Reposition existing overlay
- `Retitle(WindowShim)`: New title and classes for a shown overlay (title rules)
- `Destroy(usize)`: Remove overlay by window ID
- `Clear`: Remove every overlay (focus moved to an empty workspace)
- `Reload`: Read the theme and rules again (SIGUSR1)

**WindowShim** (src/gtk_utils.rs): Simplified window data for GTK layer (id, label, geometry)

## CSS Theming

Themes are located in `themes/` directory. CSS is parsed by GTK (not full CSS spec).

Supported elements:
- `#box`: The overlay boundary container
- `#label`: Window title text
- `.animate`: Class added to parent for triggering transitions
- `.class-<WM_CLASS>`, `.instance-<instance>` and rule classes: on the same container (see Rules)

See [GTK CSS Properties](https://docs.gtk.org/gtk3/css-properties.html) for supported properties.

## Important Implementation Notes

- **Window Title Filter**: Main overlay windows use title `__GLIMMER_WINDOW__` to identify themselves (src/gtk_utils.rs)
- **Geometry Conversion**: i3 Rect coordinates are converted to GTK geometry via From trait (src/overlay.rs)
- **Overlay Removal**: An overlay is removed 2 seconds after its window's last event (GlimmerManager). `GLIMMER_DISMOUNT_MS` overrides it for tests; `tools/probe-overlay.sh` sets 10 s so loaded CI machines still see overlays
- **Single Focus**: Only one overlay is shown at a time (focused window); with `--linger MS` an unfocused overlay gets `.leaving` and closes after MS, otherwise it is destroyed at once
- **RGBA Required**: Application requires compositor and RGBA visual support for transparency
