## 1. Add Toggle State Management

- [x] 1.1 Add `is_expanded: Rc<Cell<bool>>` state field to OpponentListWindow struct
- [x] 1.2 Initialize is_expanded to true (visible by default) in OpponentListWindow::new()

## 2. Add Toggle Button UI

- [x] 2.1 Create toggle button row container above the "Opponents" header
- [x] 2.2 Add "OP" label with control-bar-button CSS class
- [x] 2.3 Add GestureClick controller to toggle button
- [x] 2.4 Add "active" CSS class to button by default (panel starts expanded)

## 3. Implement Toggle Logic

- [x] 3.1 Implement click handler that toggles is_expanded state
- [x] 3.2 Show/hide content container (header + list_box) based on state
- [x] 3.3 Toggle "active" CSS class on button based on state

## 4. Add CSS Styling

- [x] 4.1 Add .opponent-toggle-row CSS for the toggle button container
- [x] 4.2 Reuse control-bar-button styling for OP button appearance

## 5. Add Reset Method

- [x] 5.1 Add reset_toggle_state() method to reset to expanded on game start
- [x] 5.2 Call reset_toggle_state() from appropriate location in main.rs when game starts

## 6. Testing

- [x] 6.1 Run cargo build to verify compilation
- [x] 6.2 Run cargo test to verify existing tests pass
- [x] 6.3 Manual testing: verify toggle shows/hides panel content
