## 1. Viewmodel Changes

- [x] 1.1 Add `minimized: bool` field to `CompositionGuidesViewModel`
- [x] 1.2 Add `is_minimized()`, `set_minimized()`, and `toggle_minimized()` methods
- [x] 1.3 Update `compute_state_hash()` to include minimized state
- [x] 1.4 Add unit tests for minimize state management

## 2. Minimize Button in Header

- [x] 2.1 Add minimize button widget to composition guides header row
- [x] 2.2 Style minimize button with CSS (hover feedback, sizing)
- [x] 2.3 Wire minimize button click to update viewmodel minimized state

## 3. Minimized Restore Button Window

- [x] 3.1 Create new `MinimizedRestoreButton` widget/window struct
- [x] 3.2 Configure layer-shell for restore button (overlay layer, bottom-right anchor)
- [x] 3.3 Style restore button with CSS (compact appearance, dark theme)
- [x] 3.4 Wire restore button click to toggle minimized state

## 4. Window Visibility Coordination

- [x] 4.1 Update `CompositionGuidesWindow` to own both panel and restore button windows
- [x] 4.2 Update `show()` to check minimized state and show appropriate window
- [x] 4.3 Update `hide()` to hide both windows
- [x] 4.4 Add `update_geometry()` logic to restore button window
- [x] 4.5 Implement viewmodel-driven visibility coordination (poll minimized state)

## 5. Testing and Integration

- [x] 5.1 Test minimize button click collapses panel and shows restore button
- [x] 5.2 Test restore button click hides restore button and shows panel
- [x] 5.3 Test geometry update repositions restore button correctly
- [x] 5.4 Test external visibility toggle preserves minimized state
