//! Live Battlegrounds Timewarped Tavern shop state tracker.
//!
//! Parses `Power.log` directly to track the Timewarped Tavern lifecycle:
//! - Opening via `TAG_CHANGE Entity=GameEntity tag=BACON_ALT_TAVERN_IN_PROGRESS value=1`
//! - Offered cards via `GameState.DebugPrintEntityChoices()` (preserving exact
//!   left-to-right `Entities[0..n]` screen order and `entity_id` identity)
//! - Exact on-screen reveal via `ChoiceCardMgr.WaitThenShowChoices() - id=K BEGIN`
//!   (so the overlay never pops up early while combat animations are still playing)
//! - Follow-up choices after buying a 1-Chronum card (re-centering remaining cards
//!   and keeping each card's stats locked to the same minion)
//! - In-place card replacements (`CHANGE_ENTITY`) and `ZONE_POSITION` swaps
//!   (keeping stats attached to the same `entity_id` if positions change)
//! - Clean close on `BACON_ALT_TAVERN_IN_PROGRESS value=0`, `CREATE_GAME`, or game end.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::RwLock;

use lazy_static::lazy_static;
use regex::Regex;

/// Monotonic revision bumped whenever live Timewarped shop state changes.
pub static TIMEWARPED_REV: AtomicU64 = AtomicU64::new(0);

/// A single card currently offered in the Timewarped Tavern shop.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TimewarpedOffer {
    /// Hearthstone entity ID — stays invariant even if the card shifts slots.
    pub entity_id: u32,
    /// Card ID (e.g. `BG37_Giant_895`, `BG34_Treasure_917`).
    pub card_id: String,
    /// Display name from `Power.log` (e.g. `Timewarped Sr. Scout`).
    pub name: String,
    /// Chronum cost (`1` or `2`, when known from `BACON_OVERRIDE_BG_COST`).
    pub cost: Option<u32>,
    /// Current left-to-right display slot (`0..n`).
    pub slot_index: usize,
}

/// Snapshot of the live Timewarped Tavern shop for the UI overlay.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TimewarpedShopSnapshot {
    /// True once the Timewarped Tavern is active AND visible on screen (`BEGIN` fired).
    pub visible: bool,
    /// Choice ID currently displayed (used to detect a new shop / reset user dismiss).
    pub visit_id: u64,
    /// Offered cards in exact left-to-right screen order.
    pub offers: Vec<TimewarpedOffer>,
}

lazy_static! {
    static ref CHOICES_HEADER_RE: Regex = Regex::new(
        r"GameState\.DebugPrintEntityChoices\(\) - id=(\d+).*ChoiceType=(\w+)"
    )
    .expect("invalid CHOICES_HEADER_RE");

    static ref CHOICES_SOURCE_RE: Regex = Regex::new(
        r"GameState\.DebugPrintEntityChoices\(\) -\s+Source=\[.*?cardId=(\S+)"
    )
    .expect("invalid CHOICES_SOURCE_RE");

    static ref CHOICES_ENTITY_RE: Regex = Regex::new(
        r"GameState\.DebugPrintEntityChoices\(\) -\s+Entities\[(\d+)\]=\[entityName=(.*?) id=(\d+) zone=(\w+) zonePos=(\d+) cardId=(\S+)"
    )
    .expect("invalid CHOICES_ENTITY_RE");

    static ref WAIT_SHOW_BEGIN_RE: Regex = Regex::new(
        r"ChoiceCardMgr\.WaitThenShowChoices\(\) - id=(\d+) BEGIN"
    )
    .expect("invalid WAIT_SHOW_BEGIN_RE");

    static ref WAIT_HIDE_RE: Regex = Regex::new(
        r"ChoiceCardMgr\.WaitThenHideChoicesFromPacket\(\) - id=(\d+)"
    )
    .expect("invalid WAIT_HIDE_RE");

    static ref SEND_CHOICES_HEADER_RE: Regex = Regex::new(
        r"GameState\.SendChoices\(\) - id=(\d+)"
    )
    .expect("invalid SEND_CHOICES_HEADER_RE");

    static ref OVERRIDE_COST_RE: Regex = Regex::new(
        r"TAG_CHANGE Entity=(?:\[.*?id=(\d+).*?\]|(\d+)) tag=BACON_OVERRIDE_BG_COST value=(\d+)"
    )
    .expect("invalid OVERRIDE_COST_RE");

    static ref CHANGE_ENTITY_RE: Regex = Regex::new(
        r"CHANGE_ENTITY - Updating Entity=(?:\[.*?id=(\d+).*?\]|(\d+)) CardID=(\S+)"
    )
    .expect("invalid CHANGE_ENTITY_RE");

    static ref ZONE_POS_RE: Regex = Regex::new(
        r"TAG_CHANGE Entity=\[.*?id=(\d+) zone=(\w+).*?\] tag=ZONE_POSITION value=(\d+)"
    )
    .expect("invalid ZONE_POS_RE");

    static ref LIVE_TRACKER: RwLock<TimewarpedShopTracker> =
        RwLock::new(TimewarpedShopTracker::default());
}

#[derive(Debug, Clone)]
struct PendingChoice {
    choice_id: u32,
    choice_type: String,
    source_card_id: String,
    offers: Vec<TimewarpedOffer>,
}

/// Stateful `Power.log` tracker for Battlegrounds Timewarped Tavern shops.
#[derive(Debug, Default)]
pub struct TimewarpedShopTracker {
    /// True while `BACON_ALT_TAVERN_IN_PROGRESS == 1`.
    in_alt_tavern: bool,
    /// Monotonically incremented each time a new Timewarped Tavern visit begins.
    visit_id: u64,
    /// True once at least one choice in the current visit has visually appeared (`BEGIN`).
    visit_shown: bool,
    /// Choice block currently being accumulated from consecutive `DebugPrintEntityChoices` lines.
    accumulating: Option<PendingChoice>,
    /// Most recent Timewarped choice awaiting `WaitThenShowChoices() - id=K BEGIN`.
    buffered_choice: Option<(u32, Vec<TimewarpedOffer>)>,
    /// Currently visible Timewarped choice (`choice_id`, `offers`).
    active_choice_id: Option<u32>,
    active_offers: Vec<TimewarpedOffer>,
    /// Known Chronum costs keyed by `entity_id` (populated from `BACON_OVERRIDE_BG_COST`).
    entity_costs: HashMap<u32, u32>,
    /// Zone positions for active shop entities if reordered in place (`entity_id -> zone_pos`).
    entity_zone_pos: HashMap<u32, u32>,
}

impl TimewarpedShopTracker {
    /// Current UI snapshot.
    #[must_use]
    pub fn snapshot(&self) -> TimewarpedShopSnapshot {
        TimewarpedShopSnapshot {
            visible: self.in_alt_tavern && self.active_choice_id.is_some() && !self.active_offers.is_empty(),
            visit_id: self.visit_id,
            offers: self.active_offers.clone(),
        }
    }

    /// Clear all tracked shop state (new game / game end).
    pub fn reset(&mut self) -> bool {
        let had_visible = self.active_choice_id.is_some() || !self.active_offers.is_empty();
        self.in_alt_tavern = false;
        self.visit_shown = false;
        self.accumulating = None;
        self.buffered_choice = None;
        self.active_choice_id = None;
        self.active_offers.clear();
        self.entity_costs.clear();
        self.entity_zone_pos.clear();
        had_visible
    }

    /// Feed a single raw `Power.log` line. Returns `true` if the visible UI snapshot changed.
    pub fn feed_line(&mut self, line: &str) -> bool {
        // Ignore PowerTaskList duplicates and DEF CHANGE noise.
        if line.contains("PowerTaskList") || line.contains("DEF CHANGE") {
            return false;
        }

        // Flush an in-progress DebugPrintEntityChoices block once we leave it.
        let mut changed = false;
        if self.accumulating.is_some() && !line.contains("GameState.DebugPrintEntityChoices()") {
            if self.flush_accumulating() {
                changed = true;
            }
        }

        // 1. New game / game complete resets everything cleanly
        if line.contains("GameState.DebugPrintPower()")
            && (line.contains("CREATE_GAME")
                || line.contains("tag=STATE value=COMPLETE"))
        {
            return self.reset() || changed;
        }

        // 2. Timewarped Tavern enter / exit
        if line.contains("GameState.DebugPrintPower()")
            && line.contains("BACON_ALT_TAVERN_IN_PROGRESS")
        {
            if line.contains("value=1") {
                self.in_alt_tavern = true;
                self.visit_id = self.visit_id.wrapping_add(1);
                self.visit_shown = false;
                self.buffered_choice = None;
                self.active_choice_id = None;
                self.active_offers.clear();
                self.entity_zone_pos.clear();
                return changed;
            } else if line.contains("value=0") {
                let was_visible = self.active_choice_id.is_some() && !self.active_offers.is_empty();
                self.in_alt_tavern = false;
                self.visit_shown = false;
                self.accumulating = None;
                self.buffered_choice = None;
                self.active_choice_id = None;
                self.active_offers.clear();
                self.entity_costs.clear();
                self.entity_zone_pos.clear();
                return was_visible || changed;
            }
        }

        // 3. Chronum cost tags (`BACON_OVERRIDE_BG_COST`) while in alt tavern
        if self.in_alt_tavern
            && line.contains("BACON_OVERRIDE_BG_COST")
            && let Some(caps) = OVERRIDE_COST_RE.captures(line)
        {
            let eid_str = caps.get(1).or_else(|| caps.get(2)).map(|m| m.as_str());
            if let Some(Ok(eid)) = eid_str.map(str::parse::<u32>)
                && let Some(Ok(cost)) = caps.get(3).map(|m| m.as_str().parse::<u32>())
            {
                self.entity_costs.insert(eid, cost);
                for o in &mut self.active_offers {
                    if o.entity_id == eid && o.cost != Some(cost) {
                        o.cost = Some(cost);
                        changed = true;
                    }
                }
            }
        }

        // 4. Accumulate `GameState.DebugPrintEntityChoices()` blocks
        if line.contains("GameState.DebugPrintEntityChoices()") {
            if let Some(caps) = CHOICES_HEADER_RE.captures(line) {
                if self.flush_accumulating() {
                    changed = true;
                }
                if let (Some(id_m), Some(ct_m)) = (caps.get(1), caps.get(2))
                    && let Ok(choice_id) = id_m.as_str().parse::<u32>()
                {
                    self.accumulating = Some(PendingChoice {
                        choice_id,
                        choice_type: ct_m.as_str().to_string(),
                        source_card_id: String::new(),
                        offers: Vec::new(),
                    });
                }
                return changed;
            }
            if let Some(ref mut acc) = self.accumulating {
                if let Some(caps) = CHOICES_SOURCE_RE.captures(line)
                    && let Some(src) = caps.get(1)
                {
                    acc.source_card_id = src.as_str().to_string();
                } else if let Some(caps) = CHOICES_ENTITY_RE.captures(line)
                    && let (Some(slot_m), Some(name_m), Some(id_m), Some(card_m)) =
                        (caps.get(1), caps.get(2), caps.get(3), caps.get(6))
                    && let (Ok(slot_index), Ok(entity_id)) = (
                        slot_m.as_str().parse::<usize>(),
                        id_m.as_str().parse::<u32>(),
                    )
                {
                    let card_id = card_m.as_str().trim_end_matches(']').to_string();
                    let name = name_m.as_str().to_string();
                    let cost = self.entity_costs.get(&entity_id).copied();
                    acc.offers.push(TimewarpedOffer {
                        entity_id,
                        card_id,
                        name,
                        cost,
                        slot_index,
                    });
                }
            }
            return changed;
        }

        // 5. Exact on-screen reveal: `ChoiceCardMgr.WaitThenShowChoices() - id=K BEGIN`
        if line.contains("WaitThenShowChoices")
            && let Some(caps) = WAIT_SHOW_BEGIN_RE.captures(line)
            && let Some(Ok(id)) = caps.get(1).map(|m| m.as_str().parse::<u32>())
        {
            if let Some((buf_id, offers)) = self.buffered_choice.as_ref()
                && *buf_id == id
                && self.in_alt_tavern
            {
                self.active_choice_id = Some(id);
                self.active_offers = offers.clone();
                self.visit_shown = true;
                self.buffered_choice = None;
                return true;
            }
            return changed;
        }

        // 6. User selected a choice or choice UI hid (`SendChoices` / `WaitThenHideChoicesFromPacket`)
        if self.active_choice_id.is_some() {
            let picked_id = if line.contains("GameState.SendChoices()") {
                SEND_CHOICES_HEADER_RE
                    .captures(line)
                    .and_then(|c| c.get(1))
                    .and_then(|m| m.as_str().parse::<u32>().ok())
            } else if line.contains("WaitThenHideChoicesFromPacket") {
                WAIT_HIDE_RE
                    .captures(line)
                    .and_then(|c| c.get(1))
                    .and_then(|m| m.as_str().parse::<u32>().ok())
            } else {
                None
            };
            if let Some(id) = picked_id
                && self.active_choice_id == Some(id)
            {
                self.active_choice_id = None;
                self.active_offers.clear();
                return true;
            }
        }

        // 7. In-place card replacement (`CHANGE_ENTITY`) on any active or buffered Timewarped card
        if self.in_alt_tavern
            && line.contains("CHANGE_ENTITY")
            && let Some(caps) = CHANGE_ENTITY_RE.captures(line)
        {
            let eid_str = caps.get(1).or_else(|| caps.get(2)).map(|m| m.as_str());
            if let (Some(Ok(eid)), Some(card_m)) = (eid_str.map(str::parse::<u32>), caps.get(3)) {
                let new_card = card_m.as_str().to_string();
                for o in &mut self.active_offers {
                    if o.entity_id == eid && o.card_id != new_card {
                        o.card_id = new_card.clone();
                        changed = true;
                    }
                }
                if let Some((_, ref mut buf)) = self.buffered_choice {
                    for o in buf.iter_mut() {
                        if o.entity_id == eid {
                            o.card_id = new_card.clone();
                        }
                    }
                }
            }
        }

        // 8. In-shop `ZONE_POSITION` updates for PLAY-zone shop cards (preserves entity_id -> stats binding)
        if self.in_alt_tavern
            && !self.active_offers.is_empty()
            && line.contains("tag=ZONE_POSITION")
            && let Some(caps) = ZONE_POS_RE.captures(line)
            && let (Some(id_m), Some(zone_m), Some(pos_m)) = (caps.get(1), caps.get(2), caps.get(3))
            && zone_m.as_str() == "PLAY"
            && let (Ok(eid), Ok(pos)) = (
                id_m.as_str().parse::<u32>(),
                pos_m.as_str().parse::<u32>(),
            )
            && pos > 0
            && self.active_offers.iter().any(|o| o.entity_id == eid)
        {
            self.entity_zone_pos.insert(eid, pos);
            // Re-sort active offers by their latest PLAY zone_position (1-based) so
            // each badge moves with the exact same entity_id.
            let mut order: Vec<(usize, u32)> = self
                .active_offers
                .iter()
                .enumerate()
                .map(|(i, o)| {
                    let z = self
                        .entity_zone_pos
                        .get(&o.entity_id)
                        .copied()
                        .unwrap_or((i + 1) as u32);
                    (i, z)
                })
                .collect();
            order.sort_by_key(|&(orig_i, z)| (z, orig_i));
            let reordered: Vec<TimewarpedOffer> = order
                .into_iter()
                .enumerate()
                .map(|(new_slot, (orig_i, _))| {
                    let mut o = self.active_offers[orig_i].clone();
                    o.slot_index = new_slot;
                    o
                })
                .collect();
            if reordered != self.active_offers {
                self.active_offers = reordered;
                changed = true;
            }
        }

        changed
    }

    fn flush_accumulating(&mut self) -> bool {
        let Some(mut acc) = self.accumulating.take() else {
            return false;
        };
        if !self.in_alt_tavern || acc.choice_type != "GENERAL" || acc.offers.is_empty() {
            return false;
        }

        // Verify this is actually a Timewarped shop choice (and not e.g. a discover
        // triggered outside alt tavern): check source or Timewarped card IDs.
        let is_shop_source = acc.source_card_id == "BG34_BlackMarket"
            || acc.source_card_id.starts_with("BG34_HERO_000")
            || acc
                .offers
                .iter()
                .any(|o| crate::services::bg_timewarped_stats::is_timewarped_card_id(&o.card_id));
        if !is_shop_source {
            return false;
        }

        // Refresh latest costs and normalize slot_index 0..n
        acc.offers.sort_by_key(|o| o.slot_index);
        for (i, o) in acc.offers.iter_mut().enumerate() {
            o.slot_index = i;
            if o.cost.is_none() {
                o.cost = self.entity_costs.get(&o.entity_id).copied();
            }
        }

        if self.visit_shown {
            // Player is ALREADY looking at the Timewarped shop (e.g., bought a 1-cost card
            // and Hearthstone immediately sent the remaining affordable cards). Update right away
            // so stats track the surviving cards in their new centered positions without flicker!
            self.active_choice_id = Some(acc.choice_id);
            self.active_offers = acc.offers;
            self.buffered_choice = None;
            true
        } else {
            // Initial shop choice arrives before combat finishes visually — buffer until
            // `ChoiceCardMgr.WaitThenShowChoices() - id=K BEGIN`.
            self.buffered_choice = Some((acc.choice_id, acc.offers));
            false
        }
    }
}

/// Feed a raw `Power.log` line into the global Timewarped shop tracker.
pub fn feed_power_line(line: &str) {
    if let Ok(mut tracker) = LIVE_TRACKER.write()
        && tracker.feed_line(line)
    {
        TIMEWARPED_REV.fetch_add(1, Ordering::Relaxed);
    }
}

/// Reset the global Timewarped shop tracker (e.g., when switching to Constructed or ending a game).
pub fn reset() {
    if let Ok(mut tracker) = LIVE_TRACKER.write()
        && tracker.reset()
    {
        TIMEWARPED_REV.fetch_add(1, Ordering::Relaxed);
    }
}

/// Populate sample Timewarped Tavern offers for `--preview` / Hub Preview Mode.
pub fn set_preview_offers(offers: Vec<TimewarpedOffer>) {
    if let Ok(mut tracker) = LIVE_TRACKER.write() {
        tracker.in_alt_tavern = true;
        tracker.visit_id = tracker.visit_id.wrapping_add(1);
        tracker.visit_shown = true;
        tracker.active_choice_id = Some(999);
        tracker.active_offers = offers;
        TIMEWARPED_REV.fetch_add(1, Ordering::Relaxed);
    }
}

/// Read the latest Timewarped shop snapshot for UI rendering.
#[must_use]
pub fn live() -> TimewarpedShopSnapshot {
    LIVE_TRACKER
        .read()
        .map(|t| t.snapshot())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replays_real_power_log_timewarped_two_pick_shop() {
        let mut tracker = TimewarpedShopTracker::default();
        let setup_lines = [
            "D 23:56:50.664 GameState.DebugPrintPower() - TAG_CHANGE Entity=GameEntity tag=BACON_ALT_TAVERN_IN_PROGRESS value=1",
            "D 23:56:50.664 GameState.DebugPrintPower() - TAG_CHANGE Entity=7810 tag=BACON_OVERRIDE_BG_COST value=2",
            "D 23:56:50.664 GameState.DebugPrintPower() - TAG_CHANGE Entity=7811 tag=BACON_OVERRIDE_BG_COST value=2",
            "D 23:56:50.664 GameState.DebugPrintPower() - TAG_CHANGE Entity=7812 tag=BACON_OVERRIDE_BG_COST value=2",
            "D 23:56:50.664 GameState.DebugPrintPower() - TAG_CHANGE Entity=7813 tag=BACON_OVERRIDE_BG_COST value=1",
            "D 23:56:50.664 GameState.DebugPrintPower() - TAG_CHANGE Entity=7814 tag=BACON_OVERRIDE_BG_COST value=1",
            "D 23:56:50.735 GameState.DebugPrintEntityChoices() - id=5 Player=Test TaskList=2554 ChoiceType=GENERAL CountMin=1 CountMax=1",
            "D 23:56:50.735 GameState.DebugPrintEntityChoices() -   Source=[entityName=Timewarped Tavern System id=265 zone=PLAY zonePos=0 cardId=BG34_BlackMarket player=5]",
            "D 23:56:50.735 GameState.DebugPrintEntityChoices() -   Entities[0]=[entityName=Timewarped Wallow id=7810 zone=SETASIDE zonePos=0 cardId=BG37_Giant_892 player=5]",
            "D 23:56:50.735 GameState.DebugPrintEntityChoices() -   Entities[1]=[entityName=Timewarped On the House id=7811 zone=SETASIDE zonePos=0 cardId=BG34_Treasure_903 player=5]",
            "D 23:56:50.735 GameState.DebugPrintEntityChoices() -   Entities[2]=[entityName=Timewarped Deliverer id=7812 zone=SETASIDE zonePos=0 cardId=BG37_Giant_232 player=5]",
            "D 23:56:50.735 GameState.DebugPrintEntityChoices() -   Entities[3]=[entityName=Timewarped Plunderer id=7813 zone=SETASIDE zonePos=0 cardId=BG34_PreMadeChamp_067 player=5]",
            "D 23:56:50.735 GameState.DebugPrintEntityChoices() -   Entities[4]=[entityName=Timewarped Revelation id=7814 zone=SETASIDE zonePos=0 cardId=BG34_Treasure_953 player=5]",
            "D 23:56:50.735 ChoiceCardMgr.WaitThenShowChoices() - id=5 WAIT for taskList 2554",
        ];
        for l in setup_lines {
            tracker.feed_line(l);
        }

        // Still hidden during combat until BEGIN fires!
        assert!(!tracker.snapshot().visible);

        // Combat finishes -> shop reveals on screen
        assert!(tracker.feed_line("D 23:57:15.648 ChoiceCardMgr.WaitThenShowChoices() - id=5 BEGIN"));
        let snap1 = tracker.snapshot();
        assert!(snap1.visible);
        assert_eq!(snap1.offers.len(), 5);
        assert_eq!(snap1.offers[0].entity_id, 7810);
        assert_eq!(snap1.offers[0].cost, Some(2));
        assert_eq!(snap1.offers[3].entity_id, 7813);
        assert_eq!(snap1.offers[3].cost, Some(1));

        // Player buys slot 2 -> hides first choice, then immediately updates to remaining 2 cards
        assert!(tracker.feed_line("D 23:57:38.022 GameState.SendChoices() - id=5 ChoiceType=GENERAL"));
        assert!(!tracker.snapshot().visible);

        let second_choice = [
            "D 23:57:38.378 GameState.DebugPrintEntityChoices() - id=6 Player=Test TaskList=2557 ChoiceType=GENERAL CountMin=1 CountMax=1",
            "D 23:57:38.378 GameState.DebugPrintEntityChoices() -   Source=[entityName=Timewarped Tavern System id=265 zone=PLAY zonePos=0 cardId=BG34_BlackMarket player=5]",
            "D 23:57:38.378 GameState.DebugPrintEntityChoices() -   Entities[0]=[entityName=Timewarped Plunderer id=7813 zone=SETASIDE zonePos=0 cardId=BG34_PreMadeChamp_067 player=5]",
            "D 23:57:38.378 GameState.DebugPrintEntityChoices() -   Entities[1]=[entityName=Timewarped Revelation id=7814 zone=SETASIDE zonePos=0 cardId=BG34_Treasure_953 player=5]",
            "D 23:57:38.378 ChoiceCardMgr.WaitThenShowChoices() - id=6 WAIT for taskList 2557",
        ];
        for l in second_choice {
            tracker.feed_line(l);
        }
        let snap2 = tracker.snapshot();
        assert!(snap2.visible);
        assert_eq!(snap2.offers.len(), 2);
        assert_eq!(snap2.offers[0].entity_id, 7813);
        assert_eq!(snap2.offers[0].card_id, "BG34_PreMadeChamp_067");
        assert_eq!(snap2.offers[1].entity_id, 7814);
        assert_eq!(snap2.offers[1].card_id, "BG34_Treasure_953");

        // Shop closes
        assert!(tracker.feed_line(
            "D 23:57:40.076 GameState.DebugPrintPower() - TAG_CHANGE Entity=GameEntity tag=BACON_ALT_TAVERN_IN_PROGRESS value=0"
        ));
        assert!(!tracker.snapshot().visible);
    }

    #[test]
    fn tracks_in_place_replacement_and_play_zone_reordering() {
        let mut tracker = TimewarpedShopTracker::default();
        for l in [
            "D 00:00:01 GameState.DebugPrintPower() - TAG_CHANGE Entity=GameEntity tag=BACON_ALT_TAVERN_IN_PROGRESS value=1",
            "D 00:00:01 GameState.DebugPrintEntityChoices() - id=2 Player=P TaskList=1 ChoiceType=GENERAL CountMin=1 CountMax=1",
            "D 00:00:01 GameState.DebugPrintEntityChoices() -   Source=[entityName=Timewarped Tavern System id=1 zone=PLAY zonePos=0 cardId=BG34_BlackMarket player=1]",
            "D 00:00:01 GameState.DebugPrintEntityChoices() -   Entities[0]=[entityName=Card A id=100 zone=SETASIDE zonePos=0 cardId=BG37_Giant_895 player=1]",
            "D 00:00:01 GameState.DebugPrintEntityChoices() -   Entities[1]=[entityName=Card B id=101 zone=SETASIDE zonePos=0 cardId=BG34_Giant_041 player=1]",
            "D 00:00:01 ChoiceCardMgr.WaitThenShowChoices() - id=2 WAIT for taskList 1",
            "D 00:00:02 ChoiceCardMgr.WaitThenShowChoices() - id=2 BEGIN",
        ] {
            tracker.feed_line(l);
        }

        // In-place card transformation via CHANGE_ENTITY
        assert!(tracker.feed_line(
            "D 00:00:03 GameState.DebugPrintPower() - CHANGE_ENTITY - Updating Entity=[entityName=Card A id=100 zone=SETASIDE zonePos=0 cardId=BG37_Giant_895 player=1] CardID=BG34_Giant_205"
        ));
        assert_eq!(tracker.snapshot().offers[0].card_id, "BG34_Giant_205");

        // PLAY-zone position swap keeps each entity's stats bound to the same entity_id
        tracker.feed_line(
            "D 00:00:04 GameState.DebugPrintPower() - TAG_CHANGE Entity=[entityName=Card A id=100 zone=PLAY zonePos=1 cardId=BG34_Giant_205 player=1] tag=ZONE_POSITION value=2"
        );
        assert!(tracker.feed_line(
            "D 00:00:04 GameState.DebugPrintPower() - TAG_CHANGE Entity=[entityName=Card B id=101 zone=PLAY zonePos=2 cardId=BG34_Giant_041 player=1] tag=ZONE_POSITION value=1"
        ));
        let snap = tracker.snapshot();
        assert_eq!(snap.offers[0].entity_id, 101);
        assert_eq!(snap.offers[0].card_id, "BG34_Giant_041");
        assert_eq!(snap.offers[1].entity_id, 100);
        assert_eq!(snap.offers[1].card_id, "BG34_Giant_205");
    }
}
