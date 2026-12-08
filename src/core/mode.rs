//! Game mode classification for unified Battlegrounds + Constructed routing.

/// High-level Hearthstone game mode detected from `Power.log`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum GameMode {
    /// No active game (or game mode not yet known).
    #[default]
    None,
    /// Hearthstone Battlegrounds (Solo, Duos, Friendly, Tutorial).
    Battlegrounds { duos: bool },
    /// Deck-based Constructed / Arena / Brawl / Solo modes.
    Constructed {
        game_type: String,
        format_type: String,
    },
    /// Modes that neither use Battlegrounds nor Constructed decks (e.g. Mercenaries).
    Unsupported(String),
}

impl GameMode {
    /// Classify a Hearthstone `GameType` string (from `GameState.DebugPrintGame() - GameType=...`).
    #[must_use]
    pub fn from_game_type(game_type: &str, format_type: Option<&str>) -> Self {
        let gt = game_type.trim();
        if gt.is_empty() {
            return Self::None;
        }
        if gt.starts_with("GT_BATTLEGROUNDS") {
            let duos = gt.contains("DUO");
            return Self::Battlegrounds { duos };
        }
        if gt.starts_with("GT_MERCENARIES") {
            return Self::Unsupported(gt.to_string());
        }
        Self::Constructed {
            game_type: gt.to_string(),
            format_type: format_type.unwrap_or("").to_string(),
        }
    }

    /// Update the format type if currently in Constructed mode.
    pub fn set_format_type(&mut self, fmt: &str) {
        if let Self::Constructed { format_type, .. } = self {
            *format_type = fmt.trim().to_string();
        }
    }

    #[must_use]
    pub fn is_battlegrounds(&self) -> bool {
        matches!(self, Self::Battlegrounds { .. })
    }

    #[must_use]
    pub fn is_constructed(&self) -> bool {
        matches!(self, Self::Constructed { .. })
    }

    /// Short human-readable badge for the overlay control bar.
    #[must_use]
    pub fn short_badge(&self) -> &'static str {
        match self {
            Self::None => "IDLE",
            Self::Battlegrounds { duos: true } => "BG DUOS",
            Self::Battlegrounds { duos: false } => "BG",
            Self::Constructed {
                game_type,
                format_type,
            } => {
                if game_type == "GT_ARENA" {
                    "ARENA"
                } else if game_type == "GT_TAVERNBRAWL" {
                    "BRAWL"
                } else if game_type == "GT_VS_AI" {
                    "SOLO"
                } else {
                    match format_type.as_str() {
                        "FT_STANDARD" => "STD",
                        "FT_WILD" => "WILD",
                        "FT_TWIST" => "TWIST",
                        "FT_CLASSIC" => "CLASSIC",
                        _ => "DECK",
                    }
                }
            }
            Self::Unsupported(_) => "OTHER",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_battlegrounds_variants() {
        assert_eq!(
            GameMode::from_game_type("GT_BATTLEGROUNDS", None),
            GameMode::Battlegrounds { duos: false }
        );
        assert_eq!(
            GameMode::from_game_type("GT_BATTLEGROUNDS_DUO", None),
            GameMode::Battlegrounds { duos: true }
        );
        assert_eq!(
            GameMode::from_game_type("GT_BATTLEGROUNDS_FRIENDLY", None),
            GameMode::Battlegrounds { duos: false }
        );
    }

    #[test]
    fn classifies_constructed_and_mercenaries() {
        let mut mode = GameMode::from_game_type("GT_RANKED", None);
        assert!(mode.is_constructed());
        assert_eq!(mode.short_badge(), "DECK");
        mode.set_format_type("FT_STANDARD");
        assert_eq!(mode.short_badge(), "STD");

        let wild = GameMode::from_game_type("GT_RANKED", Some("FT_WILD"));
        assert_eq!(wild.short_badge(), "WILD");

        let arena = GameMode::from_game_type("GT_ARENA", None);
        assert_eq!(arena.short_badge(), "ARENA");

        let mercs = GameMode::from_game_type("GT_MERCENARIES_PVE", None);
        assert!(matches!(mercs, GameMode::Unsupported(_)));
    }
}
