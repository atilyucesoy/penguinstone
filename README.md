# PenguinStone

**A unified, native Linux overlay tracker for Hearthstone Battlegrounds and Constructed (Standard, Wild, Twist, Arena) — written in Rust + GTK4.**

No Electron, no Overwolf, no second Wine prefix. PenguinStone runs natively on Linux (~150–250 MB RAM vs 2–4 GB for Electron/Wine trackers), works on **GNOME (Wayland via XWayland)**, **KDE Plasma**, **Sway**, and **Hyprland**, and automatically switches overlays depending on the game mode you queue.

---

## Features

### Automatic Mode Switching
PenguinStone watches Hearthstone's `Power.log` and `Decks.log` from outside your Wine/Lutris/Proton/Bottles prefix and routes automatically:
* **Battlegrounds (`GT_BATTLEGROUNDS*`)** → activates Battlegrounds overlays and hides Constructed panels.
* **Constructed / Arena / Brawl (`GT_RANKED`, `GT_CASUAL`, `GT_ARENA`, `GT_VS_AI`, …)** → activates Constructed overlays and hides Battlegrounds panels.

### Constructed (Standard / Wild / Twist / Arena)
* **Automatic Decklist Detection:** Reads `Decks.log` (`Finding Game With Deck:` + `Deck Contents Received:`) and decodes official Blizzard deckstrings (`AAE...`, including E.T.C. / Zilliax sideboards).
* **Zone-Truth Deck Tracking:** Remaining cards, draw odds (`1x` / `2x`), rarity colors, shuffled-in gifts/plagues/bombs (`🎁 ← Origin`), and Top/Bottom-of-deck tracking invalidated cleanly on `SHUFFLE_DECK`.
* **Opponent Tracking:** Played cards (deck-originated separated from created cards), opponent hand slots (`M` mulligan, `T#` turn drawn, `Coin` deduction, `✦` created-by tooltips), and opponent archetype detection (strictly ignoring generated cards).
* **Active Secrets Helper:** Detects each hidden secret's real `CLASS` tag (even off-class discovered secrets), performs conservative auto-deduction, and supports click-to-cross-off.
* **Structural Global Effects & Contextual Counters:** Tracks active `PLAYER`/`HERO`/`GAME` enchantments, board attack damage & lethal alerts (`⚔` / `🎯`), fatigue, Imbue, DK corpses, Rogue combo plays, and Cairn-synced card counters (Rafaam 9/9, Godfrey's Atlas FIFO queue, Tol'vir 1-cost minions, Lotus Troublemaker, Ceaseless Expanse, Zarimi, Aessina, resurrection pools).
* **Patch Resilience:** 12-hour HearthstoneJSON ETag auto-update + card-text drift alerts for hardcoded card logic (`--doctor`).

### Battlegrounds
* Lobby player names & MMR (8,000+ Blizzard public leaderboard) on portraits via read-only `/proc/<pid>/mem` inspection (with OCR fallback).
* Opponent last-seen board popups on portrait hover (stats, golden frame, keywords).
* Tavern minion browser filtered by lobby tribes, tiers, and keywords (with Bob's shop highlighting and golden card previews).
* HSReplay comp guides, hero selection stats, lingering-buff counters, session MMR tracking, and optional Node.js combat odds simulation (`sidecar/`).

### Linux & Wine Quality of Life
* **Fixes the Wine 10 MB log-truncation bug automatically:** patches `client.config` with `FileSizeLimit.Int=-1` and merges `[Power]` + `[Decks]` into `log.config` without overwriting other trackers' sections.
* **Works on GNOME Wayland + KDE / Sway / Hyprland:** automatic XWayland override-redirect on GNOME, native `gtk4-layer-shell` on wlroots/KDE compositors, drag/resize layout mode (`⇲`), and automatic 4K scaling.

---

## Building & Running on Fedora

```bash
sudo dnf install -y rust cargo clippy rustfmt gtk4-devel gtk4-layer-shell-devel
cargo build --release
```

### Diagnose & Auto-Configure Hearthstone Logging (Lutris / Steam / Bottles)

```bash
./target/release/penguinstone --doctor
./target/release/penguinstone --doctor --fix
```

### Launch

```bash
./target/release/penguinstone
```

Optional Battlegrounds memory-reading check (`kernel.yama.ptrace_scope = 0`):

```bash
./target/release/penguinstone --memory-probe
```

---

## Running Tests

PenguinStone includes 400+ unit tests plus deterministic integration replay tests against real anonymized `Power.log` + `Decks.log` fixtures (`tests/constructed_replay.rs`):

```bash
cargo test
```

---

## License & Attribution

MIT License — see [LICENSE](LICENSE) and [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

PenguinStone builds upon the MIT-licensed work of:
* [HeIIKaiser/bg-tracker-linux](https://github.com/HeIIKaiser/bg-tracker-linux) & [steffektif/battlegrounds-tracker-linux](https://codeberg.org/steffektif/battlegrounds-tracker-linux) (Rust + GTK4 Battlegrounds overlay foundation)
* [Ratpido-dev/cairn](https://github.com/Ratpido-dev/cairn) (Constructed engine design, Wine 10 MB cap fix, declarative edge cases, and anonymized replay fixtures)
