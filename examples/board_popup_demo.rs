//! Renders the last-board popup with sample minions.
use std::sync::Arc;

use penguinstone::data::cards::CardDatabase;
use penguinstone::services::card_art::CardArtService;
use penguinstone::services::minion_pool;
use penguinstone::services::opponent_board::{BoardSnapshot, MinionSnapshot};
use penguinstone::ui::panels::OpponentBoardPopup;
use gtk4::glib;
use gtk4::prelude::*;

fn main() -> glib::ExitCode {
    unsafe { penguinstone::ui::layer::select_gdk_backend() };
    let app = gtk4::Application::builder().application_id("dev.bgt.boarddemo").build();
    app.connect_activate(|app| {
        let hold = app.hold();
        let mut db = CardDatabase::new();
        db.load_cached().expect("cards");
        minion_pool::init(&db);
        let popup = OpponentBoardPopup::new(Arc::new(CardArtService::new()));
        let (w, h) = std::env::var("DEMO_GAME")
            .ok()
            .and_then(|v| v.split_once('x').map(|(a, b)| (a.parse().unwrap(), b.parse().unwrap())))
            .unwrap_or((1920u32, 1080u32));
        let s = penguinstone::ui::layer::ui_scale().max(1);
        popup.set_game_geometry(0, 0, w / s as u32, h / s as u32);
        let m = |id: &str, a, hp, golden, f: &dyn Fn(&mut MinionSnapshot)| {
            let mut x = MinionSnapshot {
                card_id: id.into(), attack: a, health: hp, golden,
                taunt: false, divine_shield: false, poisonous: false, venomous: false,
                windfury: false, reborn: false, cleave: false, stealth: false, board_position: 0,
            };
            f(&mut x);
            x
        };
        let minions = vec![
            m("BG33_893", 779, 526, false, &|_| {}),
            m("BGS_004", 1100, 754, true, &|x| x.divine_shield = true),
            m("BG28_300", 12, 9, false, &|x| x.taunt = true),
            m("BG32_237", 6, 3, false, &|x| { x.reborn = true; x.venomous = true; }),
            m("BG26_524", 45, 47, true, &|x| { x.taunt = true; x.divine_shield = true; x.windfury = true }),
            m("BG32_891", 3, 4, false, &|_| {}),
            m("BG37_180", 1, 7, false, &|x| x.stealth = true),
        ];
        let snap = BoardSnapshot {
            game_id: "demo".into(), player_number: 3, hero_card_id: "TB_BaconShop_HERO_57".into(),
            hp_left: 24, turn: 11, minions, captured_at: chrono::Utc::now(),
        };
        let popup = std::rc::Rc::new(popup);
        let p = popup.clone();
        glib::timeout_add_local_once(std::time::Duration::from_millis(500), move || {
            p.show("Heistbaron Togwaggle", Some(&snap), None, 0, 0);
        });
        std::mem::forget((popup, hold));
    });
    app.run_with_args::<&str>(&[])
}
