# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Project Overview

Glimmer is a visual window decoration tool for i3 window manager written in Rust. It draws animated overlay windows on top of focused i3 windows using GTK, providing visual feedback without relying on i3's built-in borders or transparency.

**Key requirement**: This project requires GTK to be installed on the system. It does NOT support Sway, only i3.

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
```

## Architecture

### Threading Model

The application uses a dual-threaded architecture:

1. **GTK Main Thread**: Handles all GTK UI operations and window rendering
2. **Actix Actor Thread**: Manages i3 IPC communication and actor system

Communication between threads happens via `glib::MainContext::channel` (see src/gtk_utils.rs:128).

### Actor System (Actix)

The codebase uses the Actix actor framework with three main actors:

#### 1. I3Ipc Actor (src/actors/i3_ipc.rs)
- Subscribes to i3 window events via tokio-i3ipc
- Listens for window changes (focus, move, close, fullscreen)
- Fetches window tree data and forwards to GlimmerManager
- Note: Uses two i3 IPC clients due to concurrent read/subscribe needs (see line 47)

#### 2. GlimmerManager Actor (src/actors/glimmer_manager.rs)
- SystemService singleton that manages GlimmerInstance lifecycle
- Maintains HashMap of window ID to GlimmerInstance WeakAddr
- Handles the GTK sender attachment for cross-thread communication
- Cleans up instances when they notify of termination

#### 3. GlimmerInstance Actor (src/actors/glimmer_instance.rs)
- One instance per i3 window (identified by window ID)
- Converts i3 WindowChange events to GTK Messages
- Implements auto-cleanup: schedules self-termination 2 seconds after last event (line 104)
- Cancels previous kill timers on new events to keep instance alive while active

### GTK Layer (src/gtk_utils.rs)

Manages visual overlay windows with these responsibilities:

- **Window Creation**: Creates popup windows with RGBA transparency, positioned above all windows
- **Input Passthrough**: Uses `input_shape_combine_region` to make windows click-through (lines 57-71)
- **CSS Styling**: Loads user-provided CSS themes that style `#box` and `#label` elements
- **Animation**: Adds `.animate` class to container for CSS transition effects
- **Window Lifecycle**: Only one overlay is visible at a time; creating a new overlay destroys others (line 134)

### Message Flow

```
i3 Window Event
  → I3Ipc Actor (subscribes to i3)
  → GlimmerManager Actor (routes to instance)
  → GlimmerInstance Actor (converts to Messages enum)
  → glib::MainContext::channel
  → GTK Thread (creates/updates/destroys overlay windows)
```

### Key Data Structures

**WindowDataMsg**: Contains i3 window change type and full Node data (container info, geometry, name)

**Messages enum** (gtk_utils.rs:108):
- `Create(WindowShim)`: Build new overlay window
- `Update(WindowShim)`: Reposition existing overlay
- `Destroy(usize)`: Remove overlay by window ID
- `None`: No-op

**WindowShim** (gtk_utils.rs:101): Simplified window data for GTK layer (id, label, geometry)

## CSS Theming

Themes are located in `themes/` directory. CSS is parsed by GTK (not full CSS spec).

Supported elements:
- `#box`: The overlay boundary container
- `#label`: Window title text
- `.animate`: Class added to parent for triggering transitions

See [GTK CSS Properties](https://docs.gtk.org/gtk3/css-properties.html) for supported properties.

## Important Implementation Notes

- **Window Title Filter**: Main overlay windows use title `__GLIMMER_WINDOW__` to identify themselves (gtk_utils.rs:9)
- **Geometry Conversion**: i3 Rect coordinates are converted to GTK geometry via From trait (glimmer_instance.rs:57-66)
- **Instance Cleanup**: Instances auto-terminate after 2 seconds of inactivity to prevent memory leaks
- **Single Focus**: Only one overlay is shown at a time (focused window); unfocused overlays are destroyed
- **RGBA Required**: Application requires compositor and RGBA visual support for transparency
