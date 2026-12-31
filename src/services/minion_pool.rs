//! The Battlegrounds tavern pool for the minion list panel, and what the
//! current game tells us about it: which tribes are in the lobby (from
//! the minions we see), what Bob is offering right now, and our tier.
//!
//! Lobby tribes aren't in Power.log, so they're worked out from the
//! single-tribe pool minions that show up in the game. Five tribes are
//! in a lobby; after the first shop or two they're usually all known.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use crate::core::game_state::{BgPhase, GameState};
use crate::core::game_tag::GameTag;
use crate::data::cards::{CardDatabase, CardInfo};

/// Tribes in a lobby.
pub const LOBBY_TRIBES: usize = 5;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Tribe {
    Aberration,
    Beast,
    Demon,
    Dragon,
    Elemental,
    Mech,
    Murloc,
    Naga,
    Pirate,
    Quilboar,
    Undead,
    /// Amalgam-style "all tribes".
    All,
}

impl Tribe {
    pub const REAL: [Tribe; 11] = [
        Tribe::Aberration,
        Tribe::Beast,
        Tribe::Demon,
        Tribe::Dragon,
        Tribe::Elemental,
        Tribe::Mech,
        Tribe::Murloc,
        Tribe::Naga,
        Tribe::Pirate,
        Tribe::Quilboar,
        Tribe::Undead,
    ];

    pub fn from_race(r: &str) -> Option<Tribe> {
        Some(match r {
            "ABERRATION" => Tribe::Aberration,
            "BEAST" => Tribe::Beast,
            "DEMON" => Tribe::Demon,
            "DRAGON" => Tribe::Dragon,
            "ELEMENTAL" => Tribe::Elemental,
            "MECHANICAL" | "MECH" => Tribe::Mech,
            "MURLOC" => Tribe::Murloc,
            "NAGA" => Tribe::Naga,
            "PIRATE" => Tribe::Pirate,
            "QUILBOAR" => Tribe::Quilboar,
            "UNDEAD" => Tribe::Undead,
            "ALL" => Tribe::All,
            _ => return None,
        })
    }

    /// HSReplay's numeric race id (composition guides' `primary_tribe`).
    pub fn from_race_id(id: i32) -> Option<Tribe> {
        Some(match id {
            11 => Tribe::Undead,
            14 => Tribe::Murloc,
            15 => Tribe::Demon,
            17 => Tribe::Mech,
            18 => Tribe::Elemental,
            20 => Tribe::Beast,
            23 => Tribe::Pirate,
            24 => Tribe::Dragon,
            26 => Tribe::All,
            43 => Tribe::Quilboar,
            92 => Tribe::Naga,
            126 => Tribe::Aberration,
            _ => return None,
        })
    }

    pub fn name(self) -> &'static str {
        crate::i18n::tr(match self {
            Tribe::Aberration => "Aberration",
            Tribe::Beast => "Beast",
            Tribe::Demon => "Demon",
            Tribe::Dragon => "Dragon",
            Tribe::Elemental => "Elemental",
            Tribe::Mech => "Mech",
            Tribe::Murloc => "Murloc",
            Tribe::Naga => "Naga",
            Tribe::Pirate => "Pirate",
            Tribe::Quilboar => "Quilboar",
            Tribe::Undead => "Undead",
            Tribe::All => "All tribes",
        })
    }

    /// Button label.
    pub fn short(self) -> &'static str {
        crate::i18n::tr(match self {
            Tribe::Aberration => "Abe",
            Tribe::Beast => "Bst",
            Tribe::Demon => "Dem",
            Tribe::Dragon => "Drg",
            Tribe::Elemental => "Ele",
            Tribe::Mech => "Mch",
            Tribe::Murloc => "Mur",
            Tribe::Naga => "Nag",
            Tribe::Pirate => "Pir",
            Tribe::Quilboar => "Qb",
            Tribe::Undead => "Und",
            Tribe::All => "All",
        })
    }

    /// CSS-friendly id.
    pub fn css(self) -> &'static str {
        match self {
            Tribe::Aberration => "aberration",
            Tribe::Beast => "beast",
            Tribe::Demon => "demon",
            Tribe::Dragon => "dragon",
            Tribe::Elemental => "elemental",
            Tribe::Mech => "mech",
            Tribe::Murloc => "murloc",
            Tribe::Naga => "naga",
            Tribe::Pirate => "pirate",
            Tribe::Quilboar => "quilboar",
            Tribe::Undead => "undead",
            Tribe::All => "all",
        }
    }
}

/// Keyword filters (HDT/Firestone style).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Keyword {
    Battlecry,
    Deathrattle,
    EndOfTurn,
    Rally,
    StartOfCombat,
    Avenge,
    DivineShield,
    Taunt,
    Reborn,
    Magnetic,
    BloodGem,
    SpellSynergy,
}

impl Keyword {
    pub const ALL: [Keyword; 12] = [
        Keyword::Battlecry,
        Keyword::Deathrattle,
        Keyword::EndOfTurn,
        Keyword::Rally,
        Keyword::StartOfCombat,
        Keyword::Avenge,
        Keyword::DivineShield,
        Keyword::Taunt,
        Keyword::Reborn,
        Keyword::Magnetic,
        Keyword::BloodGem,
        Keyword::SpellSynergy,
    ];

    pub fn name(self) -> &'static str {
        crate::i18n::tr(match self {
            Keyword::Battlecry => "Battlecry",
            Keyword::Deathrattle => "Deathrattle",
            Keyword::EndOfTurn => "End of Turn",
            Keyword::Rally => "Rally",
            Keyword::StartOfCombat => "Start of Combat",
            Keyword::Avenge => "Avenge",
            Keyword::DivineShield => "Divine Shield",
            Keyword::Taunt => "Taunt",
            Keyword::Reborn => "Reborn",
            Keyword::Magnetic => "Magnetic",
            Keyword::BloodGem => "Blood Gems",
            Keyword::SpellSynergy => "Spell synergy",
        })
    }

    pub fn short(self) -> &'static str {
        match self {
            Keyword::Battlecry => "B",
            Keyword::Deathrattle => "D",
            Keyword::EndOfTurn => "E",
            Keyword::Rally => "Ra",
            Keyword::StartOfCombat => "SoC",
            Keyword::Avenge => "Av",
            Keyword::DivineShield => "DS",
            Keyword::Taunt => "T",
            Keyword::Reborn => "Re",
            Keyword::Magnetic => "M",
            Keyword::BloodGem => "BG",
            Keyword::SpellSynergy => "SpS",
        }
    }

    /// Optional extra keywords hidden by default to keep the BG bar compact;
    /// toggled on from the PenguinStone Hub settings.
    pub fn is_extra(self) -> bool {
        matches!(
            self,
            Keyword::StartOfCombat
                | Keyword::Avenge
                | Keyword::Taunt
                | Keyword::Reborn
                | Keyword::BloodGem
        )
    }

    fn matches(self, c: &CardInfo, text: &str) -> bool {
        let has = |m: &str| c.mechanics.iter().any(|x| x == m);
        let refs = |m: &str| c.referenced_tags.iter().any(|x| x == m);
        let lower = text.to_lowercase();
        match self {
            Keyword::Battlecry => has("BATTLECRY"),
            Keyword::Deathrattle => has("DEATHRATTLE"),
            Keyword::EndOfTurn => has("END_OF_TURN_TRIGGER") || has("END_OF_TURN") || lower.contains("end of turn"),
            Keyword::Rally => has("BACON_RALLY") || lower.contains("rally"),
            Keyword::StartOfCombat => has("START_OF_COMBAT") || lower.contains("start of combat"),
            Keyword::Avenge => has("AVENGE"),
            Keyword::DivineShield => has("DIVINE_SHIELD") || refs("DIVINE_SHIELD") || lower.contains("divine shield"),
            Keyword::Taunt => has("TAUNT") || refs("TAUNT") || lower.contains("taunt"),
            Keyword::Reborn => has("REBORN") || refs("REBORN") || lower.contains("reborn"),
            Keyword::Magnetic => has("MAGNETIC") || has("MODULAR") || refs("MAGNETIC"),
            Keyword::BloodGem => refs("BACON_BLOOD_GEM_TOOLTIP") || lower.contains("blood gem"),
            Keyword::SpellSynergy => lower.contains("spell"),
        }
    }
}

/// A minion or tavern spell in the pool.
#[derive(Debug, Clone)]
pub struct PoolCard {
    pub card_id: String,
    pub dbf_id: i32,
    pub name: String,
    pub tier: i32,
    /// Real tribes; empty for neutral minions and spells. `All` for amalgams.
    pub tribes: Vec<Tribe>,
    pub keywords: Vec<Keyword>,
    pub attack: i32,
    pub health: i32,
    /// Plain card text.
    pub text: String,
    pub is_spell: bool,
    /// The golden version's card id.
    pub golden_id: Option<String>,
}

impl PoolCard {
    pub fn is_neutral(&self) -> bool {
        !self.is_spell && self.tribes.is_empty()
    }

    /// In a lobby with these tribes (`None` = not known yet: everything).
    pub fn in_lobby(&self, tribes: Option<&[Tribe]>) -> bool {
        let Some(t) = tribes else { return true };
        self.is_spell
            || self.tribes.is_empty()
            || self.tribes.iter().any(|x| *x == Tribe::All || t.contains(x))
    }
}

/// Card text without markup.
pub fn plain_text(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut in_tag = false;
    for ch in raw.replace("[x]", "").chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if in_tag => {}
            '\n' => out.push(' '),
            '$' | '#' | '@' => {}
            _ => out.push(ch),
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn golden_id(db: &CardDatabase, c: &CardInfo) -> Option<String> {
    c.bg_premium_dbf_id
        .and_then(|d| db.dbf_id_to_card_id(d))
        .map(str::to_owned)
}

pub struct Pool {
    pub cards: Vec<PoolCard>,
    /// Any card id (normal or golden) -> index in `cards`.
    by_card_id: HashMap<String, usize>,
    /// DBF id (normal or golden) -> index.
    by_dbf: HashMap<i32, usize>,
    /// Battlegrounds minions outside the pool (tokens, retired cards) that
    /// comp guides may still name.
    others: HashMap<i32, PoolCard>,
    others_by_card_id: HashMap<String, i32>,
    /// Battlegrounds hero card id -> name.
    heroes: HashMap<String, String>,
}

impl Pool {
    pub fn build(db: &CardDatabase) -> Pool {
        let mut cards = Vec::new();
        for c in db.iter() {
            if !(c.is_bg_pool_minion || c.is_bg_pool_spell) || c.bg_duos_exclusive {
                continue;
            }
            let Some(tier) = c.tech_level.filter(|t| (1..=7).contains(t)) else { continue };
            let text = plain_text(c.text.as_deref().unwrap_or(""));
            let is_spell = !c.is_bg_pool_minion;
            let mut tribes: Vec<Tribe> = c.races.iter().filter_map(|r| Tribe::from_race(r)).collect();
            tribes.sort();
            tribes.dedup();
            let keywords = if is_spell {
                Vec::new()
            } else {
                Keyword::ALL.iter().copied().filter(|k| k.matches(c, &text)).collect()
            };
            cards.push(PoolCard {
                card_id: c.card_id.clone(),
                dbf_id: c.dbf_id,
                name: c.name.clone(),
                tier,
                tribes,
                keywords,
                attack: c.attack.unwrap_or(0),
                health: c.health.unwrap_or(0),
                text: plain_text(c.display_text()),
                is_spell,
                golden_id: golden_id(db, c),
            });
        }
        cards.sort_by(|a, b| a.tier.cmp(&b.tier).then_with(|| a.name.cmp(&b.name)));
        let mut by_card_id = HashMap::new();
        let mut by_dbf = HashMap::new();
        for (i, c) in cards.iter().enumerate() {
            by_card_id.insert(c.card_id.clone(), i);
            by_dbf.insert(c.dbf_id, i);
        }
        // Golden versions point at their normal card.
        for c in db.iter() {
            if let Some(&i) = c.bg_normal_dbf_id.and_then(|n| by_dbf.get(&n)) {
                by_card_id.entry(c.card_id.clone()).or_insert(i);
                by_dbf.entry(c.dbf_id).or_insert(i);
            }
        }
        let mut others = HashMap::new();
        for c in db.iter() {
            if by_dbf.contains_key(&c.dbf_id) || c.card_type != "MINION" || c.set != "BATTLEGROUNDS" {
                continue;
            }
            let Some(tier) = c.tech_level.filter(|t| (1..=7).contains(t)) else { continue };
            let mut tribes: Vec<Tribe> = c.races.iter().filter_map(|r| Tribe::from_race(r)).collect();
            tribes.sort();
            tribes.dedup();
            others.insert(
                c.dbf_id,
                PoolCard {
                    card_id: c.card_id.clone(),
                    dbf_id: c.dbf_id,
                    name: c.name.clone(),
                    tier,
                    tribes,
                    keywords: Vec::new(),
                    attack: c.attack.unwrap_or(0),
                    health: c.health.unwrap_or(0),
                    text: plain_text(c.display_text()),
                    is_spell: false,
                    golden_id: golden_id(db, c),
                },
            );
        }
        let mut others_by_card_id: HashMap<String, i32> =
            others.values().map(|c| (c.card_id.clone(), c.dbf_id)).collect();
        for c in db.iter() {
            if let Some(n) = c.bg_normal_dbf_id.filter(|n| others.contains_key(n)) {
                others_by_card_id.entry(c.card_id.clone()).or_insert(n);
            }
        }
        let heroes = db.bg_heroes().map(|c| (c.card_id.clone(), c.name.clone())).collect();
        Pool { cards, by_card_id, by_dbf, others, others_by_card_id, heroes }
    }

    pub fn hero_name(&self, id: &str) -> Option<&str> {
        self.heroes.get(id).map(String::as_str)
    }

    pub fn by_card_id(&self, id: &str) -> Option<&PoolCard> {
        self.by_card_id.get(id).map(|&i| &self.cards[i])
    }

    pub fn by_dbf(&self, dbf: i32) -> Option<&PoolCard> {
        self.by_dbf.get(&dbf).map(|&i| &self.cards[i])
    }

    /// A Battlegrounds minion outside the pool, by card id.
    fn other_by_card_id(&self, id: &str) -> Option<&PoolCard> {
        self.others_by_card_id.get(id).and_then(|d| self.others.get(d))
    }

    /// Like `by_dbf`, also finding Battlegrounds minions outside the pool.
    pub fn any_by_dbf(&self, dbf: i32) -> Option<&PoolCard> {
        self.by_dbf(dbf).or_else(|| self.others.get(&dbf))
    }

    pub fn max_tier(&self) -> i32 {
        self.cards.iter().map(|c| c.tier).max().unwrap_or(6)
    }
}

static POOL: OnceLock<Pool> = OnceLock::new();

/// Builds the pool once the card database is loaded.
pub fn init(db: &CardDatabase) {
    if POOL.get().is_none() && !db.is_empty() {
        let pool = Pool::build(db);
        tracing::info!(
            "Minion pool: {} minions, {} spells",
            pool.cards.iter().filter(|c| !c.is_spell).count(),
            pool.cards.iter().filter(|c| c.is_spell).count()
        );
        let _ = POOL.set(pool);
        // Session rows drawn before the names were known.
        crate::services::session::SESSION_REV.fetch_add(1, Ordering::Relaxed);
        LIVE_REV.fetch_add(1, Ordering::Relaxed);
    }
}

pub fn pool() -> Option<&'static Pool> {
    POOL.get()
}

/// What the current game shows.
#[derive(Debug, Clone, Default)]
pub struct Live {
    pub in_game: bool,
    /// Tribes proven to be in the lobby, best evidence first.
    pub tribes: Vec<Tribe>,
    /// Card DBF ids (normal versions) Bob is offering right now.
    pub shop: HashSet<i32>,
    /// Our tavern tier.
    pub tier: i32,
    /// Highest tier in this game (7 when tier 7 is on).
    pub max_tier: i32,
    /// `tribes` came from the game's memory.
    pub tribes_exact: bool,
    /// (player id, leaderboard place 1-8) for everyone in the game.
    pub places: Vec<(i32, i32)>,
}

impl Live {
    /// Lobby tribes once all of them are known.
    pub fn known_tribes(&self) -> Option<&[Tribe]> {
        (self.tribes.len() >= LOBBY_TRIBES || self.tribes_exact).then_some(&self.tribes[..])
    }
}

#[derive(Default)]
struct Tracking {
    live: Live,
    /// Tribe -> distinct single-tribe pool minions seen.
    evidence: BTreeMap<Tribe, HashSet<i32>>,
    last_scan: Option<Instant>,
    last_len: usize,
    /// A look was skipped; do one once the log goes quiet.
    dirty: bool,
    /// The lobby's tribes as read from the game's memory (exact).
    memory_tribes: Option<Vec<Tribe>>,
}

static TRACK: Mutex<Option<Tracking>> = Mutex::new(None);
/// Bumped whenever `live()` changes.
pub static LIVE_REV: AtomicU64 = AtomicU64::new(1);

pub fn live() -> Live {
    TRACK.lock().ok().and_then(|t| t.as_ref().map(|t| t.live.clone())).unwrap_or_default()
}

/// Sets what the game shows (for demos and tests).
#[doc(hidden)]
pub fn demo_set_live(live: Live) {
    if let Ok(mut t) = TRACK.lock() {
        t.get_or_insert_with(Tracking::default).live = live;
    }
    LIVE_REV.fetch_add(1, Ordering::Relaxed);
}

/// The lobby's tribes read from the game's memory; these win over the
/// tribes worked out from the minions seen.
pub fn set_memory_tribes(mut tribes: Vec<Tribe>) {
    tribes.sort();
    tribes.dedup();
    let Ok(mut g) = TRACK.lock() else { return };
    let t = g.get_or_insert_with(Tracking::default);
    if t.memory_tribes.as_ref() == Some(&tribes) {
        return;
    }
    tracing::info!("Lobby tribes from memory: {:?}", tribes);
    t.memory_tribes = Some(tribes.clone());
    t.live.tribes = tribes;
    t.live.tribes_exact = true;
    LIVE_REV.fetch_add(1, Ordering::Relaxed);
}

/// A new game: forget the old lobby.
pub fn new_game() {
    if let Ok(mut t) = TRACK.lock() {
        *t = Some(Tracking::default());
    }
    LIVE_REV.fetch_add(1, Ordering::Relaxed);
}

pub fn game_ended() {
    if let Ok(mut t) = TRACK.lock() {
        if let Some(t) = t.as_mut() {
            t.live.in_game = false;
            t.live.shop.clear();
        }
    }
    LIVE_REV.fetch_add(1, Ordering::Relaxed);
}

/// Populate realistic mock lobby state for `--preview` / Hub Preview Mode.
pub fn set_preview_state(tier: i32, tribes: Vec<Tribe>) {
    if let Ok(mut guard) = TRACK.lock() {
        let t = guard.get_or_insert_with(Tracking::default);
        t.live.in_game = true;
        t.live.tier = tier;
        t.live.max_tier = 6;
        t.live.tribes = tribes;
        t.live.tribes_exact = true;
        t.live.shop.clear();
    }
    LIVE_REV.fetch_add(1, Ordering::Relaxed);
}

fn tag_by_name(e: &crate::core::entity::Entity, name: &str) -> Option<i32> {
    e.get_tag(GameTag::Unknown(name.into()))
}

/// A look at the game was skipped and should still happen.
pub fn needs_rescan() -> bool {
    TRACK.lock().ok().is_some_and(|t| t.as_ref().is_some_and(|t| t.dirty))
}

/// Looks at the game now (when the log has gone quiet after a skip).
pub fn observe_state_now(state: &GameState) {
    if let Ok(mut t) = TRACK.lock() {
        if let Some(t) = t.as_mut() {
            t.last_scan = None;
        }
    }
    observe_state(state);
}

/// Looks at the game (at most every 400 ms).
pub fn observe_state(state: &GameState) {
    let Some(pool) = POOL.get() else { return };
    if !state.is_battlegrounds() {
        return;
    }
    let Ok(mut guard) = TRACK.lock() else { return };
    let t = guard.get_or_insert_with(Tracking::default);
    let now = Instant::now();
    let len = state.entities().len();
    // The very first look of a game always happens; after that, at most
    // every 400 ms (a full scan per log line would be far too slow).
    if t.last_scan.is_some_and(|l| now.duration_since(l) < Duration::from_millis(400)) && t.last_len != 0 {
        t.dirty = true;
        return;
    }
    t.dirty = false;
    t.last_scan = Some(now);
    t.last_len = len;

    let phase = state.phase();
    let me = state.local_player();
    let my_pid = me
        .and_then(|p| state.entities().get(p.entity_id))
        .and_then(|e| e.get_tag(GameTag::PlayerId));
    // Bob's side of the table: whoever controls Bob (his hero card).
    let bob_pid = state
        .entities()
        .iter()
        .find(|e| e.card_id().is_some_and(|c| c.starts_with("TB_BaconShopBob")))
        .and_then(|e| e.controller());
    let mut shop = HashSet::new();
    for e in state.entities().iter() {
        let Some(id) = e.card_id() else { continue };
        let theirs = match (bob_pid, my_pid) {
            (Some(b), _) => e.controller() == Some(b),
            (None, Some(m)) => e.controller().is_some_and(|c| c != m),
            (None, None) => false,
        };
        // In combat the opponent's board sits on Bob's side too.
        let in_shop = phase != BgPhase::Combat && phase != BgPhase::GameOver && e.zone() == Some(1) && theirs;
        // Pool minions anywhere prove their tribe. Bob only offers pool
        // minions, so anything in his shop counts too, even when our card
        // data doesn't know it's in the pool yet (new patch).
        let card = match pool.by_card_id(id) {
            Some(c) => c,
            None => match pool.other_by_card_id(id).filter(|_| in_shop) {
                Some(c) => c,
                None => continue,
            },
        };
        if !card.is_spell && card.tribes.len() == 1 && card.tribes[0] != Tribe::All {
            t.evidence.entry(card.tribes[0]).or_default().insert(card.dbf_id);
        }
        if in_shop {
            shop.insert(card.dbf_id);
        }
    }
    let mut ranked: Vec<(Tribe, usize)> = t.evidence.iter().map(|(k, v)| (*k, v.len())).collect();
    ranked.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    let mut tribes: Vec<Tribe> = match &t.memory_tribes {
        Some(m) => m.clone(),
        None => ranked.into_iter().take(LOBBY_TRIBES).map(|(k, _)| k).collect(),
    };
    tribes.sort();

    // Heroes carry the game's top tavern tier (6, or 7 when tier 7 is on).
    let max_tier = me
        .into_iter()
        .flat_map(|p| [p.hero_entity_id, Some(p.entity_id), state.game_entity_id()])
        .flatten()
        .filter_map(|id| state.entities().get(id))
        .filter_map(|e| tag_by_name(e, "BACON_MAX_PLAYER_TECH_LEVEL"))
        .max()
        .filter(|v| *v > 0)
        .unwrap_or(6)
        .max(if t.evidence_has_tier7(pool) { 7 } else { 0 });
    let live = Live {
        in_game: phase.is_in_game(),
        tribes,
        shop,
        tier: me.map(|p| p.tavern_tier).unwrap_or(1),
        max_tier,
        tribes_exact: t.memory_tribes.is_some(),
        places: {
            let mut p: Vec<(i32, i32)> = state
                .players()
                .iter()
                .filter(|p| (1..=8).contains(&p.player_number) && (1..=8).contains(&p.leaderboard_place))
                .map(|p| (p.player_number, p.leaderboard_place))
                .collect();
            p.sort();
            p
        },
    };
    let changed = live.in_game != t.live.in_game
        || live.tribes != t.live.tribes
        || live.shop != t.live.shop
        || live.tier != t.live.tier
        || live.max_tier != t.live.max_tier
        || live.places != t.live.places;
    if changed {
        if live.tribes != t.live.tribes {
            tracing::info!("Lobby tribes so far: {:?}", live.tribes);
        }
        t.live = live;
        LIVE_REV.fetch_add(1, Ordering::Relaxed);
    }
}

impl Tracking {
    fn evidence_has_tier7(&self, pool: &Pool) -> bool {
        self.evidence
            .values()
            .flatten()
            .any(|d| pool.by_dbf(*d).is_some_and(|c| c.tier >= 7))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn db() -> Option<CardDatabase> {
        let mut db = CardDatabase::new();
        match db.load_cached() {
            Ok(true) => Some(db),
            _ => None,
        }
    }

    #[test]
    fn text_is_plain() {
        assert_eq!(
            plain_text("[x]<b>Battlecry:</b> Give a\nfriendly Beast +$2/+2."),
            "Battlecry: Give a friendly Beast +2/+2."
        );
    }

    #[test]
    fn lobby_tribes_and_shop_from_entities() {
        use crate::core::game_state::BgPlayer;
        let Some(db) = db() else { return };
        init(&db);
        let pool = pool().unwrap();
        let mut st = GameState::new();
        st.set_battlegrounds(true);
        st.set_phase(BgPhase::Recruit);
        st.add_player(BgPlayer { entity_id: 2, player_number: 1, is_local: true, ..Default::default() });
        st.set_local_player_id(2);
        st.entities_mut().get_or_create(2).set_tag(GameTag::PlayerId, 7);
        // Two single-tribe minions each of three tribes, one in the shop.
        let mut id = 100;
        let mut shop_dbf = 0;
        for tribe in [Tribe::Beast, Tribe::Mech, Tribe::Undead] {
            for c in pool.cards.iter().filter(|c| c.tribes == vec![tribe]).take(2) {
                let e = st.entities_mut().get_or_create(id);
                e.set_card_id(c.card_id.clone());
                e.set_tag(GameTag::Zone, 1);
                e.set_tag(GameTag::Controller, if id == 100 { 15 } else { 7 });
                if id == 100 {
                    shop_dbf = c.dbf_id;
                }
                id += 1;
            }
        }
        new_game();
        observe_state(&st);
        let live = live();
        assert_eq!(live.tribes, vec![Tribe::Beast, Tribe::Mech, Tribe::Undead]);
        assert!(live.known_tribes().is_none());
        assert_eq!(live.shop.iter().copied().collect::<Vec<_>>(), vec![shop_dbf]);
        assert!(live.in_game);
    }

    #[test]
    fn pool_from_cached_cards() {
        let Some(db) = db() else { return };
        let pool = Pool::build(&db);
        let minions = pool.cards.iter().filter(|c| !c.is_spell).count();
        assert!(minions > 150, "{minions} minions");
        assert!(pool.cards.iter().any(|c| c.is_spell));
        let ww = pool.by_card_id("BGS_004").expect("Wrath Weaver");
        assert_eq!(ww.tier, 1);
        assert_eq!(ww.tribes, vec![Tribe::Demon]);
        // Golden maps to the normal card.
        assert_eq!(pool.by_card_id("TB_BaconUps_079").map(|c| c.dbf_id), Some(ww.dbf_id));
        assert!(pool.cards.iter().any(|c| c.keywords.contains(&Keyword::Deathrattle)));
        assert_eq!(ww.golden_id.as_deref(), Some("TB_BaconUps_079"));
    }
}
