//! Stable per-game identifier helpers.
//!
//! Extracted from the former `screen_capture` module when the screenshot
//! opponent-board pipeline was replaced by log-derived board snapshots.
//! The game id is *not* a screenshot concern anymore — it keys SQLite
//! opponent-board history and session bookkeeping — but the parsing rules
//! are unchanged (timestamp from the `CREATE_GAME` log line).

use std::time::{SystemTime, UNIX_EPOCH};

/// Helper function to determine if a year is a leap year.
fn is_leap_year(year: u64) -> bool {
    (year.is_multiple_of(4) && !year.is_multiple_of(100)) || year.is_multiple_of(400)
}

/// Generates a unique game ID based on the current timestamp.
/// This is used as a fallback when log timestamp parsing fails.
#[must_use]
pub fn generate_game_id() -> String {
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);

    format!("game_{}", timestamp)
}

/// Parses a game ID from a Power.log timestamp.
///
/// Log lines have the format: `D HH:MM:SS.mmmmmmm ...`
/// This extracts the timestamp and combines it with the provided date
/// to create a unique game identifier that is stable across tracker restarts.
///
/// # Arguments
/// * `log_line` - A line from Power.log containing a timestamp
/// * `date` - The date string in YYYYMMDD format (e.g., "20260216")
///
/// # Returns
/// A game ID in format `game_<YYYYMMDD>_<HHMMSS>_<mmm>`, or None if parsing fails.
///
/// # Example
/// ```
/// use penguinstone::services::game_id::parse_game_id_from_log_timestamp;
/// let line = "D 12:34:56.7890123 PowerTaskList.DebugPrintPower() - CREATE_GAME";
/// let game_id = parse_game_id_from_log_timestamp(line, "20260216");
/// assert_eq!(game_id, Some("game_20260216_123456_789".to_string()));
/// ```
#[must_use]
pub fn parse_game_id_from_log_timestamp(log_line: &str, date: &str) -> Option<String> {
    // Log format: "D HH:MM:SS.mmmmmmm ..."
    // We need at least "D HH:MM:SS.mmm" = 15 characters
    if log_line.len() < 15 {
        return None;
    }

    // Check for the "D " prefix
    if !log_line.starts_with("D ") {
        return None;
    }

    // Extract timestamp portion: "HH:MM:SS.mmmmmmm"
    let timestamp_part = &log_line[2..];

    // Find the space after the timestamp
    let space_pos = timestamp_part.find(' ')?;
    let timestamp = &timestamp_part[..space_pos];

    // Parse HH:MM:SS.m[mm...]
    // Expected format: "12:34:56.7890123" (at least "12:34:56.7" = 10 chars)
    if timestamp.len() < 10 {
        return None;
    }

    // Validate format: check for colons and dot
    if timestamp.chars().nth(2) != Some(':')
        || timestamp.chars().nth(5) != Some(':')
        || timestamp.chars().nth(8) != Some('.')
    {
        return None;
    }

    // Extract components
    let hours = &timestamp[0..2];
    let minutes = &timestamp[3..5];
    let seconds = &timestamp[6..8];
    let millis = &timestamp[9..12.min(timestamp.len())];

    // Validate that components are numeric
    if !hours.chars().all(|c| c.is_ascii_digit())
        || !minutes.chars().all(|c| c.is_ascii_digit())
        || !seconds.chars().all(|c| c.is_ascii_digit())
        || !millis.chars().all(|c| c.is_ascii_digit())
    {
        return None;
    }

    // Pad millis to 3 digits if shorter
    let millis_padded = format!("{:0<3}", millis);

    Some(format!(
        "game_{}_{}{}{}_{}",
        date,
        hours,
        minutes,
        seconds,
        &millis_padded[..3]
    ))
}

/// Gets the current date as YYYYMMDD string for game ID generation.
#[must_use]
pub fn get_current_date() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);

    // Simple date calculation (not accounting for leap seconds, but good enough)
    let days = secs / 86400;
    let mut year = 1970;
    let mut remaining_days = days;

    loop {
        let days_in_year = if is_leap_year(year) { 366 } else { 365 };
        if remaining_days < days_in_year {
            break;
        }
        remaining_days -= days_in_year;
        year += 1;
    }

    let mut month = 1u32;
    let days_in_months = if is_leap_year(year) {
        [31, 29, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31]
    } else {
        [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31]
    };

    for days_in_month in days_in_months {
        if remaining_days < days_in_month {
            break;
        }
        remaining_days -= days_in_month;
        month += 1;
    }

    let day = remaining_days + 1; // 1-indexed

    format!("{:04}{:02}{:02}", year, month, day)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_generate_game_id() {
        let id1 = generate_game_id();
        let id2 = generate_game_id();

        // IDs should start with "game_"
        assert!(id1.starts_with("game_"));
        assert!(id2.starts_with("game_"));

        // IDs should be unique (different timestamps)
        // Note: in fast tests they might be the same millisecond, so just check format
        assert!(id1.len() > 5);
    }

    #[test]
    fn test_parse_game_id_from_log_timestamp_valid() {
        let line = "D 12:34:56.7890123 PowerTaskList.DebugPrintPower() - CREATE_GAME";
        let game_id = parse_game_id_from_log_timestamp(line, "20260216");
        assert_eq!(game_id, Some("game_20260216_123456_789".to_string()));
    }

    #[test]
    fn test_parse_game_id_from_log_timestamp_different_time() {
        let line = "D 09:05:01.1234567 PowerTaskList.DebugPrintPower() - TAG_CHANGE";
        let game_id = parse_game_id_from_log_timestamp(line, "20260101");
        assert_eq!(game_id, Some("game_20260101_090501_123".to_string()));
    }

    #[test]
    fn test_parse_game_id_from_log_timestamp_short_millis() {
        // Some log lines might have fewer decimal places
        let line = "D 23:59:59.12 PowerTaskList.DebugPrintPower()";
        let game_id = parse_game_id_from_log_timestamp(line, "20251231");
        assert_eq!(game_id, Some("game_20251231_235959_120".to_string()));
    }

    #[test]
    fn test_parse_game_id_from_log_timestamp_invalid_prefix() {
        let line = "W 12:34:56.7890123 Some warning";
        assert!(parse_game_id_from_log_timestamp(line, "20260216").is_none());
    }

    #[test]
    fn test_parse_game_id_from_log_timestamp_too_short() {
        assert!(parse_game_id_from_log_timestamp("D 12:34", "20260216").is_none());
    }

    #[test]
    fn test_parse_game_id_from_log_timestamp_malformed() {
        let line = "D 12-34-56.789 Something";
        assert!(parse_game_id_from_log_timestamp(line, "20260216").is_none());
    }

    #[test]
    fn test_parse_game_id_from_log_timestamp_empty() {
        assert!(parse_game_id_from_log_timestamp("", "20260216").is_none());
    }

    #[test]
    fn test_get_current_date_format() {
        let date = get_current_date();
        // Should be 8 characters: YYYYMMDD
        assert_eq!(date.len(), 8);
        // Should be all digits
        assert!(date.chars().all(|c| c.is_ascii_digit()));
        // Year should be reasonable (2020+)
        let year: u32 = date[0..4].parse().unwrap();
        assert!(year >= 2020);
    }
}
