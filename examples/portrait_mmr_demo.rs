//! Renders the ratings next to the portraits with sample players.
use penguinstone::services::minion_pool::{self, Live};
use penguinstone::services::mmr::{PLAYER_RATINGS, PlayerRating};
use penguinstone::services::x11_geometry::WindowGeometry;
use gtk4::glib;
use gtk4::prelude::*;

fn main() -> glib::ExitCode {
    unsafe { penguinstone::ui::layer::select_gdk_backend() };
    let app = gtk4::Application::builder().application_id("dev.bgt.pmmrdemo").build();
    app.connect_activate(|app| {
        let hold = app.hold();
        let (w, h) = std::env::var("DEMO_GAME")
            .ok()
            .and_then(|v| v.split_once('x').map(|(a, b)| (a.parse().unwrap(), b.parse().unwrap())))
            .unwrap_or((1920u32, 1080u32));
        *penguinstone::services::mmr::GAME_GEOMETRY.lock().unwrap() =
            Some(WindowGeometry { x: 0, y: 0, width: w, height: h });
        let rows = [("Fireside", Some(11616), 64), ("Bobsbuddy", Some(9404), 245), ("HellKaiser", Some(9079), 315),
            ("tavernrat", None, 0), ("Леший", Some(17526), 1), ("", None, 0), ("Murlocking", Some(8001), 2660), ("TripleGold", Some(17120), 2)];
        *PLAYER_RATINGS.lock().unwrap() = rows.iter().enumerate().map(|(i, (n, r, k))| PlayerRating {
            player_id: i as i32 + 1, name: n.to_string(), rating: *r, rank: r.map(|_| *k as u32), region: r.map(|_| "EU".into()),
        }).collect();
        minion_pool::demo_set_live(Live { in_game: true, places: (1..=8).map(|i| (i, 9 - i)).collect(), ..Default::default() });
        std::mem::forget((penguinstone::ui::panels::portrait_mmr::PortraitMmr::new(), hold));
    });
    app.run_with_args::<&str>(&[])
}
