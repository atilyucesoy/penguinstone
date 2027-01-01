# Changelog

All notable changes to **PenguinStone** are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.3.2] - 2027-01-01

### Added
- **Full Arena Support (Classic Arena & Underground Arena):**
  - **Arena Draft Hero & Card Picker:** Floats live current-patch tier (`S`–`D`), 50%-normalized class winrates & ranks (`#1`–`#11` on Hero Pick), real unmodified Deck Winrates (Card Pick, Legendary Buckets with `+3` package badges, and Redraft), and `★ BEST` highlights directly above all 3 offered Arena choices.
  - **Strict Deck Synergy Hover & Conflict Warnings:** Reads your drafted deck live from memory and flags hard deck conflicts (`⚠` for Highlander duplicates, No-Minion, Pure Class) and unambiguous deck synergies (`✦1`–`✦3` for Excavate, Starship, Imbue, Dragon/Mech/Elemental/Undead/Secret/Weapon/Forge/Overload conditions) in a compact 1–3 card hover popup without distorting the real Deck WR.
  - **Underground Arena Redraft Cut-5 Helper:** Automatically pops up beside Hearthstone's right-side deck tray when trimming a 35-card redraft deck back to 30, highlighting the lowest Deck WR cards to cut with a red indented left accent and live countdown (`CUT 5` → `CUT 1`).
  - **Dedicated Arena Hub Tab & Preview Modes:** Added an **Arena** page in the Hub (`Overview | Standard | Battlegrounds | Arena | Setup`) with per-feature toggles and live desktop previews (`--preview=arena` and `--preview=redraft`).
- **Zero-setup portable Node.js for Battlegrounds Combat Odds:** Auto-downloads a single portable Node.js 22 LTS binary when system `node` is missing (**SteamOS / Steam Deck Desktop Mode**, Bazzite, immutable distros; `BGT_AUTO_NODE=0` to opt out).
- **In-Hub Updates card:** Displays installed version, live status, **Check for Updates**, and one-click **Restart & Update** / **Open Release** inside **Hub → Setup**.
- **Wayland `wlr-layer-shell` drag & corner-resize:** Full click-and-drag repositioning, corner drag-to-resize, **Lock Panels**, **Move Overlays Mode**, and **Reset Positions** on KDE Plasma / SteamOS Desktop Mode / Sway / Hyprland.
- **Community PRs (`#1`–`#4`, thanks @Ayce45):** Native Linux Hearthstone client (`hearthstone-linux-gui`), `--launch <command>` for `ptrace_scope=1` memory reading, **Lock Panels** touchscreen toggle, BG session hero name fix, and full French localization (`frFR`).

### Fixed
- **Arena class stats aggregation & Core reprint lookup:** Aggregated Firestone Arena class stats across all Hero Power entries (fixing tiny alternate-HP rows overwriting 40k+ game class totals) and resolved `CORE_` / same-name reprint card IDs (e.g. `CORE_REV_023` ↔ `REV_023`).
- **Arena card & hero alignment:** Calibrated separate exact 3-column centers for Arena Hero Pick and Card Pick screens.

---

## [0.3.0] - 2027-01-01

### Added
- **Zero-setup portable Node.js for Battlegrounds Combat Odds:** On systems without system Node.js (such as **SteamOS / Steam Deck Desktop Mode**, Bazzite, or immutable distros), PenguinStone now checks `$APPDIR`, `PATH`, Linuxbrew, `nvm`, Volta, `fnm`, and automatically downloads a single portable Node.js 22 LTS binary into `~/.cache/battlegrounds-tracker/node/bin/node` in the background (`BGT_AUTO_NODE=0` to opt out).
- **In-Hub Updates card:** Added an **Updates** section in **Hub → Setup** displaying the installed version, live check/download status, a **Check for Updates** button, and a one-click **Restart & Update** button (for AppImage installs) or **Open Release** link (for source builds).
- **Wayland `wlr-layer-shell` drag & corner-resize:** Overlay panels on native Wayland compositors (**KDE Plasma**, **SteamOS Desktop Mode**, **Sway**, **Hyprland**) now support click-and-drag repositioning, corner drag-to-resize, **Lock Panels**, **Move Overlays Mode**, and **Reset Positions**.
- **Native Linux client (`#1`, thanks @Ayce45):** Hearthstone installed with [hearthstone-linux-gui](https://github.com/DawnMagnet/hearthstone-linux-gui) is auto-detected, its `log.config` and log size cap are configured automatically, its memory can be read, and its fullscreen window is preserved on GNOME.
- **`--launch <command>` (`#1`, thanks @Ayce45):** Launch Hearthstone directly from PenguinStone so the read-only memory reader works under the default `kernel.yama.ptrace_scope=1` without modifying sysctl settings.
- **Lock Panels (`#2`, thanks @Ayce45):** Added a **Lock Panels** switch in **Hub → Setup** to prevent accidental drags or resizes on touchscreens and Steam Deck.
- **French interface (`#4`, thanks @Ayce45):** Full French localization (`frFR`) for overlays, Hub, card names, card text, and card images, configurable in **Hub → Setup** or via `BGT_LANG=en|fr`.
- **README screenshots & animated showcase GIF:** Added live Hub, Battlegrounds, and Standard overlay screenshots plus an animated demo GIF in `assets/screenshots/`.

### Fixed
- **Session hero names (`#3`, thanks @Ayce45):** Battlegrounds session finishes no longer display raw card IDs such as `BG36_HERO_101` when the end-of-game log omits the hero name.

### Updated
- Updated bundled Battlegrounds combat simulator (`@firestone-hs/simulate-bgs-battle`) to `2.1.9`.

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

[0.3.2]: https://github.com/atilyucesoy/penguinstone/compare/v0.3.0...v0.3.2
[0.3.0]: https://github.com/atilyucesoy/penguinstone/compare/v0.2.0...v0.3.0
[0.2.0]: https://github.com/atilyucesoy/penguinstone/compare/v0.1.5...v0.2.0
[0.1.5]: https://github.com/atilyucesoy/penguinstone/compare/v0.1.0...v0.1.5
[0.1.0]: https://github.com/atilyucesoy/penguinstone/releases/tag/v0.1.0
