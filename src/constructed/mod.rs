//! Pure Constructed (Standard / Wild / Twist / Arena) deck tracking engine.
//!
//! Architecture ported from Cairn (MIT) to idiomatic, zero-GTK Rust so the entire
//! tracking engine can be unit- and replay-tested headlessly.

pub mod deck_view;
pub mod decks_log;
pub mod deckstring;
pub mod edge_cases;
pub mod effects;
pub mod power_log;
pub mod secrets;
pub mod state;

use std::collections::HashSet;

use crate::constructed::deck_view::{
    ConstructedView, compute_deck_view, identify_deck_from_library, pick_queued_deck,
};
use crate::constructed::decks_log::{DecksLogEvent, DecksLogParser, PlayerDeck, QueueEvent};
use crate::constructed::deckstring::extract_deckstring;
use crate::constructed::edge_cases::archetypes::{
    ReferenceArchetype, detect_archetype, pretty_class_name,
};
use crate::constructed::edge_cases::counters::{ConstructedCounter, compute_counters};
use crate::constructed::edge_cases::pools::{PoolEntry, pool_for};
use crate::constructed::power_log::{PowerEvent, PowerLogParser};
use crate::constructed::secrets::{SecretCandidate, opponent_secret_candidates};
use crate::constructed::state::{ConstructedEngine, ConstructedGame, learn_own_account, round_number};
use crate::core::mode::GameMode;
use crate::data::cards::CardDatabase;

/// Complete, UI-ready Constructed snapshot sent from the background runtime to GTK4.
#[derive(Debug, Clone, Default)]
pub struct ConstructedSnapshot {
    pub active: bool,
    pub mode: GameMode,
    pub turn_round: i32,
    pub turn_seconds: Option<u64>,
    pub spectated: bool,
    pub view: ConstructedView,
    pub secrets: Vec<SecretCandidate>,
    pub counters: Vec<ConstructedCounter>,
    pub opponent_archetype: String,
    pub opponent_class_display: String,
    pub player_class_display: String,
    pub deck_source: String,
    /// Hover pools indexed by `card_id` for the local player's deck/hand cards.
    pub hover_pools: Vec<(String, String, Vec<PoolEntry>)>,
}

/// Stateful facade coordinating `Power.log`, `Decks.log`, manual deck overrides,
/// secret cross-offs, and mode detection for Constructed games.
#[derive(Debug, Default)]
pub struct ConstructedTracker {
    power_parser: PowerLogParser,
    engine: ConstructedEngine,
    decks_parser: DecksLogParser,
    deck_library: Vec<PlayerDeck>,
    queue_events: Vec<QueueEvent>,
    manual_deck: Option<PlayerDeck>,
    reference_archetypes: Vec<ReferenceArchetype>,
    manually_ruled_out_secrets: HashSet<String>,
    own_account: Option<String>,
    current_mode: GameMode,
}

impl ConstructedTracker {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn current_mode(&self) -> &GameMode {
        &self.current_mode
    }

    #[must_use]
    pub fn current_game(&self) -> Option<&ConstructedGame> {
        self.engine.current_game()
    }

    /// Feed a raw `Power.log` line; returns `true` if a Constructed state change occurred
    /// or the detected [`GameMode`] changed.
    pub fn feed_power_line(&mut self, line: &str) -> bool {
        let events = self.power_parser.feed(line);
        if events.is_empty() {
            return false;
        }
        let mut changed = false;
        for ev in events {
            match &ev {
                PowerEvent::CreateGame { .. } => {
                    self.current_mode = GameMode::None;
                    self.manually_ruled_out_secrets.clear();
                    changed = true;
                }
                PowerEvent::GameInfo { key, value } => {
                    if key == "GameType" {
                        let fmt = self
                            .engine
                            .current_game()
                            .and_then(|g| g.format_type.as_deref());
                        self.current_mode = GameMode::from_game_type(value, fmt);
                        changed = true;
                    } else if key == "FormatType" {
                        self.current_mode.set_format_type(value);
                        changed = true;
                    }
                }
                _ => {
                    if !self.current_mode.is_battlegrounds() {
                        changed = true;
                    }
                }
            }
            self.engine.apply(ev);
        }

        if let Some(acc) = learn_own_account(&self.engine.games, 3) {
            self.own_account = Some(acc);
        }
        changed
    }

    /// Feed a raw `Decks.log` line (captures both library decks and queue events).
    pub fn feed_decks_line(&mut self, line: &str) -> bool {
        match self.decks_parser.feed(line) {
            Some(DecksLogEvent::DeckReceived(deck)) => {
                self.upsert_library_deck(deck);
                true
            }
            Some(DecksLogEvent::Queued(ev)) => {
                self.upsert_library_deck(ev.deck.clone());
                self.queue_events.push(ev);
                // Clear stale manual override when the player queues a fresh deck
                self.manual_deck = None;
                true
            }
            None => false,
        }
    }

    /// Pre-load an existing `Decks.log` file at startup or session rotation.
    pub fn load_decks_log_text(&mut self, text: &str) {
        for line in text.lines() {
            self.feed_decks_line(line);
        }
    }

    /// Set a manually pasted deckstring (e.g. from the UI deck import popover).
    pub fn set_manual_deck_from_text(&mut self, input: &str) -> Option<PlayerDeck> {
        let (name, code) = extract_deckstring(input)?;
        let deck = PlayerDeck {
            name: name.unwrap_or_else(|| "Imported Deck".to_string()),
            deck_id: None,
            deckstring: code,
        };
        self.manual_deck = Some(deck.clone());
        Some(deck)
    }

    /// Add a reference opponent archetype decklist from pasted deckstring text.
    pub fn add_reference_archetype_from_text(
        &mut self,
        input: &str,
        db: &CardDatabase,
    ) -> Option<String> {
        let (name, code) = extract_deckstring(input)?;
        let label = name.unwrap_or_else(|| "Custom List".to_string());
        let arch = ReferenceArchetype::from_deckstring(label.clone(), &code, db)?;
        self.reference_archetypes.push(arch);
        Some(label)
    }

    /// Toggle manual cross-off for an opponent secret candidate.
    pub fn toggle_secret_ruled_out(&mut self, card_id: &str) {
        if !self.manually_ruled_out_secrets.remove(card_id) {
            self.manually_ruled_out_secrets.insert(card_id.to_string());
        }
    }

    fn upsert_library_deck(&mut self, deck: PlayerDeck) {
        if let Some(id) = deck.deck_id {
            if let Some(existing) = self.deck_library.iter_mut().find(|d| d.deck_id == Some(id)) {
                *existing = deck;
                return;
            }
        } else if let Some(existing) = self
            .deck_library
            .iter_mut()
            .find(|d| d.deckstring == deck.deckstring)
        {
            *existing = deck;
            return;
        }
        self.deck_library.push(deck);
    }

    /// Build a complete, immutable [`ConstructedSnapshot`] for the GTK4 overlay.
    #[must_use]
    pub fn snapshot(&self, db: &CardDatabase) -> ConstructedSnapshot {
        let Some(game) = self.engine.current_game() else {
            return ConstructedSnapshot {
                mode: self.current_mode.clone(),
                ..Default::default()
            };
        };

        if game.is_deckless_mode() || !self.current_mode.is_constructed() {
            return ConstructedSnapshot {
                active: false,
                mode: self.current_mode.clone(),
                ..Default::default()
            };
        }

        let own = self.own_account.as_deref();
        let spectated = game.is_spectated(own);

        let (active_deck, deck_source) = if let Some(ref manual) = self.manual_deck {
            (Some(manual), "manual")
        } else if let Some(queued) = pick_queued_deck(&self.queue_events, game) {
            (Some(queued), "Decks.log queue")
        } else if let Some(matched) = identify_deck_from_library(game, &self.deck_library, db, own)
        {
            (Some(matched), "Decks.log library")
        } else {
            (None, "none")
        };

        let view = compute_deck_view(game, active_deck, db, own);
        let local = game.local_player_id(own);
        let opp_id = local.and_then(|l| game.opponent_player_id(l));
        let secrets = opponent_secret_candidates(game, db, local, &self.manually_ruled_out_secrets);
        let counters = compute_counters(game, &view, db, own);
        let opponent_archetype = detect_archetype(
            game,
            opp_id,
            (!view.opponent_class.is_empty()).then_some(view.opponent_class.as_str()),
            &self.reference_archetypes,
        );

        let mut hover_pools = Vec::new();
        for cid in ["EDR_891", "EDR_892", "MIS_102"] {
            if let Some((label, entries)) = pool_for(game, db, cid, local) {
                if !entries.is_empty() {
                    hover_pools.push((cid.to_string(), label.to_string(), entries));
                }
            }
        }

        ConstructedSnapshot {
            active: !game.complete,
            mode: self.current_mode.clone(),
            turn_round: round_number(game.turns),
            turn_seconds: game.turn_seconds(),
            spectated,
            opponent_class_display: pretty_class_name(&view.opponent_class).to_string(),
            player_class_display: pretty_class_name(&view.player_class).to_string(),
            view,
            secrets,
            counters,
            opponent_archetype,
            deck_source: deck_source.to_string(),
            hover_pools,
        }
    }
}
