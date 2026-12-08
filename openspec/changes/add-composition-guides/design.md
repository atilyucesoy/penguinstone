## Context

The battlegrounds tracker currently displays hero picking stats from HSReplay during hero selection. Players have requested the composition (tribe) guides feature from the original deck tracker, which shows strategic guides for different endgame compositions.

HSReplay provides a public API at `https://hsreplay.net/api/v1/battlegrounds/comp_guides/` that returns detailed composition guides including:
- Tier ranking and difficulty rating
- Primary tribe association
- Core and addon card DBF IDs
- Guide text (how to play, when to commit, common enablers)
- Card references in format `[[Card Name||DBF_ID]]`

The existing codebase follows patterns established by the hero picking panel:
- ViewModels manage state with `Arc<RwLock<T>>` for thread-safe sharing
- Panels poll viewmodels via `glib::timeout_add_local` timers
- Messages flow through `UiCommand` enum variants
- Panels implement the `Panel` trait for consistent lifecycle

## Goals / Non-Goals

**Goals:**
- Display composition guides in a dedicated overlay panel
- Fetch guides from HSReplay public API (no auth required)
- Show tier rankings with color coding (matching hero picker style)
- Allow users to toggle panel visibility
- Filter/highlight compositions by primary tribe

**Non-Goals:**
- Real-time composition detection (detecting what comp player is building) - future enhancement
- Card image previews for referenced cards - already tracked in features.md as item #9
- Integration with combat simulator
- Persistence of panel position/preferences (follow existing app config pattern later)

## Decisions

### Decision 1: Single Panel vs Tab-Based View
**Choice:** Single scrollable panel with tier-grouped compositions

**Alternatives Considered:**
- Tab-based view with tribe filters - More complex, harder to scan at a glance
- Expandable accordion - Too many clicks during gameplay

**Rationale:** Players need to quickly scan options. Grouping by tier (S/A/B/C/D) with visual separation lets players find relevant comps fast. The list is ~25 compositions, manageable in a scrollable view.

### Decision 2: When to Show the Panel
**Choice:** Manual toggle (always available when BG game is active)

**Alternatives Considered:**
- Auto-show during recruit phase only - Would hide during combat when players also think about strategy
- Context-sensitive showing - Too complex, unpredictable UX

**Rationale:** Composition guides are reference material consulted at various points. Manual toggle via keyboard shortcut or settings gives players control.

### Decision 3: Data Fetching Strategy
**Choice:** Fetch once at app start, cache in memory, refresh on demand

**Alternatives Considered:**
- Fetch per game - Unnecessary API calls, guides don't change per-game
- Fetch lazily when panel opened - Adds loading latency at point of need

**Rationale:** Composition guides are relatively static (updated by content creators, not per-match). Fetching at startup ensures instant display. Data is ~15KB, acceptable to keep in memory.

### Decision 4: Card Reference Parsing
**Choice:** Display card names as highlighted text, no image preview (yet)

**Alternatives Considered:**
- Full card image popover - Already tracked as separate feature #9
- Strip card references entirely - Loses valuable information

**Rationale:** The `[[Card Name||DBF_ID]]` syntax should be parsed to show just the card name with visual distinction (underline/color). This provides value without the complexity of image loading. Feature #9 will add hover previews later.

### Decision 5: Panel Position
**Choice:** Right side of screen, below opponent list area

**Alternatives Considered:**
- Left side with hero picker - Would overlap during hero selection
- Center overlay - Too intrusive

**Rationale:** Right side keeps it accessible without conflicting with other panels. The opponent list is positioned on the right, so composition guides can stack below or be positioned via config.

## Risks / Trade-offs

**[Risk] API changes breaking deserialization**
Mitigation: Use `#[serde(default)]` liberally, log warnings for missing fields, don't fail entirely on parse errors.

**[Risk] Panel too large for smaller screens**
Mitigation: Make panel scrollable, consider collapsed/expanded view modes in future iteration.

**[Risk] Card reference parsing regex complexity**
Mitigation: Use simple regex pattern `\[\[([^|]+)\|\|(\d+)\]\]`, handle edge cases gracefully.

**[Trade-off] Fetching at startup adds to initial load time**
Acceptable because: Data is small (~15KB), request is parallel to other startup operations, and ensures instant availability when needed.

**[Trade-off] No tribe-based filtering in v1**
Acceptable because: Full list is browsable, filtering adds complexity. Can add in future iteration based on user feedback.
