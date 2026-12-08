# Third-party notices

PenguinStone is MIT-licensed (see [LICENSE](LICENSE)). It builds on, bundles,
or follows the work below. Thank you to everyone involved.

## Built on

| Project | Author | License | How it's used |
| --- | --- | --- | --- |
| [Battlegrounds Tracker for Linux](https://codeberg.org/steffektif/battlegrounds-tracker-linux) | steffektif | MIT | Original Rust + GTK4 Battlegrounds tracker base: log parsing, game state, opponent boards, hero stats, combat odds, and GTK4 overlay. |
| [BG Tracker for Linux](https://github.com/HeIIKaiser/bg-tracker-linux) | HeIIKaiser | MIT | Fork foundation: GNOME XWayland / layer-shell overlay engine, `/proc/<pid>/mem` Mono reader, portrait MMR, minion list, comp guides, counters, drag/resize layout, and 4K scaling. |
| [Cairn](https://github.com/Ratpido-dev/cairn) | Ratpido-dev | MIT | Constructed (Standard/Wild/Arena) engine design ported to Rust: `Decks.log` queue parser, deckstring decoder, `client.config` 10 MB cap fix, `Power.log` Constructed state machine, secrets deduction, structural global effects, declarative edge-case registries, card-text drift detection, and anonymized `Power.log` replay test fixtures. |

## Bundled in the AppImage

| Component | License | Notes |
| --- | --- | --- |
| [@firestone-hs/simulate-bgs-battle](https://www.npmjs.com/package/@firestone-hs/simulate-bgs-battle) | MIT | Firestone's Battlegrounds combat simulator, used for combat odds (runs on your Node.js) |
| [@firestone-hs/reference-data](https://www.npmjs.com/package/@firestone-hs/reference-data) | MIT | Card/game reference data used by the simulator |
| [@firestone-hs/deckstrings](https://github.com/HearthSim/npm-deckstrings) (HearthSim) | ISC | Dependency of the simulator |
| [RxJS](https://github.com/ReactiveX/rxjs) | Apache-2.0 | Dependency of the simulator |
| [tslib](https://github.com/microsoft/tslib) | 0BSD | Dependency of the simulator |
| [zone.js](https://github.com/angular/angular/tree/main/packages/zone.js) | MIT | Dependency of the simulator |
| [Tesseract OCR](https://github.com/tesseract-ocr/tesseract) and its [trained data](https://github.com/tesseract-ocr/tessdata) | Apache-2.0 | OCR fallback for names and the menu rating |
| [Leptonica](http://www.leptonica.org/) | BSD-2-Clause | Image library used by Tesseract |
| [GTK 4](https://www.gtk.org/), GLib, Pango, Cairo, GDK-Pixbuf, HarfBuzz and their dependencies | LGPL-2.1-or-later and others | UI toolkit, dynamically linked |
| [gtk4-layer-shell](https://github.com/wmww/gtk4-layer-shell) | MIT | Overlay windows on KDE, Sway, Hyprland |
| Rust crates listed in `Cargo.lock` (gtk4-rs, tokio, reqwest, serde, x11rb, rusqlite, ...) | MIT and/or Apache-2.0, mostly | Compiled into the program |

The AppImage carries the Debian/Ubuntu copyright files of the bundled system
libraries under `usr/share/doc/`, and this file under `usr/share/doc/bg-tracker/`.

## Code and designs followed (no code copied)

| Project | License | What we followed |
| --- | --- | --- |
| [unity-spy-.net4.5](https://github.com/Zero-to-Heroes/unity-spy-.net4.5) by Zero-to-Heroes (Firestone), based on [UnitySpy](https://github.com/hackf5/unityspy) by hackf5 | MIT | How to walk Hearthstone's Mono runtime, the struct offsets, and where the game keeps tribes, player names, the leaderboard, the screen and the rating. Re-implemented in Rust. |
| [Firestone](https://github.com/Zero-to-Heroes/firestone) | see its repository | The minion list's grouping (tiers by tribe, tribes and keywords by tier) and the name/rating tags on the leaderboard portraits. |
| [Hearthstone Deck Tracker](https://github.com/HearthSim/Hearthstone-Deck-Tracker) and its MMR plugin | see their repositories | The idea: last seen boards, opponents' MMR from the public leaderboard, lingering-buff counters. |

## Data and images downloaded at runtime

| Source | Used for |
| --- | --- |
| [HearthstoneJSON](https://hearthstonejson.com/) (HearthSim) | Card data, card art and row tiles |
| [Firestone](https://www.firestoneapp.com/)'s public image and data servers | Golden card renders, the simulator's card database |
| [HSReplay](https://hsreplay.net/) (HearthSim) | Comp guides, hero statistics |
| [Blizzard's Battlegrounds leaderboard](https://hearthstone.blizzard.com/en-us/community/leaderboards) | Ratings of players at 8,000+ |

Card names, card art and game data are © Blizzard Entertainment. Hearthstone® is a
trademark of Blizzard Entertainment, Inc. This project is not affiliated with or
endorsed by Blizzard, HearthSim, or Firestone.
