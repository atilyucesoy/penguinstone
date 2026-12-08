## 1. Theme System

- [x] 1.1 Create `src/ui/theme.rs` module with color constants (BG_PRIMARY, TEXT_PRIMARY, TIER_S, etc.)
- [x] 1.2 Add tier CSS class definitions to theme module (.tier-s, .tier-a, .tier-b, .tier-c, .tier-d)
- [x] 1.3 Add difficulty CSS class definitions (.difficulty-easy, .difficulty-medium, .difficulty-hard)
- [x] 1.4 Add common panel CSS classes (.tracker-panel, .tracker-header, .tracker-button)
- [x] 1.5 Create `global_css()` function that returns combined CSS string
- [x] 1.6 Register theme module in `src/ui/mod.rs`

## 2. Control Bar Window

- [x] 2.1 Create `src/ui/panels/control_bar.rs` with new ControlBarWindow struct
- [x] 2.2 Implement turn counter label in control bar
- [x] 2.3 Add HG (Hero Guide) toggle button to control bar
- [x] 2.4 Add CG (Composition Guide) toggle button to control bar
- [x] 2.5 Position control bar at top-right of game window using layer-shell
- [x] 2.6 Apply theme CSS to control bar
- [x] 2.7 Register control bar module in `src/ui/panels/mod.rs`

## 3. Guide Toggle State Management

- [x] 3.1 Add `ActiveGuide` enum (HeroGuide, CompositionGuide) - in control_bar.rs
- [x] 3.2 ~Add `active_guide` field to GameViewModel~ (Using control bar's internal state instead)
- [x] 3.3 Implement toggle logic in control bar button click handlers
- [x] 3.4 Add visual highlighting for active button state
- [x] 3.5 Wire control bar state polling in main.rs to toggle guide visibility

## 4. Hero Guide Panel Updates

- [x] 4.1 Rename panel header from "Hero Stats" to "Hero Guide"
- [x] 4.2 Update hero picking window positioning to right side of game window
- [x] 4.3 Update `update_geometry()` to use right-side margins
- [ ] 4.4 Modify visibility logic to check active_guide state from viewmodel
- [ ] 4.5 Add selected hero indicator for post-selection display
- [ ] 4.6 Ensure hero guide content persists after hero selection completes
- [ ] 4.7 Replace inline CSS with theme module classes

## 5. Composition Guide Panel Updates

- [x] 5.1 Update composition guides window positioning to right side (same as hero guide)
- [x] 5.2 Update `update_geometry()` to use same margins as hero guide
- [ ] 5.3 Modify visibility logic to check active_guide state from viewmodel
- [ ] 5.4 Replace inline CSS with theme module classes

## 6. Opponent List Position Update

- [x] 6.1 Change opponent list anchoring from right to left edge
- [x] 6.2 Update `update_geometry()` to calculate left-side margins
- [x] 6.3 Update `set_position()` to use left margin instead of right
- [ ] 6.4 Replace inline CSS with theme module classes

## 7. Opponent Board Popup Position Update

- [x] 7.1 Add `set_game_geometry()` method to store game window bounds
- [x] 7.2 Update OpponentBoardPopup positioning to use game window top-center
- [x] 7.3 Wire game geometry updates to popup in main.rs
- [ ] 7.4 Replace inline CSS with theme module classes

## 8. Main Application Wiring

- [x] 8.1 Load global theme CSS at application startup in main.rs
- [x] 8.2 Remove old turn counter from click-through overlay
- [x] 8.3 Create and wire ControlBarWindow in main.rs
- [x] 8.4 Update visibility logic to show/hide control bar with overlay
- [x] 8.5 Wire guide toggle state to hero guide and composition guide visibility
- [x] 8.6 Update geometry updates to include control bar positioning
- [x] 8.7 Update geometry updates to include popup positioning

## 9. CSS Cleanup

- [ ] 9.1 Remove duplicated CSS from hero_picking_window.rs (use theme)
- [ ] 9.2 Remove duplicated CSS from composition_guides.rs (use theme)
- [ ] 9.3 Remove duplicated CSS from opponent_list.rs (use theme)
- [ ] 9.4 Remove duplicated CSS from opponent_board_popup.rs (use theme)
- [ ] 9.5 Remove duplicated tier CSS from turn_counter.rs (use theme)
- [ ] 9.6 Update main.rs load_panel_css() to use theme module

## 10. Testing and Verification

- [x] 10.1 Build and run application (compiles, tests pass)
- [ ] 10.2 Verify control bar appears at top-right with turn counter and buttons
- [ ] 10.3 Test HG button toggles hero guide visibility
- [ ] 10.4 Test CG button toggles composition guide visibility
- [ ] 10.5 Verify opponent list appears on left side
- [ ] 10.6 Verify opponent screenshot popup appears at top-center
- [ ] 10.7 Verify all components have consistent theming
- [ ] 10.8 Test minimize/restore functionality still works
