## Context

The Battlegrounds Tracker currently operates as a CLI application that watches Hearthstone log files and parses game events using tokio async runtime. Phase 1 established:
- Log watching via `notify` crate with debounced file events
- Event parsing with regex-based log line extraction
- Game state tracking (turn, phase, players, entities)
- 91% test coverage across core functionality

The application needs to transition from CLI output to graphical overlays that display game information on top of Hearthstone. This requires:
- GTK4 for native Linux UI (standard for GNOME/Linux desktop apps)
- gtk4-layer-shell for Wayland overlay support (the modern Linux display protocol)
- A bridge between tokio (log parsing) and glib (GTK4 event loop) runtimes

### Constraints
- Hearthstone runs fullscreen; overlays must not capture input
- Linux supports both Wayland (modern) 
- Log parsing must continue uninterrupted while UI updates
- Minimal latency from game event to UI update

## Goals / Non-Goals

**Goals:**
- Create transparent, click-through overlay windows for game information display
- Establish GTK4 application lifecycle with proper startup/shutdown
- Build reusable panel system for organizing UI components
- Implement thread-safe communication between tokio runtime and GTK4 main loop
- Display turn counter as proof-of-concept panel
- Support Wayland (primary) 

**Non-Goals:**
- Complex UI styling or theming (basic CSS only)
- Multiple monitor support (single overlay on primary display)
- Persistent configuration/settings UI
- Advanced panels beyond turn counter (future phases)
- Windows/macOS support

## Decisions

### 1. GTK4 with gtk4-layer-shell for Overlays

**Choice**: Use gtk4-rs bindings with gtk4-layer-shell for Wayland overlay windows

**Alternatives considered**:
- **egui/eframe**: Immediate-mode GUI, simpler but lacks native layer-shell support
- **iced**: Elm-inspired, good but immature layer-shell ecosystem
- **Raw X11/Wayland**: Maximum control but massive implementation effort
- **Qt**: Cross-platform but heavier dependency, less idiomatic in Rust

**Rationale**: GTK4 is the standard Linux toolkit with mature Rust bindings. gtk4-layer-shell provides first-class Wayland overlay support (anchoring, layer assignment, keyboard interactivity control). X11 support deferred to Phase 7.

### 2. Dual-Runtime Architecture (tokio + glib)

**Choice**: Keep tokio for log watching, use glib main context for UI, bridge via glib channels

**Alternatives considered**:
- **Pure glib async**: Would require rewriting log watcher with gio
- **Pure tokio with gtk4 on separate thread**: GTK must run on main thread
- **async-channel crate**: Extra dependency when glib already provides channels

**Rationale**: Log watching already works well with tokio. GTK4 requires the glib main loop. glib::MainContext::channel() provides a clean bridge - sender is Send+Sync for tokio tasks, receiver integrates with glib event loop.

### 3. ViewModel Pattern for UI State

**Choice**: Implement simple ViewModel structs with glib property notifications

**Alternatives considered**:
- **Direct state mutation**: Race conditions between threads
- **Full MVVM framework**: Over-engineered for current needs
- **RefCell + Rc sharing**: Not thread-safe across runtime boundary

**Rationale**: ViewModels hold UI-specific state (turn number, phase text). Updates come through glib channels. GObject property system enables future reactive bindings. Simple structs avoid framework complexity while maintaining clean separation.

### 4. Panel-Based UI Architecture

**Choice**: Panels as self-contained widgets with standard interface (show/hide/position)

**Alternatives considered**:
- **Single monolithic overlay**: Hard to extend, test, or configure
- **Floating windows per panel**: More complex window management
- **Plugin system**: Over-engineered for current phase

**Rationale**: Panels provide natural organization for different information types (turn counter, stats, recommendations). Each panel can be independently developed, tested, and positioned. Standard interface enables future configurability.

## Risks / Trade-offs

### [Risk] GTK4 threading constraints
GTK widgets must be accessed from main thread only.
→ **Mitigation**: All widget updates go through glib channel receiver attached to main context. ViewModel updates are the only cross-thread operation.

### [Risk] Layer-shell availability
gtk4-layer-shell requires compositor support (wlr-layer-shell protocol).
→ **Mitigation**: Log error and exit gracefully if not running on Wayland. X11 support planned for Phase 7.

### [Risk] Click-through behavior inconsistency
Different compositors may handle input passthrough differently.
→ **Mitigation**: Use layer-shell exclusive zone = 0 and keyboard interactivity = none. Test on major compositors (Sway, GNOME, KDE).

### [Risk] Performance impact on game
Overlay rendering could affect game performance.
→ **Mitigation**: Minimal redraw (only on state change). Use CSS opacity rather than alpha blending where possible. Profile with actual gameplay.

### [Trade-off] Two async runtimes
Running both tokio and glib increases complexity and memory.
→ **Accepted**: Cleaner than rewriting either component. Memory overhead is minimal (~few MB). Clear boundaries between runtimes.

### [Trade-off] No Windows/macOS support
GTK4 + layer-shell is Linux-specific.
→ **Accepted**: Project scope is Linux-native tracker. Future cross-platform would require different UI layer anyway.

## Open Questions

1. **Overlay positioning**: Should panels anchor to screen edges or allow free positioning? 
ANSWER: Should attach to game window (hearthstone). Later the user might be able to position the them freely.

2. **Multi-monitor**: Which monitor gets the overlay if Hearthstone is on secondary? Defer to future phase - assume primary display for now.

3. **HiDPI scaling**: GTK4 handles scaling automatically, but need to verify overlay size is appropriate at different scales.
