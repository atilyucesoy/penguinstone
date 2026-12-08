# Battlegrounds Tracker for Linux - Documentation

This documentation covers the analysis, design, and implementation of a native Linux/Wayland Battlegrounds tracker, inspired by the Windows-only Hearthstone Deck Tracker (HDT).

## Documentation Structure

```
docs/
├── README.md                    # This file
├── appimage.md                  # AppImage packaging & distribution
├── features.md                  # Feature tracking (implemented + requested)
├── improvements.md              # Enhancement tracking
├── open-issues.md               # Bug tracking
├── tech-debt.md                 # Architectural & quality concerns
├── tasks.md                     # Current-phase task tracking
├── analysis/                    # HDT codebase analysis
│   ├── hdt-overview.md         # HDT architecture and structure
│   ├── battlegrounds-features.md # All BG features in HDT
│   ├── log-parsing.md          # Log file parsing system
│   ├── bobs-buddy.md           # Combat simulation analysis
│   ├── hsreplay-api.md         # HSReplay/Tier7 API integration
│   ├── session-tracking.md     # Session and stats tracking
│   ├── memory-reading-linux.md # Win-chances feasibility (log-only via Firestone simulator)
│   └── overlay-system.md       # UI overlay implementation
├── architecture/               # New app architecture
│   ├── overview.md             # High-level architecture
│   ├── components.md           # Component breakdown
│   └── data-flow.md            # Data flow diagrams
├── implementation/             # Implementation details
│   ├── roadmap.md              # Development phases and timeline
│   ├── phase-1-foundation.md   # Log parsing implementation
│   ├── phase-2-overlays.md     # GTK4 overlay implementation
│   ├── phase-3-api.md          # HSReplay API integration
│   ├── phase-4-session.md      # Session tracking
│   ├── phase-5-simulator.md    # Combat simulator (basic)
│   ├── phase-6-simulator-full.md # Combat simulator (complete)
│   └── phase-7-polish.md       # Advanced features
├── specifications/             # Technical specifications
│   ├── log-format.md           # Power.log format specification
│   ├── entity-system.md        # Entity and tag system
│   ├── combat-rules.md         # BG combat mechanics
│   └── api-endpoints.md        # HSReplay API endpoints
└── reference/                  # Reference materials
    ├── hdt-file-map.md         # Key HDT files for reference
    ├── game-tags.md            # Hearthstone game tags
    └── glossary.md             # Terms and definitions
```

## Quick Links

- [HDT Analysis Overview](analysis/hdt-overview.md)
- [Battlegrounds Features List](analysis/battlegrounds-features.md)
- [Architecture Overview](architecture/overview.md)
- [Implementation Roadmap](implementation/roadmap.md)
- [Win chances & opponent board](features.md) — shipped combat sim (odds panel) + log-based opponent board popup
- [AppImage packaging](appimage.md)
- [Configuration reference](configuration.md)

## Project Goals

1. **Native Linux/Wayland support** - No Wine/Proton needed for the tracker itself
2. **Full Battlegrounds feature parity** - All HDT BG features including combat simulation
3. **HSReplay integration** - Tier7 stats for hero/quest/trinket picking
4. **Modern Rust codebase** - Fast, safe, maintainable

## Technology Stack

- **Language:** Rust
- **UI Framework:** GTK4 with gtk4-layer-shell (Wayland)
- **Database:** SQLite (via rusqlite)
- **Async Runtime:** Tokio
- **HTTP Client:** Reqwest
