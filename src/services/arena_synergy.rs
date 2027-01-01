//! Arena Draft Strict Synergy Detector — identifies ONLY unambiguous deck
//! interactions (max 1–3 cards shown on hover) without ever modifying the real
//! Deck Winrate percentage.
//!
//! Includes:
//! - Hard deck-building conflicts (Highlander duplicates, No-Minion, Pure Class)
//! - Unambiguous stacking mechanics (Excavate, Starship, Imbue)
//! - Explicit conditional requirements (`"if you're holding a dragon"`,
//!   `"if you played an elemental"`, `"magnetic"` + Mechs, `"if an undead died"`,
//!   `"if you control a secret"`, `"give your weapon"`, `"if you've forged"`,
//!   `"while you're overloaded"`).

use std::collections::{HashMap, HashSet};

use crate::data::cards::{CardMeta, card_meta_for_id, local_name};

/// Maximum number of synergy / anti-synergy cards displayed on hover.
pub const MAX_SYNERGY_CARDS: usize = 3;

/// One unambiguous synergy or hard anti-synergy with a card already in the deck.
#[derive(Debug, Clone, PartialEq)]
pub struct SynergyLink {
    pub card_id: String,
    pub card_name: String,
    /// Short human-readable tag (e.g. `"Excavate"`, `"Dragon"`, `"Breaks Highlander"`).
    pub reason: &'static str,
    /// `true` for severe anti-synergy (e.g. breaking Highlander), `false` for positive synergy.
    pub negative: bool,
    priority: u8,
}

impl SynergyLink {
    #[must_use]
    pub const fn is_negative(&self) -> bool {
        self.negative
    }
}

/// Strict synergy inspection result for one offered Arena choice.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SynergyReport {
    /// Up to 3 unambiguous positive / negative linked cards in the drafted deck.
    pub links: Vec<SynergyLink>,
}

impl SynergyReport {
    #[must_use]
    pub fn has_negative(&self) -> bool {
        self.links.iter().any(SynergyLink::is_negative)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Theme {
    Excavate,
    Starship,
    Imbue,
    Dragon,
    Mech,
    Elemental,
    Undead,
    Secret,
    Weapon,
    Forge,
    Overload,
}

impl Theme {
    const fn label(self) -> &'static str {
        match self {
            Self::Excavate => "Excavate",
            Self::Starship => "Starship",
            Self::Imbue => "Imbue",
            Self::Dragon => "Dragon",
            Self::Mech => "Mech",
            Self::Elemental => "Elemental",
            Self::Undead => "Undead",
            Self::Secret => "Secret",
            Self::Weapon => "Weapon",
            Self::Forge => "Forge",
            Self::Overload => "Overload",
        }
    }

    const fn priority(self) -> u8 {
        match self {
            Self::Excavate | Self::Starship | Self::Imbue => 3,
            Self::Dragon | Self::Mech | Self::Elemental | Self::Undead => 2,
            Self::Secret | Self::Weapon | Self::Forge | Self::Overload => 2,
        }
    }

    const fn is_stacking(self) -> bool {
        matches!(self, Self::Excavate | Self::Starship | Self::Imbue)
    }
}

#[derive(Debug, Default)]
struct CardProfile {
    enablers: HashSet<Theme>,
    payoffs: HashSet<Theme>,
    highlander: bool,
    no_minions: bool,
    no_neutrals: bool,
    is_minion: bool,
    is_neutral: bool,
}

fn clean_text(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut in_tag = false;
    for ch in raw.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            '\n' | '\r' => out.push(' '),
            c if !in_tag => out.push(c.to_ascii_lowercase()),
            _ => {}
        }
    }
    out
}

fn has_mech(meta: &CardMeta, needle: &str) -> bool {
    meta.mechanics
        .iter()
        .any(|m| m.eq_ignore_ascii_case(needle))
}

fn has_ref(meta: &CardMeta, needle: &str) -> bool {
    meta.referenced_tags
        .iter()
        .any(|m| m.eq_ignore_ascii_case(needle))
}

fn has_race(meta: &CardMeta, race: &str) -> bool {
    meta.races
        .iter()
        .any(|r| r.eq_ignore_ascii_case(race) || r.eq_ignore_ascii_case("ALL"))
}

fn build_profile(meta: &CardMeta) -> CardProfile {
    let mut p = CardProfile {
        is_minion: meta.card_type.eq_ignore_ascii_case("MINION"),
        is_neutral: meta
            .card_class
            .as_deref()
            .is_some_and(|c| c.eq_ignore_ascii_case("NEUTRAL")),
        ..Default::default()
    };
    let txt = clean_text(&meta.text);

    // --- Hard deck-wide restrictions (unambiguous anti-synergies) ---
    if txt.contains("no duplicates") {
        p.highlander = true;
    }
    if txt.contains("no minions in your deck") || txt.contains("your deck has no minions") {
        p.no_minions = true;
    }
    if txt.contains("no neutral cards") {
        p.no_neutrals = true;
    }

    // --- Unambiguous stacking mechanics ---
    if has_mech(meta, "EXCAVATE") || txt.contains("excavated") || txt.contains("excavate a") {
        p.enablers.insert(Theme::Excavate);
        p.payoffs.insert(Theme::Excavate);
    }
    if has_mech(meta, "STARSHIP_PIECE") || has_ref(meta, "STARSHIP") || txt.contains("starship") {
        p.enablers.insert(Theme::Starship);
        p.payoffs.insert(Theme::Starship);
    }
    if has_mech(meta, "IMBUE") || txt.contains("imbue your hero power") {
        p.enablers.insert(Theme::Imbue);
        p.payoffs.insert(Theme::Imbue);
    }

    // --- Strict conditional tribal requirements (never match generators like "Assemble a Taunt") ---
    if has_race(meta, "DRAGON") {
        p.enablers.insert(Theme::Dragon);
    }
    if txt.contains("holding a dragon") || txt.contains("if you're holding a dragon") {
        p.payoffs.insert(Theme::Dragon);
    }

    if has_race(meta, "MECH") {
        p.enablers.insert(Theme::Mech);
    }
    if has_mech(meta, "MODULAR") || txt.contains("if you control a mech") || txt.contains("your mechs") {
        p.payoffs.insert(Theme::Mech);
    }

    if has_race(meta, "ELEMENTAL") {
        p.enablers.insert(Theme::Elemental);
    }
    if txt.contains("played an elemental last turn") || txt.contains("played an elemental") {
        p.payoffs.insert(Theme::Elemental);
    }

    if has_race(meta, "UNDEAD") {
        p.enablers.insert(Theme::Undead);
    }
    if txt.contains("undead died after your last turn") || txt.contains("if a friendly undead died") {
        p.payoffs.insert(Theme::Undead);
    }

    // --- Strict Secret / Weapon / Forge / Overload conditions ---
    if has_mech(meta, "SECRET") {
        p.enablers.insert(Theme::Secret);
    }
    if txt.contains("if you control a secret") || txt.contains("draw a secret") {
        p.payoffs.insert(Theme::Secret);
    }

    if meta.card_type.eq_ignore_ascii_case("WEAPON") {
        p.enablers.insert(Theme::Weapon);
    }
    if txt.contains("give your weapon")
        || txt.contains("if you have a weapon")
        || txt.contains("draw a weapon")
    {
        p.payoffs.insert(Theme::Weapon);
    }

    if has_mech(meta, "FORGE") {
        p.enablers.insert(Theme::Forge);
    }
    if txt.contains("if you've forged") || txt.contains("after you forge") {
        p.payoffs.insert(Theme::Forge);
    }

    if has_mech(meta, "OVERLOAD") {
        p.enablers.insert(Theme::Overload);
    }
    if txt.contains("while you're overloaded") || txt.contains("if you're overloaded") {
        p.payoffs.insert(Theme::Overload);
    }

    p
}

/// Evaluate strict, unambiguous deck synergies for an offered Arena card (plus
/// any Legendary Bucket package cards) against the already-drafted deck.
#[must_use]
pub fn evaluate_against_deck(
    offered_card_id: &str,
    package_card_ids: &[String],
    drafted_deck: &[String],
) -> SynergyReport {
    if drafted_deck.is_empty() {
        return SynergyReport::default();
    }
    let Some(offered_meta) = card_meta_for_id(offered_card_id) else {
        return SynergyReport::default();
    };
    let pkg_metas: Vec<CardMeta> = package_card_ids
        .iter()
        .filter_map(|id| card_meta_for_id(id))
        .collect();
    let deck_metas: Vec<CardMeta> = drafted_deck
        .iter()
        .filter_map(|id| card_meta_for_id(id))
        .collect();
    evaluate_metas(&offered_meta, &pkg_metas, &deck_metas)
}

/// Pure metadata evaluator (unit-testable without global disk state).
#[must_use]
pub fn evaluate_metas(
    offered: &CardMeta,
    package: &[CardMeta],
    deck: &[CardMeta],
) -> SynergyReport {
    if deck.is_empty() {
        return SynergyReport::default();
    }

    let mut off_prof = build_profile(offered);
    for p in package {
        let pp = build_profile(p);
        off_prof.enablers.extend(pp.enablers);
        off_prof.payoffs.extend(pp.payoffs);
        off_prof.highlander |= pp.highlander;
        off_prof.no_minions |= pp.no_minions;
        off_prof.no_neutrals |= pp.no_neutrals;
    }

    let deck_profiles: Vec<(&CardMeta, CardProfile)> =
        deck.iter().map(|c| (c, build_profile(c))).collect();

    let mut by_name: HashMap<String, SynergyLink> = HashMap::new();

    let mut deck_counts: HashMap<&str, usize> = HashMap::new();
    for c in deck {
        *deck_counts.entry(c.card_id.as_str()).or_insert(0) += 1;
    }

    // --- 1. Hard Deck-Building Conflicts ---
    let offered_in_deck = deck_counts.contains_key(offered.card_id.as_str());
    for (dc, dp) in &deck_profiles {
        let dname = local_name(&dc.card_id, &dc.name);

        if dp.highlander && offered_in_deck {
            record_link(&mut by_name, &dc.card_id, dname, "Breaks Highlander", true, 10);
            continue;
        }
        if off_prof.highlander && deck_counts.get(dc.card_id.as_str()).copied().unwrap_or(0) >= 2 {
            record_link(&mut by_name, &dc.card_id, dname, "Duplicate in deck", true, 10);
            continue;
        }
        if (dp.no_minions && off_prof.is_minion) || (off_prof.no_minions && dp.is_minion) {
            record_link(&mut by_name, &dc.card_id, dname, "Breaks No-Minion", true, 9);
            continue;
        }
        if (dp.no_neutrals && off_prof.is_neutral) || (off_prof.no_neutrals && dp.is_neutral) {
            record_link(&mut by_name, &dc.card_id, dname, "Breaks Pure Class", true, 8);
            continue;
        }
    }

    // --- 2. Unambiguous Positive Synergies ---
    for (dc, dp) in &deck_profiles {
        let same_card = dc.card_id == offered.card_id;
        let mut best: Option<Theme> = None;

        for &theme in &off_prof.payoffs {
            if dp.enablers.contains(&theme) && (!same_card || theme.is_stacking()) {
                if best.is_none_or(|b| theme.priority() > b.priority()) {
                    best = Some(theme);
                }
            }
        }
        for &theme in &dp.payoffs {
            if off_prof.enablers.contains(&theme) && (!same_card || theme.is_stacking()) {
                if best.is_none_or(|b| theme.priority() > b.priority()) {
                    best = Some(theme);
                }
            }
        }

        if let Some(theme) = best {
            record_link(
                &mut by_name,
                &dc.card_id,
                local_name(&dc.card_id, &dc.name),
                theme.label(),
                false,
                theme.priority(),
            );
        }
    }

    let mut links: Vec<SynergyLink> = by_name.into_values().collect();
    links.sort_by(|a, b| {
        b.negative
            .cmp(&a.negative)
            .then_with(|| b.priority.cmp(&a.priority))
            .then_with(|| a.card_name.cmp(&b.card_name))
    });
    links.truncate(MAX_SYNERGY_CARDS);

    SynergyReport { links }
}

fn record_link(
    map: &mut HashMap<String, SynergyLink>,
    card_id: &str,
    card_name: String,
    reason: &'static str,
    negative: bool,
    priority: u8,
) {
    let replace = map.get(&card_name).is_none_or(|prev| {
        (negative && !prev.negative) || (negative == prev.negative && priority > prev.priority)
    });
    if replace {
        map.insert(
            card_name.clone(),
            SynergyLink {
                card_id: card_id.to_string(),
                card_name,
                reason,
                negative,
                priority,
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card(id: &str, name: &str, ctype: &str, cost: i32, races: &[&str], mechs: &[&str], text: &str) -> CardMeta {
        CardMeta {
            card_id: id.into(),
            name: name.into(),
            card_class: Some("WARRIOR".into()),
            card_type: ctype.into(),
            cost: Some(cost),
            races: races.iter().map(|s| (*s).into()).collect(),
            mechanics: mechs.iter().map(|s| (*s).into()).collect(),
            referenced_tags: Vec::new(),
            spell_school: None,
            text: text.into(),
        }
    }

    #[test]
    fn chisel_does_not_falsely_synergize_with_taunt_minions() {
        let chisel = card("CATA_999", "Chisel", "SPELL", 2, &[], &[], "<b>Assemble</b> a <b>Taunt</b> minion. Give it +2/+3.");
        let deck = vec![
            card("T1", "Blast Tortoise", "MINION", 5, &["BEAST"], &["TAUNT"], "<b>Taunt</b>"),
            card("T2", "Gargantuan Slitherer", "MINION", 6, &["BEAST"], &["TAUNT"], "<b>Taunt</b>"),
        ];
        let rep = evaluate_metas(&chisel, &[], &deck);
        assert!(rep.links.is_empty(), "Chisel must NOT claim Taunt synergy: {:?}", rep.links);
    }

    #[test]
    fn detects_excavate_and_highlander_conflict_strictly() {
        let brawler = card(
            "WW_349",
            "Badlands Brawler",
            "MINION",
            7,
            &[],
            &["BATTLECRY"],
            "<b>Battlecry:</b> Start a Brawl! If you've <b>Excavated</b> twice, this always wins.",
        );
        let deck = vec![
            card("WW_001", "Kobold Miner", "MINION", 2, &[], &["BATTLECRY", "EXCAVATE"], "<b>Battlecry:</b> <b>Excavate</b> a treasure."),
            card("WW_002", "Blast Charge", "SPELL", 2, &[], &["EXCAVATE"], "Deal 3 damage. <b>Excavate</b> a treasure."),
        ];
        let rep = evaluate_metas(&brawler, &[], &deck);
        assert_eq!(rep.links.len(), 2);
        assert!(rep.links.iter().all(|l| !l.is_negative() && l.reason == "Excavate"));

        let axe = card("CORE_CS2_106", "Fiery War Axe", "WEAPON", 3, &[], &[], "");
        let hl_deck = vec![
            card("WW_0700", "Reno, Lone Ranger", "HERO", 8, &[], &["BATTLECRY"], "<b>Battlecry:</b> If your deck started with no duplicates, empty the enemy board."),
            card("CORE_CS2_106", "Fiery War Axe", "WEAPON", 3, &[], &[], ""),
        ];
        let hl_rep = evaluate_metas(&axe, &[], &hl_deck);
        assert!(hl_rep.has_negative());
        assert_eq!(hl_rep.links[0].card_name, "Reno, Lone Ranger");
    }

    #[test]
    fn caps_hover_links_to_three_cards() {
        let dragon_payoff = card("DRG_01", "Dragon Speaker", "MINION", 5, &["DRAGON"], &[], "If you're holding a Dragon, deal 4 damage.");
        let deck = vec![
            card("D1", "Azure Drake", "MINION", 5, &["DRAGON"], &[], ""),
            card("D2", "Twilight Drake", "MINION", 4, &["DRAGON"], &[], ""),
            card("D3", "Onyxian Drake", "MINION", 4, &["DRAGON"], &[], ""),
            card("D4", "Ysera", "MINION", 9, &["DRAGON"], &[], ""),
        ];
        let rep = evaluate_metas(&dragon_payoff, &[], &deck);
        assert_eq!(rep.links.len(), MAX_SYNERGY_CARDS);
    }
}
