//! Built-in Overlay Preview Mode (`penguinstone --preview` or Hub Preview buttons).
//!
//! Populates Battlegrounds or Standard overlays with realistic sample data and
//! seeds `GAME_GEOMETRY` from the primary monitor when Hearthstone isn't open,
//! so you can inspect styling, opacity, alignment, and live-reloaded `theme.css`
//! edits in seconds without launching a match.

use crate::data::cards::local_name;
use crate::i18n::{tr, trf};
use std::sync::atomic::{AtomicU64, AtomicU8, Ordering};
use std::sync::Mutex;

use gtk4::prelude::*;

use crate::constructed::deck_view::{ConstructedView, DeckCardRow, PlayedCardRow};
use crate::constructed::edge_cases::counters::{ConstructedCounter, CounterGroup, CounterKind};
use crate::constructed::history::DeckProgressStats;
use crate::constructed::hsmonk::MulliganOverlayData;
use crate::constructed::ConstructedSnapshot;
use crate::core::mode::GameMode;
use crate::services::bg_timewarped_shop::{self, TimewarpedOffer};
use crate::services::minion_pool::{self, Tribe};
use crate::services::mmr::{GAME_GEOMETRY, MENU_VISIBLE};
use crate::services::x11_geometry::WindowGeometry;

/// Active overlay preview suite.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum PreviewMode {
    Off = 0,
    Battlegrounds = 1,
    Standard = 2,
    Arena = 3,
    ArenaRedraftCut = 4,
}

impl PreviewMode {
    fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::Battlegrounds,
            2 => Self::Standard,
            3 => Self::Arena,
            4 => Self::ArenaRedraftCut,
            _ => Self::Off,
        }
    }
}

static ACTIVE_MODE: AtomicU8 = AtomicU8::new(0);
static PREVIEW_REV: AtomicU64 = AtomicU64::new(0);
static PENDING_MODE: Mutex<Option<PreviewMode>> = Mutex::new(None);

/// Currently active preview mode.
#[must_use]
pub fn active_mode() -> PreviewMode {
    PreviewMode::from_u8(ACTIVE_MODE.load(Ordering::Relaxed))
}

/// Monotonic revision bumped whenever preview mode changes.
#[must_use]
pub fn rev() -> u64 {
    PREVIEW_REV.load(Ordering::Relaxed)
}

/// Request a preview mode change from CLI startup or Hub buttons (applied on the GTK main loop).
pub fn request_preview(mode: PreviewMode) {
    if let Ok(mut pending) = PENDING_MODE.lock() {
        *pending = Some(mode);
    }
}

/// Take any pending preview mode change requested since the last UI tick.
pub fn take_pending() -> Option<PreviewMode> {
    PENDING_MODE.lock().ok().and_then(|mut p| p.take())
}

/// Record the applied preview mode and notify polling panels.
pub fn set_active_mode(mode: PreviewMode) {
    ACTIVE_MODE.store(mode as u8, Ordering::Relaxed);
    PREVIEW_REV.fetch_add(1, Ordering::Relaxed);
}

/// Ensure `GAME_GEOMETRY` has a valid desktop target when Hearthstone isn't open.
pub fn ensure_preview_geometry() -> WindowGeometry {
    if let Ok(guard) = GAME_GEOMETRY.lock()
        && let Some(g) = *guard
        && g.width >= 400
        && g.height >= 300
    {
        return g;
    }

    let mut geom = WindowGeometry {
        x: 0,
        y: 0,
        width: 1920,
        height: 1080,
    };

    if let Some(display) = gdk4::Display::default() {
        let monitors = display.monitors();
        if let Some(item) = monitors.item(0)
            && let Ok(mon) = item.downcast::<gdk4::Monitor>()
        {
            let rect = mon.geometry();
            let s = mon.scale_factor().max(1);
            geom = WindowGeometry {
                x: rect.x() * s,
                y: rect.y() * s,
                width: (rect.width() * s).max(640) as u32,
                height: (rect.height() * s).max(480) as u32,
            };
        }
    }

    if let Ok(mut guard) = GAME_GEOMETRY.lock() {
        *guard = Some(geom);
    }
    geom
}

/// Populate Battlegrounds mock state (Minion Bar, Timewarped Shop, Session visibility).
pub fn populate_bg_preview() {
    MENU_VISIBLE.store(false, Ordering::Relaxed);
    minion_pool::set_preview_state(
        4,
        vec![
            Tribe::Beast,
            Tribe::Dragon,
            Tribe::Elemental,
            Tribe::Mech,
            Tribe::Murloc,
        ],
    );
    bg_timewarped_shop::set_preview_offers(vec![
        TimewarpedOffer {
            entity_id: 9001,
            card_id: "BG37_Giant_895".into(),
            name: local_name("BG37_Giant_895", "Timewarped Sr. Scout"),
            cost: Some(2),
            slot_index: 0,
        },
        TimewarpedOffer {
            entity_id: 9002,
            card_id: "BG37_HeroPowerSpell_005".into(),
            name: local_name("BG37_HeroPowerSpell_005", "Power of Zerek"),
            cost: Some(2),
            slot_index: 1,
        },
        TimewarpedOffer {
            entity_id: 9003,
            card_id: "BG34_Treasure_917".into(),
            name: local_name("BG34_Treasure_917", "Timewarped New Recruit"),
            cost: Some(1),
            slot_index: 2,
        },
        TimewarpedOffer {
            entity_id: 9004,
            card_id: "BG34_Giant_041".into(),
            name: local_name("BG34_Giant_041", "Timewarped Greenskeeper"),
            cost: Some(1),
            slot_index: 3,
        },
        TimewarpedOffer {
            entity_id: 9005,
            card_id: "BG34_Giant_074t".into(),
            name: local_name("BG34_Giant_074t", "Timewarped Nellie's Ship"),
            cost: Some(1),
            slot_index: 4,
        },
    ]);
}

/// Clear Battlegrounds preview mock state.
pub fn clear_bg_preview() {
    minion_pool::game_ended();
    bg_timewarped_shop::reset();
}

/// Populate Arena Draft preview mock state (3 offered cards for Warrior pick #12 with deck synergies).
pub fn populate_arena_preview() {
    use crate::services::hs_memory::{ArenaDraftOption, ArenaDraftSnapshot, ArenaDraftStep};
    MENU_VISIBLE.store(false, Ordering::Relaxed);
    crate::services::hs_memory::set_preview_arena_draft(Some(ArenaDraftSnapshot {
        underground: true,
        step: ArenaDraftStep::Card,
        pick_number: 12,
        redrafting: false,
        hero_card_id: Some("HERO_01".into()),
        drafted_deck: vec![
            "WW_001".into(),       // Kobold Miner (Excavate)
            "DEEP_019".into(),     // Blast Charge (Excavate)
            "CORE_GVG_085".into(), // Annoy-o-Tron (Mech)
        ],
        options: vec![
            ArenaDraftOption {
                card_id: "WW_349".into(), // Badlands Brawler (Excavate payoff)
                package_card_ids: Vec::new(),
            },
            ArenaDraftOption {
                card_id: "TTN_458".into(),
                package_card_ids: Vec::new(),
            },
            ArenaDraftOption {
                card_id: "CORE_REV_023".into(), // Demolition Renovator (tests CORE_ reprint lookup!)
                package_card_ids: Vec::new(),
            },
        ],
    }));
}

/// Populate Arena Redraft Cut-5 preview state (35 cards -> cut 5 lowest WR).
pub fn populate_arena_redraft_cut_preview() {
    use crate::services::hs_memory::{ArenaDraftSnapshot, ArenaDraftStep};
    MENU_VISIBLE.store(false, Ordering::Relaxed);
    let sample_ids = [
        "CORE_REV_023", "WW_349", "TTN_458", "CORE_GVG_085", "CORE_CS2_106",
        "CORE_EX1_400", "CORE_EX1_606", "CORE_CS2_108", "CORE_EX1_402", "CORE_EX1_410",
        "WW_001", "DEEP_019", "CORE_UNG_205", "CORE_LOOT_413", "CORE_UNG_928",
        "CORE_SCH_713", "CORE_LOE_039", "BE_044", "CATA_721", "EDR_856",
        "TLC_100", "TIME_023", "MEND_043", "JAIL_866", "TLC_256",
        "BE_855", "BE_861", "TIME_040", "EDR_492", "JAIL_205",
        "MEND_045", "BE_014", "TLC_429", "CORE_EX1_407", "CORE_NEW1_011",
    ];
    crate::services::hs_memory::set_preview_arena_draft(Some(ArenaDraftSnapshot {
        underground: true,
        step: ArenaDraftStep::RedraftCut,
        pick_number: 35,
        redrafting: true,
        hero_card_id: Some("HERO_01".into()),
        drafted_deck: sample_ids.into_iter().map(String::from).collect(),
        options: Vec::new(),
    }));
}

/// Clear Arena Draft preview mock state.
pub fn clear_arena_preview() {
    crate::services::hs_memory::set_preview_arena_draft(None);
}

/// Clear preview-seeded `GAME_GEOMETRY` when Hearthstone is not running.
pub fn clear_preview_geometry_if_no_game() {
    if !crate::services::window_detector::is_hearthstone_running()
        && let Ok(mut guard) = GAME_GEOMETRY.lock()
    {
        *guard = None;
    }
}

/// Build a realistic Standard deck + opponent + counters snapshot for live preview.
#[must_use]
pub fn build_standard_preview_snapshot() -> ConstructedSnapshot {
    let rows = vec![
        preview_row("CORE_EX1_169", "Innervate", 0, 2, 1, "FREE"),
        preview_row("CORE_CS2_008", "Moonfire", 0, 2, 0, "COMMON"),
        preview_row("VAC_507", "Cactus Construct", 1, 2, 2, "COMMON"),
        preview_row("WW_818", "Living Roots", 1, 2, 0, "COMMON"),
        preview_row("CORE_CS2_013", "Wild Growth", 2, 2, 2, "FREE"),
        preview_row("TOY_806", "Splish-Splash Whelp", 2, 2, 1, "RARE"),
        preview_row("CORE_EX1_164", "Nourish", 3, 2, 2, "RARE"),
        preview_row("CORE_CS2_012", "Swipe", 3, 2, 1, "FREE"),
        preview_row("ETC_385", "Summer Flowerchild", 4, 2, 2, "EPIC"),
        preview_row("TTN_950", "Eonar, the Life-Binder", 5, 1, 1, "LEGENDARY"),
        preview_row("GDB_142", "The Ceaseless Expanse", 8, 1, 0, "LEGENDARY"),
    ];

    let opponent_plays = vec![
        PlayedCardRow {
            card_id: "CORE_CS2_029".into(),
            label: local_name("CORE_CS2_029", "Fireball"),
            cost: 4,
            count: 1,
            rarity: "FREE".into(),
            created: false,
            origin: String::new(),
        },
        PlayedCardRow {
            card_id: "CORE_CS2_024".into(),
            label: local_name("CORE_CS2_024", "Frostbolt"),
            cost: 2,
            count: 2,
            rarity: "COMMON".into(),
            created: false,
            origin: String::new(),
        },
        PlayedCardRow {
            card_id: "GAME_005".into(),
            label: local_name("GAME_005", "The Coin"),
            cost: 0,
            count: 1,
            rarity: "FREE".into(),
            created: true,
            origin: tr("Start").into(),
        },
    ];

    let mut view = ConstructedView::default();
    view.deck_name = tr("Preview Druid").into();
    view.player_class = "DRUID".into();
    view.opponent_class = "MAGE".into();
    view.rows = rows;
    view.remaining_total = 12;
    view.my_hand_count = 6;
    view.opponent_plays = opponent_plays;
    view.opp_remaining_total = 19;

    let mut deck_stats = DeckProgressStats::default();
    deck_stats.wins = 7;
    deck_stats.losses = 3;

    ConstructedSnapshot {
        active: true,
        preview: false,
        mode: GameMode::Constructed {
            game_type: "GT_RANKED".into(),
            format_type: "FT_STANDARD".into(),
        },
        turn_round: 6,
        turn_seconds: Some(34),
        spectated: false,
        view,
        secrets: Vec::new(),
        counters: vec![ConstructedCounter {
            icon: "⚔",
            text: trf("Board Attack: {}", &[&11]),
            short: "Atk 11".into(),
            alert: false,
            kind: CounterKind::Good,
            group: CounterGroup::Attack,
            card_id: String::new(),
        }],
        opponent_archetype: "Tempo Mage".into(),
        opponent_class_display: "Mage".into(),
        player_class_display: "Druid".into(),
        player_hero_card_id: "HERO_06".into(),
        opponent_hero_card_id: "HERO_08".into(),
        deck_source: "Preview".into(),
        deckstring: String::new(),
        deck_stats: Some(deck_stats),
        all_decks: Vec::new(),
        hsguru_diff: None,
        hsguru_status: None,
        hover_pools: Vec::new(),
        mulligan: MulliganOverlayData::default(),
    }
}

fn preview_row(
    card_id: &str,
    name: &str,
    cost: i32,
    total: u32,
    remaining: u32,
    rarity: &str,
) -> DeckCardRow {
    DeckCardRow {
        dbf_id: 0,
        name: local_name(card_id, name),
        cost,
        total,
        remaining,
        card_id: card_id.into(),
        rarity: rarity.into(),
        gift: false,
        origin: String::new(),
    }
}
