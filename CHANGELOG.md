# Changelog

All notable changes to **PenguinStone** are documented in this file.

## [0.1.0] - 2026-12-12

First public release of **PenguinStone** — a unified, native Linux Rust + GTK4 overlay tracker for Hearthstone Battlegrounds and Constructed.

### Highlights & New Features

#### Hub, Design & Linux Desktop Integration
- **PenguinStone Hub (`src/ui/hub.rs`)**: Dedicated launcher and settings window with Overview, Standard, Battlegrounds, and Setup tabs, live Hearthstone process status, deck winrate history, and BG session summaries.
- **Minimalistic Earthly Hearthstone Theme**: Unified cedar, antique bronze, parchment, forest sage, amber gold, and terracotta design language across the Hub and all overlays, plus a custom minimal geometric Hearthstone rune logo (`assets/penguinstone.svg`).
- **Desktop Installer & Auto-Updater**: Local launcher installer (`scripts/install-local.sh`), AppImage packaging (`scripts/build-appimage.sh`), automated GitHub Releases (`release.yml`), daily BG combat simulator patch checks (`auto-patch-update.yml`), and AppImage self-updating (`atilyucesoy/penguinstone`).
- **Free Panel Dragging & Resizing**: Drag overlay panels directly to reposition, pull the bottom-right resize handle smoothly without portrait distortion, and collapse/expand panels cleanly in place.

#### Battlegrounds
- **Hero Picker Helper (`src/services/bg_hero_stats.rs`, `src/ui/panels/hero_picking_window.rs`)**: Floating tier (`S`–`D`), Avg Placement, Top-4 %, and 1st-place % badges directly above each offered hero portrait, live **`High MMR`** (`All` ↔ `Top 10%`) toggle, High-MMR divergence indicators, and instant Hero Reroll token updates.
- **Timewarped Tavern Stats (`src/services/bg_timewarped_stats.rs`, `src/services/bg_timewarped_shop.rs`, `src/ui/panels/timewarped_panel.rs`)**: Floating tier (`S`–`D`), Avg Placement, impact delta, Chronum cost, and `★ BEST` indicators above every offered Timewarped card. Waits for visual shop reveal (`ChoiceCardMgr.WaitThenShowChoices BEGIN`) and tracks cards by `entity_id` so stats stay bound to the same minion as remaining cards re-center or transform.
- **Combat Odds Simulator Overhaul (`src/ui/panels/odds_panel.rs`, `src/services/sim_mapper.rs`, `src/services/simulator.rs`, `sidecar/server.mjs`)**:
  - Compact inline `W / T / L` odds bar with exact `100%` / `0%` reporting when all simulations agree.
  - Fixed local controller resolution, `PowerTaskList` duplicate phase-flip filtering, pre-combat shop clearance timing, and stale "Simulating…" clearing.
  - Automatic background download and refresh of `firestone-cards.json` for zero-touch patch compatibility.
- **Minion & Comp Browser (`src/ui/panels/minion_tiers.rs`, `src/ui/panels/tribe_icons.rs`)**: Flush-right tier bar with custom tribe icons (including Blizzard-style elementals and green murlocs), `Spells` and `Comps` pinned to the far right, and individual per-keyword toggles in the Hub.
- **Revamped BG Session Tracker (`src/ui/panels/session_panel.rs`)**: Clean current MMR + delta header, played hero portraits with accurate finish placements and hoverable final boards, New Session reset, and lobby-only default (optional in-game toggle in Hub).
- **Accurate Opponent Last-Seen Boards**: Captures true start-of-combat opponent warbands and accurately resolves shifted leaderboard portraits.

#### Constructed (Standard / Wild / Twist / Arena)
- **Pre-Game Deck & Winrate Preview**: Displays the highlighted decklist, hero portrait, and `W-L` record directly on the deck-selection screen.
- **Live Mulligan Winrate Helper (`src/constructed/hsmonk.rs`)**: Floating HSMonk opening-hand winrate badges above offered mulligan cards.
- **Streamlined In-Game Overlays (`src/ui/constructed_overlay.rs`)**: Faded card-art deck rows with full-card hover previews, clean `W-L` display, opponent hand markers aligned with card positions (highlighting Coin & generated cards), movable attack damage & contextual counters strip, active secret deduction, and Hub access by clicking the top-right Penguin badge.
- **Strict BG / Constructed Isolation**: Automatic mode routing and memory scene checks ensure Battlegrounds and Constructed overlays never bleed into one another.
