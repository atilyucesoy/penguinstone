//! Official Blizzard Hearthstone deckstring decoder (`AAE...`).
//!
//! Ported from Cairn's `deckstring.py` (MIT).
//! Format: base64-encoded unsigned LEB128 varint stream:
//! `[0, version=1, format, heroes..., 1x cards, 2x cards, Nx cards, optional 0x01 sideboards]`

use base64::{Engine as _, engine::general_purpose::STANDARD};
use thiserror::Error;

/// Hearthstone constructed deck format stored inside a deckstring.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeckFormat {
    Wild,
    Standard,
    Classic,
    Twist,
    Unknown(u64),
}

impl From<u64> for DeckFormat {
    fn from(v: u64) -> Self {
        match v {
            1 => Self::Wild,
            2 => Self::Standard,
            3 => Self::Classic,
            4 => Self::Twist,
            other => Self::Unknown(other),
        }
    }
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum DeckstringError {
    #[error("invalid base64: {0}")]
    InvalidBase64(String),
    #[error("unexpected end of stream while reading varint")]
    UnexpectedEof,
    #[error("varint overflow")]
    VarintOverflow,
    #[error("non-zero reserved header byte")]
    InvalidReservedByte,
    #[error("unsupported deckstring version: {0}")]
    UnsupportedVersion(u64),
}

/// Decoded Blizzard deckstring.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodedDeck {
    pub format: DeckFormat,
    /// Hero DBF IDs (usually 1).
    pub heroes: Vec<i32>,
    /// Main deck cards as `(dbf_id, count)`.
    pub cards: Vec<(i32, u32)>,
    /// Sideboard cards (E.T.C., Zilliax, etc.) as `(dbf_id, count, owner_dbf_id)`.
    pub sideboards: Vec<(i32, u32, i32)>,
}

impl DecodedDeck {
    /// Total number of cards in the main deck.
    #[must_use]
    pub fn size(&self) -> u32 {
        self.cards.iter().map(|&(_, c)| c).sum()
    }
}

struct Cursor<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Cursor<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }

    fn read_byte(&mut self) -> Option<u8> {
        let b = *self.data.get(self.pos)?;
        self.pos += 1;
        Some(b)
    }

    fn read_varint(&mut self) -> Result<u64, DeckstringError> {
        let mut result: u64 = 0;
        let mut shift: u32 = 0;
        loop {
            let byte = self.read_byte().ok_or(DeckstringError::UnexpectedEof)?;
            result |= u64::from(byte & 0x7F) << shift;
            if byte & 0x80 == 0 {
                return Ok(result);
            }
            shift += 7;
            if shift > 63 {
                return Err(DeckstringError::VarintOverflow);
            }
        }
    }
}

/// Decode a Blizzard base64 deckstring (e.g. `AAECA...` / `AAEBA...`).
pub fn decode_deckstring(deckstring: &str) -> Result<DecodedDeck, DeckstringError> {
    let trimmed = deckstring.trim();
    let raw = STANDARD
        .decode(trimmed)
        .map_err(|e| DeckstringError::InvalidBase64(e.to_string()))?;

    let mut cur = Cursor::new(&raw);

    if cur.read_varint()? != 0 {
        return Err(DeckstringError::InvalidReservedByte);
    }
    let version = cur.read_varint()?;
    if version != 1 {
        return Err(DeckstringError::UnsupportedVersion(version));
    }
    let format = DeckFormat::from(cur.read_varint()?);

    let hero_count = cur.read_varint()? as usize;
    let mut heroes = Vec::with_capacity(hero_count);
    for _ in 0..hero_count {
        heroes.push(cur.read_varint()? as i32);
    }

    let mut cards = Vec::new();
    for bucket in [1u32, 2, 3] {
        let n = cur.read_varint()? as usize;
        for _ in 0..n {
            let dbf_id = cur.read_varint()? as i32;
            let count = if bucket == 3 {
                cur.read_varint()? as u32
            } else {
                bucket
            };
            cards.push((dbf_id, count));
        }
    }

    let mut sideboards = Vec::new();
    if cur.read_byte() == Some(0x01) {
        for bucket in [1u32, 2, 3] {
            let n = cur.read_varint()? as usize;
            for _ in 0..n {
                let dbf_id = cur.read_varint()? as i32;
                let count = if bucket == 3 {
                    cur.read_varint()? as u32
                } else {
                    bucket
                };
                let owner = cur.read_varint()? as i32;
                sideboards.push((dbf_id, count, owner));
            }
        }
    }

    Ok(DecodedDeck {
        format,
        heroes,
        cards,
        sideboards,
    })
}

/// Extract a Blizzard deckstring from clipboard text (handles full Hearthstone
/// export blocks starting with `### Deck Name` as well as bare `AAE...` strings).
#[must_use]
pub fn extract_deckstring(input: &str) -> Option<(Option<String>, String)> {
    let mut name: Option<String> = None;
    for raw_line in input.lines() {
        let line = raw_line.trim();
        if let Some(rest) = line.strip_prefix("### ") {
            let n = rest.trim();
            if !n.is_empty() {
                name = Some(n.to_string());
            }
        } else if line.starts_with("AAE") && decode_deckstring(line).is_ok() {
            return Some((name, line.to_string()));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn encode_varint(mut v: u64, out: &mut Vec<u8>) {
        loop {
            let mut b = (v & 0x7F) as u8;
            v >>= 7;
            if v != 0 {
                b |= 0x80;
            }
            out.push(b);
            if v == 0 {
                break;
            }
        }
    }

    fn make_deckstring(
        fmt: u64,
        heroes: &[u64],
        ones: &[u64],
        twos: &[u64],
        many: &[(u64, u64)],
        sideboard_ones: &[(u64, u64)],
    ) -> String {
        let mut buf = Vec::new();
        encode_varint(0, &mut buf);
        encode_varint(1, &mut buf);
        encode_varint(fmt, &mut buf);
        encode_varint(heroes.len() as u64, &mut buf);
        for &h in heroes {
            encode_varint(h, &mut buf);
        }
        encode_varint(ones.len() as u64, &mut buf);
        for &c in ones {
            encode_varint(c, &mut buf);
        }
        encode_varint(twos.len() as u64, &mut buf);
        for &c in twos {
            encode_varint(c, &mut buf);
        }
        encode_varint(many.len() as u64, &mut buf);
        for &(c, n) in many {
            encode_varint(c, &mut buf);
            encode_varint(n, &mut buf);
        }
        if !sideboard_ones.is_empty() {
            buf.push(0x01);
            encode_varint(sideboard_ones.len() as u64, &mut buf);
            for &(c, owner) in sideboard_ones {
                encode_varint(c, &mut buf);
                encode_varint(owner, &mut buf);
            }
            encode_varint(0, &mut buf);
            encode_varint(0, &mut buf);
        }
        STANDARD.encode(buf)
    }

    #[test]
    fn decodes_standard_deck_with_sideboard() {
        let code = make_deckstring(
            2,
            &[813],
            &[1001, 90749],
            &[2002, 2003],
            &[(3003, 3)],
            &[(4001, 90749), (4002, 90749)],
        );
        let deck = decode_deckstring(&code).expect("valid deckstring");
        assert_eq!(deck.format, DeckFormat::Standard);
        assert_eq!(deck.heroes, vec![813]);
        assert_eq!(
            deck.cards,
            vec![(1001, 1), (90749, 1), (2002, 2), (2003, 2), (3003, 3)]
        );
        assert_eq!(deck.size(), 9);
        assert_eq!(deck.sideboards, vec![(4001, 1, 90749), (4002, 1, 90749)]);
    }

    #[test]
    fn rejects_corrupt_inputs() {
        assert!(matches!(
            decode_deckstring("not valid base64!!!"),
            Err(DeckstringError::InvalidBase64(_))
        ));
        // non-zero reserved byte
        let bad = STANDARD.encode([1u8, 1, 2]);
        assert_eq!(decode_deckstring(&bad), Err(DeckstringError::InvalidReservedByte));
        // unsupported version
        let bad_ver = STANDARD.encode([0u8, 2, 2]);
        assert_eq!(
            decode_deckstring(&bad_ver),
            Err(DeckstringError::UnsupportedVersion(2))
        );
    }

    #[test]
    fn extracts_from_full_hearthstone_export_block() {
        let code = make_deckstring(2, &[813], &[1001], &[2002], &[], &[]);
        let block = format!("### My Priest\n# Class: Priest\n# Format: Standard\n{code}\n");
        let (name, extracted) = extract_deckstring(&block).expect("extracted");
        assert_eq!(name.as_deref(), Some("My Priest"));
        assert_eq!(extracted, code);
    }
}
