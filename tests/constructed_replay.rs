//! Deterministic replay integration tests against real anonymized `Power.log`
//! and `Decks.log` fixtures from Cairn (MIT).

use std::collections::HashMap;
use std::path::PathBuf;
use std::process::Command;

use penguinstone::constructed::ConstructedTracker;
use penguinstone::constructed::deck_view::{
    compute_deck_view, opponent_class, pick_queued_deck,
};
use penguinstone::constructed::decks_log::parse_queue_events;
use penguinstone::constructed::edge_cases::HARDCODED_CARDS;
use penguinstone::constructed::edge_cases::counters::{CounterGroup, CounterKind, compute_counters};
use penguinstone::constructed::power_log::PowerLogParser;
use penguinstone::constructed::state::{
    ConstructedEngine, ConstructedEntity, ConstructedEvent, ConstructedGame,
};
use penguinstone::core::mode::GameMode;
use penguinstone::data::cards::{CardDatabase, CardInfo};

fn fixtures_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/cairn")
}

fn read_fixture_power_log(folder: &str) -> String {
    let dir = fixtures_dir().join(folder);
    let plain = dir.join("Power.log");
    if plain.is_file() {
        return std::fs::read_to_string(plain).expect("read Power.log");
    }
    let gz = dir.join("Power.log.gz");
    assert!(gz.is_file(), "Missing fixture {:?}", gz);
    let out = Command::new("gzip")
        .args(["-dc", gz.to_str().unwrap()])
        .output()
        .expect("run gzip -dc");
    assert!(out.status.success(), "gzip -dc failed on {:?}", gz);
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn replay_fixture(folder: &str) -> Vec<ConstructedGame> {
    let text = read_fixture_power_log(folder);
    let mut parser = PowerLogParser::new();
    let mut engine = ConstructedEngine::new();
    for line in text.lines() {
        engine.feed(parser.feed(line));
    }
    engine.feed(parser.flush());
    engine.games
}

fn minimal_constructed_db() -> CardDatabase {
    let mut db = CardDatabase::default();
    let heroes = [
        ("HERO_09", 813, "Anduin Wrynn", "PRIEST"),
        ("HERO_09a", 41887, "Tyrande Whisperwind", "PRIEST"),
        ("HERO_09b", 57761, "Madame Lazul", "PRIEST"),
        ("HERO_09c", 60354, "King Anduin", "PRIEST"),
        ("HERO_03", 930, "Valeera Sanguinar", "ROGUE"),
        ("HERO_03a", 40195, "Maiev Shadowsong", "ROGUE"),
        ("HERO_05", 31, "Rexxar", "HUNTER"),
        ("HERO_07", 893, "Gul'dan", "WARLOCK"),
    ];
    for (cid, dbf, name, cls) in heroes {
        db.insert_card(CardInfo {
            card_id: cid.into(),
            dbf_id: dbf,
            name: name.into(),
            card_type: "HERO".into(),
            card_class: cls.into(),
            ..Default::default()
        });
    }
    // Add hero skin variants observed in real fixtures
    for suffix in ["ak", "al", "am", "an", "ao", "ap", "aq", "ar", "as", "at", "au", "av", "aw", "ax", "ay", "az", "ba", "bb", "bc", "bd", "be", "bf", "bg", "bh", "bi", "bj", "bk", "bl", "bm", "bn", "bo", "bp", "bq", "br", "bs", "bt", "bu", "bv", "bw", "bx", "by", "bz"] {
        db.insert_card(CardInfo {
            card_id: format!("HERO_09{suffix}"),
            dbf_id: 90000 + suffix.as_bytes()[0] as i32 * 100 + suffix.as_bytes()[1] as i32,
            name: "Priest Hero".into(),
            card_type: "HERO".into(),
            card_class: "PRIEST".into(),
            ..Default::default()
        });
        db.insert_card(CardInfo {
            card_id: format!("HERO_03{suffix}"),
            dbf_id: 95000 + suffix.as_bytes()[0] as i32 * 100 + suffix.as_bytes()[1] as i32,
            name: "Rogue Hero".into(),
            card_type: "HERO".into(),
            card_class: "ROGUE".into(),
            ..Default::default()
        });
    }
    db.insert_card(CardInfo {
        card_id: "JAIL_430".into(),
        dbf_id: 110001,
        name: "Soulbreaker Azalina".into(),
        card_type: "MINION".into(),
        card_class: "PRIEST".into(),
        cost: Some(6),
        rarity: "LEGENDARY".into(),
        ..Default::default()
    });
    db.insert_card(CardInfo {
        card_id: "CATA_560".into(),
        dbf_id: 110002,
        name: "Tol'vir Confrontation".into(),
        card_type: "SPELL".into(),
        card_class: "HUNTER".into(),
        cost: Some(4),
        rarity: "EPIC".into(),
        ..Default::default()
    });
    db.insert_card(CardInfo {
        card_id: "CORE_AT_029".into(),
        dbf_id: 110003,
        name: "Buccaneer".into(),
        card_type: "MINION".into(),
        card_class: "ROGUE".into(),
        cost: Some(1),
        rarity: "COMMON".into(),
        ..Default::default()
    });
    db.insert_card(CardInfo {
        card_id: "CORE_AT_055".into(),
        dbf_id: 110004,
        name: "Flash Heal".into(),
        card_type: "SPELL".into(),
        card_class: "PRIEST".into(),
        cost: Some(1),
        rarity: "COMMON".into(),
        ..Default::default()
    });
    db.insert_card(CardInfo {
        card_id: "CORE_AT_064".into(),
        dbf_id: 110005,
        name: "Bash".into(),
        card_type: "SPELL".into(),
        card_class: "WARRIOR".into(),
        cost: Some(2),
        rarity: "COMMON".into(),
        ..Default::default()
    });
    db
}

#[test]
fn replays_2026_08_01_three_ranked_standard_games() {
    let games = replay_fixture("Hearthstone_2026_08_01_00_06_06");
    assert_eq!(games.len(), 3);

    for game in &games {
        assert_eq!(game.game_type.as_deref(), Some("GT_RANKED"));
        assert_eq!(game.format_type.as_deref(), Some("FT_STANDARD"));

        let local = game.local_player_id(None).expect("local player identified");
        assert_ne!(
            game.player_names.get(&local).map(String::as_str),
            Some("UNKNOWN HUMAN PLAYER")
        );
        let hero = game.hero_card_id(local).expect("hero identified");
        assert!(hero.starts_with("HERO_09"), "unexpected hero: {hero}");
    }

    // Game 3 was truncated mid-mulligan in the real log — must parse without panicking
    let complete_flags: Vec<bool> = games.iter().map(|g| g.complete).collect();
    assert_eq!(complete_flags, vec![true, true, false]);

    // Ground truth from Cairn's test_fixture_replay.py: Win then Loss
    let local_result = |g: &ConstructedGame| -> Option<String> {
        let local = g.local_player_id(None)?;
        let name = g.player_names.get(&local)?;
        g.results.get(name).cloned()
    };
    assert_eq!(local_result(&games[0]).as_deref(), Some("WON"));
    assert_eq!(local_result(&games[1]).as_deref(), Some("LOST"));

    for g in games.iter().filter(|g| g.complete) {
        let local = g.local_player_id(None).unwrap();
        let draws = g
            .events
            .iter()
            .filter(|ev| {
                matches!(
                    ev,
                    ConstructedEvent::Draw {
                        player_id: Some(p),
                        during_mulligan: false,
                        ..
                    } if *p == local
                )
            })
            .count();
        assert!((3..=60).contains(&draws), "unexpected draw count: {draws}");
    }
}

#[test]
fn replays_2026_08_01_azalina_rogue_zone_truth_and_counters() {
    let folder = "Hearthstone_2026_08_01_19_09_13";
    let decks = fixtures_dir().join(folder).join("Decks.log");
    assert!(decks.is_file());

    let games = replay_fixture(folder);
    assert_eq!(games.len(), 1);
    let game = &games[0];

    let decks_text = std::fs::read_to_string(&decks).unwrap();
    let queue = parse_queue_events(&decks_text);
    let picked = pick_queued_deck(&queue, game);
    assert!(picked.is_some(), "queued deck should be picked from Decks.log");

    // Register the exact hero card IDs seen in this fixture so opponent_class resolves offline
    let mut db = minimal_constructed_db();
    for ent in game.entities.values() {
        if let Some(ref cid) = ent.card_id {
            if cid.starts_with("HERO_03") && db.get_by_card_id(cid).is_none() {
                db.insert_card(CardInfo {
                    card_id: cid.clone(),
                    dbf_id: 99003,
                    name: "Rogue Hero".into(),
                    card_type: "HERO".into(),
                    card_class: "ROGUE".into(),
                    ..Default::default()
                });
            }
            if cid.starts_with("HERO_09") && db.get_by_card_id(cid).is_none() {
                db.insert_card(CardInfo {
                    card_id: cid.clone(),
                    dbf_id: 99009,
                    name: "Priest Hero".into(),
                    card_type: "HERO".into(),
                    card_class: "PRIEST".into(),
                    ..Default::default()
                });
            }
        }
    }

    let view = compute_deck_view(game, picked, &db, None);

    // Ground truth from Cairn's test_azalina_fixture.py:
    // 28 entities remain in deck at end of game (zone-truth including Azalina copies)
    assert_eq!(view.remaining_total, 28);

    // Unknown Azalina deck copies must be grouped (>= 10 in one group)
    let max_unknown_entry = view
        .entries
        .iter()
        .filter(|e| !e.known)
        .map(|e| e.count)
        .max()
        .unwrap_or(0);
    assert!(
        max_unknown_entry >= 10,
        "expected >= 10 grouped Azalina entries, got {max_unknown_entry}"
    );

    assert_eq!(opponent_class(game, &db, None).as_deref(), Some("ROGUE"));

    let counters = compute_counters(game, &view, &db, None);
    let icons: Vec<&str> = counters.iter().map(|c| c.icon).collect();
    assert!(!icons.contains(&"⏳"), "Rafaam must not trigger when absent");
    assert!(!icons.contains(&"✦"));
    assert!(!icons.contains(&"🐉"));
    assert!(!icons.contains(&"🕯"));

    for atk in counters.iter().filter(|c| c.group == CounterGroup::Attack) {
        assert!(matches!(atk.kind, CounterKind::Good | CounterKind::Bad));
        assert!(atk.text.parse::<i32>().is_ok());
    }
}

#[test]
fn replays_remaining_2026_08_02_fixtures_cleanly() {
    let db = minimal_constructed_db();
    for folder in [
        "Hearthstone_2026_08_02_01_25_43",
        "Hearthstone_2026_08_02_12_07_01",
    ] {
        let text = read_fixture_power_log(folder);
        let mut tracker = ConstructedTracker::new();
        for line in text.lines() {
            tracker.feed_power_line(line);
        }
        assert!(tracker.current_game().is_some());
        let snap = tracker.snapshot(&db);
        assert!(snap.mode.is_constructed());
    }
}

#[test]
fn tolvir_counts_only_printed_1_cost_minions() {
    let db = minimal_constructed_db();
    let mut game = ConstructedGame::default();
    game.format_type = Some("FT_STANDARD".into());
    game.turns = 12;
    game.player_names.insert(1, "Me#1".into());
    game.player_names.insert(2, "Hunter#2".into());
    game.entities.insert(
        20,
        ConstructedEntity {
            entity_id: 20,
            card_id: Some("HERO_09".into()),
            tags: HashMap::from([
                ("CONTROLLER".into(), "1".into()),
                ("ZONE".into(), "PLAY".into()),
                ("CARDTYPE".into(), "HERO".into()),
            ]),
            ..Default::default()
        },
    );
    game.entities.insert(
        21,
        ConstructedEntity {
            entity_id: 21,
            card_id: Some("HERO_05".into()),
            tags: HashMap::from([
                ("CONTROLLER".into(), "2".into()),
                ("ZONE".into(), "PLAY".into()),
                ("CARDTYPE".into(), "HERO".into()),
            ]),
            ..Default::default()
        },
    );
    game.events.push(ConstructedEvent::Draw {
        player_id: Some(1),
        entity_id: 1,
        card_id: Some("CORE_AT_055".into()),
        during_mulligan: true,
        turn: 0,
    });
    // Opponent Hunter plays: 2x 1-cost minion (counts), 1x 1-cost spell (ignored), 1x 2-cost spell reduced to 1 (ignored)
    game.events.push(ConstructedEvent::Play {
        player_id: Some(2),
        entity_id: 300,
        card_id: Some("CORE_AT_029".into()),
        turn: 4,
    });
    game.events.push(ConstructedEvent::Play {
        player_id: Some(2),
        entity_id: 301,
        card_id: Some("CORE_AT_029".into()),
        turn: 5,
    });
    game.events.push(ConstructedEvent::Play {
        player_id: Some(2),
        entity_id: 302,
        card_id: Some("CORE_AT_055".into()),
        turn: 6,
    });
    game.events.push(ConstructedEvent::Play {
        player_id: Some(2),
        entity_id: 303,
        card_id: Some("CORE_AT_064".into()),
        turn: 6,
    });

    let view = compute_deck_view(&game, None, &db, None);
    assert_eq!(view.opp_replay.len(), 1);
    assert_eq!(view.opp_replay[0].label, "Buccaneer");
    assert_eq!(view.opp_replay[0].count, 2);
}

#[test]
fn detects_card_text_drift_for_hardcoded_cards_and_switches_modes() {
    let mut db = CardDatabase::default();
    db.insert_card(CardInfo {
        card_id: "CATA_560".into(),
        dbf_id: 1,
        name: "Tol'vir Confrontation".into(),
        text: Some("Summon each 1-Cost minion you played this game.".into()),
        ..Default::default()
    });
    let prev = HashMap::from([(
        "CATA_560".to_string(),
        "Replay every 1-Cost card you played this game.".to_string(),
    )]);
    let alerts = db.detect_text_drift(&prev, HARDCODED_CARDS);
    assert_eq!(alerts.len(), 1);
    assert_eq!(alerts[0].card_id, "CATA_560");

    // Verify ConstructedTracker mode routing: Ranked -> Battlegrounds -> Arena
    let mut tracker = ConstructedTracker::new();
    tracker.feed_power_line("D 00:01:00.0000000 GameState.DebugPrintPower() - CREATE_GAME");
    tracker.feed_power_line("D 00:01:00.1000000 GameState.DebugPrintGame() - GameType=GT_RANKED");
    tracker.feed_power_line("D 00:01:00.1000001 GameState.DebugPrintGame() - FormatType=FT_STANDARD");
    assert!(tracker.current_mode().is_constructed());
    assert_eq!(tracker.current_mode().short_badge(), "STD");

    tracker.feed_power_line("D 00:15:00.0000000 GameState.DebugPrintPower() - CREATE_GAME");
    tracker.feed_power_line("D 00:15:00.1000000 GameState.DebugPrintGame() - GameType=GT_BATTLEGROUNDS");
    assert_eq!(
        *tracker.current_mode(),
        GameMode::Battlegrounds { duos: false }
    );
    assert!(!tracker.snapshot(&db).active);

    tracker.feed_power_line("D 00:40:00.0000000 GameState.DebugPrintPower() - CREATE_GAME");
    tracker.feed_power_line("D 00:40:00.1000000 GameState.DebugPrintGame() - GameType=GT_ARENA");
    assert_eq!(tracker.current_mode().short_badge(), "ARENA");
    assert!(tracker.snapshot(&db).active);
}
