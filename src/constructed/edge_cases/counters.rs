//! Declarative contextual Constructed counters strip.
//!
//! Ported from Cairn's `counters.py` (MIT). Counters appear only when contextually
//! relevant (fatigue, imbue, board attack damage & lethal distance, DK corpses,
//! Rogue combo plays, Rafaam 9/9, Godfrey Atlas, Yogg 5 spells, Lotus Troublemaker,
//! Tol'vir 1-cost minions, Zarimi dragons, Aessina dead minions, Ceaseless Expanse).

use std::collections::HashSet;

use crate::constructed::deck_view::{ConstructedView, TOLVIR_CARD_ID, plays_costing};
use crate::constructed::edge_cases::atlas::GODFREY_CARD_ID;
use crate::constructed::state::{
    ConstructedEntity, ConstructedEvent, ConstructedGame, ZONE_DECK, ZONE_HAND, ZONE_PLAY,
};
use crate::data::cards::CardDatabase;

const RAFAAM_PREFIX: &str = "TIME_005";
const FIVE_SPELLS: &[&str] = &["YOG_521", "YOG_528", "YOG_518", "YOG_411"];
const TROUBLEMAKER: &[&str] = &["JAIL_470"];
const TROUBLEMAKER_COST: i32 = 2;
const ZARIMI: &[&str] = &["TOY_385"];
const AESSINA: &[&str] = &["EDR_430"];
const CEASELESS: &[&str] = &["GDB_142"];
const CEASELESS_BASE: i32 = 100;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CounterKind {
    Neutral,
    Good, // Local player
    Bad,  // Opponent
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CounterGroup {
    Panel,
    Attack,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConstructedCounter {
    pub icon: &'static str,
    pub text: String,
    pub short: String,
    pub alert: bool,
    pub kind: CounterKind,
    pub group: CounterGroup,
    pub card_id: String,
}

struct CounterContext<'a> {
    game: &'a ConstructedGame,
    local: Option<i32>,
    opponent: Option<i32>,
    local_class: Option<&'a str>,
    opponent_class: Option<&'a str>,
    my_seen: HashSet<String>,
    opp_seen: HashSet<String>,
}

impl<'a> CounterContext<'a> {
    fn new(
        game: &'a ConstructedGame,
        view: &'a ConstructedView,
        own_account: Option<&str>,
    ) -> Self {
        let local = game.local_player_id(own_account);
        let opponent = local.and_then(|l| game.opponent_player_id(l));
        let mut my_seen = HashSet::new();
        let mut opp_seen = HashSet::new();

        if let Some(lpid) = local {
            for e in game.entities.values() {
                if let (Some(cid), Some(ctrl)) = (e.card_id.as_ref(), e.controller()) {
                    if ctrl == lpid {
                        my_seen.insert(cid.clone());
                    } else {
                        opp_seen.insert(cid.clone());
                    }
                }
            }
            for row in &view.rows {
                if !row.card_id.is_empty() {
                    my_seen.insert(row.card_id.clone());
                }
            }
        }

        Self {
            game,
            local,
            opponent,
            local_class: (!view.player_class.is_empty()).then_some(view.player_class.as_str()),
            opponent_class: (!view.opponent_class.is_empty())
                .then_some(view.opponent_class.as_str()),
            my_seen,
            opp_seen,
        }
    }

    fn player(&self, of_local: bool) -> Option<i32> {
        if of_local { self.local } else { self.opponent }
    }

    fn class_of(&self, of_local: bool) -> Option<&str> {
        if of_local {
            self.local_class
        } else {
            self.opponent_class
        }
    }

    fn seen_cards(&self, of_local: bool) -> &HashSet<String> {
        if of_local {
            &self.my_seen
        } else {
            &self.opp_seen
        }
    }

    fn has_seen(&self, of_local: bool, prefixes: &[&str]) -> bool {
        let seen = self.seen_cards(of_local);
        seen.iter()
            .any(|cid| prefixes.iter().any(|p| cid.starts_with(p)))
    }

    fn seen_card(&self, of_local: bool, prefixes: &[&str]) -> String {
        let mut matches: Vec<&String> = self
            .seen_cards(of_local)
            .iter()
            .filter(|cid| prefixes.iter().any(|p| cid.starts_with(p)))
            .collect();
        matches.sort_by(|a, b| a.len().cmp(&b.len()).then_with(|| a.cmp(b)));
        matches.first().map(|s| (*s).clone()).unwrap_or_default()
    }

    fn relevant(&self, of_local: bool, prefixes: &[&str], klass: Option<&str>) -> bool {
        self.has_seen(of_local, prefixes)
            || (klass.is_some() && self.class_of(of_local) == klass)
    }

    fn hero(&self, of_local: bool) -> Option<&ConstructedEntity> {
        let pid = self.player(of_local)?;
        self.game.entities.values().find(|e| {
            e.zone() == Some(ZONE_PLAY)
                && e.tags.get("CARDTYPE").map(String::as_str) == Some("HERO")
                && e.controller() == Some(pid)
        })
    }

    fn hero_card_id(&self, of_local: bool) -> String {
        self.player(of_local)
            .and_then(|pid| self.game.hero_card_id(pid))
            .unwrap_or("")
            .to_string()
    }

    fn current_player(&self) -> Option<i32> {
        if self.game.current_player.is_some() {
            return self.game.current_player;
        }
        self.game.player_entity.iter().find_map(|(&pid, &eid)| {
            self.game
                .entities
                .get(&eid)
                .filter(|e| e.int_tag("CURRENT_PLAYER") != 0)
                .map(|_| pid)
        })
    }

    fn weapon_atk(&self, of_local: bool) -> i32 {
        let Some(pid) = self.player(of_local) else {
            return 0;
        };
        self.game
            .entities
            .values()
            .find(|e| {
                e.zone() == Some(ZONE_PLAY)
                    && e.tags.get("CARDTYPE").map(String::as_str) == Some("WEAPON")
                    && e.controller() == Some(pid)
            })
            .map(|e| e.int_tag("ATK"))
            .unwrap_or(0)
    }

    fn side_damage(&self, of_local: bool) -> i32 {
        let Some(pid) = self.player(of_local) else {
            return 0;
        };
        let ready_now = self
            .current_player()
            .map(|cur| cur == pid)
            .unwrap_or(of_local);

        let mut total: i32 = self
            .game
            .entities
            .values()
            .filter(|e| {
                e.zone() == Some(ZONE_PLAY)
                    && e.tags.get("CARDTYPE").map(String::as_str) == Some("MINION")
                    && e.controller() == Some(pid)
            })
            .map(|e| e.int_tag("ATK") * attacks_left(e, ready_now))
            .sum();

        if let Some(hero) = self.hero(of_local) {
            let atk = hero.int_tag("ATK").max(self.weapon_atk(of_local));
            if atk > 0 {
                total += atk * attacks_left(hero, ready_now);
            }
        }
        total
    }
}

fn attacks_left(e: &ConstructedEntity, ready_now: bool) -> i32 {
    if e.int_tag("CANT_ATTACK") != 0 || e.int_tag("FROZEN") != 0 || e.int_tag("DORMANT") != 0 {
        return 0;
    }
    let max_attacks = if e.int_tag("WINDFURY") != 0 { 2 } else { 1 };
    let done = e.int_tag("NUM_ATTACKS_THIS_TURN");
    if !ready_now {
        return max_attacks;
    }
    if e.tags.get("CARDTYPE").map(String::as_str) == Some("MINION")
        && e.int_tag("NUM_TURNS_IN_PLAY") == 0
        && e.int_tag("CHARGE") == 0
        && e.int_tag("RUSH") == 0
    {
        return 0;
    }
    (max_attacks - done).max(0)
}

fn side_prefix(of_local: bool) -> &'static str {
    if of_local { "" } else { "Opp: " }
}

fn side_kind(of_local: bool) -> CounterKind {
    if of_local {
        CounterKind::Good
    } else {
        CounterKind::Bad
    }
}

/// Compute all active contextual Constructed counters for the current match state.
#[must_use]
pub fn compute_counters(
    game: &ConstructedGame,
    view: &ConstructedView,
    db: &CardDatabase,
    own_account: Option<&str>,
) -> Vec<ConstructedCounter> {
    let ctx = CounterContext::new(game, view, own_account);
    let mut out = Vec::new();

    // 1. Board attack damage & lethal distance (both sides)
    for of_local in [true, false] {
        if ctx.hero(of_local).is_some() {
            let dmg = ctx.side_damage(of_local);
            out.push(ConstructedCounter {
                icon: "⚔",
                text: dmg.to_string(),
                short: dmg.to_string(),
                alert: false,
                kind: side_kind(of_local),
                group: CounterGroup::Attack,
                card_id: String::new(),
            });
            if dmg > 0 {
                if let Some(target) = ctx.hero(!of_local) {
                    let hp = target.int_tag_or("HEALTH", 30)
                        - target.int_tag("DAMAGE")
                        + target.int_tag("ARMOR");
                    if dmg >= hp {
                        out.push(ConstructedCounter {
                            icon: "🎯",
                            text: format!("{}LETHAL! ({dmg}/{hp})", side_prefix(of_local)),
                            short: format!("{dmg}/{hp}"),
                            alert: true,
                            kind: side_kind(of_local),
                            group: CounterGroup::Panel,
                            card_id: ctx.hero_card_id(!of_local),
                        });
                    }
                }
            }
        }
    }

    // 2. Fatigue warning & active fatigue damage
    if let Some(lpid) = ctx.local {
        if view.remaining_total == 0 && game.turns > 0 {
            out.push(ConstructedCounter {
                icon: "🂠",
                text: "FATIGUE".into(),
                short: "FATIGUE".into(),
                alert: true,
                kind: CounterKind::Good,
                group: CounterGroup::Panel,
                card_id: ctx.hero_card_id(true),
            });
        }
        if let Some(peid) = game.player_entity.get(&lpid) {
            if let Some(ent) = game.entities.get(peid) {
                let fat = ent.int_tag("FATIGUE");
                if fat > 0 {
                    out.push(ConstructedCounter {
                        icon: "☠",
                        text: format!("Fatigue {fat}"),
                        short: fat.to_string(),
                        alert: true,
                        kind: CounterKind::Neutral,
                        group: CounterGroup::Panel,
                        card_id: String::new(),
                    });
                }
            }
        }
    }
    if ctx.opponent.is_some() && view.opp_remaining_total == 0 && game.turns > 0 {
        out.push(ConstructedCounter {
            icon: "🂠",
            text: "Opp: FATIGUE".into(),
            short: "FATIGUE".into(),
            alert: true,
            kind: CounterKind::Bad,
            group: CounterGroup::Panel,
            card_id: ctx.hero_card_id(false),
        });
    }

    // 3. Imbue hero power level (both sides)
    for of_local in [true, false] {
        if let Some(pid) = ctx.player(of_local) {
            let level = game
                .entities
                .values()
                .filter(|e| {
                    e.zone() == Some(ZONE_PLAY)
                        && e.controller() == Some(pid)
                        && e.tags.get("CARDTYPE").map(String::as_str) == Some("HERO_POWER")
                })
                .map(|e| e.int_tag("TAG_SCRIPT_DATA_NUM_1"))
                .max()
                .unwrap_or(0);
            if level > 0 {
                out.push(ConstructedCounter {
                    icon: "✧",
                    text: format!("{}Imbue {level}", side_prefix(of_local)),
                    short: level.to_string(),
                    alert: false,
                    kind: side_kind(of_local),
                    group: CounterGroup::Panel,
                    card_id: ctx.hero_card_id(of_local),
                });
            }
        }
    }

    // 4. Death Knight Corpses (both sides)
    for of_local in [true, false] {
        if ctx.class_of(of_local) == Some("DEATHKNIGHT") {
            if let Some(pid) = ctx.player(of_local) {
                if let Some(peid) = game.player_entity.get(&pid) {
                    if let Some(ent) = game.entities.get(peid) {
                        if ent.tags.contains_key("CORPSES") {
                            let n = ent.int_tag("CORPSES");
                            out.push(ConstructedCounter {
                                icon: "☠",
                                text: format!("{}Corpses {n}", side_prefix(of_local)),
                                short: n.to_string(),
                                alert: false,
                                kind: side_kind(of_local),
                                group: CounterGroup::Panel,
                                card_id: ctx.hero_card_id(of_local),
                            });
                        }
                    }
                }
            }
        }
    }

    // 5. Rogue plays this turn (Combo helper)
    if ctx.local_class == Some("ROGUE") {
        if let Some(lpid) = ctx.local {
            let n = game
                .events
                .iter()
                .filter(|ev| {
                    matches!(ev, ConstructedEvent::Play { player_id: Some(p), turn, .. }
                        if *p == lpid && *turn == game.turns)
                })
                .count();
            out.push(ConstructedCounter {
                icon: "▶",
                text: format!("{n} played this turn"),
                short: n.to_string(),
                alert: false,
                kind: CounterKind::Good,
                group: CounterGroup::Panel,
                card_id: ctx.hero_card_id(true),
            });
        }
    }

    // 6. Rafaam 9/9 lethal counter (both sides)
    for of_local in [true, false] {
        if !ctx.has_seen(of_local, &[RAFAAM_PREFIX]) {
            continue;
        }
        let Some(pid) = ctx.player(of_local) else {
            continue;
        };
        let played: HashSet<&str> = game
            .events
            .iter()
            .filter_map(|ev| match ev {
                ConstructedEvent::Play {
                    player_id: Some(p),
                    card_id: Some(cid),
                    ..
                } if *p == pid
                    && cid.starts_with(RAFAAM_PREFIX)
                    && cid != RAFAAM_PREFIX =>
                {
                    Some(cid.as_str())
                }
                _ => None,
            })
            .collect();
        let n = played.len().min(9);
        out.push(ConstructedCounter {
            icon: "⏳",
            text: if n >= 9 {
                format!("{}Rafaam {n}/9 — LETHAL", side_prefix(of_local))
            } else {
                format!("{}Rafaam {n}/9", side_prefix(of_local))
            },
            short: format!("{n}/9"),
            alert: n >= 8,
            kind: side_kind(of_local),
            group: CounterGroup::Panel,
            card_id: ctx.seen_card(of_local, &[RAFAAM_PREFIX]),
        });
    }

    // 7. Godfrey's Atlas waiting queue count
    for (of_local, cards) in [(true, &view.my_atlas), (false, &view.opp_atlas)] {
        if cards.is_empty() {
            continue;
        }
        let n = cards.len();
        out.push(ConstructedCounter {
            icon: "📜",
            text: format!("{}Atlas {n}", side_prefix(of_local)),
            short: n.to_string(),
            alert: false,
            kind: side_kind(of_local),
            group: CounterGroup::Panel,
            card_id: GODFREY_CARD_ID.to_string(),
        });
    }

    // 8. 5-spells cycle (Yogg)
    for of_local in [true, false] {
        if !ctx.has_seen(of_local, FIVE_SPELLS) {
            continue;
        }
        let Some(pid) = ctx.player(of_local) else {
            continue;
        };
        let n = game
            .events
            .iter()
            .filter(|ev| match ev {
                ConstructedEvent::Play {
                    player_id: Some(p),
                    card_id: Some(cid),
                    ..
                } if *p == pid => db
                    .get_by_card_id(cid)
                    .is_some_and(|c| c.card_type == "SPELL"),
                _ => false,
            })
            .count();
        let shown = n.min(5);
        out.push(ConstructedCounter {
            icon: "✦",
            text: format!("{}Spells {shown}/5", side_prefix(of_local)),
            short: format!("{shown}/5"),
            alert: n >= 5,
            kind: side_kind(of_local),
            group: CounterGroup::Panel,
            card_id: ctx.seen_card(of_local, FIVE_SPELLS),
        });
        break;
    }

    // 9. Lotus Troublemaker (2-cost shots, armed by ROGUE or seen card)
    for of_local in [true, false] {
        if !ctx.relevant(of_local, TROUBLEMAKER, Some("ROGUE")) {
            continue;
        }
        let pid = ctx.player(of_local);
        let since = troublemaker_since(game, pid);
        let played: u32 = plays_costing(game, db, pid, TROUBLEMAKER_COST, since, None)
            .iter()
            .map(|c| c.count)
            .sum();
        let exact = if of_local {
            troublemaker_exact_tag(game, pid)
        } else {
            None
        };
        let n = exact.unwrap_or(played + 1);
        let cid = ctx.seen_card(of_local, TROUBLEMAKER);
        out.push(ConstructedCounter {
            icon: "⇶",
            text: format!("{}Shots {n}", side_prefix(of_local)),
            short: n.to_string(),
            alert: !of_local && n >= 5,
            kind: side_kind(of_local),
            group: CounterGroup::Panel,
            card_id: if cid.is_empty() {
                TROUBLEMAKER[0].to_string()
            } else {
                cid
            },
        });
    }

    // 10. Tol'vir Confrontation (1-cost minions, armed by HUNTER or seen card)
    for (of_local, cards) in [(true, &view.my_replay), (false, &view.opp_replay)] {
        if !ctx.relevant(of_local, &[TOLVIR_CARD_ID], Some("HUNTER")) {
            continue;
        }
        let n: u32 = cards.iter().map(|c| c.count).sum();
        let cid = ctx.seen_card(of_local, &[TOLVIR_CARD_ID]);
        out.push(ConstructedCounter {
            icon: "↻",
            text: format!("{}1-cost minions: {n}", side_prefix(of_local)),
            short: n.to_string(),
            alert: !of_local && n >= 6,
            kind: side_kind(of_local),
            group: CounterGroup::Panel,
            card_id: if cid.is_empty() {
                TOLVIR_CARD_ID.to_string()
            } else {
                cid
            },
        });
    }

    // 11. Timewinder Zarimi (8 dragons)
    for of_local in [true, false] {
        if !ctx.has_seen(of_local, ZARIMI) {
            continue;
        }
        let Some(pid) = ctx.player(of_local) else {
            continue;
        };
        let n = game
            .events
            .iter()
            .filter(|ev| match ev {
                ConstructedEvent::Play {
                    player_id: Some(p),
                    card_id: Some(cid),
                    ..
                } if *p == pid => db.get_by_card_id(cid).is_some_and(|c| c.is_dragon()),
                _ => false,
            })
            .count();
        let shown = n.min(8);
        out.push(ConstructedCounter {
            icon: "🐉",
            text: format!("{}Dragons {shown}/8", side_prefix(of_local)),
            short: format!("{shown}/8"),
            alert: n >= 8,
            kind: side_kind(of_local),
            group: CounterGroup::Panel,
            card_id: ctx.seen_card(of_local, ZARIMI),
        });
        break;
    }

    // 12. Aessina (20 friendly minions died)
    for of_local in [true, false] {
        if !ctx.has_seen(of_local, AESSINA) {
            continue;
        }
        let Some(pid) = ctx.player(of_local) else {
            continue;
        };
        let n = game
            .events
            .iter()
            .filter(|ev| matches!(ev, ConstructedEvent::Death { player_id: Some(p), .. } if *p == pid))
            .count();
        let shown = n.min(20);
        out.push(ConstructedCounter {
            icon: "🕯",
            text: format!("{}Died {shown}/20", side_prefix(of_local)),
            short: format!("{shown}/20"),
            alert: n >= 20,
            kind: side_kind(of_local),
            group: CounterGroup::Panel,
            card_id: ctx.seen_card(of_local, AESSINA),
        });
        break;
    }

    // 13. The Ceaseless Expanse (dynamic mana cost)
    for of_local in [true, false] {
        if !ctx.has_seen(of_local, CEASELESS) {
            continue;
        }
        let cost = ceaseless_cost(game, ctx.player(of_local));
        out.push(ConstructedCounter {
            icon: "🌌",
            text: format!("{}Ceaseless ({cost})", side_prefix(of_local)),
            short: format!("({cost})"),
            alert: cost <= 10,
            kind: side_kind(of_local),
            group: CounterGroup::Panel,
            card_id: ctx.seen_card(of_local, CEASELESS),
        });
    }

    out
}

fn troublemaker_exact_tag(game: &ConstructedGame, pid: Option<i32>) -> Option<u32> {
    let pid = pid?;
    game.entities
        .values()
        .filter(|e| {
            e.card_id
                .as_deref()
                .is_some_and(|cid| TROUBLEMAKER.contains(&cid))
                && e.controller() == Some(pid)
                && matches!(e.zone(), Some(ZONE_HAND | ZONE_DECK))
        })
        .map(|e| e.int_tag("TAG_SCRIPT_DATA_NUM_1").max(1) as u32)
        .max()
}

fn troublemaker_since(game: &ConstructedGame, pid: Option<i32>) -> i32 {
    let Some(pid) = pid else {
        return 0;
    };
    let mut arrivals = Vec::new();
    for e in game.entities.values() {
        if e.card_id
            .as_deref()
            .is_some_and(|cid| TROUBLEMAKER.contains(&cid))
            && e.controller() == Some(pid)
        {
            if game.initial_deck_ids.contains(&e.entity_id) || e.hand_turn.is_none() {
                return 0;
            }
            if let Some(t) = e.hand_turn {
                arrivals.push(t);
            }
        }
    }
    arrivals.into_iter().min().unwrap_or(0)
}

fn ceaseless_cost(game: &ConstructedGame, pid: Option<i32>) -> i32 {
    if let Some(pid) = pid {
        let in_hand = game
            .entities
            .values()
            .filter(|e| {
                e.card_id
                    .as_deref()
                    .is_some_and(|cid| CEASELESS.contains(&cid))
                    && e.controller() == Some(pid)
                    && e.zone() == Some(ZONE_HAND)
                    && e.tags.contains_key("COST")
            })
            .map(|e| e.int_tag_or("COST", CEASELESS_BASE))
            .min();
        if let Some(c) = in_hand {
            return c;
        }
    }
    let count = game
        .events
        .iter()
        .filter(|ev| match ev {
            ConstructedEvent::Draw { turn, .. } => *turn > 0,
            ConstructedEvent::Play { .. } | ConstructedEvent::Death { .. } => true,
            _ => false,
        })
        .count() as i32;
    (CEASELESS_BASE - count).max(0)
}
