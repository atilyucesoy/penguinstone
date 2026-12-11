//! HSGuru (`hsguru.com`) integration: deck URL / deckstring parsing,
//! card-by-card decklist comparison, and deep-link generation.

use std::collections::BTreeMap;
use std::time::Duration;

use crate::constructed::deckstring::{decode_deckstring, extract_deckstring};
use crate::core::mode::GameMode;
use crate::data::cards::CardDatabase;

/// One card difference between your active deck and an imported HSGuru / reference list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiffCard {
    pub dbf_id: i32,
    pub card_id: String,
    pub name: String,
    pub cost: i32,
    pub rarity: String,
    /// Positive count difference (`1` or `2`).
    pub count: u32,
}

/// Card-by-card comparison between your active deck and a reference HSGuru list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeckDiff {
    pub reference_name: String,
    pub reference_code: String,
    pub source_url: Option<String>,
    pub shared_count: u32,
    pub your_total: u32,
    pub reference_total: u32,
    /// Cards present in your deck (or extra copies) not in the HSGuru reference.
    pub only_in_yours: Vec<DiffCard>,
    /// Cards present in the HSGuru reference (or extra copies) missing from your deck.
    pub only_in_reference: Vec<DiffCard>,
}

impl DeckDiff {
    #[must_use]
    pub fn similarity_pct(&self) -> f64 {
        let denom = self.your_total.max(self.reference_total);
        if denom == 0 {
            0.0
        } else {
            (f64::from(self.shared_count) / f64::from(denom)) * 100.0
        }
    }
}

/// Result of resolving an HSGuru URL or raw deckstring input.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedHsGuruDeck {
    pub name: String,
    pub deckstring: String,
    pub source_url: Option<String>,
}

/// Minimal percent-encoder for putting a Blizzard deckstring into a query param.
#[must_use]
pub fn url_encode_component(input: &str) -> String {
    let mut out = String::with_capacity(input.len() + 16);
    for b in input.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char);
            }
            _ => {
                out.push('%');
                out.push_str(&format!("{b:02X}"));
            }
        }
    }
    out
}

/// Minimal percent-decoder for query parameters from HSGuru URLs.
#[must_use]
pub fn url_decode_component(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                if let Ok(v) = u8::from_str_radix(hex, 16) {
                    out.push(v);
                    i += 3;
                    continue;
                }
            }
        }
        if bytes[i] == b'+' {
            out.push(b' ');
        } else {
            out.push(bytes[i]);
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Build a direct HSGuru deckviewer URL for any Blizzard deckstring.
#[must_use]
pub fn hsguru_deck_url(deckstring: &str) -> String {
    format!(
        "https://www.hsguru.com/deckviewer?code={}",
        url_encode_component(deckstring.trim())
    )
}

/// Build an HSGuru meta URL filtered by Constructed format and optional class.
#[must_use]
pub fn hsguru_meta_url(mode: &GameMode, class_name: &str) -> String {
    let fmt = match mode {
        GameMode::Constructed { format_type, .. } => match format_type.as_str() {
            "FT_WILD" => "1",
            "FT_TWIST" => "4",
            _ => "2", // Standard default
        },
        _ => "2",
    };
    let cls = class_name.trim();
    if cls.is_empty() {
        format!("https://www.hsguru.com/meta?format={fmt}")
    } else {
        format!(
            "https://www.hsguru.com/meta?format={fmt}&player_class={}",
            url_encode_component(cls)
        )
    }
}

/// Extract a Blizzard deckstring directly from an HSGuru URL (`?code=...`,
/// `/deck/<code_or_slug>`) or raw Hearthstone deckstring/export block without
/// making any network requests.
#[must_use]
pub fn extract_deck_offline(input: &str) -> Option<ResolvedHsGuruDeck> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return None;
    }

    let is_url = trimmed.starts_with("http://") || trimmed.starts_with("https://");
    let source_url = is_url.then(|| trimmed.to_string());

    // 1. Check query params like `?code=AAECA...` or `&deck=AAECA...`
    if let Some((_, query)) = trimmed.split_once('?') {
        let query = query.split('#').next().unwrap_or(query);
        for pair in query.split('&') {
            let Some((k, v)) = pair.split_once('=') else {
                continue;
            };
            if matches!(k, "code" | "deck" | "deckstring") {
                let decoded = url_decode_component(v);
                if let Some((name, code)) = extract_deckstring(&decoded) {
                    return Some(ResolvedHsGuruDeck {
                        name: name.unwrap_or_else(|| "HSGuru Deck".to_string()),
                        deckstring: code,
                        source_url,
                    });
                }
            }
        }
    }

    // 2. Check URL path segments (e.g. `https://www.hsguru.com/deck/AAECA...`)
    if is_url {
        let path_part = trimmed.split('?').next().unwrap_or(trimmed);
        for seg in path_part.split('/') {
            let decoded = url_decode_component(seg);
            if let Some((_, code)) = extract_deckstring(&decoded) {
                return Some(ResolvedHsGuruDeck {
                    name: "HSGuru Deck".to_string(),
                    deckstring: code,
                    source_url,
                });
            }
        }
        return None;
    }

    // 3. Raw deckstring or full Hearthstone export text
    let (name, code) = extract_deckstring(trimmed)?;
    Some(ResolvedHsGuruDeck {
        name: name.unwrap_or_else(|| "Imported Deck".to_string()),
        deckstring: code,
        source_url: None,
    })
}

/// Resolve an HSGuru URL (fetching the page if it uses a numeric/short deck ID
/// like `https://www.hsguru.com/deck/12345`) or decode a raw deckstring directly.
pub async fn resolve_hsguru_input(input: &str) -> Result<ResolvedHsGuruDeck, String> {
    if let Some(local) = extract_deck_offline(input) {
        return Ok(local);
    }

    let trimmed = input.trim();
    if !(trimmed.starts_with("https://") || trimmed.starts_with("http://")) {
        return Err("Clipboard does not contain a valid deckstring or HSGuru URL.".to_string());
    }
    let host_ok = trimmed.contains("hsguru.com/") || trimmed.contains("d0nkey.top/");
    if !host_ok {
        return Err("Unsupported URL — paste an hsguru.com deck URL or a Blizzard deckstring.".to_string());
    }

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .user_agent("PenguinStone/0.1 (Linux Hearthstone Tracker)")
        .build()
        .map_err(|e| format!("HTTP client error: {e}"))?;

    let resp = client
        .get(trimmed)
        .send()
        .await
        .map_err(|e| format!("Failed to reach HSGuru: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("HSGuru returned HTTP {}", resp.status().as_u16()));
    }
    let body = resp
        .text()
        .await
        .map_err(|e| format!("Failed to read HSGuru page: {e}"))?;

    extract_deck_from_html(&body, trimmed).ok_or_else(|| {
        "No deckstring found on that HSGuru page — copy the deck code directly from HSGuru."
            .to_string()
    })
}

/// Scan fetched HSGuru HTML/JSON for a valid Blizzard deckstring (`AAE...`) and `<title>`.
#[must_use]
pub fn extract_deck_from_html(html: &str, url: &str) -> Option<ResolvedHsGuruDeck> {
    let title = extract_html_title(html)
        .map(|t| {
            t.split(" - ")
                .next()
                .unwrap_or(&t)
                .trim()
                .to_string()
        })
        .filter(|t| !t.is_empty())
        .unwrap_or_else(|| "HSGuru Deck".to_string());

    // Look for `AAE` base64 tokens anywhere in the payload (JSON attrs, copy buttons, query links)
    let bytes = html.as_bytes();
    let mut i = 0;
    while i + 20 < bytes.len() {
        if &bytes[i..i + 3] == b"AAE" {
            let start = i;
            let mut end = i + 3;
            while end < bytes.len() {
                let c = bytes[end];
                if c.is_ascii_alphanumeric() || matches!(c, b'+' | b'/' | b'=') {
                    end += 1;
                } else {
                    break;
                }
            }
            let candidate = &html[start..end];
            if candidate.len() >= 20 && decode_deckstring(candidate).is_ok() {
                return Some(ResolvedHsGuruDeck {
                    name: title,
                    deckstring: candidate.to_string(),
                    source_url: Some(url.to_string()),
                });
            }
            i = end;
        } else {
            i += 1;
        }
    }
    None
}

fn extract_html_title(html: &str) -> Option<String> {
    let lower = html.to_ascii_lowercase();
    let start = lower.find("<title>")? + 7;
    let end = lower[start..].find("</title>")? + start;
    Some(html[start..end].trim().to_string())
}

/// Compare your active deckstring against a reference HSGuru/imported deckstring.
pub fn compare_decklists(
    your_deckstring: &str,
    reference: &ResolvedHsGuruDeck,
    db: &CardDatabase,
) -> Result<DeckDiff, String> {
    let ref_decoded = decode_deckstring(&reference.deckstring)
        .map_err(|e| format!("Invalid HSGuru deckstring: {e}"))?;

    let your_decoded = if your_deckstring.trim().is_empty() {
        None
    } else {
        decode_deckstring(your_deckstring).ok()
    };

    let mut your_map: BTreeMap<i32, u32> = BTreeMap::new();
    let mut your_total = 0u32;
    if let Some(ref y) = your_decoded {
        for &(dbf, cnt) in &y.cards {
            *your_map.entry(dbf).or_insert(0) += cnt;
            your_total += cnt;
        }
    }

    let mut ref_map: BTreeMap<i32, u32> = BTreeMap::new();
    let mut ref_total = 0u32;
    for &(dbf, cnt) in &ref_decoded.cards {
        *ref_map.entry(dbf).or_insert(0) += cnt;
        ref_total += cnt;
    }

    let mut shared_count = 0u32;
    let mut only_in_yours = Vec::new();
    let mut only_in_reference = Vec::new();

    let mut all_ids: Vec<i32> = your_map.keys().chain(ref_map.keys()).copied().collect();
    all_ids.sort_unstable();
    all_ids.dedup();

    for dbf_id in all_ids {
        let yc = your_map.get(&dbf_id).copied().unwrap_or(0);
        let rc = ref_map.get(&dbf_id).copied().unwrap_or(0);
        let common = yc.min(rc);
        shared_count += common;
        if yc > rc {
            only_in_yours.push(make_diff_card(dbf_id, yc - rc, db));
        } else if rc > yc {
            only_in_reference.push(make_diff_card(dbf_id, rc - yc, db));
        }
    }

    let sort_cards = |list: &mut Vec<DiffCard>| {
        list.sort_by(|a, b| a.cost.cmp(&b.cost).then_with(|| a.name.cmp(&b.name)));
    };
    sort_cards(&mut only_in_yours);
    sort_cards(&mut only_in_reference);

    Ok(DeckDiff {
        reference_name: reference.name.clone(),
        reference_code: reference.deckstring.clone(),
        source_url: reference.source_url.clone(),
        shared_count,
        your_total,
        reference_total: ref_total,
        only_in_yours,
        only_in_reference,
    })
}

fn make_diff_card(dbf_id: i32, count: u32, db: &CardDatabase) -> DiffCard {
    if let Some(info) = db.get_by_dbf_id(dbf_id) {
        DiffCard {
            dbf_id,
            card_id: info.card_id.clone(),
            name: info.name.clone(),
            cost: info.cost.unwrap_or(0),
            rarity: info.rarity.clone(),
            count,
        }
    } else {
        DiffCard {
            dbf_id,
            card_id: String::new(),
            name: format!("Card #{dbf_id}"),
            cost: 0,
            rarity: String::new(),
            count,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::{Engine as _, engine::general_purpose::STANDARD};

    fn push_varint(buf: &mut Vec<u8>, mut v: u64) {
        loop {
            let mut b = (v & 0x7F) as u8;
            v >>= 7;
            if v != 0 {
                b |= 0x80;
            }
            buf.push(b);
            if v == 0 {
                break;
            }
        }
    }

    fn make_test_deckstring(cards_1x: &[u64], cards_2x: &[u64]) -> String {
        let mut buf = Vec::new();
        push_varint(&mut buf, 0);
        push_varint(&mut buf, 1); // version
        push_varint(&mut buf, 2); // standard
        push_varint(&mut buf, 1); // 1 hero
        push_varint(&mut buf, 930); // Valeera
        push_varint(&mut buf, cards_1x.len() as u64);
        for &c in cards_1x {
            push_varint(&mut buf, c);
        }
        push_varint(&mut buf, cards_2x.len() as u64);
        for &c in cards_2x {
            push_varint(&mut buf, c);
        }
        push_varint(&mut buf, 0); // Nx
        STANDARD.encode(buf)
    }

    #[test]
    fn parses_hsguru_deckviewer_url_and_builds_links() {
        let code = make_test_deckstring(&[1001, 1002], &[2001, 2002, 2003, 2004, 2005]);
        let url = hsguru_deck_url(&code);
        assert!(url.starts_with("https://www.hsguru.com/deckviewer?code="));

        let parsed = extract_deck_offline(&url).expect("should extract from query url");
        assert_eq!(parsed.deckstring, code);
        assert_eq!(parsed.source_url.as_deref(), Some(url.as_str()));

        let meta = hsguru_meta_url(
            &GameMode::Constructed {
                game_type: "GT_RANKED".into(),
                format_type: "FT_STANDARD".into(),
            },
            "Rogue",
        );
        assert_eq!(meta, "https://www.hsguru.com/meta?format=2&player_class=Rogue");
    }

    #[test]
    fn extracts_deckstring_from_hsguru_html() {
        let code = make_test_deckstring(&[1001, 1002, 1003], &[2001, 2002, 2003, 2004, 2005]);
        let html = format!(
            "<html><head><title>Cycle Rogue - HSGuru</title></head><body><button data-code=\"{code}\">Copy</button></body></html>"
        );
        let resolved = extract_deck_from_html(&html, "https://www.hsguru.com/deck/999").unwrap();
        assert_eq!(resolved.name, "Cycle Rogue");
        assert_eq!(resolved.deckstring, code);
    }

    #[test]
    fn compares_decklists_accurately() {
        let yours = make_test_deckstring(&[1001, 1002], &[2001, 2002]);
        let hsguru_code = make_test_deckstring(&[1001, 1003], &[2001, 2003]);
        let resolved = ResolvedHsGuruDeck {
            name: "HSGuru Top List".into(),
            deckstring: hsguru_code,
            source_url: None,
        };
        let db = CardDatabase::new();
        let diff = compare_decklists(&yours, &resolved, &db).unwrap();
        assert_eq!(diff.your_total, 6);
        assert_eq!(diff.reference_total, 6);
        assert_eq!(diff.shared_count, 3); // 1001 (1x) + 2001 (2x)
        assert!((diff.similarity_pct() - 50.0).abs() < 0.01);
        assert_eq!(diff.only_in_yours.len(), 2); // 1002 (1x), 2002 (2x)
        assert_eq!(diff.only_in_reference.len(), 2); // 1003 (1x), 2003 (2x)
    }
}
