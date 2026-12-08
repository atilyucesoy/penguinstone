## Context

Currently `LogWatcher::default_log_path()` returns a hardcoded path to a single `Power.log` file. However, Hearthstone creates a new timestamped log folder for each game session:

```
Logs/
├── Hearthstone_2026_02_08_13_50_41/
│   └── Power.log
├── Hearthstone_2026_02_08_19_13_01/
│   └── Power.log
└── Hearthstone_2026_02_09_13_00_03/  ← newest
    └── Power.log
```

The tracker needs to find the most recent session folder automatically.

**Known installation paths:**
1. **Bottles (Flatpak)**: `~/.var/app/com.usebottles.bottles/data/bottles/bottles/Blizz/drive_c/Program Files (x86)/Hearthstone/Logs/`
2. **Steam/Proton**: `~/.local/share/Steam/steamapps/compatdata/477160/pfx/drive_c/users/steamuser/AppData/Local/Blizzard/Hearthstone/Logs/`

## Goals / Non-Goals

**Goals:**
- Automatically find the newest `Hearthstone_*` log folder
- Support multiple installation paths (Bottles, Steam/Proton)
- Maintain backward compatibility (API returns `PathBuf`)
- Handle case when no log folders exist yet (return first valid base path)

**Non-Goals:**
- Auto-detecting arbitrary installation paths
- Watching for new session folders during runtime (user restarts tracker for new sessions)
- Supporting Windows or macOS paths

## Decisions

### 1. Search order for installation paths

**Decision:** Check Bottles path first, then Steam/Proton.

**Rationale:** The user is using Bottles (based on working log path). Bottles is also more common for Battle.net games on Linux since it provides better compatibility than raw Proton.

**Alternatives considered:**
- Check both in parallel → Unnecessary complexity
- Environment variable config → Over-engineering for 2 paths

### 2. Folder selection strategy

**Decision:** Sort `Hearthstone_*` folders by filesystem modification time (`mtime`), pick newest.

**Rationale:** The folder name contains a timestamp, but parsing it is fragile. Filesystem mtime is reliable and automatically updated when files inside change.

**Alternatives considered:**
- Parse folder name timestamp → Fragile, locale-dependent date format
- Check `Power.log` mtime inside each folder → Extra I/O, same result

### 3. Fallback behavior when no folders exist

**Decision:** Return path to `Power.log` in the base Logs directory (the old behavior). The watcher will wait for file creation.

**Rationale:** Maintains backward compatibility. User may start tracker before Hearthstone.

## Risks / Trade-offs

| Risk | Mitigation |
|------|------------|
| New session starts while tracker running | User restarts tracker. Could add folder watching later. |
| Both Bottles and Steam installed | First match wins. User can override with CLI arg. |
| Permission errors reading directories | Log warning, try next path. |
| Very old log folders accumulating | Not our problem - Hearthstone manages its own folders. |
