## 1. Dependencies and Project Setup

- [x] 1.1 Add GTK4, gtk4-layer-shell, and glib dependencies to Cargo.toml
- [x] 1.2 Verify system dependencies are installed (gtk4-devel, gtk4-layer-shell-devel)
- [x] 1.3 Create src/ui/ module directory structure

## 2. GTK4 Application Shell

- [x] 2.1 Create src/ui/app.rs with GtkApplication setup and application ID
- [x] 2.2 Implement startup signal handler for resource initialization
- [x] 2.3 Implement activate signal handler for window creation
- [x] 2.4 Implement shutdown signal handler for cleanup
- [x] 2.5 Refactor main.rs to launch GTK4 app with tokio runtime on background thread

## 3. ViewModel Infrastructure

- [x] 3.1 Create src/ui/viewmodel.rs with UiMessage enum (TurnChanged, GameStarted, GameEnded)
- [x] 3.2 Implement async-channel creation (Sender/Receiver pair) - replaced glib channel
- [x] 3.3 Create GameViewModel struct holding turn, is_game_active fields
- [x] 3.4 Implement message handler that updates ViewModel from channel messages
- [x] 3.5 Integrate channel sender into main event loop (pass to handle_event)

## 4. Overlay Window (Wayland)

- [x] 4.1 Create src/ui/overlay.rs with Wayland session validation
- [x] 4.2 Implement Wayland overlay using gtk4-layer-shell (layer, anchors, exclusivity)
- [x] 4.3 Configure click-through behavior (input passthrough)
- [x] 4.4 Set up transparent background with CSS

## 5. Panel System

- [x] 5.1 Create src/ui/panel.rs with Panel trait definition
- [x] 5.2 Implement PanelContainer widget using GtkFixed or GtkOverlay
- [x] 5.3 Implement panel registration and lookup by ID
- [x] 5.4 Add show/hide methods for panel visibility control
- [x] 5.5 Create default CSS stylesheet for panels (panel.css)
- [x] 5.6 Load CSS stylesheet on application startup

## 6. Turn Counter Panel

- [x] 6.1 Create src/ui/panels/turn_counter.rs implementing Panel trait
- [x] 6.2 Build panel widget with Label for turn display
- [x] 6.3 Implement update method to refresh turn text from ViewModel
- [x] 6.4 Bind panel visibility to is_game_active state
- [x] 6.5 Register turn counter panel with panel system
- [x] 6.6 Style turn counter with CSS (background, font, positioning)

## 7. Integration and Testing

- [x] 7.1 Wire up channel receiver to update ViewModel and panels
- [x] 7.2 Connect game state changes (turn, game start/end) to channel sender
- [ ] 7.3 Manual test: overlay appears on Wayland with transparency
- [ ] 7.4 Manual test: turn counter updates in real-time during game
- [ ] 7.5 Update project tasks.md with Phase 2 completion status
