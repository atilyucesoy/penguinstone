//! PenguinStone Hub — Hearthstone tavern-themed native GTK4 companion & settings window.
//!
//! Opens when PenguinStone is launched so users never need to run commands from
//! a terminal. Shows live Hearthstone connection status, Constructed deck
//! winrates (with hero portraits), Battlegrounds session summary (with hero
//! portraits), all Standard & Battlegrounds overlay toggles, individual toggles
//! for every Battlegrounds keyword, and one-click Hearthstone setup diagnostics.

use crate::i18n::{tr, trf};
use std::cell::Cell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{
    Align, Application, ApplicationWindow, Box as GtkBox, Button, CssProvider, FlowBox, Label,
    Orientation, Picture, PolicyType, ScrolledWindow, SelectionMode, Separator, Stack,
    StackSwitcher, Switch,
};

use crate::constructed::default_hero_card_id_for_class;
use crate::constructed::history::ConstructedHistoryStore;
use crate::services::card_art::CardArtService;
use crate::services::minion_pool::Keyword;
use crate::services::{hs_memory, hs_setup, minion_pool, mmr, session};
use crate::ui::constructed_overlay::is_constructed_active;
use crate::ui::{layer, user_layout};

/// Signal set when the user clicks the in-game Penguin badge to bring up Hub settings.
static OPEN_HUB_REQUESTED: AtomicBool = AtomicBool::new(false);

/// Embedded naturalistic Hearthstone-inspired PenguinStone SVG emblem.
const APP_LOGO_SVG: &[u8] = include_bytes!("../../assets/penguinstone.svg");

/// Request that the PenguinStone Hub window be raised and focused on the UI thread.
pub fn request_open_hub() {
    OPEN_HUB_REQUESTED.store(true, Ordering::Release);
}

/// Minimalistic Earthly Hearthstone & Nature CSS theme for the PenguinStone Hub window.
#[must_use]
pub fn hub_css() -> &'static str {
    r#"
    window.ps-hub-window {
        background-color: #17130f;
        color: #f2eadc;
    }
    .ps-hub-header {
        background-color: #1f1a14;
        border-bottom: 1px solid rgba(148, 122, 82, 0.42);
        padding: 14px 18px;
    }
    .ps-hub-brand {
        font-size: 15pt;
        font-weight: bold;
        color: #e5bc5b;
        letter-spacing: 0.2px;
    }
    .ps-hub-tagline {
        font-size: 8.5pt;
        color: #aca08c;
    }
    .ps-hub-status {
        font-size: 8.8pt;
        font-weight: bold;
        padding: 4px 11px;
        border-radius: 99px;
        background-color: #2b241c;
        color: #cfc3af;
        border: 1px solid rgba(148, 122, 82, 0.42);
    }
    .ps-hub-status.waiting {
        background-color: rgba(154, 108, 34, 0.20);
        color: #e5bc5b;
        border: 1px solid rgba(229, 188, 91, 0.48);
    }
    .ps-hub-status.ready {
        background-color: rgba(74, 124, 77, 0.22);
        color: #7bc47f;
        border: 1px solid rgba(123, 196, 127, 0.48);
    }
    .ps-hub-status.active {
        background-color: rgba(68, 118, 134, 0.26);
        color: #8fd0dc;
        border: 1px solid rgba(125, 180, 207, 0.50);
    }
    .ps-hub-switcher {
        background-color: #1b1611;
        border-bottom: 1px solid rgba(148, 122, 82, 0.28);
        padding: 7px 14px;
    }
    .ps-hub-switcher button {
        background-image: none;
        background-color: transparent;
        color: #aca08c;
        border: 1px solid transparent;
        border-radius: 6px;
        padding: 5px 13px;
        margin: 0px 3px;
        font-weight: bold;
        font-size: 9.2pt;
        box-shadow: none;
        transition: background-color 120ms ease, border-color 120ms ease, color 120ms ease;
    }
    .ps-hub-switcher button:hover {
        background-image: none;
        background-color: #2b241c;
        color: #f2eadc;
        border-color: rgba(148, 122, 82, 0.36);
    }
    .ps-hub-switcher button:active {
        background-image: none;
        background-color: #382f25;
    }
    .ps-hub-switcher button:checked {
        background-image: none;
        background-color: rgba(154, 114, 44, 0.32);
        color: #f5d882;
        border-color: rgba(229, 188, 91, 0.62);
    }
    .ps-hub-switcher button:focus {
        outline: 1.5px solid rgba(229, 188, 91, 0.72);
        outline-offset: 1px;
    }
    .ps-hub-page {
        padding: 14px 18px 18px 18px;
        background-color: #17130f;
    }
    .ps-hub-card {
        background-color: #231d17;
        border: 1px solid rgba(148, 122, 82, 0.42);
        border-radius: 9px;
        padding: 14px 16px;
    }
    .ps-hub-card-title {
        font-size: 8.8pt;
        font-weight: bold;
        color: #e5bc5b;
        margin-bottom: 2px;
        letter-spacing: 0.6px;
    }
    .ps-hub-window separator {
        background-color: rgba(148, 122, 82, 0.20);
        min-height: 1px;
        margin: 1px 0px;
    }
    .ps-hub-row-title {
        font-size: 9.8pt;
        font-weight: bold;
        color: #f2eadc;
    }
    .ps-hub-row-desc {
        font-size: 8.5pt;
        color: #aca08c;
    }
    .ps-hub-val {
        font-size: 9.5pt;
        font-weight: bold;
        color: #f2eadc;
        font-feature-settings: "tnum" 1;
    }
    .ps-hub-stat-big {
        font-size: 15.5pt;
        font-weight: bold;
        color: #f6ecd9;
        font-feature-settings: "tnum" 1;
    }
    .ps-hub-delta-pos { font-size: 10.5pt; font-weight: bold; color: #7bc47f; font-feature-settings: "tnum" 1; }
    .ps-hub-delta-neg { font-size: 10.5pt; font-weight: bold; color: #e07668; font-feature-settings: "tnum" 1; }
    .ps-hub-delta-flat { font-size: 10.5pt; font-weight: bold; color: #aca08c; font-feature-settings: "tnum" 1; }
    .ps-hub-deck-row {
        background-color: #2b241c;
        border: 1px solid rgba(148, 122, 82, 0.30);
        border-radius: 6px;
        padding: 7px 10px;
        transition: background-color 120ms ease, border-color 120ms ease;
    }
    .ps-hub-deck-row:hover {
        background-color: #342b21;
        border-color: rgba(148, 122, 82, 0.50);
    }
    .ps-hub-portrait {
        border: 1px solid rgba(148, 122, 82, 0.58);
        border-radius: 5px;
        background-color: #17130f;
    }
    .ps-hub-btn {
        background-image: none;
        background-color: #2f271f;
        color: #f2eadc;
        border: 1px solid rgba(148, 122, 82, 0.48);
        border-radius: 6px;
        padding: 5px 12px;
        font-weight: bold;
        font-size: 8.8pt;
        box-shadow: none;
        transition: background-color 120ms ease, border-color 120ms ease, color 120ms ease;
    }
    .ps-hub-btn:hover {
        background-image: none;
        background-color: #3f3428;
        color: #ffffff;
        border-color: rgba(229, 188, 91, 0.72);
    }
    .ps-hub-btn:active {
        background-image: none;
        background-color: #4d4030;
    }
    .ps-hub-btn:focus {
        outline: 1.5px solid rgba(229, 188, 91, 0.75);
        outline-offset: 1px;
    }
    .ps-hub-btn:disabled {
        opacity: 0.45;
    }
    .ps-hub-btn.gold {
        background-image: none;
        background-color: #594624;
        color: #f8de96;
        border-color: rgba(229, 188, 91, 0.72);
    }
    .ps-hub-btn.gold:hover {
        background-image: none;
        background-color: #70582c;
        color: #ffffff;
        border-color: #e5bc5b;
    }
    .ps-hub-btn.gold:active {
        background-image: none;
        background-color: #4a3a1d;
    }
    .ps-hub-seg {
        background-image: none;
        background-color: #2b241c;
        color: #cfc3af;
        border: 1px solid rgba(148, 122, 82, 0.42);
        border-radius: 6px;
        padding: 4px 10px;
        font-size: 8.8pt;
        font-weight: bold;
        box-shadow: none;
        transition: background-color 120ms ease, border-color 120ms ease, color 120ms ease;
    }
    .ps-hub-seg:hover {
        background-image: none;
        background-color: #3a3025;
        color: #f2eadc;
        border-color: rgba(196, 158, 92, 0.62);
    }
    .ps-hub-seg:active {
        background-image: none;
        background-color: #483c2d;
    }
    .ps-hub-seg:focus {
        outline: 1.5px solid rgba(229, 188, 91, 0.75);
        outline-offset: 1px;
    }
    .ps-hub-seg.active {
        background-image: none;
        background-color: rgba(154, 114, 44, 0.44);
        color: #f8de96;
        border-color: #e5bc5b;
    }
    .ps-hub-kw-chip {
        background-image: none;
        background-color: #2b241c;
        color: #aca08c;
        border: 1px solid rgba(148, 122, 82, 0.38);
        border-radius: 6px;
        padding: 4px 10px;
        font-size: 8.8pt;
        font-weight: bold;
        box-shadow: none;
        transition: background-color 120ms ease, border-color 120ms ease, color 120ms ease;
    }
    .ps-hub-kw-chip:hover {
        background-image: none;
        background-color: #3a3025;
        color: #f2eadc;
        border-color: rgba(196, 158, 92, 0.56);
    }
    .ps-hub-kw-chip:active {
        background-image: none;
        background-color: #483c2d;
    }
    .ps-hub-kw-chip:focus {
        outline: 1.5px solid rgba(229, 188, 91, 0.75);
        outline-offset: 1px;
    }
    .ps-hub-kw-chip.active {
        background-image: none;
        background-color: rgba(74, 124, 77, 0.34);
        color: #c5ecc6;
        border-color: rgba(123, 196, 127, 0.68);
    }
    .ps-hub-window switch {
        background-image: none;
        background-color: #322a21;
        border: 1px solid rgba(148, 122, 82, 0.48);
        border-radius: 99px;
        transition: background-color 140ms ease, border-color 140ms ease;
    }
    .ps-hub-window switch:hover {
        border-color: rgba(229, 188, 91, 0.68);
    }
    .ps-hub-window switch:checked {
        background-image: none;
        background-color: #4e8050;
        border-color: #7bc47f;
    }
    .ps-hub-window switch:focus {
        outline: 1.5px solid rgba(229, 188, 91, 0.75);
        outline-offset: 1px;
    }
    .ps-hub-window switch slider {
        background-image: none;
        background-color: #f2eadc;
        border-radius: 99px;
        box-shadow: none;
    }
    .ps-hub-window scale {
        padding: 6px 0px;
    }
    .ps-hub-window scale trough {
        background-image: none;
        background-color: #332a21;
        border: 1px solid rgba(148, 122, 82, 0.42);
        border-radius: 99px;
        min-height: 6px;
    }
    .ps-hub-window scale highlight {
        background-image: none;
        background-color: #c79a44;
        border-radius: 99px;
        min-height: 6px;
    }
    .ps-hub-window scale slider {
        background-image: none;
        background-color: #f2eadc;
        border: 1.5px solid #e5bc5b;
        border-radius: 99px;
        min-width: 15px;
        min-height: 15px;
        margin: -5px 0px;
        box-shadow: none;
        transition: background-color 120ms ease, border-color 120ms ease;
    }
    .ps-hub-window scale slider:hover {
        background-color: #ffffff;
        border-color: #f5d882;
    }
    .ps-hub-window scale:focus trough {
        outline: 1.5px solid rgba(229, 188, 91, 0.72);
        outline-offset: 2px;
    }
    .ps-hub-window scrollbar { background-color: transparent; border: none; }
    .ps-hub-window scrollbar trough { background-color: transparent; min-width: 6px; min-height: 6px; }
    .ps-hub-window scrollbar slider {
        background-color: rgba(168, 145, 110, 0.34);
        border-radius: 99px;
        min-width: 5px;
        min-height: 28px;
        border: none;
    }
    .ps-hub-window scrollbar slider:hover { background-color: rgba(229, 188, 91, 0.72); }
    .ps-hub-diag-ok { color: #7bc47f; font-size: 9pt; font-weight: bold; }
    .ps-hub-diag-warn { color: #e5bc5b; font-size: 9pt; font-weight: bold; }
    .ps-hub-notice {
        background-color: rgba(154, 108, 34, 0.22);
        border: 1px solid rgba(229, 188, 91, 0.56);
        border-radius: 8px;
        padding: 9px 12px;
        color: #f6df98;
        font-size: 8.8pt;
        font-weight: bold;
    }
    .ps-hub-mono { font-family: monospace; font-size: 8.5pt; color: #cfc3af; }
    "#
}

/// Companion Hub window for PenguinStone.
pub struct HubWindow {
    window: ApplicationWindow,
}

impl HubWindow {
    pub fn new(
        app: &Application,
        hs_running: Arc<AtomicBool>,
        logs_dir: Option<PathBuf>,
    ) -> Self {
        gtk4::Window::set_default_icon_name("penguinstone");
        let window = ApplicationWindow::builder()
            .application(app)
            .title("PenguinStone")
            .default_width(596)
            .default_height(660)
            .resizable(true)
            .build();
        window.add_css_class("ps-hub-window");

        // Load Hub CSS
        let css = CssProvider::new();
        css.load_from_string(hub_css());
        gtk4::style_context_add_provider_for_display(
            &WidgetExt::display(&window),
            &css,
            gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );

        // Closing the Hub exits PenguinStone cleanly (even though app.hold() is active).
        window.connect_close_request(|w| {
            if let Some(a) = w.application() {
                a.quit();
            }
            glib::Propagation::Proceed
        });

        let hero_art = Arc::new(CardArtService::new());

        let root = GtkBox::new(Orientation::Vertical, 0);

        // --- Header Banner ---
        let header = GtkBox::new(Orientation::Horizontal, 12);
        header.add_css_class("ps-hub-header");

        if let Some(logo) = load_logo_picture(38) {
            header.append(&logo);
        }

        let title_col = GtkBox::new(Orientation::Vertical, 2);
        title_col.set_hexpand(true);
        let brand = Label::new(Some("PenguinStone"));
        brand.add_css_class("ps-hub-brand");
        brand.set_xalign(0.0);
        let tagline = Label::new(Some(tr(
            "Hearthstone Tracker for Linux · Standard, Battlegrounds & Arena",
        )));
        tagline.add_css_class("ps-hub-tagline");
        tagline.set_xalign(0.0);
        title_col.append(&brand);
        title_col.append(&tagline);

        let status_pill = Label::new(Some(tr("● Waiting for Hearthstone...")));
        status_pill.add_css_class("ps-hub-status");
        status_pill.add_css_class("waiting");
        status_pill.set_valign(Align::Center);

        header.append(&title_col);
        header.append(&status_pill);
        root.append(&header);

        // --- Navigation Tabs ---
        let stack = Stack::new();
        stack.set_vexpand(true);
        let switcher = StackSwitcher::new();
        switcher.set_stack(Some(&stack));
        switcher.add_css_class("ps-hub-switcher");
        switcher.set_halign(Align::Fill);
        root.append(&switcher);

        // === Tab 1: Overview ===
        let (overview_page, restart_notice, bg_mmr_lbl, bg_delta_lbl, bg_heroes_box, std_decks_box) =
            build_overview_tab(Arc::clone(&hero_art));
        stack.add_titled(&overview_page, Some("overview"), tr("Overview"));

        // === Tab 2: Standard ===
        let std_page = build_standard_tab();
        stack.add_titled(&std_page, Some("standard"), "Standard");

        // === Tab 3: Battlegrounds ===
        let bg_page = build_bg_tab();
        stack.add_titled(&bg_page, Some("bg"), "Battlegrounds");

        // === Tab 4: Arena ===
        let arena_page = build_arena_tab();
        stack.add_titled(&arena_page, Some("arena"), tr("Arena"));

        // === Tab 5: Setup ===
        let setup_page = build_setup_tab(logs_dir);
        stack.add_titled(&setup_page, Some("setup"), tr("Setup"));

        root.append(&stack);
        window.set_child(Some(&root));

        // --- Live 1s Status + Session + Constructed Stats Refresher ---
        let last_session_rev = Rc::new(Cell::new(u64::MAX));
        let last_std_active = Rc::new(Cell::new(false));
        let last_hs_running = Rc::new(Cell::new(hs_running.load(Ordering::Relaxed)));
        let win_weak = window.downgrade();

        // Populate overview immediately on startup
        refresh_bg_overview(&bg_mmr_lbl, &bg_delta_lbl, &bg_heroes_box, &hero_art);
        refresh_std_overview(&std_decks_box, &hero_art);

        // Fast watcher so clicking the top-right Penguin in-game focuses the Hub immediately
        {
            let win_open = window.downgrade();
            glib::timeout_add_local(Duration::from_millis(150), move || {
                let Some(win) = win_open.upgrade() else {
                    return glib::ControlFlow::Break;
                };
                if OPEN_HUB_REQUESTED.swap(false, Ordering::AcqRel) {
                    win.present();
                }
                glib::ControlFlow::Continue
            });
        }

        glib::timeout_add_local(Duration::from_secs(1), move || {
            if win_weak.upgrade().is_none() {
                return glib::ControlFlow::Break;
            }

            let running = hs_running.load(Ordering::Relaxed);
            let prev_running = last_hs_running.replace(running);
            if prev_running && !running {
                // Hearthstone just closed — once the user reopens it, the newly written
                // log.config / client.config will be loaded automatically.
                hs_setup::clear_config_patched_flag();
            }
            restart_notice.set_visible(running && hs_setup::config_patched_this_run());
            let std_active = is_constructed_active();
            let bg_active = minion_pool::live().in_game;
            let bg_menu = mmr::MENU_VISIBLE.load(Ordering::Relaxed);
            let scene = hs_memory::view().scene;

            let (status_text, status_cls) = if !running {
                (tr("● Waiting for Hearthstone..."), "waiting")
            } else if std_active {
                (tr("● In Constructed Match"), "active")
            } else if bg_active {
                (tr("● In Battlegrounds Match"), "active")
            } else if bg_menu {
                (tr("● Battlegrounds Lobby"), "ready")
            } else if matches!(
                scene,
                Some(
                    hs_memory::SCENE_TOURNAMENT
                        | hs_memory::SCENE_FRIENDLY
                        | hs_memory::SCENE_TAVERN_BRAWL
                )
            ) {
                (tr("● Play / Deck Selection"), "ready")
            } else {
                (tr("● Hearthstone Running"), "ready")
            };
            status_pill.set_text(status_text);
            status_pill.remove_css_class("waiting");
            status_pill.remove_css_class("ready");
            status_pill.remove_css_class("active");
            status_pill.add_css_class(status_cls);

            let srev = session::SESSION_REV.load(Ordering::Relaxed);
            if srev != last_session_rev.get() {
                last_session_rev.set(srev);
                refresh_bg_overview(&bg_mmr_lbl, &bg_delta_lbl, &bg_heroes_box, &hero_art);
            }

            // Refresh Standard deck winrates whenever a Constructed match finishes
            let prev_std = last_std_active.replace(std_active);
            if prev_std && !std_active {
                refresh_std_overview(&std_decks_box, &hero_art);
            }

            glib::ControlFlow::Continue
        });

        Self { window }
    }

    /// Show and focus the PenguinStone Hub window.
    pub fn present(&self) {
        self.window.present();
    }
}

fn load_logo_picture(px: i32) -> Option<Picture> {
    let loader = gdk4::gdk_pixbuf::PixbufLoader::new();
    loader.set_size(px, px);
    loader.write(APP_LOGO_SVG).ok()?;
    loader.close().ok()?;
    let pb = loader.pixbuf()?;
    let pic = Picture::new();
    pic.set_size_request(px, px);
    pic.set_can_shrink(true);
    pic.set_halign(Align::Start);
    pic.set_valign(Align::Center);
    pic.set_hexpand(false);
    pic.set_vexpand(false);
    pic.set_paintable(Some(&gdk4::Texture::for_pixbuf(&pb)));
    Some(pic)
}

fn make_hero_portrait(art: &Arc<CardArtService>, card_id: &str) -> Picture {
    let pic = Picture::new();
    pic.set_size_request(32, 32);
    pic.set_can_shrink(true);
    pic.set_halign(Align::Start);
    pic.set_valign(Align::Center);
    pic.set_hexpand(false);
    pic.set_vexpand(false);
    pic.set_content_fit(gtk4::ContentFit::Cover);
    pic.add_css_class("ps-hub-portrait");
    if !card_id.is_empty() {
        let cached = art.cache_path(card_id);
        if cached.is_file() {
            if let Ok(pb) = gdk4::gdk_pixbuf::Pixbuf::from_file_at_scale(&cached, 32, 32, true) {
                pic.set_paintable(Some(&gdk4::Texture::for_pixbuf(&pb)));
            }
        } else {
            let art = Arc::clone(art);
            let id = card_id.to_string();
            let weak = pic.downgrade();
            glib::spawn_future_local(async move {
                if let Ok(path) = art.get(&id).await {
                    if let (Some(p), Ok(pb)) = (
                        weak.upgrade(),
                        gdk4::gdk_pixbuf::Pixbuf::from_file_at_scale(&path, 32, 32, true),
                    ) {
                        p.set_paintable(Some(&gdk4::Texture::for_pixbuf(&pb)));
                    }
                }
            });
        }
    }
    pic
}

fn build_overview_tab(
    hero_art: Arc<CardArtService>,
) -> (ScrolledWindow, Label, Label, Label, GtkBox, GtkBox) {
    let page = GtkBox::new(Orientation::Vertical, 12);
    page.add_css_class("ps-hub-page");

    // Shown only on first launch if PenguinStone patched log.config while Hearthstone
    // was already running (Hearthstone only reads log.config at startup).
    let restart_notice = Label::new(Some(
        tr("Hearthstone logging was just configured — restart Hearthstone once so live overlays can attach."),
    ));
    restart_notice.add_css_class("ps-hub-notice");
    restart_notice.set_wrap(true);
    restart_notice.set_xalign(0.0);
    restart_notice.set_visible(false);
    page.append(&restart_notice);

    // --- Battlegrounds Session Card ---
    let bg_card = GtkBox::new(Orientation::Vertical, 8);
    bg_card.add_css_class("ps-hub-card");

    let bg_hdr = GtkBox::new(Orientation::Horizontal, 8);
    let bg_title = Label::new(Some(tr("BATTLEGROUNDS SESSION")));
    bg_title.add_css_class("ps-hub-card-title");
    bg_title.set_hexpand(true);
    bg_title.set_xalign(0.0);
    bg_hdr.append(&bg_title);
    bg_card.append(&bg_hdr);

    let mmr_row = GtkBox::new(Orientation::Horizontal, 10);
    let bg_mmr_lbl = Label::new(Some("— MMR"));
    bg_mmr_lbl.add_css_class("ps-hub-stat-big");
    let bg_delta_lbl = Label::new(None);
    bg_delta_lbl.add_css_class("ps-hub-delta-flat");
    bg_delta_lbl.set_valign(Align::Center);
    mmr_row.append(&bg_mmr_lbl);
    mmr_row.append(&bg_delta_lbl);
    bg_card.append(&mmr_row);

    let bg_heroes_box = GtkBox::new(Orientation::Vertical, 5);
    bg_card.append(&bg_heroes_box);
    page.append(&bg_card);

    // --- Constructed Decks Card ---
    let std_card = GtkBox::new(Orientation::Vertical, 8);
    std_card.add_css_class("ps-hub-card");

    let std_hdr = GtkBox::new(Orientation::Horizontal, 8);
    let std_title = Label::new(Some(tr("STANDARD / CONSTRUCTED DECKS")));
    std_title.add_css_class("ps-hub-card-title");
    std_title.set_hexpand(true);
    std_title.set_xalign(0.0);
    let refresh_btn = Button::with_label(tr("Refresh"));
    refresh_btn.add_css_class("ps-hub-btn");
    std_hdr.append(&std_title);
    std_hdr.append(&refresh_btn);
    std_card.append(&std_hdr);

    let std_decks_box = GtkBox::new(Orientation::Vertical, 5);
    std_card.append(&std_decks_box);
    {
        let box_ref = std_decks_box.clone();
        let art_ref = Arc::clone(&hero_art);
        refresh_btn.connect_clicked(move |_| {
            refresh_std_overview(&box_ref, &art_ref);
        });
    }
    page.append(&std_card);

    // Hint footer
    let hint = Label::new(Some(
        tr("Tip: Drag the bottom-right corner of any overlay panel to resize it, or click ─ to collapse it to a + button."),
    ));
    hint.add_css_class("ps-hub-row-desc");
    hint.set_wrap(true);
    hint.set_xalign(0.0);
    page.append(&hint);

    let scroll = ScrolledWindow::builder()
        .hscrollbar_policy(PolicyType::Never)
        .vscrollbar_policy(PolicyType::Automatic)
        .child(&page)
        .build();
    (
        scroll,
        restart_notice,
        bg_mmr_lbl,
        bg_delta_lbl,
        bg_heroes_box,
        std_decks_box,
    )
}

fn refresh_bg_overview(
    mmr_lbl: &Label,
    delta_lbl: &Label,
    heroes_box: &GtkBox,
    hero_art: &Arc<CardArtService>,
) {
    let s = session::session();
    if let Some(ref cur) = s.current {
        mmr_lbl.set_text(&format!("{} MMR", format_number(cur.rating)));
    } else {
        mmr_lbl.set_text(tr("No BG MMR yet"));
    }

    delta_lbl.remove_css_class("ps-hub-delta-pos");
    delta_lbl.remove_css_class("ps-hub-delta-neg");
    delta_lbl.remove_css_class("ps-hub-delta-flat");
    match s.delta() {
        Some(d) if d > 0 => {
            delta_lbl.set_text(&format!("(+{d})"));
            delta_lbl.add_css_class("ps-hub-delta-pos");
            delta_lbl.set_visible(true);
        }
        Some(d) if d < 0 => {
            delta_lbl.set_text(&format!("({d})"));
            delta_lbl.add_css_class("ps-hub-delta-neg");
            delta_lbl.set_visible(true);
        }
        Some(_) => {
            delta_lbl.set_text("(±0)");
            delta_lbl.add_css_class("ps-hub-delta-flat");
            delta_lbl.set_visible(true);
        }
        None => {
            delta_lbl.set_visible(false);
        }
    }

    clear_box(heroes_box);
    if !s.games_log.is_empty() {
        for g in s.games_log.iter().rev().take(8) {
            let row = GtkBox::new(Orientation::Horizontal, 8);
            row.add_css_class("ps-hub-deck-row");
            let place = Label::new(Some(&format!("#{}", g.placement)));
            place.add_css_class(if g.placement <= 4 {
                "ps-hub-delta-pos"
            } else {
                "ps-hub-delta-neg"
            });
            place.set_valign(Align::Center);
            row.append(&place);
            if !g.hero_card_id.is_empty() {
                row.append(&make_hero_portrait(hero_art, &g.hero_card_id));
            }
            let name = if g.display_hero().is_empty() {
                tr("Battlegrounds Game").to_string()
            } else {
                g.display_hero().to_string()
            };
            let hero_lbl = Label::new(Some(&name));
            hero_lbl.add_css_class("ps-hub-row-title");
            hero_lbl.set_hexpand(true);
            hero_lbl.set_xalign(0.0);
            hero_lbl.set_valign(Align::Center);
            let board_hint = Label::new(Some(&trf("{} minions", &[&g.board.len()])));
            board_hint.add_css_class("ps-hub-row-desc");
            board_hint.set_valign(Align::Center);
            row.append(&hero_lbl);
            row.append(&board_hint);
            heroes_box.append(&row);
        }
    } else if !s.placements.is_empty() {
        let joined: Vec<String> = s
            .placements
            .iter()
            .rev()
            .take(8)
            .map(|p| format!("#{p}"))
            .collect();
        let lbl = Label::new(Some(&trf("Recent finishes: {}", &[&joined.join("  ")])));
        lbl.add_css_class("ps-hub-row-desc");
        lbl.set_xalign(0.0);
        heroes_box.append(&lbl);
    } else {
        let empty = Label::new(Some(
            tr("No Battlegrounds games played in this session yet. Hover finishes on the BG screen to inspect your final board."),
        ));
        empty.add_css_class("ps-hub-row-desc");
        empty.set_wrap(true);
        empty.set_xalign(0.0);
        heroes_box.append(&empty);
    }
}

fn refresh_std_overview(decks_box: &GtkBox, hero_art: &Arc<CardArtService>) {
    clear_box(decks_box);
    let path = ConstructedHistoryStore::default_path();
    let decks = ConstructedHistoryStore::open(&path)
        .and_then(|db| db.all_deck_summaries())
        .unwrap_or_default();

    if decks.is_empty() {
        let empty = Label::new(Some(
            tr("No Standard / Constructed matches recorded yet. Play a match to start tracking per-deck winrates."),
        ));
        empty.add_css_class("ps-hub-row-desc");
        empty.set_wrap(true);
        empty.set_xalign(0.0);
        decks_box.append(&empty);
        return;
    }

    for d in decks.iter().take(10) {
        let row = GtkBox::new(Orientation::Horizontal, 8);
        row.add_css_class("ps-hub-deck-row");

        let hero_cid = default_hero_card_id_for_class(&d.player_class);
        if !hero_cid.is_empty() {
            row.append(&make_hero_portrait(hero_art, hero_cid));
        }

        let name_col = GtkBox::new(Orientation::Vertical, 1);
        name_col.set_hexpand(true);
        name_col.set_valign(Align::Center);
        let name = Label::new(Some(&crate::i18n::tr_deck(&d.deck_name)));
        name.add_css_class("ps-hub-row-title");
        name.set_xalign(0.0);
        name.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        name_col.append(&name);
        if !d.player_class.is_empty() {
            let cls = Label::new(Some(crate::i18n::tr_shared(&d.player_class)));
            cls.add_css_class("ps-hub-row-desc");
            cls.set_xalign(0.0);
            name_col.append(&cls);
        }

        let stat = Label::new(Some(&format!(
            "{}-{} ({:.0}%)",
            d.wins,
            d.losses,
            d.winrate_pct(),
        )));
        stat.add_css_class(if d.winrate_pct() >= 50.0 {
            "ps-hub-delta-pos"
        } else {
            "ps-hub-delta-neg"
        });
        stat.set_valign(Align::Center);

        row.append(&name_col);
        row.append(&stat);
        decks_box.append(&row);
    }
}

fn build_standard_tab() -> ScrolledWindow {
    let page = GtkBox::new(Orientation::Vertical, 12);
    page.add_css_class("ps-hub-page");

    let card = GtkBox::new(Orientation::Vertical, 10);
    card.add_css_class("ps-hub-card");
    let hdr = Label::new(Some(tr("STANDARD / CONSTRUCTED OVERLAYS")));
    hdr.add_css_class("ps-hub-card-title");
    hdr.set_xalign(0.0);
    card.append(&hdr);

    card.append(&make_switch_row(
        tr("Pre-Game Deck & Winrate Preview"),
        tr("Show the selected decklist and winrate on the Play screen before queueing"),
        user_layout::std_deck_preview_visible(),
        |on| user_layout::set_std_deck_preview_visible(on),
    ));
    card.append(&Separator::new(Orientation::Horizontal));

    card.append(&make_switch_row(
        tr("Mulligan Winrate Overlay (HSMonk)"),
        tr("Show mulligan winrate, keep %, and kept impact directly above each opening card"),
        user_layout::std_mulligan_visible(),
        |on| user_layout::set_std_mulligan_visible(on),
    ));
    card.append(&Separator::new(Orientation::Horizontal));

    card.append(&make_switch_row(
        tr("My Deck Panel"),
        tr("Show remaining cards, hero portrait, tile artwork, and full card hover preview"),
        user_layout::std_deck_visible(),
        |on| user_layout::set_std_deck_visible(on),
    ));
    card.append(&Separator::new(Orientation::Horizontal));

    card.append(&make_switch_row(
        tr("Fade Drawn Cards In Place"),
        tr("Keep drawn cards dimmed in your decklist instead of removing them as you draw"),
        user_layout::std_fade_drawn_cards(),
        |on| user_layout::set_std_fade_drawn_cards(on),
    ));
    card.append(&Separator::new(Orientation::Horizontal));

    card.append(&make_switch_row(
        tr("Opponent Panel & On-Board Hand Badges"),
        tr("Track played cards, secrets, and show Coin / generated badges on opponent's hand"),
        user_layout::std_opp_visible(),
        |on| user_layout::set_std_opp_visible(on),
    ));
    card.append(&Separator::new(Orientation::Horizontal));

    card.append(&make_switch_row(
        tr("Board Counters Strip"),
        tr("Show live board attack totals and active deck/spell counters"),
        user_layout::std_counters_visible(),
        |on| user_layout::set_std_counters_visible(on),
    ));
    card.append(&Separator::new(Orientation::Horizontal));

    card.append(&make_switch_row(
        tr("LETHAL! Damage Indicator"),
        tr("Show a red alert pill when your board attack can kill the opponent"),
        !user_layout::lethal_alert_hidden(),
        |on| user_layout::set_lethal_alert_hidden(!on),
    ));
    page.append(&card);

    ScrolledWindow::builder()
        .hscrollbar_policy(PolicyType::Never)
        .vscrollbar_policy(PolicyType::Automatic)
        .child(&page)
        .build()
}

fn build_arena_tab() -> ScrolledWindow {
    let page = GtkBox::new(Orientation::Vertical, 12);
    page.add_css_class("ps-hub-page");

    // --- Arena Draft Overlays Card ---
    let card = GtkBox::new(Orientation::Vertical, 10);
    card.add_css_class("ps-hub-card");
    let hdr = Label::new(Some(tr("ARENA OVERLAYS")));
    hdr.add_css_class("ps-hub-card-title");
    hdr.set_xalign(0.0);
    card.append(&hdr);

    card.append(&make_switch_row(
        tr("Arena Draft Card & Hero Picker"),
        tr("Float live tier & Deck WR cards above offered Arena heroes, Legendary Buckets, and cards (Classic & Underground)"),
        user_layout::arena_picker_visible(),
        |on| user_layout::set_arena_picker_visible(on),
    ));
    card.append(&Separator::new(Orientation::Horizontal));

    card.append(&make_switch_row(
        tr("Deck Synergy Hover & Warnings"),
        tr("Show ⚠ for hard deck conflicts (e.g. Highlander) and ✦ badges for unambiguous deck synergies on hover"),
        user_layout::arena_synergy_visible(),
        |on| user_layout::set_arena_synergy_visible(on),
    ));
    card.append(&Separator::new(Orientation::Horizontal));

    card.append(&make_switch_row(
        tr("Underground Redraft Cut Helper"),
        tr("Highlight the lowest Deck WR cards to cut when trimming a 35-card Underground redraft deck back to 30"),
        user_layout::arena_redraft_cut_visible(),
        |on| user_layout::set_arena_redraft_cut_visible(on),
    ));
    page.append(&card);

    // --- Preview & Requirements Card ---
    let prev_card = GtkBox::new(Orientation::Vertical, 8);
    prev_card.add_css_class("ps-hub-card");
    let phdr = Label::new(Some(tr("ARENA PREVIEW & NOTES")));
    phdr.add_css_class("ps-hub-card-title");
    phdr.set_xalign(0.0);
    prev_card.append(&phdr);

    let prev_row = GtkBox::new(Orientation::Horizontal, 10);
    let prev_text = GtkBox::new(Orientation::Vertical, 2);
    prev_text.set_hexpand(true);
    let pt = Label::new(Some(tr("Preview Arena Overlays")));
    pt.add_css_class("ps-hub-row-title");
    pt.set_xalign(0.0);
    let pd = Label::new(Some(tr(
        "Test Draft Pick or Underground Redraft Cut overlays live on your desktop",
    )));
    pd.add_css_class("ps-hub-row-desc");
    pd.set_wrap(true);
    pd.set_xalign(0.0);
    prev_text.append(&pt);
    prev_text.append(&pd);

    let btns = GtkBox::new(Orientation::Horizontal, 4);
    btns.set_valign(Align::Center);
    let pick_btn = Button::with_label(tr("Draft Pick"));
    let cut_btn = Button::with_label(tr("Redraft Cut"));
    let off_btn = Button::with_label(tr("Off"));
    for b in [&pick_btn, &cut_btn, &off_btn] {
        b.add_css_class("ps-hub-seg");
    }
    let mark = |m: crate::ui::preview::PreviewMode, pb: &Button, cb: &Button, ob: &Button| {
        for b in [pb, cb, ob] {
            b.remove_css_class("active");
        }
        match m {
            crate::ui::preview::PreviewMode::Arena => pb.add_css_class("active"),
            crate::ui::preview::PreviewMode::ArenaRedraftCut => cb.add_css_class("active"),
            _ => ob.add_css_class("active"),
        }
    };
    mark(
        crate::ui::preview::active_mode(),
        &pick_btn,
        &cut_btn,
        &off_btn,
    );
    for (btn, mode) in [
        (&pick_btn, crate::ui::preview::PreviewMode::Arena),
        (&cut_btn, crate::ui::preview::PreviewMode::ArenaRedraftCut),
        (&off_btn, crate::ui::preview::PreviewMode::Off),
    ] {
        let pb = pick_btn.clone();
        let cb = cut_btn.clone();
        let ob = off_btn.clone();
        btn.connect_clicked(move |_| {
            crate::ui::preview::request_preview(mode);
            mark(mode, &pb, &cb, &ob);
        });
    }
    btns.append(&pick_btn);
    btns.append(&cut_btn);
    btns.append(&off_btn);
    prev_row.append(&prev_text);
    prev_row.append(&btns);
    prev_card.append(&prev_row);

    prev_card.append(&Separator::new(Orientation::Horizontal));

    let note = Label::new(Some(tr(
        "In-match Arena deck tracking works automatically from Power.log. Live Draft & Redraft overlays read choices from memory — start Hearthstone with `penguinstone --launch <command>` (or enable `ptrace_scope=0`).",
    )));
    note.add_css_class("ps-hub-row-desc");
    note.set_wrap(true);
    note.set_xalign(0.0);
    prev_card.append(&note);
    page.append(&prev_card);

    ScrolledWindow::builder()
        .hscrollbar_policy(PolicyType::Never)
        .vscrollbar_policy(PolicyType::Automatic)
        .child(&page)
        .build()
}

fn build_bg_tab() -> ScrolledWindow {
    let page = GtkBox::new(Orientation::Vertical, 12);
    page.add_css_class("ps-hub-page");

    // --- Overlays & Guides Card ---
    let card = GtkBox::new(Orientation::Vertical, 10);
    card.add_css_class("ps-hub-card");
    let hdr = Label::new(Some(tr("BATTLEGROUNDS OVERLAYS & GUIDES")));
    hdr.add_css_class("ps-hub-card-title");
    hdr.set_xalign(0.0);
    card.append(&hdr);

    card.append(&make_switch_row(
        tr("Minion List & Comp Guides"),
        tr("Show the tavern tier, tribe, keyword browser, and comp guides bar"),
        !user_layout::minions_hidden(),
        |on| user_layout::set_minions_hidden(!on),
    ));
    card.append(&Separator::new(Orientation::Horizontal));

    card.append(&make_switch_row(
        tr("Hero Picker Helper (Auto-Show)"),
        tr("Show tier & winrate cards directly above offered heroes at game start"),
        user_layout::bg_hero_picker_auto(),
        |on| user_layout::set_bg_hero_picker_auto(on),
    ));
    card.append(&Separator::new(Orientation::Horizontal));

    card.append(&make_switch_row(
        tr("High MMR Hero Rankings"),
        tr("Use Top 10% (~7.2k+ MMR) hero stats by default (also toggleable live above heroes)"),
        !matches!(
            user_layout::bg_hero_mmr_bracket(),
            crate::services::bg_hero_stats::MmrBracket::All
        ),
        |on| {
            user_layout::set_bg_hero_mmr_bracket(if on {
                crate::services::bg_hero_stats::MmrBracket::Top10
            } else {
                crate::services::bg_hero_stats::MmrBracket::All
            })
        },
    ));
    card.append(&Separator::new(Orientation::Horizontal));

    card.append(&make_switch_row(
        tr("Keep Hero Panel Pinned In-Game"),
        tr("Keep your picked hero's card visible after hero selection"),
        user_layout::bg_hero_guide_visible(),
        |on| user_layout::set_bg_hero_guide_visible(on),
    ));
    card.append(&Separator::new(Orientation::Horizontal));

    card.append(&make_switch_row(
        tr("Timewarped Shop Stats"),
        tr("Show card tiers and placement stats above offered Timewarped minions"),
        user_layout::bg_timewarped_visible(),
        |on| user_layout::set_bg_timewarped_visible(on),
    ));
    card.append(&Separator::new(Orientation::Horizontal));

    let comp_row = GtkBox::new(Orientation::Horizontal, 10);
    let comp_text = GtkBox::new(Orientation::Vertical, 2);
    comp_text.set_hexpand(true);
    let ct = Label::new(Some(tr("Composition Guides")));
    ct.add_css_class("ps-hub-row-title");
    ct.set_xalign(0.0);
    let cd = Label::new(Some(tr("Jump straight to the Comps view in the BG Minion bar")));
    cd.add_css_class("ps-hub-row-desc");
    cd.set_xalign(0.0);
    comp_text.append(&ct);
    comp_text.append(&cd);
    let comp_btn = Button::with_label(tr("Open Comps"));
    comp_btn.add_css_class("ps-hub-btn");
    comp_btn.set_valign(Align::Center);
    comp_btn.connect_clicked(|_| {
        user_layout::set_minions_hidden(false);
        crate::ui::panels::minion_tiers::request_view("comps");
    });
    comp_row.append(&comp_text);
    comp_row.append(&comp_btn);
    card.append(&comp_row);
    card.append(&Separator::new(Orientation::Horizontal));

    card.append(&make_switch_row(
        tr("Keep BG Session Panel Visible In-Game"),
        tr("By default, Session shows only on the first BG screen. Enable to also keep it on the left while playing"),
        user_layout::bg_session_in_game(),
        |on| user_layout::set_bg_session_in_game(on),
    ));
    card.append(&Separator::new(Orientation::Horizontal));

    card.append(&make_switch_row(
        tr("Opponent Portrait MMR"),
        tr("Show leaderboard ratings next to opponents' portraits"),
        !user_layout::ratings_hidden(),
        |on| user_layout::set_ratings_hidden(!on),
    ));
    card.append(&Separator::new(Orientation::Horizontal));

    card.append(&make_switch_row(
        tr("Top-Left BG Counters Strip"),
        tr("Show lingering buffs & game tallies in the top-left corner (off by default)"),
        !user_layout::bg_counters_hidden(),
        |on| user_layout::set_bg_counters_hidden(!on),
    ));
    card.append(&Separator::new(Orientation::Horizontal));

    // Tribe Display Style: Symbols vs Letters
    let tribe_row = GtkBox::new(Orientation::Horizontal, 10);
    let tribe_text = GtkBox::new(Orientation::Vertical, 2);
    tribe_text.set_hexpand(true);
    let t_title = Label::new(Some(tr("Tribe Bar Style")));
    t_title.add_css_class("ps-hub-row-title");
    t_title.set_xalign(0.0);
    let t_desc = Label::new(Some(tr("Choose Blizzard-style tribe symbols or letter abbreviations")));
    t_desc.add_css_class("ps-hub-row-desc");
    t_desc.set_xalign(0.0);
    t_desc.set_wrap(true);
    tribe_text.append(&t_title);
    tribe_text.append(&t_desc);

    let seg_box = GtkBox::new(Orientation::Horizontal, 4);
    seg_box.set_valign(Align::Center);
    let sym_btn = Button::with_label(tr("Symbols"));
    sym_btn.add_css_class("ps-hub-seg");
    let let_btn = Button::with_label(tr("Letters"));
    let_btn.add_css_class("ps-hub-seg");
    if user_layout::tribe_text_labels() {
        let_btn.add_css_class("active");
    } else {
        sym_btn.add_css_class("active");
    }
    {
        let sb = sym_btn.clone();
        let lb = let_btn.clone();
        sym_btn.connect_clicked(move |_| {
            user_layout::set_tribe_text_labels(false);
            sb.add_css_class("active");
            lb.remove_css_class("active");
        });
    }
    {
        let sb = sym_btn.clone();
        let lb = let_btn.clone();
        let_btn.connect_clicked(move |_| {
            user_layout::set_tribe_text_labels(true);
            lb.add_css_class("active");
            sb.remove_css_class("active");
        });
    }
    seg_box.append(&sym_btn);
    seg_box.append(&let_btn);
    tribe_row.append(&tribe_text);
    tribe_row.append(&seg_box);
    card.append(&tribe_row);

    page.append(&card);

    // --- Individual Keyword Toggles Card ---
    let kw_card = GtkBox::new(Orientation::Vertical, 8);
    kw_card.add_css_class("ps-hub-card");
    let khdr = Label::new(Some(tr("MINION BAR KEYWORDS (CLICK TO TOGGLE EACH)")));
    khdr.add_css_class("ps-hub-card-title");
    khdr.set_xalign(0.0);
    kw_card.append(&khdr);

    let kdesc = Label::new(Some(
        tr("Pick exactly which keyword filter buttons appear in your in-game Battlegrounds minion bar."),
    ));
    kdesc.add_css_class("ps-hub-row-desc");
    kdesc.set_wrap(true);
    kdesc.set_xalign(0.0);
    kw_card.append(&kdesc);

    let flow = FlowBox::new();
    flow.set_selection_mode(SelectionMode::None);
    flow.set_row_spacing(6);
    flow.set_column_spacing(6);
    flow.set_max_children_per_line(3);
    flow.set_homogeneous(false);

    for k in Keyword::ALL {
        let default_on = !k.is_extra();
        let enabled = user_layout::bg_keyword_enabled(k.short(), default_on);
        let btn = Button::with_label(&format!("{} ({})", k.name(), crate::ui::panels::minion_tiers::kw_pill_label(k)));
        btn.add_css_class("ps-hub-kw-chip");
        if enabled {
            btn.add_css_class("active");
        }
        let short = k.short();
        let b_ref = btn.clone();
        btn.connect_clicked(move |_| {
            let now = !user_layout::bg_keyword_enabled(short, default_on);
            user_layout::set_bg_keyword_enabled(short, now);
            if now {
                b_ref.add_css_class("active");
            } else {
                b_ref.remove_css_class("active");
            }
        });
        flow.append(&btn);
    }
    kw_card.append(&flow);
    page.append(&kw_card);

    // Session info note
    let sess_card = GtkBox::new(Orientation::Vertical, 6);
    sess_card.add_css_class("ps-hub-card");
    let shdr = Label::new(Some(tr("BG SESSION PANEL")));
    shdr.add_css_class("ps-hub-card-title");
    shdr.set_xalign(0.0);
    sess_card.append(&shdr);

    let sdesc = Label::new(Some(
        tr("Appears on the left-middle of the first Battlegrounds screen with your MMR delta, heroes & finishes (hover to see your final board), and the New Session button."),
    ));
    sdesc.add_css_class("ps-hub-row-desc");
    sdesc.set_wrap(true);
    sdesc.set_xalign(0.0);
    sess_card.append(&sdesc);
    page.append(&sess_card);

    ScrolledWindow::builder()
        .hscrollbar_policy(PolicyType::Never)
        .vscrollbar_policy(PolicyType::Automatic)
        .child(&page)
        .build()
}

fn build_setup_tab(logs_dir: Option<PathBuf>) -> ScrolledWindow {
    let page = GtkBox::new(Orientation::Vertical, 12);
    page.add_css_class("ps-hub-page");

    // --- Appearance, Live Theme CSS & Overlay Preview Card ---
    let look_card = GtkBox::new(Orientation::Vertical, 10);
    look_card.add_css_class("ps-hub-card");

    let lhdr = Label::new(Some(tr("APPEARANCE & LIVE PREVIEW")));
    lhdr.add_css_class("ps-hub-card-title");
    lhdr.set_xalign(0.0);
    look_card.append(&lhdr);

    // 1. Global Overlay Opacity Slider
    let op_row = GtkBox::new(Orientation::Horizontal, 10);
    let op_text = GtkBox::new(Orientation::Vertical, 2);
    op_text.set_hexpand(true);
    let op_title = Label::new(Some(tr("Overlay Opacity")));
    op_title.add_css_class("ps-hub-row-title");
    op_title.set_xalign(0.0);
    let op_desc = Label::new(Some(tr("Adjust transparency across all in-game overlays live")));
    op_desc.add_css_class("ps-hub-row-desc");
    op_desc.set_xalign(0.0);
    op_text.append(&op_title);
    op_text.append(&op_desc);

    let init_pct = (user_layout::overlay_opacity() * 100.0).round();
    let op_val_lbl = Label::new(Some(&format!("{:.0}%", init_pct)));
    op_val_lbl.add_css_class("ps-hub-val");
    op_val_lbl.set_width_chars(4);
    op_val_lbl.set_xalign(1.0);

    let scale = gtk4::Scale::with_range(Orientation::Horizontal, 45.0, 100.0, 1.0);
    scale.set_draw_value(false);
    scale.set_size_request(136, -1);
    scale.set_valign(Align::Center);
    scale.set_value(init_pct);
    {
        let lbl = op_val_lbl.clone();
        scale.connect_value_changed(move |s| {
            let pct = s.value().round();
            lbl.set_text(&format!("{pct:.0}%"));
            user_layout::set_overlay_opacity(pct / 100.0);
        });
    }
    op_row.append(&op_text);
    op_row.append(&scale);
    op_row.append(&op_val_lbl);
    look_card.append(&op_row);
    look_card.append(&Separator::new(Orientation::Horizontal));

    // 2. Live Overlay Preview segmented control (no Hearthstone launch required)
    let prev_row = GtkBox::new(Orientation::Horizontal, 8);
    let prev_text = GtkBox::new(Orientation::Vertical, 2);
    prev_text.set_hexpand(true);
    let pt = Label::new(Some(tr("Overlay Preview Mode")));
    pt.add_css_class("ps-hub-row-title");
    pt.set_xalign(0.0);
    let pd = Label::new(Some(tr("Preview BG or Standard overlays live on your desktop without launching Hearthstone")));
    pd.add_css_class("ps-hub-row-desc");
    pd.set_wrap(true);
    pd.set_xalign(0.0);
    prev_text.append(&pt);
    prev_text.append(&pd);

    let prev_btns = GtkBox::new(Orientation::Horizontal, 4);
    prev_btns.set_valign(Align::Center);
    let bg_prev_btn = Button::with_label("BG");
    let std_prev_btn = Button::with_label("Standard");
    let arena_prev_btn = Button::with_label("Arena");
    let stop_prev_btn = Button::with_label(tr("Off"));
    for b in [&bg_prev_btn, &std_prev_btn, &arena_prev_btn, &stop_prev_btn] {
        b.add_css_class("ps-hub-seg");
    }
    let mark_preview = |mode: crate::ui::preview::PreviewMode,
                        bg_b: &Button,
                        std_b: &Button,
                        ar_b: &Button,
                        off_b: &Button| {
        for b in [bg_b, std_b, ar_b, off_b] {
            b.remove_css_class("active");
        }
        match mode {
            crate::ui::preview::PreviewMode::Battlegrounds => bg_b.add_css_class("active"),
            crate::ui::preview::PreviewMode::Standard => std_b.add_css_class("active"),
            crate::ui::preview::PreviewMode::Arena
            | crate::ui::preview::PreviewMode::ArenaRedraftCut => ar_b.add_css_class("active"),
            crate::ui::preview::PreviewMode::Off => off_b.add_css_class("active"),
        }
    };
    mark_preview(
        crate::ui::preview::active_mode(),
        &bg_prev_btn,
        &std_prev_btn,
        &arena_prev_btn,
        &stop_prev_btn,
    );
    for (btn, mode) in [
        (&bg_prev_btn, crate::ui::preview::PreviewMode::Battlegrounds),
        (&std_prev_btn, crate::ui::preview::PreviewMode::Standard),
        (&arena_prev_btn, crate::ui::preview::PreviewMode::Arena),
        (&stop_prev_btn, crate::ui::preview::PreviewMode::Off),
    ] {
        let bg_b = bg_prev_btn.clone();
        let std_b = std_prev_btn.clone();
        let ar_b = arena_prev_btn.clone();
        let off_b = stop_prev_btn.clone();
        btn.connect_clicked(move |_| {
            crate::ui::preview::request_preview(mode);
            mark_preview(mode, &bg_b, &std_b, &ar_b, &off_b);
        });
    }
    prev_btns.append(&bg_prev_btn);
    prev_btns.append(&std_prev_btn);
    prev_btns.append(&arena_prev_btn);
    prev_btns.append(&stop_prev_btn);
    prev_row.append(&prev_text);
    prev_row.append(&prev_btns);
    look_card.append(&prev_row);
    look_card.append(&Separator::new(Orientation::Horizontal));

    // 3. Custom Live-Reload CSS (`~/.config/penguinstone/theme.css`)
    let css_row = GtkBox::new(Orientation::Horizontal, 10);
    let css_text = GtkBox::new(Orientation::Vertical, 2);
    css_text.set_hexpand(true);
    let ct = Label::new(Some(tr("Live-Reload Custom CSS")));
    ct.add_css_class("ps-hub-row-title");
    ct.set_xalign(0.0);
    let css_path_str = crate::ui::theme::user_theme_path()
        .map(|p| p.display().to_string())
        .unwrap_or_else(|| "~/.config/penguinstone/theme.css".to_string());
    let cd = Label::new(Some(&trf("Edits to {} apply instantly with zero restart", &[&css_path_str])));
    cd.add_css_class("ps-hub-row-desc");
    cd.set_wrap(true);
    cd.set_xalign(0.0);
    css_text.append(&ct);
    css_text.append(&cd);
    let css_btn = Button::with_label(tr("Edit theme.css"));
    css_btn.add_css_class("ps-hub-btn");
    css_btn.set_valign(Align::Center);
    css_btn.connect_clicked(|_| {
        if let Some(p) = crate::ui::theme::ensure_user_theme_file() {
            let _ = std::process::Command::new("xdg-open").arg(&p).spawn();
        }
    });
    css_row.append(&css_text);
    css_row.append(&css_btn);
    look_card.append(&css_row);
    page.append(&look_card);

    // --- App Updates Card (current version, live status, one-click check & restart) ---
    let upd_card = GtkBox::new(Orientation::Vertical, 8);
    upd_card.add_css_class("ps-hub-card");
    let uhdr = Label::new(Some(tr("UPDATES")));
    uhdr.add_css_class("ps-hub-card-title");
    uhdr.set_xalign(0.0);
    upd_card.append(&uhdr);

    let upd_row = GtkBox::new(Orientation::Horizontal, 10);
    let upd_text = GtkBox::new(Orientation::Vertical, 2);
    upd_text.set_hexpand(true);
    let utitle = Label::new(Some(&format!(
        "PenguinStone v{}",
        crate::services::updater::VERSION
    )));
    utitle.add_css_class("ps-hub-row-title");
    utitle.set_xalign(0.0);
    let udesc = Label::new(Some(if crate::services::updater::is_appimage() {
        tr("AppImage auto-updates in the background")
    } else {
        tr("Installed from source — click to check GitHub Releases")
    }));
    udesc.add_css_class("ps-hub-row-desc");
    udesc.set_wrap(true);
    udesc.set_xalign(0.0);
    upd_text.append(&utitle);
    upd_text.append(&udesc);

    let upd_btns = GtkBox::new(Orientation::Horizontal, 6);
    upd_btns.set_valign(Align::Center);
    let check_upd_btn = Button::with_label(tr("Check for Updates"));
    check_upd_btn.add_css_class("ps-hub-btn");
    check_upd_btn.connect_clicked(|_| {
        crate::services::updater::check_now();
    });
    let apply_upd_btn = Button::with_label(tr("Restart & Update"));
    apply_upd_btn.add_css_class("ps-hub-btn");
    apply_upd_btn.add_css_class("gold");
    apply_upd_btn.set_visible(false);
    let manual_url = Rc::new(std::cell::RefCell::new(String::new()));
    {
        let url_ref = Rc::clone(&manual_url);
        apply_upd_btn.connect_clicked(move |btn| {
            let url = url_ref.borrow().clone();
            if !url.is_empty() {
                let _ = std::process::Command::new("xdg-open").arg(&url).spawn();
            } else if crate::services::updater::spawn_restart() {
                if let Some(app) = btn
                    .root()
                    .and_then(|r| r.downcast::<ApplicationWindow>().ok())
                    .and_then(|w| w.application())
                {
                    app.quit();
                }
            }
        });
    }
    upd_btns.append(&check_upd_btn);
    upd_btns.append(&apply_upd_btn);
    upd_row.append(&upd_text);
    upd_row.append(&upd_btns);
    upd_card.append(&upd_row);
    page.append(&upd_card);

    // Keep the Updates card synced with updater::status_rev()
    {
        let desc_w = udesc.downgrade();
        let check_w = check_upd_btn.downgrade();
        let apply_w = apply_upd_btn.downgrade();
        let url_ref = Rc::clone(&manual_url);
        let last_rev = Cell::new(u64::MAX);
        glib::timeout_add_local(Duration::from_millis(500), move || {
            let (Some(desc), Some(chk), Some(app_b)) =
                (desc_w.upgrade(), check_w.upgrade(), apply_w.upgrade())
            else {
                return glib::ControlFlow::Break;
            };
            let rev = crate::services::updater::status_rev();
            if rev == last_rev.get() {
                return glib::ControlFlow::Continue;
            }
            last_rev.set(rev);
            use crate::services::updater::UpdateState;
            match crate::services::updater::status() {
                UpdateState::Idle => {}
                UpdateState::Checking => {
                    desc.set_text(tr("Checking GitHub Releases..."));
                    chk.set_sensitive(false);
                    app_b.set_visible(false);
                }
                UpdateState::UpToDate => {
                    desc.set_text(&trf(
                        "Up to date (v{})",
                        &[&crate::services::updater::VERSION],
                    ));
                    chk.set_sensitive(true);
                    app_b.set_visible(false);
                }
                UpdateState::Downloading(v) => {
                    desc.set_text(&trf("Downloading v{}...", &[&v]));
                    chk.set_sensitive(false);
                    app_b.set_visible(false);
                }
                UpdateState::ReadyToRestart(v) => {
                    desc.set_text(&trf("v{} downloaded — restart to apply", &[&v]));
                    *url_ref.borrow_mut() = String::new();
                    app_b.set_label(tr("Restart & Update"));
                    app_b.set_visible(true);
                    chk.set_sensitive(false);
                }
                UpdateState::AvailableManual { version, url } => {
                    desc.set_text(&trf("v{} available on GitHub Releases", &[&version]));
                    *url_ref.borrow_mut() = url;
                    app_b.set_label(tr("Open Release"));
                    app_b.set_visible(true);
                    chk.set_sensitive(true);
                }
                UpdateState::Error(msg) => {
                    desc.set_text(&trf("Update check failed: {}", &[&msg]));
                    chk.set_sensitive(true);
                    app_b.set_visible(false);
                }
            }
            glib::ControlFlow::Continue
        });
    }

    // --- Hearthstone Config & Diagnostics Card ---
    let diag_card = GtkBox::new(Orientation::Vertical, 8);
    diag_card.add_css_class("ps-hub-card");

    let dhdr = GtkBox::new(Orientation::Horizontal, 8);
    let dtitle = Label::new(Some(tr("HEARTHSTONE SETUP & DIAGNOSTICS")));
    dtitle.add_css_class("ps-hub-card-title");
    dtitle.set_hexpand(true);
    dtitle.set_xalign(0.0);
    let fix_btn = Button::with_label(tr("Auto-Fix Config"));
    fix_btn.add_css_class("ps-hub-btn");
    fix_btn.add_css_class("gold");
    dhdr.append(&dtitle);
    dhdr.append(&fix_btn);
    diag_card.append(&dhdr);

    let diag_list = GtkBox::new(Orientation::Vertical, 5);
    diag_card.append(&diag_list);

    populate_diagnostics(&diag_list, logs_dir.as_deref(), false);
    {
        let dl = diag_list.clone();
        let ld = logs_dir.clone();
        fix_btn.connect_clicked(move |_| {
            populate_diagnostics(&dl, ld.as_deref(), true);
        });
    }
    page.append(&diag_card);

    // --- Overlay Layout & UI Scale Card ---
    let layout_card = GtkBox::new(Orientation::Vertical, 10);
    layout_card.add_css_class("ps-hub-card");
    let lhdr = Label::new(Some(tr("OVERLAY LAYOUT & SCALE")));
    lhdr.add_css_class("ps-hub-card-title");
    lhdr.set_xalign(0.0);
    layout_card.append(&lhdr);

    layout_card.append(&make_switch_row(
        tr("Lock Panels"),
        tr("Panels can't be dragged or resized by accident in-game (handy on touch screens)"),
        user_layout::panels_locked(),
        user_layout::set_panels_locked,
    ));
    layout_card.append(&Separator::new(Orientation::Horizontal));

    layout_card.append(&make_switch_row(
        tr("Move Overlays Mode"),
        tr("Drag any overlay panel anywhere, even locked or click-through ones"),
        layer::edit_mode(),
        |on| layer::set_edit_mode(on),
    ));
    layout_card.append(&Separator::new(Orientation::Horizontal));

    let reset_row = GtkBox::new(Orientation::Horizontal, 10);
    let rtxt = Label::new(Some(tr("Reset all overlay panel positions and custom corner-resize scales")));
    rtxt.add_css_class("ps-hub-row-desc");
    rtxt.set_hexpand(true);
    rtxt.set_xalign(0.0);
    rtxt.set_wrap(true);
    let reset_pos_btn = Button::with_label(tr("Reset Positions"));
    reset_pos_btn.add_css_class("ps-hub-btn");
    reset_pos_btn.set_valign(Align::Center);
    reset_pos_btn.connect_clicked(|_| {
        layer::reset_positions();
    });
    reset_row.append(&rtxt);
    reset_row.append(&reset_pos_btn);
    layout_card.append(&reset_row);
    layout_card.append(&Separator::new(Orientation::Horizontal));

    // UI Scale selector (Auto / 1x / 2x)
    let scale_row = GtkBox::new(Orientation::Horizontal, 10);
    let stxt = GtkBox::new(Orientation::Vertical, 2);
    stxt.set_hexpand(true);
    let stitle = Label::new(Some(tr("Overlay UI Scale")));
    stitle.add_css_class("ps-hub-row-title");
    stitle.set_xalign(0.0);
    let sdesc = Label::new(Some(tr("Applies on next launch (Auto uses 2x on 4K displays)")));
    sdesc.add_css_class("ps-hub-row-desc");
    sdesc.set_xalign(0.0);
    stxt.append(&stitle);
    stxt.append(&sdesc);

    let sseg = GtkBox::new(Orientation::Horizontal, 4);
    sseg.set_valign(Align::Center);
    let b_auto = Button::with_label("Auto");
    let b_1x = Button::with_label("1x");
    let b_2x = Button::with_label("2x");
    for b in [&b_auto, &b_1x, &b_2x] {
        b.add_css_class("ps-hub-seg");
    }
    let mark_scale = |choice: Option<i32>, a: &Button, b1: &Button, b2: &Button| {
        for b in [a, b1, b2] {
            b.remove_css_class("active");
        }
        match choice {
            None => a.add_css_class("active"),
            Some(1) => b1.add_css_class("active"),
            _ => b2.add_css_class("active"),
        }
    };
    mark_scale(user_layout::ui_scale_choice(), &b_auto, &b_1x, &b_2x);
    for (btn, val) in [(&b_auto, None), (&b_1x, Some(1)), (&b_2x, Some(2))] {
        let a = b_auto.clone();
        let b1 = b_1x.clone();
        let b2 = b_2x.clone();
        btn.connect_clicked(move |_| {
            user_layout::set_ui_scale_choice(val);
            mark_scale(val, &a, &b1, &b2);
        });
    }
    sseg.append(&b_auto);
    sseg.append(&b_1x);
    sseg.append(&b_2x);
    scale_row.append(&stxt);
    scale_row.append(&sseg);
    layout_card.append(&scale_row);
    layout_card.append(&Separator::new(Orientation::Horizontal));

    // Interface language (Auto / English / Français)
    let lang_row = GtkBox::new(Orientation::Horizontal, 10);
    let ltxt = GtkBox::new(Orientation::Vertical, 2);
    ltxt.set_hexpand(true);
    let ltitle = Label::new(Some(tr("Language")));
    ltitle.add_css_class("ps-hub-row-title");
    ltitle.set_xalign(0.0);
    let ldesc = Label::new(Some(tr("Applies on next launch (Auto follows the system)")));
    ldesc.add_css_class("ps-hub-row-desc");
    ldesc.set_xalign(0.0);
    ldesc.set_wrap(true);
    ltxt.append(&ltitle);
    ltxt.append(&ldesc);
    lang_row.append(&ltxt);
    let lseg = GtkBox::new(Orientation::Horizontal, 4);
    lseg.set_valign(Align::Center);
    let choices = [("Auto", None), ("English", Some("en")), ("Français", Some("fr"))];
    let buttons: Vec<Button> = choices.iter().map(|(name, _)| Button::with_label(name)).collect();
    let current = user_layout::language();
    for (btn, (_, code)) in buttons.iter().zip(choices) {
        btn.add_css_class("ps-hub-seg");
        if current.as_deref() == code {
            btn.add_css_class("active");
        }
        let all = buttons.clone();
        btn.connect_clicked(move |b| {
            user_layout::set_language(code);
            for other in &all {
                other.remove_css_class("active");
            }
            b.add_css_class("active");
        });
        lseg.append(btn);
    }
    lang_row.append(&lseg);
    layout_card.append(&lang_row);

    page.append(&layout_card);

    ScrolledWindow::builder()
        .hscrollbar_policy(PolicyType::Never)
        .vscrollbar_policy(PolicyType::Automatic)
        .child(&page)
        .build()
}

fn populate_diagnostics(container: &GtkBox, logs_dir: Option<&std::path::Path>, apply_fix: bool) {
    clear_box(container);
    let report = hs_setup::run_doctor(logs_dir, apply_fix);

    let add_line = |ok: bool, label: &str, detail: String| {
        let row = GtkBox::new(Orientation::Vertical, 1);
        let top = Label::new(Some(&format!("{}  {}", if ok { "✓" } else { "⚠" }, label)));
        top.add_css_class(if ok {
            "ps-hub-diag-ok"
        } else {
            "ps-hub-diag-warn"
        });
        top.set_xalign(0.0);
        let sub = Label::new(Some(&detail));
        sub.add_css_class("ps-hub-mono");
        sub.set_xalign(0.0);
        sub.set_ellipsize(gtk4::pango::EllipsizeMode::Middle);
        row.append(&top);
        row.append(&sub);
        container.append(&row);
    };

    add_line(
        report.hs_install_dir.is_some(),
        tr("Hearthstone Installation"),
        report
            .hs_install_dir
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| tr("Not detected (start Hearthstone once or set HEARTHSTONE_PREFIX)").into()),
    );

    let log_cfg_ok = !report.log_config_paths.is_empty()
        && report.log_config_paths.iter().all(|(_, ok)| *ok);
    add_line(
        log_cfg_ok,
        "log.config (Power + Decks)",
        if log_cfg_ok {
            tr("Configured for both Standard & Battlegrounds").into()
        } else {
            tr("Incomplete — click Auto-Fix Config").into()
        },
    );

    add_line(
        report.client_config_ok,
        tr("client.config (10 MB Wine Log Cap Fix)"),
        if report.client_config_ok {
            tr("FileSizeLimit.Int=-1 enabled").into()
        } else {
            tr("Missing — click Auto-Fix Config").into()
        },
    );

    // With --launch the game's memory is readable whatever ptrace_scope says.
    let ptrace_ok = report.ptrace_scope.as_deref() == Some("0") || hs_memory::view().ok;
    add_line(
        ptrace_ok,
        tr("Memory Reader"),
        if ptrace_ok {
            tr("BG tribes, opponent hover & Play-screen deck picker enabled").into()
        } else {
            tr("Restricted — start with `penguinstone --launch <command>` or set `sysctl kernel.yama.ptrace_scope=0`").into()
        },
    );

    add_line(
        true,
        tr("Display Session"),
        trf(
            "{} ({}) · Overlay backend: {}",
            &[&report.desktop_env, &report.session_type, &if layer::using_x11() {
                "X11 / XWayland"
            } else {
                "Wayland layer-shell"
            }],
        ),
    );
}

fn make_switch_row(
    title: &str,
    description: &str,
    initial: bool,
    on_toggle: impl Fn(bool) + 'static,
) -> GtkBox {
    let row = GtkBox::new(Orientation::Horizontal, 12);

    let text_col = GtkBox::new(Orientation::Vertical, 2);
    text_col.set_hexpand(true);
    let t = Label::new(Some(title));
    t.add_css_class("ps-hub-row-title");
    t.set_xalign(0.0);
    let d = Label::new(Some(description));
    d.add_css_class("ps-hub-row-desc");
    d.set_xalign(0.0);
    d.set_wrap(true);
    text_col.append(&t);
    text_col.append(&d);

    let sw = Switch::new();
    sw.set_active(initial);
    sw.set_valign(Align::Center);
    sw.connect_state_set(move |_, active| {
        on_toggle(active);
        glib::Propagation::Proceed
    });

    row.append(&text_col);
    row.append(&sw);
    row
}

fn clear_box(b: &GtkBox) {
    while let Some(child) = b.first_child() {
        b.remove(&child);
    }
}

fn format_number(n: u32) -> String {
    let s = n.to_string();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hub_css_defines_core_classes() {
        let css = hub_css();
        assert!(css.contains(".ps-hub-window"));
        assert!(css.contains(".ps-hub-card"));
        assert!(css.contains(".ps-hub-status.waiting"));
        assert!(css.contains("background-image: none;"));
    }

    #[test]
    fn formats_mmr_numbers() {
        assert_eq!(format_number(950), "950");
        assert_eq!(format_number(1432), "1,432");
        assert_eq!(format_number(12345), "12,345");
    }
}
