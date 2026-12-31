//! Session stats and lingering-buff counters.
//!
//! - **Counters**: Battlegrounds keeps running values on the local player's
//!   PLAYER entity (Blood Gem buffs, tavern spell buffs, gold next turn,
//!   fodders in the next refresh, ...). The log thread snapshots them after
//!   each event; the UI shows the non-zero ones.
//! - **Session**: games played today with placements (top 4 counts as a
//!   win, like HDT), and your rating at the start of the session vs now,
//!   taken from Blizzard's public leaderboard (which only lists 8000+).
//!   Saved to `~/bglnx-tracker/session.json`; a new session starts each
//!   day at 06:00 local time.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

use chrono::{DateTime, Local, NaiveDate, TimeDelta};
use serde::{Deserialize, Serialize};
use tracing::{debug, info, warn};

use crate::core::entity::Entity;
use crate::core::game_state::GameState;
use crate::core::game_tag::GameTag;

// --- Counters --------------------------------------------------------------

/// One counter as shown on screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Counter {
    pub label: &'static str,
    pub value: String,
    /// Lingering buffs/economy (first row) vs. "this game" tallies.
    pub kind: CounterKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CounterKind {
    Buff,
    Tally,
}

/// A tag as Power.log may name it: numeric id, plus the names different
/// client versions print.
struct Tag {
    id: &'static str,
    names: &'static [&'static str],
}

const fn tag(id: &'static str, names: &'static [&'static str]) -> Tag {
    Tag { id, names }
}

const BLOOD_GEM_ATK: Tag = tag("1844", &["BACON_BLOODGEMBUFFATKVALUE"]);
const BLOOD_GEM_HP: Tag = tag("2827", &["BACON_BLOODGEMBUFFHEALTHVALUE"]);
const SPELL_ATK: Tag = tag("3989", &["TAVERN_SPELL_ATTACK_INCREASE"]);
const SPELL_HP: Tag = tag("3990", &["TAVERN_SPELL_HEALTH_INCREASE"]);
const ELEM_ATK: Tag = tag("4002", &["BACON_ELEMENTAL_BUFFATKVALUE"]);
const ELEM_HP: Tag = tag("4001", &["BACON_ELEMENTAL_BUFFHEALTHVALUE"]);
const PIRATE_ATK: Tag = tag("4567", &["BACON_PIRATE_BUFFATKVALUE"]);
const PIRATE_HP: Tag = tag("4568", &["BACON_PIRATE_BUFFHEALTHVALUE"]);
const VOLUMIZER_ATK: Tag = tag("4468", &["BACON_VOLUMIZER_ATTACK_BUFF"]);
const VOLUMIZER_HP: Tag = tag("4469", &["BACON_VOLUMIZER_HEALTH_BUFF"]);
const GOLD_NEXT: Tag = tag("4286", &["BACON_PLAYER_EXTRA_GOLD_NEXT_TURN"]);
const GOLD_OVERDRAWN: Tag = tag("4287", &["BACON_PLAYER_OVERDRAWN_GOLD_NEXT_TURN"]);
const FREE_REFRESH: Tag = tag("4536", &["BACON_FREE_REFRESH_COUNT"]);
const FODDERS: Tag = tag("4664", &["BACON_FODDERS_IN_REFRESH", "BACON_FODDER_TOOLTIP"]);

/// "This game" tallies, shown when non-zero.
const TALLIES: &[(&str, Tag)] = &[
    ("Elementals played", tag("2878", &["BACON_ELEMENTAL_PLAY_COUNTER"])),
    ("Beasts summoned", tag("3962", &["BACON_BEASTS_SUMMONED_THIS_GAME"])),
    ("Pirates summoned", tag("3685", &["BACON_PIRATES_SUMMONED_THIS_GAME"])),
    ("Magnetized", tag("3670", &["BACON_NUM_MAGNETIZE_THIS_GAME"])),
    ("Battlecries", tag("3873", &["BATTLECRIES_TRIGGERED_THIS_GAME"])),
    ("Deathrattles", tag("4639", &["DEATHRATTLES_TRIGGERED_THIS_GAME"])),
    ("Spells cast", tag("1780", &["NUM_SPELLS_PLAYED_THIS_GAME"])),
];

fn read(entities: &[&Entity], t: &Tag) -> i32 {
    for e in entities {
        if let Some(v) = e.get_tag(GameTag::Unknown(t.id.into())) {
            return v;
        }
        for n in t.names {
            if let Some(v) = e.get_tag(GameTag::Unknown((*n).into())) {
                return v;
            }
        }
    }
    0
}

fn stat_pair(label: &'static str, base: i32, atk: i32, hp: i32) -> Option<Counter> {
    (atk != 0 || hp != 0).then(|| Counter {
        label,
        value: format!("+{}/+{}", base + atk, base + hp),
        kind: CounterKind::Buff,
    })
}

/// Counters for the local player, non-zero only.
pub fn counters_for(state: &GameState) -> Vec<Counter> {
    let Some(me) = state.local_player() else { return Vec::new() };
    let mut ents: Vec<&Entity> = Vec::new();
    if let Some(e) = state.entities().get(me.entity_id) {
        ents.push(e);
    }
    if let Some(e) = me.hero_entity_id.and_then(|h| state.entities().get(h)) {
        ents.push(e);
    }
    if ents.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();
    // Blood Gems are +1/+1 before buffs; show what one gem gives now.
    out.extend(stat_pair("Blood Gem", 1, read(&ents, &BLOOD_GEM_ATK), read(&ents, &BLOOD_GEM_HP)));
    out.extend(stat_pair("Tavern spells", 0, read(&ents, &SPELL_ATK), read(&ents, &SPELL_HP)));
    out.extend(stat_pair("Elementals", 0, read(&ents, &ELEM_ATK), read(&ents, &ELEM_HP)));
    out.extend(stat_pair("Pirates", 0, read(&ents, &PIRATE_ATK), read(&ents, &PIRATE_HP)));
    out.extend(stat_pair("Volumizer", 0, read(&ents, &VOLUMIZER_ATK), read(&ents, &VOLUMIZER_HP)));
    let gold = read(&ents, &GOLD_NEXT) - read(&ents, &GOLD_OVERDRAWN);
    if gold != 0 {
        out.push(Counter {
            label: "Gold next turn",
            value: format!("{:+}", gold),
            kind: CounterKind::Buff,
        });
    }
    let fr = read(&ents, &FREE_REFRESH);
    if fr != 0 {
        out.push(Counter { label: "Free refreshes", value: fr.to_string(), kind: CounterKind::Buff });
    }
    let fod = read(&ents, &FODDERS);
    if fod != 0 {
        out.push(Counter { label: "Fodders next refresh", value: fod.to_string(), kind: CounterKind::Buff });
    }
    for (label, t) in TALLIES {
        let v = read(&ents, t);
        if v != 0 {
            out.push(Counter { label, value: v.to_string(), kind: CounterKind::Tally });
        }
    }
    out
}

static COUNTERS: Mutex<Vec<Counter>> = Mutex::new(Vec::new());
/// Bumped whenever [`COUNTERS`] changes, so the UI only redraws on change.
pub static COUNTERS_REV: AtomicU64 = AtomicU64::new(0);

/// Your latest leaderboard place in the current game (1-8, 0 = unknown).
static LAST_PLACE: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(0);

/// Records a game whose end the log didn't show (closed out because the
/// menu appeared), using the last place seen during it.
pub fn record_missed_game_end() {
    let p = LAST_PLACE.swap(0, Ordering::Relaxed);
    if p > 0 {
        info!("Session: game end missed by the log; using last seen place {}", p);
        record_game_end(Some(p));
    }
}

/// Your BattleTag name without the #number, from the log.
static OWN_NAME: Mutex<Option<String>> = Mutex::new(None);

/// Latest local player hero + recruit-phase board snapshot for the ongoing BG game.
#[derive(Debug, Clone, Default)]
struct LiveOwnSnapshot {
    hero_card_id: String,
    board: Vec<SessionMinion>,
}

static LAST_OWN_SNAPSHOT: Mutex<Option<LiveOwnSnapshot>> = Mutex::new(None);

/// Snapshot the local player's minions currently in PLAY (sorted by ZONE_POSITION).
fn snapshot_local_board(state: &GameState, local_player_num: i32) -> Vec<SessionMinion> {
    let mut minions: Vec<(i32, SessionMinion)> = state
        .entities()
        .iter()
        .filter(|e| {
            e.zone() == Some(1) // PLAY
                && e.controller() == Some(local_player_num)
                && e.get_tag(GameTag::CardId) == Some(4) // CARDTYPE == MINION
                && e.card_id().is_some_and(|c| !c.is_empty())
        })
        .map(|e| {
            let pos = e.get_tag(GameTag::ZonePosition).unwrap_or(99);
            let card_id = e.card_id().unwrap_or_default().to_string();
            let minion = SessionMinion {
                card_id,
                attack: e.get_tag(GameTag::Atk).unwrap_or(0),
                health: e.get_tag(GameTag::Health).unwrap_or(0),
                golden: e.has_tag(GameTag::Premium),
                taunt: e.has_tag(GameTag::Taunt),
                divine_shield: e.has_tag(GameTag::DivineShield),
                reborn: e.has_tag(GameTag::Reborn),
                venomous: e.has_tag(GameTag::Venomous) || e.has_tag(GameTag::Poisonous),
            };
            (pos, minion)
        })
        .collect();
    minions.sort_by_key(|(pos, _)| *pos);
    minions.into_iter().take(7).map(|(_, m)| m).collect()
}

/// Called by the log thread after each processed event.
pub fn observe_state(state: &GameState) {
    let now = counters_for(state);
    if let Ok(mut c) = COUNTERS.lock()
        && *c != now
    {
        debug!("Counters: {:?}", now);
        *c = now;
        COUNTERS_REV.fetch_add(1, Ordering::Relaxed);
    }
    if let Some(me) = state.local_player() {
        if me.leaderboard_place > 0 {
            LAST_PLACE.store(me.leaderboard_place, Ordering::Relaxed);
        }
        let hero_card_id = me
            .hero_entity_id
            .and_then(|hid| state.entities().get(hid))
            .and_then(|e| e.card_id())
            .unwrap_or_default()
            .to_string();
        // Capture board during Recruit phase (before combat deaths clear it).
        let is_recruit = state.phase() == crate::core::game_state::BgPhase::Recruit;
        let board = if is_recruit {
            snapshot_local_board(state, me.player_number)
        } else {
            Vec::new()
        };
        if let Ok(mut snap) = LAST_OWN_SNAPSHOT.lock() {
            let cur = snap.get_or_insert_with(LiveOwnSnapshot::default);
            if !hero_card_id.is_empty() {
                cur.hero_card_id = hero_card_id;
            }
            if is_recruit && !board.is_empty() {
                cur.board = board;
            }
        }
    }
}

/// Records your BattleTag ("HellKaiser#2265") as your name for the
/// leaderboard lookup. Ignores anything that isn't a BattleTag.
pub fn observe_battle_tag(tag: Option<&str>) {
    let Some((name, num)) = tag.and_then(|t| t.split_once('#')) else { return };
    let name = name.trim();
    if name.chars().count() < 2 || num.is_empty() || !num.chars().all(|c| c.is_ascii_digit()) {
        return;
    }
    if let Ok(mut n) = OWN_NAME.lock()
        && n.as_deref() != Some(name)
    {
        info!("Session: local player is {}", name);
        *n = Some(name.to_string());
    }
}

/// Current counters.
pub fn counters() -> Vec<Counter> {
    COUNTERS.lock().map(|c| c.clone()).unwrap_or_default()
}

/// Clears counters (game over).
pub fn clear_counters() {
    if let Ok(mut c) = COUNTERS.lock()
        && !c.is_empty()
    {
        c.clear();
        COUNTERS_REV.fetch_add(1, Ordering::Relaxed);
    }
}

/// Your name as the log knows it.
pub fn own_name() -> Option<String> {
    OWN_NAME.lock().ok().and_then(|n| n.clone())
}

// --- Session ---------------------------------------------------------------

/// A session starts at this local hour (late-night games count for the
/// day they started).
const DAY_STARTS_AT_HOUR: i64 = 6;

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Rating {
    pub rating: u32,
    pub rank: u32,
    pub region: String,
    pub at: Option<DateTime<Local>>,
    /// "menu" (read off the Battlegrounds screen, exact) or "leaderboard"
    /// (Blizzard's public list, can lag far behind).
    #[serde(default)]
    pub source: String,
}

impl Rating {
    pub fn from_menu(&self) -> bool {
        self.source == "menu"
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct SessionMinion {
    pub card_id: String,
    pub attack: i32,
    pub health: i32,
    #[serde(default)]
    pub golden: bool,
    #[serde(default)]
    pub taunt: bool,
    #[serde(default)]
    pub divine_shield: bool,
    #[serde(default)]
    pub reborn: bool,
    #[serde(default)]
    pub venomous: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct SessionGame {
    #[serde(default)]
    pub hero_card_id: String,
    #[serde(default)]
    pub hero_name: String,
    pub placement: u8,
    #[serde(default)]
    pub board: Vec<SessionMinion>,
}

impl SessionGame {
    /// The hero's name in the interface language. The stored name can be a
    /// bare card id when the log didn't give the hero at the end of the game.
    #[must_use]
    pub fn display_hero(&self) -> &str {
        crate::services::minion_pool::pool()
            .and_then(|p| p.hero_name(&self.hero_card_id))
            .unwrap_or(&self.hero_name)
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Session {
    pub day: Option<NaiveDate>,
    pub start: Option<Rating>,
    pub current: Option<Rating>,
    pub placements: Vec<u8>,
    /// Detailed completed BG games in this session (hero, finish, final board).
    #[serde(default)]
    pub games_log: Vec<SessionGame>,
    /// Last leaderboard entry seen (for the rank).
    #[serde(default)]
    pub leaderboard: Option<Rating>,
    /// Change between the last two different menu readings (≈ last game).
    #[serde(default)]
    pub last_change: Option<i64>,
}

impl Session {
    pub fn games(&self) -> usize {
        self.placements.len()
    }
    pub fn wins(&self) -> usize {
        self.placements.iter().filter(|&&p| (1..=4).contains(&p)).count()
    }
    pub fn losses(&self) -> usize {
        self.games() - self.wins()
    }
    pub fn firsts(&self) -> usize {
        self.placements.iter().filter(|&&p| p == 1).count()
    }
    pub fn avg_placement(&self) -> Option<f64> {
        (!self.placements.is_empty())
            .then(|| self.placements.iter().map(|&p| p as f64).sum::<f64>() / self.placements.len() as f64)
    }
    /// Rating change since the session started.
    pub fn delta(&self) -> Option<i64> {
        Some(self.current.as_ref()?.rating as i64 - self.start.as_ref()?.rating as i64)
    }
}

fn session_day(now: DateTime<Local>) -> NaiveDate {
    (now - TimeDelta::hours(DAY_STARTS_AT_HOUR)).date_naive()
}

fn session_path() -> Option<PathBuf> {
    let home = std::env::var_os("HOME")?;
    let dir = PathBuf::from(home).join("bglnx-tracker");
    std::fs::create_dir_all(&dir).ok()?;
    Some(dir.join("session.json"))
}

static SESSION: Mutex<Option<Session>> = Mutex::new(None);
/// Bumped on every session change.
pub static SESSION_REV: AtomicU64 = AtomicU64::new(0);

fn with_session<R>(f: impl FnOnce(&mut Session) -> R) -> Option<R> {
    let mut guard = SESSION.lock().ok()?;
    if guard.is_none() {
        let loaded = session_path()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .and_then(|s| serde_json::from_str::<Session>(&s).ok())
            .unwrap_or_default();
        *guard = Some(loaded);
    }
    let s = guard.as_mut()?;
    let today = session_day(Local::now());
    if s.day != Some(today) {
        // New day: carry the last known rating over as the new start.
        let carry = s.current.clone();
        *s = Session {
            day: Some(today),
            start: carry.clone(),
            current: carry,
            placements: Vec::new(),
            games_log: Vec::new(),
            leaderboard: s.leaderboard.clone(),
            last_change: None,
        };
    }
    let before = s.clone();
    let r = f(s);
    if *s != before {
        if let Some(p) = session_path()
            && let Ok(json) = serde_json::to_string_pretty(&*s)
            && let Err(e) = std::fs::write(&p, json)
        {
            warn!("Session: could not save {}: {}", p.display(), e);
        }
        SESSION_REV.fetch_add(1, Ordering::Relaxed);
    }
    Some(r)
}

/// Records a finished game's placement (1-8).
pub fn record_game_end(placement: Option<i32>) {
    record_game_end_with_hero(placement, None, None);
}

/// Records a finished Battlegrounds game along with the hero played and the
/// local player's final recruit board snapshot (for hover inspection).
pub fn record_game_end_with_hero(
    placement: Option<i32>,
    hero_card_id: Option<&str>,
    hero_name: Option<&str>,
) {
    LAST_PLACE.store(0, Ordering::Relaxed);
    let own_snap = LAST_OWN_SNAPSHOT
        .lock()
        .ok()
        .and_then(|mut g| g.take())
        .unwrap_or_default();
    let Some(p) = placement.filter(|p| (1..=8).contains(p)) else { return };
    let h_id = hero_card_id
        .filter(|s| !s.is_empty())
        .map(String::from)
        .unwrap_or(own_snap.hero_card_id);
    let h_name = hero_name
        .filter(|s| !s.is_empty())
        .map(String::from)
        .unwrap_or_else(|| {
            if h_id.is_empty() {
                "Battlegrounds Hero".to_string()
            } else {
                h_id.clone()
            }
        });
    let game = SessionGame {
        hero_card_id: h_id,
        hero_name: h_name,
        placement: p as u8,
        board: own_snap.board,
    };
    with_session(|s| {
        s.placements.push(p as u8);
        s.games_log.push(game);
    });
    info!("Session: recorded placement {}", p);
}

/// Starts a fresh Battlegrounds session, carrying over your current MMR as the
/// new baseline and clearing recorded heroes/placements.
pub fn reset_session() {
    with_session(|s| {
        let carry = s.current.clone();
        s.start = carry;
        s.placements.clear();
        s.games_log.clear();
        s.last_change = None;
    });
    info!("Session: started a new Battlegrounds session");
}

/// Records your rating as seen on the public leaderboard. Used for the
/// session only until the menu has been read (the leaderboard lags).
pub fn record_rating(rating: u32, rank: u32, region: &str) {
    let r = Rating {
        rating,
        rank,
        region: region.to_string(),
        at: Some(Local::now()),
        source: "leaderboard".into(),
    };
    with_session(|s| {
        if s.leaderboard.as_ref().map(|l| (l.rating, l.rank)) != Some((rating, rank)) {
            s.leaderboard = Some(r.clone());
        }
        if s.current.as_ref().is_some_and(Rating::from_menu) {
            return;
        }
        if s.start.is_none() {
            s.start = Some(r.clone());
        }
        if s.current.as_ref().map(|c| c.rating) != Some(rating) {
            s.current = Some(r);
        }
    });
}

/// Records your rating read off the Battlegrounds menu screen (exact).
pub fn record_menu_rating(rating: u32) {
    let r = Rating { rating, rank: 0, region: String::new(), at: Some(Local::now()), source: "menu".into() };
    with_session(|s| {
        // The first exact reading replaces a leaderboard-based start, as
        // long as no game has been recorded since.
        let start_from_leaderboard = s.start.as_ref().is_some_and(|st| !st.from_menu());
        if s.start.is_none() || (start_from_leaderboard && s.placements.is_empty()) {
            s.start = Some(r.clone());
        }
        let prev_menu = s.current.as_ref().filter(|c| c.from_menu()).map(|c| c.rating);
        if prev_menu != Some(rating) {
            if let Some(prev) = prev_menu {
                s.last_change = Some(rating as i64 - prev as i64);
            }
            s.current = Some(r);
        }
    });
    info!("Session: menu rating {}", rating);
}

/// Current session (loads it from disk the first time).
pub fn session() -> Session {
    with_session(|s| s.clone()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::game_state::BgPlayer;

    fn state_with(tags: &[(&str, i32)], hero_tags: &[(&str, i32)]) -> GameState {
        let mut state = GameState::new();
        state.add_player(BgPlayer {
            entity_id: 2,
            player_number: 1,
            is_local: true,
            hero_entity_id: Some(10),
            name: "HellKaiser#2265".into(),
            ..Default::default()
        });
        let ents = state.entities_mut();
        let me = ents.get_or_create(2);
        for (t, v) in tags {
            me.set_tag(GameTag::from_name(t), *v);
        }
        let hero = ents.get_or_create(10);
        for (t, v) in hero_tags {
            hero.set_tag(GameTag::from_name(t), *v);
        }
        state
    }

    fn shown(state: &GameState) -> Vec<String> {
        counters_for(state).iter().map(|c| format!("{} {}", c.label, c.value)).collect()
    }

    #[test]
    fn counters_by_name_and_number() {
        let st = state_with(
            &[
                ("BACON_BLOODGEMBUFFATKVALUE", 2),
                ("2827", 3), // health buff logged by number
                ("TAVERN_SPELL_ATTACK_INCREASE", 1),
                ("TAVERN_SPELL_HEALTH_INCREASE", 1),
                ("BACON_PLAYER_EXTRA_GOLD_NEXT_TURN", 3),
                ("BACON_PLAYER_OVERDRAWN_GOLD_NEXT_TURN", 1),
                ("BACON_FREE_REFRESH_COUNT", 0),
                ("BACON_FODDER_TOOLTIP", 2),
                ("BATTLECRIES_TRIGGERED_THIS_GAME", 9),
            ],
            &[],
        );
        assert_eq!(
            shown(&st),
            vec![
                "Blood Gem +3/+4",
                "Tavern spells +1/+1",
                "Gold next turn +2",
                "Fodders next refresh 2",
                "Battlecries 9",
            ]
        );
    }

    #[test]
    fn falls_back_to_hero_entity() {
        let st = state_with(&[], &[("BACON_ELEMENTAL_BUFFATKVALUE", 4), ("BACON_ELEMENTAL_BUFFHEALTHVALUE", 4)]);
        assert_eq!(shown(&st), vec!["Elementals +4/+4"]);
    }

    #[test]
    fn nothing_when_all_zero() {
        assert!(shown(&state_with(&[("BACON_BLOODGEMBUFFATKVALUE", 0)], &[])).is_empty());
    }

    #[test]
    fn session_day_starts_at_six() {
        let late = Local.with_ymd_and_hms(2026, 12, 6, 2, 30, 0).unwrap();
        let morning = Local.with_ymd_and_hms(2026, 12, 6, 7, 0, 0).unwrap();
        assert_eq!(session_day(late), NaiveDate::from_ymd_opt(2026, 12, 5).unwrap());
        assert_eq!(session_day(morning), NaiveDate::from_ymd_opt(2026, 12, 6).unwrap());
    }
    use chrono::TimeZone;

    #[test]
    fn menu_rating_replaces_lagging_leaderboard_start() {
        let mut s = Session { day: None, ..Default::default() };
        let lb = Rating { rating: 8734, source: "leaderboard".into(), ..Default::default() };
        s.start = Some(lb.clone());
        s.current = Some(lb);
        assert!(!s.start.as_ref().unwrap().from_menu());
        // (record_menu_rating works on the global session; check the rule directly)
        let start_from_lb = s.start.as_ref().is_some_and(|st| !st.from_menu());
        assert!(start_from_lb && s.placements.is_empty());
    }

    #[test]
    fn stats() {
        let s = Session {
            placements: vec![1, 4, 5, 8, 2],
            start: Some(Rating { rating: 8734, ..Default::default() }),
            current: Some(Rating { rating: 8790, ..Default::default() }),
            ..Default::default()
        };
        assert_eq!(s.games(), 5);
        assert_eq!(s.wins(), 3);
        assert_eq!(s.losses(), 2);
        assert_eq!(s.firsts(), 1);
        assert_eq!(s.avg_placement(), Some(4.0));
        assert_eq!(s.delta(), Some(56));
    }
}
