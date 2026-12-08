# Developer notes for the fork

User documentation is in [README.md](README.md). This file lists what the fork
adds on top of the original project, with implementation details.

Fork of [steffektif/battlegrounds-tracker-linux](https://codeberg.org/steffektif/battlegrounds-tracker-linux)
(MIT). Everything upstream does still works; this fork adds:

- **MMR on hover.** Rest the cursor on an opponent's portrait for a moment and a badge
  appears next to it with their name and Battlegrounds rating, like HDT's MMR addon.
  The name is read from the in-game tooltip with OCR (tesseract, bundled in the
  AppImage) and looked up on Blizzard's public leaderboard, which only lists players
  at 8,000+. Everyone else shows as "under 8,000".
  The tooltip is copied straight out of the game window over X11, not with a
  desktop screenshot, so GNOME doesn't flash the screen.
- **Lobby MMR box.** Everyone you've hovered this game, sorted by rating, with
  their leaderboard rank, on the right side of the game. Clears when a new
  game starts. Slightly different OCR readings of the same player (e.g.
  "Riemse"/"Rlemse", Cyrillic/Latin look-alikes) are merged into one row.
- **Counters strip.** Lingering buffs and economy along the top of the game,
  non-zero only: Blood Gem, tavern spells, Elementals, Pirates, Volumizer,
  gold next turn, free refreshes, fodders in the next refresh; plus "this game"
  tallies (battlecries, deathrattles, spells cast, ...). Read from the local
  player's tags in Power.log.
- **Session panel.** Today's games (the day starts at 06:00), top-4 wins/losses,
  firsts, average placement, and your rating at the start of the session vs
  now. The rating is read off the Battlegrounds menu screen (exact, and the
  difference between readings is the last game's change); the public
  leaderboard (8000+ only, lags behind) is used until the menu has been seen.
  Saved in `~/bglnx-tracker/session.json`.
- **Menu = no game.** When the Battlegrounds menu is on screen, in-game panels
  hide, and a game whose end wasn't in the log is closed out.
- **Overlay on GNOME.** GNOME has no wlr-layer-shell, so the panels used to land as
  ordinary windows on whatever monitor GNOME chose. On GNOME the UI now runs under
  XWayland (like the game) and places its own override-redirect windows above the
  game. KDE, Sway and Hyprland keep using layer-shell.
- **Previous board on portrait hover.** Hovering an opponent's portrait in the
  game shows their last seen board (not only hovering them in the opponents panel),
  drawn like the game's board: oval portraits (gold frame when golden), attack and
  health gems, tavern tier, taunt shield, divine shield glow, reborn ring, and
  badges for venom/poison, windfury and cleave.
- **Move and resize panels.** The ⇲ button on the control bar turns on layout mode:
  every panel gets an outline, can be dragged, and the mouse wheel over it changes its
  size (per-panel zoom, a `ZoomBin` with an allocation transform); ↺ puts them back. Positions are
  saved in `~/bglnx-tracker/layout.json` relative to the game window.
- **Panel size.** On a 4K screen panels are drawn 2x automatically (they look as
  designed for 1080p). The size button on the control bar cycles A (auto) / 1x /
  2x and restarts the tracker to apply it.
- **Minion list** (like HDT's and Firestone's). A bar on the right of the game
  with buttons for tavern tiers (your current tier underlined; tier 7 only when
  the game has it), the lobby's tribes, keywords (Battlecry, Deathrattle, End of
  Turn, Rally, Start of Combat, Avenge, Divine Shield, Taunt, Reborn, Magnetic,
  Blood Gems, spell synergy), tavern spells and comp guides. Click one to open the
  list: a tier shows its minions grouped by tribe with that tier's spells at the
  bottom; a tribe or keyword shows its minions grouped by tier. Each row has the
  card's art strip, stats and tier; hovering it shows the full card and its
  golden version beside the list (images from Firestone's image server, cached
  in `~/.cache/battlegrounds-tracker/renders`), plus the card text. Minions Bob
  is offering right now are highlighted.
  The lobby's tribes are read from the game's memory, like HDT and Firestone do
  (see below); if that isn't possible they're worked out from the minions seen in
  the tavern, and until all five are known every tribe is listed. **Comps** lists HSReplay's comp guides
  (ones for tribes not in the lobby last); click a comp to see its core and
  add-on minions plus when to commit and how to play. The ML button on the
  control bar switches the bar off and on.
- **Ratings next to the portraits.** With the game's memory readable, every
  player's name comes straight from the game, so all ratings show at once as small
  numbers left of the leaderboard portraits (no hovering, no OCR, no screenshots).
  The hovered portrait (for the last-board popup), the screen (menu or game) and
  your exact rating after each game come from memory too. The OCR badge and the
  Lobby MMR box remain as the fallback when memory can't be read.
- **Comp guides** come from HSReplay's public comp guides (the guides on the HDT /
  HSReplay site). The CG button opens them in the minion list's Comps view: tier,
  difficulty and art per comp; click one for its core and add-on minions, when to
  commit and how to play.
- **Reading the game's memory.** Under Proton/Wine Hearthstone is a normal Linux
  process, so the tracker reads (never writes) its memory through
  `/proc/<pid>/mem`, following Firestone's open-source reader
  ([unity-spy-.net4.5](https://github.com/Zero-to-Heroes/unity-spy-.net4.5), MIT):
  `mono-2.0-bdwgc.dll` → root domain → `Assembly-CSharp` → `GameState.s_instance`
  → `m_availableRacesInBattlegroundsExcludingAmalgam`. Linux only allows this when
  `kernel.yama.ptrace_scope` is 0 (`cat /proc/sys/kernel/yama/ptrace_scope`); to set
  it permanently: `echo 'kernel.yama.ptrace_scope = 0' | sudo tee
  /etc/sysctl.d/60-bg-tracker.conf && sudo sysctl --system`.
  `BG_Tracker_MMR-x86_64.AppImage --memory-probe` checks every step with the game
  open and prints the lobby's tribes.
- **Generic x86-64 builds.** `scripts/build-appimage.sh` builds with
  `-C target-cpu=x86-64`, so the AppImage runs on any 64-bit CPU.
- **Quits with the game.** 15 seconds after Hearthstone closes, the tracker exits
  too (only once it has seen the game running, so you can start it first).
- **Auto-update.** Run as an AppImage, it checks this repo's latest GitHub Release
  20 s after start and every 30 minutes, downloads a newer AppImage over the
  running file, shows a desktop notification, and restarts into it at a safe
  moment (Battlegrounds menu on screen, or Hearthstone closed; never mid-game).
- **Mid-game restarts.** If the tracker is restarted during a game, its in-game
  panels come back even when the log replay finishes before Hearthstone's window
  is found. The previous run's log is kept as `tracker.log.1`.
- **Lutris prefixes.** Logs under `~/Games/<prefix>/drive_c/Program Files (x86)/Hearthstone/Logs`
  are found automatically.

## Settings (environment variables)

| Variable | Default | Meaning |
|---|---|---|
| `BGT_OVERLAY` | auto | `x11` or `layer-shell` to override the GNOME detection |
| `BGT_MMR` | on | `0` turns the MMR badge off |
| `BGT_REGIONS` | `EU,US,AP` | Leaderboard regions to load, first wins when names collide |
| `BGT_MMR_DEBUG` | on | `0` stops saving OCR crops to `~/bglnx-tracker/mmr-debug/` |
| `BGT_TESSERACT` | bundled | Path to a different `tesseract` binary |
| `BGT_QUIT_WITH_GAME` | on | `0` keeps the tracker running after Hearthstone closes |
| `BGT_AUTO_UPDATE` | on | `0` turns off update checks |
| `BGT_SESSION` | on | `0` hides the session panel |
| `BGT_MINIONS` | on | `0` hides the minion list bar |
| `BGT_MEMORY` | on | `0` stops reading the game's memory |

## Releasing

Bump `version` in `Cargo.toml`, commit and push to `main`. When no tag
`v<version>` exists yet, `.github/workflows/release.yml` builds the AppImage on
GitHub, creates the tag and publishes the release. Running trackers pick it up on their next check. The repo must be public
for the updater to see releases without a token.

## Layout calibration

Portrait and tooltip positions are in `src/services/mmr.rs`, measured on a
3840×2160 client and expressed at 1080p. They scale with window height, with the
board centered at 16:9 on wider windows.
