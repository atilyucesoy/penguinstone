# Memory Reading on Linux — Re-Evaluation (Sep 2026)

Re-evaluation of the earlier conclusion that memory-based features are "not portable to Linux",
and whether combat win-chance calculation is feasible. Sources verified against primary
repositories on 2026-09-19.

## Executive Summary

**The earlier blocker was real but is now obsolete.** The "memory reading impossible" verdict
was based on HDT's 2015-era architecture. Since then, three independent developments changed
the picture:

1. **Win chances are possible WITHOUT any memory reading.** The log carries everything the
   combat simulator needs (both boards are revealed via `SHOW_ENTITY` at combat start).
   Firestone's open-source simulator (`@firestone-hs/simulate-bgs-battle`, MIT, actively
   maintained — last npm release 2026-09-18) can be used directly, as a Node sidecar.
   A competing Linux tracker (`hearthlinux`/hs-bg-tracker) proves this works end to end,
   log-driven, under Wine/Proton.
2. **HDT itself — including its memory reader — works under Steam Proton** (community
   install guides, verified 2026). Wine emulates `OpenProcess`/`ReadProcessMemory` between
   processes inside the same prefix, so HearthMirror's pointer chains work there.
3. **External (native-Linux) memory reading is proven feasible in principle**: UnitySpy
   (open-source MIT HearthMirror rewrite) reads Unity Mono process memory on Linux via
   `/proc/<pid>/maps` + `/proc/<pid>/mem` or `process_vm_readv`. It has merged Linux/macOS
   support (PR #17). Under Wine, the Mono module is a PE image (`mono-2.0-bdwgc.dll`)
   mapped into a regular Linux process — the same scanning approach applies, with PE export
   parsing instead of ELF.

**Confidence:** high for log-only win chances (working precedent), high for in-prefix
options (HDT works under Proton), medium for a native external reader (mechanism proven on
native Linux; Wine specifics untested but no known blocker).

## Angle 1: What HearthMirror actually does today

The original HearthSim/HearthMirror repo is now **private** (404 on GitHub API), but a
community decompilation (`iceshoesss/HearthMirror_Decompiled`, May 2026) shows the current
architecture:

- `Mirror.cs` uses **ScryDotNet** (`Scry.connect(procId)`) to walk the Unity **Mono runtime**
  structures inside the game process, rooted at the `Blizzard.T5.ServiceLocator` assembly
  image. It is not blind memory scanning — it resolves Mono class/field metadata
  (struct offsets for `_MonoDomain`, `_MonoImage`, `_MonoClass`, etc.).
- `Native.cs`: Windows APIs — `OpenProcess`, `CreateToolhelp32Snapshot`, `Module32First`.
- It now also supports an **IPC mode** (`Ipc/JsonRpcPipeChannel`, `IpcServer`,
  `RemoteReflectionProxy`): reflection calls proxied over a JSON-RPC pipe, which is how
  HDT can keep working when direct access fails (cf. HDT issue #4779 "HearthMirror RPC").
- Data objects relevant to us exist and are directly reusable as interface specs:
  `BattlegroundsLobbyInfo`, `BattlegroundsLobbyPlayer`, `BattlegroundsTeammateBoardState`,
  `OpponentBoardState`, `BattlegroundRatingInfo` (MMR).

Implication: any port needs (a) a way to read the game process' memory and (b) Mono
metadata walking. (b) is well-documented via UnitySpy's offset tables (version-specific
hardcoded struct offsets, same for PE/ELF/Mach-O — ABI-independent).

## Angle 2: Prior art — reading Unity Mono memory from native Linux

`hackf5/UnitySpy` ("an open source MIT licensed rewrite of the now closed source
HearthMirror, ~100x faster") has merged Linux support (PR #17):

- **Module discovery:** parse `/proc/<pid>/maps`, find module by name suffix.
- **Memory access:** two implementations —
  - `ProcessFacadeLinuxDirect`: plain reads from `/proc/<pid>/mem` (needs same-UID +
    ptrace-scope permission), and
  - `ProcessFacadeLinuxPTrace`: `process_vm_readv(2)`.
- **Mono location:** finds `mono-2.0-bdwgc.dll` (PE) / `libmonobdwgc-2.0.dylib` (Mach-O) /
  ELF equivalent by name from `MonoLibraryOffsets`; struct offsets per Unity version
  (Hearthstone is Unity 2021.3+ → `Unity2021_3_2022_3_x64` offset set exists).
- Restriction worth noting: reads validate the address is in a known mapping
  (`/proc/<pid>/maps`) before reading.

**Wine implication:** Hearthstone under Wine is still a normal Linux process. `/proc/<pid>/maps`
will list `mono-2.0-bdwgc.dll` (mapped from the prefix's game dir). The Linux facades don't
parse ELF symbols for function roots (they rely on export resolution elsewhere); under Wine
one would parse the PE export table — exactly what UnitySpy's Windows facade does — and then
use the Linux memory-read facades. No architectural blocker identified, but untested.

**Permission constraints:** `/proc/<pid>/mem` requires `ptrace`-level access (same UID, and
`kernel.yama.ptrace_scope` ≤ 1 with descendant relation, or 0). A tracker launched as a child
of the game (Steam launch options) inherits nothing useful for ptrace (wrong direction: child
cannot ptrace parent). Options: document `ptrace_scope=0`, or use a launcher wrapper that
spawns the game as its child, or run a helper inside the prefix (Angle 3).

## Angle 3: Running the reader inside the Wine prefix

- `Bakedpotato-99/Hearthstone-Deck-Tracker-linux-proton-install` (updated 2026-09-18):
  full HDT — **"Overlay works, combat simulation works, automatic update to a new version
  works. Login to hsreplay.net is also possible."** Requires `winetricks dotnet472/dotnet48`
  inside the game prefix, and `WINEFSYNC=1` "prevents a Bob's Buddy crash".
- `alexzfe/HDT-linux`: guide for HDT via Steam Proton (updated 2026-04).
- `borisbabic/firestone-linux`: Firestone Standalone (premium) under Wine.

Conclusion: Wine implements cross-process memory APIs within a prefix. A minimal
HearthMirror/ScryDotNet-style helper (even a C# console app under winetricks .NET, or a
Wine-native DLL) could run in the game prefix, read game memory, and export the few needed
values (available races, MMR, shop state) over stdout/pipe/JSON-RPC to our native tracker.
This mirrors the IPC architecture HearthMirror already adopted.

## Angle 4: Log-only win chances — no memory needed at all

- `hearthlinux` (`1MrJohan/hearthlinux`, pushed 2026-07): Python/GTK4 tracker, explicitly
  "Log-driven — no game-memory reading", claims "live board state, combat win/tie/loss odds
  (Firestone's actual simulator), opponent-board memory, and local match history".
- Their data flow: `Power.log` → `hslog` exporter → typed events → mapper →
  **`@firestone-hs/simulate-bgs-battle`** (Node sidecar).
- Mapped from logs: stats, keywords, tavern tier, hero HP/armor, attached enchantments,
  friendly hand, equipped trinkets, lobby-wide tribe buffs (`globalInfo`).
- **Still missing from logs:** `validTribes` (available races), anomalies, quests — these
  *degrade accuracy*, not correctness. Hero powers are deliberately excluded (bare IDs make
  the simulator misapply them; needs per-power `info` state).
- The package: `@firestone-hs/simulate-bgs-battle` v1.1.751 (npm, MIT, maintained by
  Firestone's author sebastientromp; 747 releases; last publish 2026-09-18; only dependency
  `@firestone-hs/reference-data`; 8.3 MB unpacked). Source repo is private, but the npm
  artifact is usable (hearthlinux runs it as a child process).
- Board snapshot timing detail from hearthlinux: both boards snapshot at the
  `BOARD_VISUAL_STATE` 1→2 (shop→combat) transition on the GAME entity; use `GameState`
  stream for state, `PowerTaskList` for UI timing (ShopReady).

**This removes the biggest assumed blocker for our Phase 5/6.** We do not need to
reimplement Bob's Buddy in Rust to get win/tie/loss percentages.

## Angle 5: Policy / risk

- HDT and Firestone both read game memory and are publicly tolerated by Blizzard for years;
  no known ban waves target tracker-style external readers. A Linux reader is the same
  mechanism class. (No official Blizzard statement found either way; treat as "tolerated
  de facto, not sanctioned".)
- Hearthstone has no kernel anti-cheat; `Battle.net`/`Hearthstone.exe` run as normal user
  processes under Wine.

## Implications for Our Linux Port

| Previously "not portable" feature | Verdict now | Recommended path |
|---|---|---|
| **Combat win chances (Bob's Buddy)** | **Feasible, log-only** | Phase 5/6 as planned, but *do not* reimplement the simulator: use `@firestone-hs/simulate-bgs-battle` as a Node sidecar (like hearthlinux), or port gradually later. Rust core → JSON over stdio → sidecar → probabilities. |
| Available races (`validTribes`) | Not in logs | Ship without initially (degrades accuracy only); later: in-prefix helper or manual race selection UI |
| Opponent board history | **Feasible, log-only** | We already snapshot boards in our own GameState; persist per-opponent in SQLite (no memory reading needed — the "HearthMirror" approach in HDT was only needed because HDT's snapshots came from combat-time memory) |
| Shop contents / tavern markers | Not in logs | In-prefix helper (Wine IPC), post-Phase 7 |
| Duos teammate boards | Not in logs | Defer; possible via in-prefix helper |
| MMR / ratings | Not in logs | Manual MMR entry (hearthlinux does exactly this) or in-prefix helper reading `BattlegroundRatingInfo` |

**Recommended plan changes:**

1. **Phase 5 (Simulator):** integrate the Firestone simulator sidecar instead of building a
   full simulator core first. This gives win/tie/loss + damage ranges in weeks instead of
   months, and matches what the competition ships. Keep our own Rust simulation as a later
   tech-debt item if we want zero external runtimes.
2. **New openspec change:** `firestone-simulator-sidecar` (input mapper from our GameState →
   simulator input; output → UI events; calibration table comparing predicted vs actual).
3. **Revisit `ptrace`/in-prefix helper as a separate post-Phase 7 effort** for races/MMR/shop.
   Do not block Phase 5 on it.
4. **Open issue #19 note:** native Bottles auto-discovery remains relevant; the hearthlinux
   prefix-discovery approach (read `WINEPREFIX` from `/proc/<pid>/environ`) is proven and
   worth adopting.

## Sources

- HearthMirror decompiled: https://github.com/iceshoesss/HearthMirror_Decompiled (Src/Mirror.cs,
  Src/Native.cs, Src/RemoteReflectionProxy.cs, Src/Objects/BattlegroundsLobbyInfo.cs)
- HearthSim/HearthMirror: https://github.com/HearthSim/HearthMirror (now 404/private)
- HDT Linux issue (70 comments): https://github.com/HearthSim/Hearthstone-Deck-Tracker/issues/2511
- HDT HearthMirror RPC issue: https://github.com/HearthSim/Hearthstone-Deck-Tracker/issues/4779
- UnitySpy: https://github.com/hackf5/unityspy (ProcessFacadeLinux*.cs,
  Native/linux.c, Offsets/MonoLibraryOffsets.cs, PR #17 "Native code for MacOS and Linux")
- HDT under Proton (working, incl. Bob's Buddy): https://github.com/Bakedpotato-99/Hearthstone-Deck-Tracker-linux-proton-install
- HDT Linux guide: https://github.com/alexzfe/HDT-linux
- Firestone standalone on Linux: https://github.com/borisbabic/firestone-linux
- Competitor log-only tracker with win odds: https://github.com/1MrJohan/hearthlinux
- Firestone BG battle simulator (npm): https://www.npmjs.com/package/@firestone-hs/simulate-bgs-battle (v1.1.751, 2026-09-18, MIT)
