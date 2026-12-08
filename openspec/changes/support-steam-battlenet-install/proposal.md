# Support Steam Battle.net Hearthstone installation

## Why

The Steam-installed Battle.net prefix places Hearthstone under the Proton prefix's
`Program Files (x86)/Hearthstone/Logs`, while the tracker currently only checks
the older Blizzard AppData layout. The tracker therefore misses the active
`Power.log` after moving from Bottles to Battle.net in Steam.

## What Changes

- Discover Hearthstone logs in both known Proton layouts:
  - `pfx/drive_c/users/steamuser/AppData/Local/Blizzard/Hearthstone/Logs`
  - `pfx/drive_c/Program Files (x86)/Hearthstone/Logs`
- Search Steam roots exposed through `~/.steam` as well as the conventional
  `~/.local/share/Steam` location.
- Keep duplicate roots and candidates out of the result list.
- Add regression coverage and document the supported layouts.

## Impact

Only log-path auto-discovery changes. `HEARTHSTONE_LOG` and the first CLI
argument remain available as explicit overrides.
