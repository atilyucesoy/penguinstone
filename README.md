# PenguinStone

**A unified, native Linux overlay tracker for Hearthstone Battlegrounds, Arena (Classic & Underground), and Constructed (Standard, Wild, Twist) — written in Rust + GTK4.**

No Electron, no Overwolf, no second Wine prefix. PenguinStone runs natively on Linux (~80–160 MB RAM for the GTK4 tracker; ~200–380 MB total when the Battlegrounds combat simulator sidecar is active), works on **GNOME (Wayland via XWayland)**, **KDE Plasma / SteamOS Desktop Mode**, **Sway**, **Hyprland**, and **X11**, supports both **Wine/Proton/Lutris/Bottles** and the **native Linux Hearthstone client**, and automatically switches overlay suites depending on the game mode you queue.

<p align="center">
  <img src="assets/screenshots/demo.gif" alt="PenguinStone live demo — Hub, Battlegrounds overlays, and Standard overlays" width="880" />
</p>

## Screenshots

| PenguinStone Hub | Battlegrounds Overlays |
| :---: | :---: |
| ![PenguinStone Hub](assets/screenshots/hub.png) | ![Battlegrounds Overlays](assets/screenshots/battlegrounds-overlay.png) |

<p align="center">
  <img src="assets/screenshots/standard-overlay.png" alt="Standard and Constructed Overlays — Decklist with faded card art, Opponent tracker, and Board Counters" width="820" />
</p>

---

## Architecture

```mermaid
flowchart LR
    HS["Hearthstone (Lutris / Steam / Bottles)"] -->|"Power.log & Decks.log"| LW["LogWatcher (async tail + rotation)"]
    HS -->|"/proc/pid/mem (BG + Scene)"| MEM["Memory Reader (read-only)"]
    LW --> MR["Mode Router (GameMode)"]
    MR -->|"GT_BATTLEGROUNDS*"| BG["BG GameController + Timewarped Tracker + Sidecar Sim"]
    MR -->|"GT_RANKED / ARENA / CASUAL"| CON["ConstructedTracker (Pure Rust)"]
    BG <--> STATS["Live Firestone BG Hero & Timewarped Stats"]
    CON <--> DB["SQLite Match History"]
    CON <--> HSM["HSMonk Mulligan Stats"]
    BG --> UI["PenguinStone Hub + GTK4 Overlays (wlr-layer-shell / XWayland)"]
    CON --> UI
    MEM --> UI
```

### Footprint Comparison

| Tracker | Stack | Modes on Linux | Typical RAM |
| :--- | :--- | :--- | :--- |
| **PenguinStone** | Rust + GTK4 (native) | Battlegrounds + Arena + Constructed | **~80–160 MB** *(~200–380 MB with BG sim)* |
| Wine + HDT / Firestone | .NET / Electron in Wine | Both (fragile overlays) | ~1.5–4.0 GB |
| Electron Linux trackers | Chromium + Node | Constructed only | ~500–900 MB |

---

## Features

### PenguinStone Hub & Earthly Design
* **Dedicated Hub Window (`Overview | Standard | Battlegrounds | Arena | Setup`):** Launches cleanly from your desktop menu (no terminal required) with live Hearthstone status, Battlegrounds session summary, Constructed deck winrates & match history, dedicated per-mode overlay controls, live **Overlay Opacity** slider, **Lock Panels** (touchscreen / Steam Deck friendly), **English / Français** language switcher, in-Hub **Updates** card (`Check for Updates` + one-click `Restart & Update`), and one-click setup diagnostics. Click the top-right Penguin badge in-game at any time to open the Hub.
* **Unified Warm Cedar & Parchment Theme:** Cohesive dark cedar, antique bronze, warm parchment, sage, and burnished gold styling across the Hub and every overlay panel, with free drag-to-move, corner drag-to-resize (on both X11/XWayland and native Wayland `wlr-layer-shell`), and live-reloading custom CSS (`~/.config/penguinstone/theme.css`).
* **Overlay Preview Mode:** Preview Battlegrounds or Standard overlays live on your desktop without launching Hearthstone (`penguinstone --preview=bg|std` or directly from **Hub → Setup**).
* **Zero-Touch Patch & App Updates:** Automatically refreshes HearthstoneJSON card data, Firestone Battlegrounds card DBs, live BG hero/Timewarped stats, and AppImage releases in the background.

### Automatic Mode Switching
PenguinStone watches Hearthstone's `Power.log`, `Decks.log`, and active scene from outside your Wine/Lutris/Proton/Bottles prefix and keeps Battlegrounds and Constructed strictly isolated:
* **Battlegrounds (`GT_BATTLEGROUNDS*`)** → activates Battlegrounds overlays and hides Constructed panels.
* **Constructed / Arena / Brawl (`GT_RANKED`, `GT_CASUAL`, `GT_ARENA`, `GT_VS_AI`, …)** → activates Constructed overlays and hides all Battlegrounds panels (including the BG session widget).

### Battlegrounds
* **Hero Picker Helper:** Floats live current-patch tier (`S`–`D`), Avg Placement, Top-4 %, and 1st-place % cards directly above each offered hero portrait, with a live **`High MMR`** toggle (`All MMR` ↔ `Top 10%`), High-MMR divergence indicators, and instant updates when using Hero Reroll tokens.
* **Timewarped Tavern Stats:** When the Timewarped shop opens, floats click-through tier (`S`–`D`), Avg Placement, placement impact, Chronum cost, and `★ BEST` badges above every offered Timewarped card — waiting for the shop reveal so combat is never spoiled, and tracking each card by `entity_id` so stats stay locked to the same minion as remaining cards shift or transform.
* **Combat Odds Simulator (`sidecar/`):** Compact, centered numbers-only `W / T / L` odds pill with a rounded proportional bar positioned directly above Bob the Bartender, powered by `@firestone-hs/simulate-bgs-battle` with exact `100%` / `0%` reporting on unanimous outcomes, automatic card DB refresh, and clean start-of-combat snapshotting.
* **Tavern Minion & Comp Browser:** Compact flush-right tavern bar featuring official Battlegrounds tribe logos (or text labels), tavern tiers 1–7, per-keyword toggles configurable in the Hub, and `Spells` + `Comps` pinned on the far right, with Bob's shop highlighting and non-overlapping normal + golden card hover previews.
* **Session Tracker:** Displays live MMR with session delta, hero portraits and finish placements, hoverable final warbands, New Session reset, and lobby-only visibility by default (with an optional in-game toggle in the Hub).
* **Lobby MMR & Opponent Boards:** Shows lobby player names & MMR (8,000+ Blizzard public leaderboard, disk-cached) on portraits and accurate start-of-combat opponent warbands on portrait hover.

### Arena (Classic & Underground)
* **Arena Draft Hero & Card Picker:** Floats live current-patch tier (`S`–`D`), 50%-normalized class winrates & ranks (`#1`–`#11` on Hero Pick), real Deck Winrates (Card Pick, Legendary Buckets with `+3` package chips, and Underground Redraft picks), and `★ BEST` badges directly above the 3 offered choices.
* **Strict Deck Synergy Hover & Conflict Warnings:** Reads your drafted deck live from memory and flags hard deck conflicts (`⚠` for Highlander duplicates, No-Minion, Pure Class) and unambiguous deck synergies (`✦1`–`✦3` for Excavate, Starship, Imbue, and explicit Dragon/Mech/Elemental/Undead/Secret/Weapon/Forge/Overload triggers) in a clean 1–3 card hover popup without altering real winrates.
* **Underground Arena Redraft Cut Helper:** Automatically appears beside Hearthstone's right-side deck tray when trimming a 35-card Underground redraft deck back to 30, highlighting the lowest Deck WR cards to cut with a red indented accent and live countdown (`CUT 5` → `CUT 1`).
* **In-Match Arena Tracking:** Automatic decklist, remaining cards, opponent played cards, secrets, board attack counters, and match history during Arena games.
* **Live Preview & Hub Controls:** Manage all Arena overlays and test `--preview=arena` or `--preview=redraft` directly from the dedicated **Hub → Arena** tab.

### Constructed (Standard / Wild / Twist)
* **Pre-Game Deck & Winrate Preview:** Displays your highlighted decklist, hero portrait, and `W-L` record right on the deck-selection screen before queuing.
* **Live Mulligan Winrate Helper:** Floats HSMonk opening-hand winrate badges above offered mulligan cards.
* **Zone-Truth Deck Tracking:** Faded card-art row strips, optional **Fade Drawn Cards In Place** (dimming drawn cards instead of removing them), full-card hover previews, remaining card counts, rarity borders, shuffled-in gifts/plagues (`🎁 ← Origin`), and Top/Bottom-of-deck tracking invalidated cleanly on `SHUFFLE_DECK`.
* **Opponent Tracking:** Played cards (separating deck-originated vs created cards), opponent hand markers aligned with actual card positions (Coin & generated-card sources), and opponent archetype detection.
* **Active Secrets & Contextual Counters:** Real `CLASS`-tag secret deduction with click-to-cross-off, movable attack damage & toggleable lethal indicator, global player/hero enchantments, fatigue, Imbue, DK corpses, Rogue combos, and Cairn-synced card counters.
* **SQLite Match History:** Automatically records completed non-spectated Constructed matches into `~/bglnx-tracker/constructed_history.db`, viewable cleanly inside the Hub.

### Linux, SteamOS & Wayland/X11 Quality of Life
* **Fixes the Wine 10 MB log-truncation bug automatically:** patches `client.config` with `FileSizeLimit.Int=-1` and merges `[Power]` + `[Decks]` into `log.config` without overwriting other trackers' sections — supporting Lutris, Steam/Proton, Bottles, and the native Linux client ([hearthstone-linux-gui](https://github.com/DawnMagnet/hearthstone-linux-gui)). *(If Hearthstone was already open on your very first launch, restart Hearthstone once so it loads the new `log.config`.)*
* **Works on Wayland, X11 & SteamOS Desktop Mode:** native `wlr-layer-shell` on **KDE Plasma / SteamOS Desktop Mode / Sway / Hyprland** with full drag-to-move, corner drag-to-resize, and **Lock Panels**; automatic XWayland override-redirect on **GNOME Wayland** (with Alt+Tab auto-hide and multi-monitor borderless handling); and automatic HiDPI / 4K scaling. *(Gaming Mode / GameScope on Steam Deck renders a single window at a time, so use **Desktop Mode** on SteamOS for floating overlays.)*
* **Zero-Setup Portable Node.js for Combat Odds:** Uses your system Node.js if installed; if none is found (such as on SteamOS, Bazzite, or immutable distros), PenguinStone automatically downloads a self-contained portable Node.js 22 LTS binary into `~/.cache/battlegrounds-tracker/node/bin/node` on first run (`BGT_AUTO_NODE=0` to disable).

---

## Installation

### Option 1: AppImage (Recommended)
Download the latest `PenguinStone-x86_64.AppImage` from [GitHub Releases](https://github.com/atilyucesoy/penguinstone/releases):

```bash
chmod +x PenguinStone-x86_64.AppImage
./PenguinStone-x86_64.AppImage
```

*(Battlegrounds combat odds work out of the box — PenguinStone uses system Node.js if present, or automatically caches a portable Node.js binary on SteamOS / immutable distros.)*

### Option 2: Build & Install Locally from Source

#### Dependencies

**Fedora:**
```bash
sudo dnf install -y rust cargo clippy rustfmt gtk4-devel gtk4-layer-shell-devel
```

**Arch Linux:**
```bash
sudo pacman -S rust gtk4 gtk4-layer-shell
```

**Ubuntu 24.04 / Debian:**
```bash
sudo apt-get install -y libgtk-4-dev pkg-config libx11-dev libxcb1-dev meson ninja-build libwayland-dev wayland-protocols
# Build gtk4-layer-shell v1.1.1 (or install libgtk4-layer-shell-dev on Debian Testing/Ubuntu 24.10+)
```

#### Build & Install Desktop Launcher
```bash
./scripts/install-local.sh
penguinstone --doctor --fix
```

Then launch **PenguinStone** from your desktop Applications menu (or run `penguinstone`).

### CLI Options & Environment Variables

| Option / Env Var | Description |
| :--- | :--- |
| `--doctor` | Inspect Hearthstone prefix, `log.config`, `client.config`, `ptrace_scope`, display backend, and card-text drift. |
| `--doctor --fix` | Automatically configure `log.config` (`[Power]` + `[Decks]`) and `client.config` (`FileSizeLimit.Int=-1`). |
| `--preview[=bg\|std\|arena\|redraft]` | Launch Overlay Preview Mode (`bg` default, `std`, `arena`, or `redraft`) to inspect overlays live without running Hearthstone. |
| `--memory-probe` | Test read-only `/proc/<pid>/mem` access (`kernel.yama.ptrace_scope = 0`). |
| `--launch <command>` | Start the game with this command. As its parent, PenguinStone can read its memory with the default `ptrace_scope=1`; it closes shortly after the game. |
| `BGT_OVERLAY=x11\|layer-shell` | Override automatic Wayland/X11 overlay backend selection. |
| `BGT_BORDERLESS=auto\|1\|0` | Control automatic borderless / un-fullscreen handling on GNOME XWayland. |
| `BGT_HIDE_UNFOCUSED=1\|0` | Control automatic overlay hiding when Alt+Tabbing away from Hearthstone. |
| `BGT_LANG=en\|fr` | Interface language (default: Hub setting, then the system locale). |
| `BGT_AUTO_UPDATE=0` | Disable automatic AppImage update checks. |
| `BGT_AUTO_NODE=0` | Disable automatic portable Node.js download when system `node` is absent. |

---

## Running Tests

PenguinStone includes 420+ unit tests plus deterministic integration replay tests against real anonymized `Power.log` + `Decks.log` fixtures (`tests/constructed_replay.rs`):

```bash
cargo test --lib
cargo test --test constructed_replay
```

---

## License & Attribution

MIT License — see [LICENSE](LICENSE), [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md), and [CHANGELOG.md](CHANGELOG.md).

PenguinStone builds upon the MIT-licensed work of:
* [HeIIKaiser/bg-tracker-linux](https://github.com/HeIIKaiser/bg-tracker-linux) & [steffektif/battlegrounds-tracker-linux](https://codeberg.org/steffektif/battlegrounds-tracker-linux) (Rust + GTK4 Battlegrounds overlay foundation)
* [Ratpido-dev/cairn](https://github.com/Ratpido-dev/cairn) (Constructed engine design, Wine 10 MB cap fix, declarative edge cases, and anonymized replay fixtures)
