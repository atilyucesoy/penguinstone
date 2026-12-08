//! Parser for Hearthstone's `Decks.log`.
//!
//! Ported from Cairn's `decks_log.py` (MIT).
//! Reads both the player's deck library (`Deck Contents Received:`) and
//! timestamped queue events (`Finding Game With Deck:`).

use std::collections::HashMap;
use std::path::Path;

use lazy_static::lazy_static;
use regex::Regex;

/// A player deck parsed from `Decks.log` or manually imported.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlayerDeck {
    pub name: String,
    pub deck_id: Option<i64>,
    pub deckstring: String,
}

/// Timestamped `Finding Game With Deck:` block — identifies the exact deck queued.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueueEvent {
    /// Timestamp (`HH:MM:SS.fffffff`) as written in `Decks.log`.
    pub ts: String,
    pub deck: PlayerDeck,
}

lazy_static! {
    static ref TS_LINE_RE: Regex =
        Regex::new(r"^[IDWE]\s+([\d:.]+)\s+(.*)$").expect("valid Decks.log regex");
}

/// Parse all known player decks (`Deck Contents Received:` blocks) from `Decks.log`.
/// When the same Deck ID appears multiple times, the latest definition wins.
#[must_use]
pub fn parse_decks_log(text: &str) -> Vec<PlayerDeck> {
    let mut decks: HashMap<String, PlayerDeck> = HashMap::new();
    let mut order: Vec<String> = Vec::new();
    let mut current_name: Option<String> = None;
    let mut current_id: Option<i64> = None;

    for raw_line in text.lines() {
        let Some(caps) = TS_LINE_RE.captures(raw_line.trim()) else {
            continue;
        };
        let payload = caps[2].trim();

        if let Some(name) = payload.strip_prefix("### ") {
            current_name = Some(name.trim().to_string());
            current_id = None;
        } else if let Some(rest) = payload.strip_prefix("# Deck ID:") {
            current_id = rest.trim().parse::<i64>().ok();
        } else if payload.starts_with("AAE") {
            if let Some(name) = current_name.take() {
                let key = current_id
                    .map(|id| id.to_string())
                    .unwrap_or_else(|| payload.to_string());
                if !decks.contains_key(&key) {
                    order.push(key.clone());
                }
                decks.insert(
                    key,
                    PlayerDeck {
                        name,
                        deck_id: current_id.take(),
                        deckstring: payload.to_string(),
                    },
                );
            }
        }
    }

    order
        .into_iter()
        .filter_map(|k| decks.remove(&k))
        .collect()
}

/// Read and parse `Decks.log` from disk (lossy UTF-8).
pub fn read_decks_log(path: &Path) -> std::io::Result<Vec<PlayerDeck>> {
    let bytes = std::fs::read(path)?;
    let text = String::from_utf8_lossy(&bytes);
    Ok(parse_decks_log(&text))
}

/// Incremental parser for live `Decks.log` tailing.
/// Tracks both `Finding Game With Deck:` queue events and `Deck Contents Received:` entries.
#[derive(Debug, Default)]
pub struct DecksLogParser {
    armed_queue: bool,
    queue_ts: Option<String>,
    current_name: Option<String>,
    current_id: Option<i64>,
}

/// Events produced by [`DecksLogParser::feed`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DecksLogEvent {
    DeckReceived(PlayerDeck),
    Queued(QueueEvent),
}

impl DecksLogParser {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn feed(&mut self, raw_line: &str) -> Option<DecksLogEvent> {
        let caps = TS_LINE_RE.captures(raw_line.trim())?;
        let ts = caps[1].to_string();
        let payload = caps[2].trim();

        if payload.starts_with("Finding Game With Deck") {
            self.armed_queue = true;
            self.queue_ts = Some(ts);
            self.current_name = None;
            self.current_id = None;
            return None;
        }
        if payload.starts_with("Deck Contents Received") {
            self.armed_queue = false;
            self.queue_ts = None;
            self.current_name = None;
            self.current_id = None;
            return None;
        }

        if let Some(name) = payload.strip_prefix("### ") {
            self.current_name = Some(name.trim().to_string());
            self.current_id = None;
            return None;
        }
        if let Some(rest) = payload.strip_prefix("# Deck ID:") {
            self.current_id = rest.trim().parse::<i64>().ok();
            return None;
        }
        if payload.starts_with("AAE") {
            if let Some(name) = self.current_name.take() {
                let deck = PlayerDeck {
                    name,
                    deck_id: self.current_id.take(),
                    deckstring: payload.to_string(),
                };
                if self.armed_queue {
                    self.armed_queue = false;
                    let q_ts = self.queue_ts.take().unwrap_or(ts);
                    return Some(DecksLogEvent::Queued(QueueEvent { ts: q_ts, deck }));
                }
                return Some(DecksLogEvent::DeckReceived(deck));
            }
        } else if self.armed_queue {
            // Block interrupted by another log line
            self.armed_queue = false;
            self.queue_ts = None;
        }

        None
    }
}

/// Convenience helper: parse all `Finding Game With Deck:` events from a full `Decks.log`.
#[must_use]
pub fn parse_queue_events(text: &str) -> Vec<QueueEvent> {
    let mut parser = DecksLogParser::new();
    let mut events = Vec::new();
    for line in text.lines() {
        if let Some(DecksLogEvent::Queued(ev)) = parser.feed(line) {
            events.push(ev);
        }
    }
    events
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "\
I 23:37:45.8505768 Deck Contents Received:
I 23:37:45.8505768 ### Thief Priest
I 23:37:45.8505768 # Deck ID: 2174489721
I 23:37:45.8505768 AAECAa0GAAACAA==
I 23:38:01.1000000 Finding Game With Deck:
I 23:38:01.1000001 ### Thief Priest
I 23:38:01.1000002 # Deck ID: 2174489721
I 23:38:01.1000003 AAECAa0GAAACAA==
";

    #[test]
    fn parses_decks_and_queue_events() {
        let decks = parse_decks_log(SAMPLE);
        assert_eq!(decks.len(), 1);
        assert_eq!(decks[0].name, "Thief Priest");
        assert_eq!(decks[0].deck_id, Some(2174489721));
        assert_eq!(decks[0].deckstring, "AAECAa0GAAACAA==");

        let queued = parse_queue_events(SAMPLE);
        assert_eq!(queued.len(), 1);
        assert_eq!(queued[0].ts, "23:38:01.1000000");
        assert_eq!(queued[0].deck.name, "Thief Priest");
    }
}
