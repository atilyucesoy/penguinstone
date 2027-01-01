# PenguinStone

**A native Linux overlay tracker for Hearthstone — Standard, Battlegrounds, and Arena.**

Built with Rust and GTK4 (no Electron, no Overwolf, no second Wine prefix). PenguinStone stays lightweight (~80–160 MB RAM), runs on **GNOME**, **KDE Plasma**, **SteamOS Desktop Mode**, **Sway**, **Hyprland**, and **X11**, works with **Lutris**, **Steam/Proton**, **Bottles**, and the native Linux client, and switches overlays automatically based on the mode you play.

<p align="center">
  <img src="assets/screenshots/demo.gif" alt="PenguinStone live demo — Hub, Battlegrounds overlays, and Standard overlays" width="880" />
</p>

## Screenshots

| PenguinStone Hub | Battlegrounds Overlays |
| :---: | :---: |
| ![PenguinStone Hub](assets/screenshots/hub.png) | ![Battlegrounds Overlays](assets/screenshots/battlegrounds-overlay.png) |

<p align="center">
  <img src="assets/screenshots/standard-overlay.png" alt="Standard Overlays — Decklist with card art, Opponent tracker, and Board Counters" width="820" />
</p>

---

## Features

### Hub & Overlays
* **Companion Hub:** Manage overlays across **Standard**, **Battlegrounds**, and **Arena**, review your session history and deck winrates, adjust overlay opacity, lock panels (touchscreen / Steam Deck friendly), switch between **English** and **Français**, preview overlays without opening Hearthstone, and check for updates in one click.
* **Clean, Movable Overlays:** Drag any panel anywhere on screen, resize from the corner, collapse panels when you want more space, or customize styling via `~/.config/penguinstone/theme.css`.

### Battlegrounds
* **Hero Picker Helper:** Displays tier (`S`–`D`), average placement, Top-4 %, and 1st-place % directly above each offered hero, with a live **`High MMR`** toggle and automatic updates on hero rerolls.
* **Timewarped Tavern Stats:** Shows tier (`S`–`D`), average placement, impact, Chronum cost, and `★ BEST` badges above offered Timewarped cards.
* **Combat Odds:** Compact `W / T / L` percentage bar positioned above Bob the Bartender.
* **Tavern Minion & Comp Browser:** Flush-right tavern bar with official tribe icons, tiers 1–7, customizable keyword filters, tavern spells, composition guides, Bob's shop highlighting, and normal + golden card hover previews.
* **Session Tracker & Lobby Info:** Tracks live MMR delta, hero finishes with hoverable final boards, lobby player ratings, and last-seen opponent boards on portrait hover.

### Arena
* **Draft Hero & Card Picker:** Floats tier (`S`–`D`), class winrates and rankings on hero selection, card and Legendary Bucket winrates on picks, and `★ BEST` highlights directly above all 3 choices.
* **Deck Synergy & Conflict Warnings:** Highlights hard deck conflicts (such as breaking Highlander) and clear deck synergies in a compact hover popup without altering real winrates.
* **Redraft Cut Helper:** When trimming a redraft deck back down to 30 cards, highlights the lowest-winrate cards to cut beside your decklist with a live countdown.
* **In-Match Tracking:** Full decklist, opponent cards, secrets, counters, and match history during Arena games.

### Standard & Wild
* **Pre-Game Deck Preview:** Shows your highlighted decklist, hero portrait, and win-loss record on the deck selection screen before queueing.
* **Mulligan Helper:** Floats opening-hand winrate badges above offered mulligan cards.
* **Live Deck & Opponent Tracking:** Card-art decklist with optional dimming of drawn cards in place, full-card hover previews, opponent played cards, on-board hand markers (Coin and created cards), and archetype detection.
* **Secrets, Counters & Match History:** Active secret tracking with click-to-rule-out, board attack and lethal alerts, contextual counters, and local match history viewable in the Hub.

### Linux & Steam Deck
* **Wayland, X11 & SteamOS:** Supports GNOME, KDE Plasma, Sway, Hyprland, X11, HiDPI / 4K displays, and **SteamOS Desktop Mode** *(Gaming Mode / GameScope only displays one fullscreen window at a time, so use Desktop Mode for floating overlays)*.
* **Automatic Hearthstone Setup:** Configures Hearthstone logging automatically on first launch. *(If Hearthstone was already open the very first time you ran PenguinStone, restart Hearthstone once.)*

---

### Footprint Comparison

| Tracker | Stack | Modes on Linux | Typical RAM |
| :--- | :--- | :--- | :--- |
| **PenguinStone** | Rust + GTK4 | Battlegrounds, Arena & Standard | **~80–160 MB** |
| Wine + HDT / Firestone | .NET / Electron in Wine | All (fragile overlays) | ~1.5–4.0 GB |
| Electron Linux trackers | Chromium + Node | Standard only | ~500–900 MB |

---

## Installation

### Option 1: AppImage (Recommended)
Download `PenguinStone-x86_64.AppImage` from [GitHub Releases](https://github.com/atilyucesoy/penguinstone/releases):

```bash
chmod +x PenguinStone-x86_64.AppImage
./PenguinStone-x86_64.AppImage
```

### Option 2: Build from Source

**Fedora:**
```bash
sudo dnf install -y rust cargo gtk4-devel gtk4-layer-shell-devel
```

**Arch Linux:**
```bash
sudo pacman -S rust gtk4 gtk4-layer-shell
```

**Ubuntu 24.04 / Debian:**
```bash
sudo apt-get install -y libgtk-4-dev pkg-config libx11-dev libxcb1-dev meson ninja-build libwayland-dev wayland-protocols
```

**Build & Install:**
```bash
./scripts/install-local.sh
```

Then launch **PenguinStone** from your desktop Applications menu (or run `penguinstone`).

### CLI Options & Environment Variables

| Option / Env Var | Description |
| :--- | :--- |
| `--launch <command>` | Launch Hearthstone from PenguinStone so live memory features (BG tribes, Arena draft, portrait hover) work with default Linux security settings. |
| `--preview[=bg\|std\|arena\|redraft]` | Preview overlays on your desktop without opening Hearthstone. |
| `--doctor [--fix]` | Check (and optionally fix) Hearthstone log configuration and system setup. |
| `BGT_LANG=en\|fr` | Override interface language (default: Hub setting or system locale). |
| `BGT_OVERLAY=x11\|layer-shell` | Override automatic Wayland/X11 overlay backend selection. |
| `BGT_BORDERLESS=auto\|1\|0` | Control automatic borderless handling on GNOME Wayland. |
| `BGT_HIDE_UNFOCUSED=1\|0` | Control automatic hiding when Alt+Tabbing away from Hearthstone. |
| `BGT_AUTO_UPDATE=0` | Disable automatic AppImage update checks. |

---

## Running Tests

```bash
cargo test --lib
cargo test --test constructed_replay
```

---

## License & Attribution

MIT License — see [LICENSE](LICENSE), [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md), and [CHANGELOG.md](CHANGELOG.md).

PenguinStone builds upon the MIT-licensed work of:
* [HeIIKaiser/bg-tracker-linux](https://github.com/HeIIKaiser/bg-tracker-linux) & [steffektif/battlegrounds-tracker-linux](https://codeberg.org/steffektif/battlegrounds-tracker-linux)
* [Ratpido-dev/cairn](https://github.com/Ratpido-dev/cairn)
