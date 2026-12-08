//! Renders the minion list panel with the cached card data
//! (DEMO_VIEW=tier3 | tribe:Beast | kw:D | spells | comps | comp:<id>;
//! DEMO_COMPS=<comp_guides.json>; DEMO_GAME=3840x2160).
use std::sync::{Arc, RwLock};

use penguinstone::data::cards::CardDatabase;
use penguinstone::services::minion_pool::{self, Live, Tribe};
use penguinstone::services::x11_geometry::WindowGeometry;
use penguinstone::ui::composition_viewmodel::CompositionGuidesViewModel;
use gtk4::glib;
use gtk4::prelude::*;

fn main() -> glib::ExitCode {
    unsafe { penguinstone::ui::layer::select_gdk_backend() };
    let app = gtk4::Application::builder().application_id("dev.bgt.miniondemo").build();
    app.connect_activate(|app| {
        let hold = app.hold();
        let (gw, gh) = std::env::var("DEMO_GAME")
            .ok()
            .and_then(|v| v.split_once('x').map(|(a, b)| (a.parse().unwrap(), b.parse().unwrap())))
            .unwrap_or((1920u32, 1080u32));
        *penguinstone::services::mmr::GAME_GEOMETRY.lock().unwrap() =
            Some(WindowGeometry { x: 0, y: 0, width: gw, height: gh });
        let mut db = CardDatabase::new();
        db.load_cached().expect("cached cards.json");
        minion_pool::init(&db);
        let pool = minion_pool::pool().unwrap();
        let shop: std::collections::HashSet<i32> = pool
            .cards
            .iter()
            .filter(|c| c.tier == 3 && !c.is_spell)
            .take(3)
            .map(|c| c.dbf_id)
            .collect();
        minion_pool::demo_set_live(Live {
            in_game: true,
            tribes: vec![Tribe::Beast, Tribe::Demon, Tribe::Mech, Tribe::Murloc, Tribe::Undead],
            shop,
            tier: 3,
            max_tier: 6,
            ..Default::default()
        });
        let vm = Arc::new(RwLock::new(CompositionGuidesViewModel::new()));
        if let Ok(path) = std::env::var("DEMO_COMPS") {
            let text = std::fs::read_to_string(path).unwrap();
            let guides = serde_json::from_str(&text).unwrap();
            vm.write().unwrap().set_guides(guides);
        }
        let panel = penguinstone::ui::panels::minion_tiers::MinionTiersPanel::new(vm);
        let view = std::env::var("DEMO_VIEW").unwrap_or_default();
        let p = panel.clone();
        glib::timeout_add_local_once(std::time::Duration::from_millis(800), move || p.demo_open(&view));
        std::mem::forget((panel, hold));
    });
    app.run_with_args::<&str>(&[])
}
