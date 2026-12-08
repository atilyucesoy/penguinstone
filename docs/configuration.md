# Configuration Reference

All user-facing configuration for the Battlegrounds Tracker: the JSON
config file plus the environment variables that affect the combat
simulator sidecar.

## Config file

`$XDG_CONFIG_HOME/battlegrounds-tracker/config.json`
(default: `~/.config/battlegrounds-tracker/config.json`)

Handled by `src/data/config.rs`; unknown keys are forward-compatible
(ignored), missing keys fall back to defaults.

### `mid_combat_reruns`

- **Type:** boolean
- **Default:** `true` (ON)
- **Affects:** the combat odds panel. When enabled, the combat simulation is
  re-run on board-affecting tag changes during the watched fight (2 s
  debounce clock starting at combat start, hard cap of 4 reruns per combat,
  see `src/controller.rs`). This is what makes the odds reflect in-combat
  scaling (deaths, token ticks, trinket effects) instead of only the
  pre-combat snapshot. Set to `false` to restore the once-per-combat
  behavior. Measured prediction accuracy with reruns: 14/16 across replayed
  real sessions vs 1/16 baseline (`docs/tech-debt.md`, ACC2).

### `auto_start_session`

- **Type:** boolean
- **Default:** `true`
- **Affects:** whether a tracking session starts automatically at tracker
  launch (session stats panel).

## Environment variables

### `BG_SIM_NODE_PATH`

- **Default:** search `PATH` for `node`
- **Affects:** which Node.js binary the simulator sidecar is spawned with.
  Checked first, before the `PATH` search. Required if `node` is not on
  `PATH` (the AppImage intentionally does not bundle node; system Node.js
  ≥ 18 is a prerequisite for combat odds). If unset/unusable, the odds panel
  degrades to a visible setup-error message and the rest of the tracker
  works normally.

### `BG_SIM_SIDECAR_DIR`

- **Default:** resolution order (see `resolve_sidecar_dir()` in
  `src/services/simulator.rs`):
  1. `BG_SIM_SIDECAR_DIR` (this env var) when set and non-empty,
  2. `$APPDIR/usr/lib/battlegrounds-tracker/sidecar/` when running as an
     AppImage (`$APPDIR` exported at execution),
  3. the `sidecar/` directory next to the crate manifest (dev builds).
- **Affects:** where the sidecar scripts (`server.mjs`, `sim-worker.mjs`,
  `node_modules/`, bundled card DB) are loaded from. Only needed for
  custom/development sidecar setups.

### `BG_SIM_WORKERS`

- **Type:** integer, ≥ 1
- **Default:** `2`
- **Affects:** the simulator's worker-thread pool size inside the node
  sidecar (`worker_threads`); each worker runs a shard of the Monte Carlo
  trials. 2 workers complete 8000-sim combats in ≈0.75 s. Only relevant on
  multi-core machines where you want to trade CPU for latency.

## Related environment variables (not simulator)

- `HEARTHSTONE_LOG` — override the Hearthstone `Power.log` path (also
  settable as the first CLI argument). See `appimage.md`.
- Steam/Proton auto-discovery checks Steam roots under `~/.steam` and
  `~/.local/share/Steam`. It supports both the direct Hearthstone AppData
  layout and Battle.net installs at
  `pfx/drive_c/Program Files (x86)/Hearthstone/Logs`.
- `XDG_CACHE_HOME` — relocates the card-art cache
  (`$XDG_CACHE_HOME/battlegrounds-tracker/art/`, HearthstoneJSON images)
  and the developer-firestone-cards cache used for tests.
- `APPDIR` — set by AppImage execution internally; used for the sidecar
  path resolution above. Not normally set by hand.
- `BG_SIM_CARDS_FILE` — test-only override for the cached card DB used by
  the sidecar contract tests (not used at runtime by the app; the sidecar
  resolves the DB itself: bundled file in AppImages, then the developer
  cache `~/.cache/battlegrounds-tracker/firestone-cards.json`).

## See also

- [AppImage distribution](appimage.md) — packaging, node prerequisite
- [tech-debt.md](tech-debt.md) — odds accuracy and remaining sim-input gaps
