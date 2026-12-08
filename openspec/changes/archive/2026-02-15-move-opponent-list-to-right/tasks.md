## 1. Change Layer-Shell Anchoring

- [x] 1.1 Change `set_anchor(Edge::Left, true)` to `set_anchor(Edge::Left, false)` in `new()`
- [x] 1.2 Change `set_anchor(Edge::Right, false)` to `set_anchor(Edge::Right, true)` in `new()`
- [x] 1.3 Change `set_margin(Edge::Left, 20)` to `set_margin(Edge::Right, 20)` in `new()`

## 2. Update set_position Method

- [x] 2.1 Rename `margin_left` parameter to `margin_right` in `set_position()`
- [x] 2.2 Change `set_margin(Edge::Left, margin_left)` to `set_margin(Edge::Right, margin_right)`

## 3. Update Geometry Calculation

- [x] 3.1 In `update_geometry()`, calculate `margin_right` using formula: `(mon_geom.x() + mon_geom.width()) - (game_x + game_width) + 10`
- [x] 3.2 Change `set_margin(Edge::Left, margin_left)` to `set_margin(Edge::Right, margin_right)`
- [x] 3.3 Update debug log message to say "right=" instead of "left="
- [x] 3.4 Update fallback positioning (lines 269-270) to use right margin

## 4. Fix Popup Positioning

- [x] 4.1 In `create_opponent_row()`, change popup X offset from `screen_x + 220` to `screen_x - 350`
- [x] 4.2 Update `get_screen_coords()` to calculate right-edge position for proper popup placement

## 5. Testing and Verification

- [x] 5.1 Build project with `cargo build`
- [x] 5.2 Run unit tests with `cargo test`
- [ ] 5.3 Manual testing: verify opponent list appears on right side
- [ ] 5.4 Manual testing: verify popup appears to left of list when hovering
- [ ] 5.5 Manual testing: verify no overlap with hero picker at game start
