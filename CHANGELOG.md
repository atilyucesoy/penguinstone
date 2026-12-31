# Changelog

All notable changes to **PenguinStone** are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added
- **Native Linux client:** Hearthstone installed with [hearthstone-linux-gui](https://github.com/DawnMagnet/hearthstone-linux-gui) is detected, its `log.config` and log size cap are set up, and its memory can be read. Its fullscreen window is left alone on GNOME.
- **`--launch <command>`:** Starts the game from PenguinStone, so the memory reader works with the default `kernel.yama.ptrace_scope=1`.
- **Lock Panels:** Hub → Setup switch that stops overlay panels from being dragged or resized by accident, e.g. on a touch screen. Off by default.
- **French interface:** Overlays, Hub, card names, texts and images are available in French. The language follows the system and can be set in Hub → Setup or with `BGT_LANG`.

### Fixed
- **Session hero names:** The Battlegrounds session list no longer shows a card id such as `BG36_HERO_101` when the log didn't give the hero at the end of the game.

---

## [0.2.0] - 2026-12-27

### Added
- **First-launch Hearthstone restart notice:** When PenguinStone creates or patches `log.config` / `client.config` while Hearthstone is already running, the Hub Overview shows a clear notice prompting a one-time Hearthstone restart (and automatically clears it once Hearthstone restarts).
- **Fresh-install auto-discovery:** Detects brand-new Hearthstone installations via `Hearthstone.exe` even before Hearthstone has created a `Logs/` folder, so `log.config` and `client.config` are configured automatically on first launch.
- **Automated release chaining:** Daily `@firestone-hs/simulate-bgs-battle` patch-update runs now invoke the AppImage release workflow directly via `workflow_call`.

### Fixed
- **First-launch tracking & session rotation:** Fixed `LogWatcher` and `Decks.log` sync failing to attach to newly created `Hearthstone_*` session folders when started before any session folder existed (`.../Logs/Power.log`), eliminating the need to restart PenguinStone after first launch.
- **First-launch overlay delay:** Moved the cold 3-region Battlegrounds leaderboard download onto a background thread and mirrored `WindowDetector` geometry straight into `GAME_GEOMETRY`, so overlays appear immediately instead of staying hidden during initial network fetches.
- **4K / HiDPI double-scaling:** Stopped dividing `WindowGeometry` twice on HiDPI displays for `game_anchor::place` overlays (Combat Odds, Hero Picker, and Constructed panels).
- **Multi-monitor fullscreen handling:** `exit_exclusive_fullscreen` now preserves Hearthstone's current monitor `(x, y, width, height)` instead of snapping secondary-monitor games back to monitor 0.
- **Startup & Preview hygiene:** Skipped redundant HearthstoneJSON `HEAD` checks immediately after a fresh download, cleared preview-seeded geometry cleanly when turning Preview Mode off, and replaced remaining `"BG Tracker"` desktop notification strings with `"PenguinStone"`.

### Updated
- Updated bundled Battlegrounds combat simulator (`@firestone-hs/simulate-bgs-battle`) to `2.1.8`.

---

## [0.1.5] - 2026-12-20

### Added
- **Official Battlegrounds tribe logos:** Replaced hand-drawn clipart with all 12 embedded official Blizzard Battlegrounds tribe emblems and rebuilt the top minions & abilities bar into a compact, centered, flush-right strip.
- **Overlay Preview Mode:** Preview Battlegrounds or Standard overlays live on your desktop without launching Hearthstone via `penguinstone --preview=bg|std` or **Hub → Setup**.
- **Live-reload custom CSS & Opacity slider:** Added live-reloading `~/.config/penguinstone/theme.css` overrides (500 ms hot reload, zero restart) and a global **Overlay Opacity** (`45%`–`100%`) slider in **Hub → Setup**.
- **Fade Drawn Cards In Place:** Added a Standard / Constructed toggle to keep drawn cards dimmed in place instead of removing them from your decklist.

### Changed
- **Unified Warm Cedar & Parchment design polish:** Harmonized the Hub and every Standard and Battlegrounds overlay onto one consistent dark-cedar, antique-bronze, warm-parchment, sage, and gold token system (removing legacy purple-gray panels, custom-styling the opacity slider and dividers, adding complete hover/focus/active states, and improving text contrast to WCAG AA).
- **Combat Odds pill:** Streamlined to a compact numbers-only `W / T / L` pill with a rounded proportional bar positioned centered directly above Bob the Bartender, showing exact `100%` / `0%` on unanimous simulations.

### Fixed
- **Minion hover card popup overlap:** Clamped card preview placement calmly to the left of the minion list so scrolling never pulls the preview under the mouse cursor.
- **Global opacity coverage:** Ensured Constructed bars, Mulligan bar, opponent board popups, and MMR overlays all respond to the Hub opacity slider.

### Updated
- Updated bundled Battlegrounds combat simulator (`@firestone-hs/simulate-bgs-battle`) from `2.1.1` through `2.1.6`.

---

## [0.1.0] - 2026-12-13

### Added
- **PenguinStone Hub:** Native Rust + GTK4 desktop companion window with live Hearthstone status, Battlegrounds session overview, Constructed deck winrates & match history, per-overlay toggles, and one-click setup diagnostics (`--doctor --fix`).
- **Automatic Mode Switching:** Watches `Power.log`, `Decks.log`, and game scene memory to switch cleanly between Battlegrounds and Constructed (Standard / Wild / Twist / Arena / Brawl) overlays with zero overlap.
- **Battlegrounds Suite:**
  - **Hero Picker Helper:** Floating current-patch tier (`S`–`D`), Avg Placement, Top-4 %, and 1st-place % badges above each offered hero with a live **`High MMR`** toggle (`All` ↔ `Top 10%`) and instant reroll updates.
  - **Timewarped Tavern Stats:** Floating tier, Avg Placement, impact, Chronum cost, and `★ BEST` badges above offered Timewarped cards tracked by `entity_id`.
  - **Combat Odds Simulator:** Bundled Node.js sidecar (`@firestone-hs/simulate-bgs-battle`) with start-of-combat snapshotting and automatic card DB updates.
  - **Tavern Minion & Comp Browser:** Tiers 1–7, lobby tribes, customizable per-keyword filters, Spells & Comps guides, Bob's shop highlighting, and normal/golden hover previews.
  - **Session Tracker, Lobby MMR & Opponent Boards:** Live MMR delta, hero portraits and placements with hoverable final boards, 8,000+ leaderboard ratings, and last-seen opponent boards on portrait hover.
- **Constructed Suite:**
  - Pre-game deck & `W-L` preview on the Play screen, live HSMonk Mulligan winrate helper, zone-truth decklist with card art & full hover previews, opponent played-card & on-board hand markers, active secret deduction with click-to-rule-out, contextual counters & toggleable LETHAL alert, and SQLite match history.
- **Linux & Wayland/X11 Support:** Native `wlr-layer-shell` (KDE Plasma / Sway / Hyprland), automatic GNOME Wayland XWayland override-redirect with Alt+Tab auto-hide and borderless handling, automatic Wine 10 MB log-cap fix (`FileSizeLimit.Int=-1`), HiDPI scaling, and AppImage packaging with built-in auto-updates.

[0.2.0]: https://github.com/atilyucesoy/penguinstone/compare/v0.1.5...v0.2.0
[0.1.5]: https://github.com/atilyucesoy/penguinstone/compare/v0.1.0...v0.1.5
[0.1.0]: https://github.com/atilyucesoy/penguinstone/releases/tag/v0.1.0
