## 1. ViewModel Updates

- [x] 1.1 Add `minimized: bool` field to HeroPickingViewModel
- [x] 1.2 Add `is_minimized()` getter method
- [x] 1.3 Add `set_minimized()`, `minimize()`, and `restore()` methods
- [x] 1.4 Update state hash computation to include minimized state
- [x] 1.5 Reset minimized state to false in clear/reset methods

## 2. Convert to Standalone Window Architecture

- [x] 2.1 Create new HeroPickingWindow struct with Window and restore_button_window fields
- [x] 2.2 Initialize main window with layer-shell (Layer::Overlay, top-left positioning)
- [x] 2.3 Remove Panel trait implementation from hero picking (kept old file but not used)

## 3. Main Panel UI

- [x] 3.1 Add header row container with horizontal orientation
- [x] 3.2 Add "Hero Stats" title label to header row
- [x] 3.3 Create minimize button (minus sign) with click handler
- [x] 3.4 Wire minimize button to call viewmodel.minimize()
- [x] 3.5 Move existing content (hero rows) below header row

## 4. Restore Button Window

- [x] 4.1 Create restore button window with layer-shell configuration
- [x] 4.2 Set namespace to "battlegrounds-tracker-hero-picking-minimized"
- [x] 4.3 Position at top-left matching main panel position
- [x] 4.4 Add restore button content (icon + "Heroes" text)
- [x] 4.5 Wire restore button click to call viewmodel.restore()
- [x] 4.6 Apply CSS styling for restore button

## 5. Visibility Coordination

- [x] 5.1 Implement show() method that checks minimized state
- [x] 5.2 Implement hide() method that hides both windows
- [x] 5.3 Implement is_visible() method
- [x] 5.4 Update periodic timer to sync minimized state with window visibility

## 6. Integration Updates

- [x] 6.1 Update main.rs to create HeroPickingWindow instead of HeroPickingPanel
- [x] 6.2 Remove hero picking panel from overlay panel registration
- [x] 6.3 Update show/hide calls in game controller for HeroPickingWindow
- [x] 6.4 Update mod.rs exports if needed

## 7. Testing and Verification

- [x] 7.1 Build and verify no compilation errors
- [ ] 7.2 Manual test: panel shows during hero selection
- [ ] 7.3 Manual test: minimize button hides panel and shows restore button
- [ ] 7.4 Manual test: restore button shows panel and hides restore button
- [ ] 7.5 Manual test: panel hides completely after hero selection
