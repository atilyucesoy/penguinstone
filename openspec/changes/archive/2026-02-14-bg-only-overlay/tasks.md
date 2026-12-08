## 1. State Tracking

- [x] 1.1 Add `hs_running: bool` state variable in main.rs message handler
- [x] 1.2 Add `bg_active: bool` state variable in main.rs message handler
- [x] 1.3 Initialize both to `false` at startup

## 2. HearthstoneRunning Handler

- [x] 2.1 Update HearthstoneRunning handler to set `hs_running = true`
- [x] 2.2 Remove immediate `overlay.show()` call from HearthstoneRunning handler
- [x] 2.3 Only show overlay if `bg_active` is already true (mid-game scenario)

## 3. HearthstoneStopped Handler

- [x] 3.1 Update HearthstoneStopped handler to set `hs_running = false`
- [x] 3.2 Ensure `bg_active` is also set to `false` (game can't be active if HS stopped)
- [x] 3.3 Keep existing `overlay.hide()` call

## 4. GameStarted Handler

- [x] 4.1 Update GameStarted handler to set `bg_active = true`
- [x] 4.2 Show overlay if `hs_running` is true

## 5. GameEnded Handler

- [x] 5.1 Update GameEnded handler to set `bg_active = false`
- [x] 5.2 Hide overlay (HS may still be running)

## 6. CatchupComplete Handler

- [x] 6.1 Check `is_game_active` field from CatchupComplete message
- [x] 6.2 If `is_game_active == true`, set `bg_active = true` and show overlay (if hs_running)
- [x] 6.3 If `is_game_active == false`, keep overlay hidden

## 7. Startup Logic

- [x] 7.1 Remove initial overlay show on startup (currently shows if HS already running)
- [x] 7.2 Let CatchupComplete determine initial visibility based on game state

## 8. Testing

- [x] 8.1 Manual test: Start tracker before HS - overlay stays hidden until BG game starts
- [x] 8.2 Manual test: Start tracker during BG game - overlay shows after catchup
- [x] 8.3 Manual test: Finish BG game - overlay hides when returning to menu
- [x] 8.4 Manual test: Close Hearthstone - overlay hides
- [x] 8.5 Manual test: Start non-BG game mode - overlay stays hidden

## 9. Documentation

- [x] 9.1 Update open-issues.md to mark issue #5 as resolved
- [x] 9.2 Run rust-skills code review
