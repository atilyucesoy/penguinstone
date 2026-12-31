//! Overlay placement that works with and without wlr-layer-shell.
//!
//! The panels were written against `gtk4_layer_shell::LayerShell`
//! (anchors + margins on a monitor). GNOME/Mutter does not implement
//! layer-shell, so there the windows ended up as ordinary toplevels
//! placed wherever the compositor wanted.
//!
//! This module offers the same calls through [`OverlayLayer`]:
//! - on a Wayland compositor with layer-shell it forwards to
//!   gtk4-layer-shell unchanged;
//! - on the X11 backend (GNOME runs us under XWayland, next to the game)
//!   it turns each window into an override-redirect X11 window, which the
//!   window manager neither moves nor decorates and keeps above normal
//!   windows, and positions it from the same anchors and margins.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::OnceLock;
use std::time::Duration;

use gtk4::gdk;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4_layer_shell::LayerShell;
pub use gtk4_layer_shell::{Edge, KeyboardMode, Layer};
use tracing::{debug, warn};

const STATE_KEY: &str = "bgt-x11-layer-state";

/// Placement backend in use for this process.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Backend {
    /// Real wlr-layer-shell (KDE, Sway, Hyprland, ...).
    LayerShell,
    /// Override-redirect X11 windows (GNOME via XWayland, or plain X11).
    X11,
}

/// Detects the backend once, from the default GDK display.
pub fn backend() -> Backend {
    static BACKEND: OnceLock<Backend> = OnceLock::new();
    *BACKEND.get_or_init(|| {
        let is_x11 = gdk::Display::default()
            .map(|d| d.is::<gdk4_x11::X11Display>())
            .unwrap_or(false);
        let b = if is_x11 { Backend::X11 } else { Backend::LayerShell };
        tracing::info!("Overlay placement backend: {:?}", b);
        b
    })
}

/// Returns `true` when running on the X11 override-redirect overlay backend
/// (GNOME Wayland via XWayland, or plain X11).
pub fn using_x11() -> bool {
    backend() == Backend::X11
}

/// Chooses the GDK backend before GTK starts.
///
/// GNOME has no layer-shell, so on GNOME we run the UI under XWayland,
/// where we can place our own windows above the game. Override with
/// `BGT_OVERLAY=layer-shell` or `BGT_OVERLAY=x11`; an explicit
/// `GDK_BACKEND` always wins.
///
/// # Safety
/// Must be called at the very start of `main`, before any other thread
/// exists (it sets an environment variable).
pub unsafe fn select_gdk_backend() {
    // Variables an earlier copy of the tracker set (inherited through a
    // restart) are ours to decide again, not the user's.
    if std::env::var_os("BGT_ENV_SET").is_some() || std::env::var_os("BGT_GDK_SCALE_SET").is_some() {
        for v in ["GDK_BACKEND", "GDK_SCALE", "GSK_RENDERER", "BGT_GDK_SCALE_SET"] {
            // SAFETY: caller guarantees no other threads are running yet.
            unsafe { std::env::remove_var(v) };
        }
    }
    // SAFETY: as above.
    unsafe { std::env::set_var("BGT_ENV_SET", "1") };
    let explicit = std::env::var("GDK_BACKEND").ok().map(|b| b.to_lowercase());
    let pref = std::env::var("BGT_OVERLAY").unwrap_or_default().to_lowercase();
    let desktop = std::env::var("XDG_CURRENT_DESKTOP")
        .unwrap_or_default()
        .to_lowercase();
    let use_x11 = match (explicit.as_deref(), pref.as_str()) {
        (Some(b), _) => b.split(',').next() == Some("x11"),
        (None, "x11") => true,
        (None, "layer-shell" | "layershell" | "wayland") => false,
        _ => desktop.split(':').any(|d| d == "gnome" || d == "ubuntu" || d == "unity"),
    };
    if use_x11 && std::env::var_os("DISPLAY").is_some() {
        // SAFETY: caller guarantees no other threads are running yet.
        unsafe { std::env::set_var("GDK_BACKEND", "x11") };
        // Panel size: GTK draws everything 2x on 4K so it looks as designed
        // for 1080p. User choice from layout.json, else automatic.
        // The size button's choice wins, then a GDK_SCALE the user set
        // themselves, then automatic.
        let from_env = std::env::var("GDK_SCALE")
            .ok()
            .and_then(|v| v.trim().parse::<i32>().ok())
            .filter(|v| (1..=4).contains(v));
        let (scale, source) = match (crate::ui::user_layout::ui_scale_choice(), from_env) {
            (Some(c), _) => (c, "size button".to_string()),
            (None, Some(e)) => (e, "GDK_SCALE from the environment".to_string()),
            (None, None) => {
                let (s, h) = auto_ui_scale();
                (s, format!("automatic, X screen height {h}"))
            }
        };
        // SAFETY: caller guarantees no other threads are running yet.
        unsafe {
            std::env::set_var("GDK_SCALE", scale.to_string());
        }
        let _ = SCALE_SOURCE.set(format!("{scale}x ({source})"));
        // GPU rendering of see-through X11 windows comes out black on some
        // setups (seen on GNOME + NVIDIA); the panels are small, so draw
        // them in software, which keeps transparency working.
        if std::env::var_os("GSK_RENDERER").is_none() {
            unsafe { std::env::set_var("GSK_RENDERER", "cairo") };
        }
    }
}

/// 2 when the X screen is at least 2160 px tall (a 4K monitor), else 1.
fn auto_ui_scale() -> (i32, u16) {
    use x11rb::connection::Connection;
    match x11rb::connect(None) {
        Ok((c, screen)) => {
            let h = c.setup().roots.get(screen).map(|r| r.height_in_pixels).unwrap_or(0);
            (if h >= 2000 { 2 } else { 1 }, h)
        }
        Err(_) => (1, 0),
    }
}

/// How the UI size was picked (for the log).
static SCALE_SOURCE: std::sync::OnceLock<String> = std::sync::OnceLock::new();

/// How the UI size was picked, e.g. "2x (automatic, X screen height 2160)".
pub fn scale_source() -> Option<&'static str> {
    SCALE_SOURCE.get().map(String::as_str)
}

/// GTK's UI scale for this run (1 or 2).
pub fn ui_scale() -> i32 {
    gdk::Display::default()
        .and_then(|d| d.monitors().item(0))
        .and_then(|m| m.downcast::<gdk::Monitor>().ok())
        .map(|m| m.scale_factor())
        .unwrap_or(1)
        .max(1)
}

#[derive(Default)]
struct X11State {
    /// top, bottom, left, right
    anchors: [bool; 4],
    margins: [i32; 4],
    monitor: Option<gdk::Monitor>,
    /// Last geometry sent to the X server.
    last: Option<(i32, i32)>,
    /// Panel name (layer namespace), the key for its saved position.
    name: Option<String>,
    /// Clicks pass through to the game (outside layout mode).
    click_through: bool,
}

// --- Layout mode: drag panels anywhere, positions remembered --------------

thread_local! {
    /// Every overlay window placed by this module.
    static WINDOWS: RefCell<Vec<glib::WeakRef<gtk4::Window>>> = const { RefCell::new(Vec::new()) };
    static EDIT_MODE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// Whether Hearthstone (or PenguinStone) currently owns desktop focus.
    static GAME_FOCUSED: std::cell::Cell<bool> = const { std::cell::Cell::new(true) };
    static FOCUS_POLL_STARTED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

fn hide_unfocused_enabled() -> bool {
    std::env::var("BGT_HIDE_UNFOCUSED")
        .map(|v| v != "0" && !v.eq_ignore_ascii_case("false"))
        .unwrap_or(true)
}

fn move_offscreen(xid: u32) {
    use x11rb::connection::Connection;
    use x11rb::protocol::xproto::{ConfigureWindowAux, ConnectionExt};
    with_x11(|c| {
        // Move override-redirect window far off-screen instead of X11-unmapping
        // behind GDK4's back (raw UnmapWindow desyncs GDK4 XInput2 click state).
        let aux = ConfigureWindowAux::new().x(-10_000).y(-10_000);
        let _ = c.configure_window(xid, &aux);
        let _ = c.flush();
    });
}

fn ensure_focus_poll_started() {
    if FOCUS_POLL_STARTED.with(|f| f.replace(true)) {
        return;
    }
    let tick_count = std::cell::Cell::new(0u32);
    glib::timeout_add_local(Duration::from_millis(250), move || {
        let n = tick_count.get().wrapping_add(1);
        tick_count.set(n);
        if n % 8 == 1 {
            crate::services::x11_geometry::maybe_apply_borderless_to_hearthstone();
        }
        let should_show = if !hide_unfocused_enabled() || edit_mode() {
            true
        } else {
            crate::services::x11_geometry::is_hearthstone_or_tracker_focused().unwrap_or(true)
        };
        let prev = GAME_FOCUSED.with(|f| f.replace(should_show));
        if prev != should_show {
            tracing::debug!(
                "Overlay focus visibility changed: {}",
                if should_show { "shown (Hearthstone focused)" } else { "hidden (Alt+Tabbed away)" }
            );
            WINDOWS.with(|ws| {
                ws.borrow_mut().retain(|w| w.upgrade().is_some());
                for w in ws.borrow().iter().filter_map(glib::WeakRef::upgrade) {
                    if !w.is_visible() {
                        continue;
                    }
                    if let Some(xid) = x11_xid(&w) {
                        if should_show {
                            if backend() == Backend::LayerShell {
                reposition_layer_shell(&w);
            } else {
                reposition(&w, true);
            }
                        } else {
                            if let Some(st) = state_of(&w) {
                                st.borrow_mut().last = None;
                            }
                            move_offscreen(xid);
                        }
                    }
                }
            });
        }
        glib::ControlFlow::Continue
    });
}

/// Whether layout mode (dragging panels) is on.
pub fn edit_mode() -> bool {
    EDIT_MODE.with(std::cell::Cell::get)
}

fn apply_input(window: &gtk4::Window) {
    let Some(surface) = window.surface() else { return };
    let through = !edit_mode() && state_of(window).is_some_and(|s| s.borrow().click_through);
    if through {
        surface.set_input_region(&gtk4::cairo::Region::create());
    } else {
        let all = gtk4::cairo::RectangleInt::new(0, 0, 100_000, 100_000);
        surface.set_input_region(&gtk4::cairo::Region::create_rectangle(&all));
    }
}

/// Makes a panel let clicks through to the game (or not). Use this
/// instead of setting the input region directly, so layout mode can make
/// it draggable and restore it afterwards.
pub fn set_click_through(window: &impl IsA<gtk4::Window>, through: bool) {
    let w: &gtk4::Window = window.upcast_ref();
    if through {
        crate::ui::zoom::set_resizable(w, false);
    }
    if let Some(st) = state_of(w) {
        st.borrow_mut().click_through = through;
        apply_input(w);
        let w2 = w.clone();
        w.connect_realize(move |_| apply_input(&w2));
    } else if through {
        // Layer-shell: plain click-through.
        w.connect_realize(|w| {
            if let Some(surface) = w.surface() {
                surface.set_input_region(&gtk4::cairo::Region::create());
            }
        });
    }
}

/// Turns layout mode on or off. While on, every panel takes the mouse (so
/// nothing reaches the game), shows an outline and can be dragged; turning
/// it off saves the positions.
pub fn set_edit_mode(on: bool) {
    thread_local! {
        static CSS: std::cell::OnceCell<()> = const { std::cell::OnceCell::new() };
    }
    CSS.with(|c| {
        c.get_or_init(|| {
            if let Some(display) = gdk::Display::default() {
                let css = gtk4::CssProvider::new();
                css.load_from_string(
                    "window.bgt-edit-mode { outline: 3px dashed #e0b44c; outline-offset: -3px; } \
                     window.bgt-edit-mode * { cursor: move; }",
                );
                gtk4::style_context_add_provider_for_display(
                    &display,
                    &css,
                    gtk4::STYLE_PROVIDER_PRIORITY_USER,
                );
            }
        });
    });
    EDIT_MODE.with(|e| e.set(on));
    WINDOWS.with(|ws| {
        ws.borrow_mut().retain(|w| w.upgrade().is_some());
        for w in ws.borrow().iter().filter_map(glib::WeakRef::upgrade) {
            if on {
                w.add_css_class("bgt-edit-mode");
            } else {
                w.remove_css_class("bgt-edit-mode");
            }
            apply_input(&w);
        }
    });
    if !on {
        crate::ui::user_layout::save();
    }
    tracing::info!("Layout mode {}", if on { "on" } else { "off" });
}

/// Puts every moved panel back where it started.
pub fn reset_positions() {
    crate::ui::user_layout::reset_offsets();
    WINDOWS.with(|ws| {
        for w in ws.borrow().iter().filter_map(glib::WeakRef::upgrade) {
            if let Some(b) = crate::ui::zoom::bin_of(&w) {
                if (b.zoom() - 1.0).abs() > 0.001 {
                    b.set_zoom(1.0);
                    if w.is_visible() {
                        crate::ui::panels::game_anchor::refit(&w);
                    }
                }
            }
            if backend() == Backend::LayerShell {
                reposition_layer_shell(&w);
            } else {
                reposition(&w, true);
            }
        }
    });
}

/// 1080p-units → logical pixels for the current game window.
fn layout_unit(scale: i32) -> f64 {
    crate::services::mmr::GAME_GEOMETRY
        .lock()
        .ok()
        .and_then(|g| *g)
        .map(|g| g.height as f64 / scale.max(1) as f64 / 1080.0)
        .unwrap_or(1.0)
}

fn pointer_root() -> Option<(i32, i32)> {
    use x11rb::connection::Connection;
    use x11rb::protocol::xproto::ConnectionExt;
    let mut out = None;
    with_x11(|c| {
        if let Some(screen) = c.setup().roots.first()
            && let Ok(cookie) = c.query_pointer(screen.root)
            && let Ok(r) = cookie.reply()
        {
            out = Some((r.root_x as i32, r.root_y as i32));
        }
    });
    out
}

#[derive(Clone, Copy)]
enum DragAction {
    Move {
        p0: (i32, i32),
        off0: (f64, f64),
    },
    MoveWayland {
        off0: (f64, f64),
    },
    Resize {
        p0: (i32, i32),
        zoom0: f64,
        base_diag: f64,
    },
    ResizeWayland {
        zoom0: f64,
        base_diag: f64,
    },
}

fn reposition_layer_shell(window: &gtk4::Window) {
    let Some(st) = state_of(window) else { return };
    let s = st.borrow();
    let (ox, oy) = s
        .name
        .as_deref()
        .map(crate::ui::user_layout::offset)
        .unwrap_or((0.0, 0.0));
    let scale = WidgetExt::display(window)
        .monitors()
        .item(0)
        .and_then(|m| m.downcast::<gdk::Monitor>().ok())
        .map(|m| m.scale_factor())
        .unwrap_or(1)
        .max(1);
    let unit = layout_unit(scale);
    let dx = (ox * unit).round() as i32;
    let dy = (oy * unit).round() as i32;
    let [top, bottom, left, right] = s.anchors;
    let [mt, mb, ml, mr] = s.margins;
    if left {
        LayerShell::set_margin(window, Edge::Left, (ml + dx).max(0));
    } else if right {
        LayerShell::set_margin(window, Edge::Right, (mr - dx).max(0));
    }
    if top {
        LayerShell::set_margin(window, Edge::Top, (mt + dy).max(0));
    } else if bottom {
        LayerShell::set_margin(window, Edge::Bottom, (mb - dy).max(0));
    }
}

fn install_layer_shell_state(window: &gtk4::Window) {
    if state_of(window).is_some() {
        return;
    }
    let st = Rc::new(RefCell::new(X11State::default()));
    // SAFETY: STATE_KEY is only used with Rc<RefCell<X11State>>.
    unsafe { window.set_data(STATE_KEY, st) };
    WINDOWS.with(|ws| ws.borrow_mut().push(window.downgrade()));
    install_drag(window);
    if edit_mode() {
        window.add_css_class("bgt-edit-mode");
    }
}

fn install_drag(window: &gtk4::Window) {
    let drag = gtk4::GestureDrag::new();
    drag.set_button(1);
    drag.set_propagation_phase(gtk4::PropagationPhase::Capture);
    let action: Rc<RefCell<Option<DragAction>>> = Rc::new(RefCell::new(None));
    let claimed = Rc::new(std::cell::Cell::new(false));
    let claimed0 = claimed.clone();
    let w = window.downgrade();
    let act0 = action.clone();
    drag.connect_drag_begin(move |g, sx, sy| {
        let Some(w) = w.upgrade() else { return };
        // Locked panels stay put (easy to nudge by accident on a touch screen);
        // taps still reach their buttons. The Hub's layout mode overrides this.
        if crate::ui::user_layout::panels_locked() && !edit_mode() {
            g.set_state(gtk4::EventSequenceState::Denied);
            return;
        }
        let click_through = state_of(&w).is_some_and(|s| s.borrow().click_through);
        let win_w = w.width() as f64;
        let win_h = w.height() as f64;
        let bin = crate::ui::zoom::bin_of(&w);
        let in_corner = !click_through
            && win_w >= 72.0
            && win_h >= 48.0
            && bin.as_ref().is_some_and(|b| b.is_resizable())
            && sx >= win_w - crate::ui::zoom::CORNER_GRIP_PX
            && sy >= win_h - crate::ui::zoom::CORNER_GRIP_PX;

        if in_corner {
            if let Some(bin) = bin {
                let scale = WidgetExt::display(&w)
                    .monitors()
                    .item(0)
                    .and_then(|m| m.downcast::<gdk::Monitor>().ok())
                    .map(|m| m.scale_factor())
                    .unwrap_or(1)
                    .max(1) as f64;
                if backend() == Backend::X11 {
                    if let Some(p) = pointer_root() {
                        claimed0.set(true);
                        g.set_state(gtk4::EventSequenceState::Claimed);
                        *act0.borrow_mut() = Some(DragAction::Resize {
                            p0: p,
                            zoom0: bin.zoom(),
                            base_diag: ((win_w + win_h) * scale).max(160.0),
                        });
                        return;
                    }
                } else {
                    claimed0.set(true);
                    g.set_state(gtk4::EventSequenceState::Claimed);
                    *act0.borrow_mut() = Some(DragAction::ResizeWayland {
                        zoom0: bin.zoom(),
                        base_diag: (win_w + win_h).max(160.0),
                    });
                    return;
                }
            }
        }

        // Allow direct click-and-drag moving on any interactive overlay panel
        // (and on click-through panels while edit_mode is on). Normal clicks
        // still pass through to buttons until the pointer moves >= 6px.
        if click_through && !edit_mode() {
            g.set_state(gtk4::EventSequenceState::Denied);
            return;
        }
        claimed0.set(false);
        let name = state_of(&w).and_then(|s| s.borrow().name.clone());
        if let Some(name) = name {
            if backend() == Backend::X11 {
                if let Some(p) = pointer_root() {
                    *act0.borrow_mut() = Some(DragAction::Move {
                        p0: p,
                        off0: crate::ui::user_layout::offset(&name),
                    });
                }
            } else {
                *act0.borrow_mut() = Some(DragAction::MoveWayland {
                    off0: crate::ui::user_layout::offset(&name),
                });
            }
        }
    });
    let w = window.downgrade();
    let act1 = action.clone();
    let claimed1 = claimed.clone();
    drag.connect_drag_update(move |g, ox, oy| {
        let (Some(w), Some(act)) = (w.upgrade(), *act1.borrow()) else {
            return;
        };
        let Some(name) = state_of(&w).and_then(|s| s.borrow().name.clone()) else {
            return;
        };
        match act {
            DragAction::Resize {
                p0,
                zoom0,
                base_diag,
            } => {
                let Some(p) = pointer_root() else { return };
                let delta = (p.0 - p0.0) as f64 + (p.1 - p0.1) as f64;
                let factor = (1.0 + delta / base_diag).clamp(0.3, 3.0);
                let z = (zoom0 * factor).clamp(crate::ui::zoom::MIN_ZOOM, crate::ui::zoom::MAX_ZOOM);
                let z = (z * 100.0).round() / 100.0;
                crate::ui::user_layout::set_zoom(&name, z);
                if let Some(bin) = crate::ui::zoom::bin_of(&w) {
                    if (bin.zoom() - z).abs() >= 0.01 {
                        // Resize in-place WITHOUT calling refit() (unmapping/remapping
                        // mid-drag cancels the active X11/GTK4 pointer grab!).
                        bin.set_zoom(z);
                        let (_, nat_w, _, _) = bin.measure(gtk4::Orientation::Horizontal, -1);
                        let (_, nat_h, _, _) = bin.measure(gtk4::Orientation::Vertical, nat_w.max(-1));
                        w.set_default_size(nat_w.max(1), nat_h.max(1));
                        w.queue_resize();
                        if backend() == Backend::LayerShell {
                reposition_layer_shell(&w);
            } else {
                reposition(&w, true);
            }
                    }
                }
            }
            DragAction::ResizeWayland { zoom0, base_diag } => {
                let delta = ox + oy;
                let factor = (1.0 + delta / base_diag).clamp(0.3, 3.0);
                let z = (zoom0 * factor).clamp(crate::ui::zoom::MIN_ZOOM, crate::ui::zoom::MAX_ZOOM);
                let z = (z * 100.0).round() / 100.0;
                crate::ui::user_layout::set_zoom(&name, z);
                if let Some(bin) = crate::ui::zoom::bin_of(&w)
                    && (bin.zoom() - z).abs() >= 0.01
                {
                    bin.set_zoom(z);
                    let (_, nat_w, _, _) = bin.measure(gtk4::Orientation::Horizontal, -1);
                    let (_, nat_h, _, _) = bin.measure(gtk4::Orientation::Vertical, nat_w.max(-1));
                    w.set_default_size(nat_w.max(1), nat_h.max(1));
                    w.queue_resize();
                }
            }
            DragAction::Move { p0, off0 } => {
                let Some(p) = pointer_root() else { return };
                if !claimed1.get() {
                    if ox.abs() < 6.0 && oy.abs() < 6.0 {
                        return;
                    }
                    claimed1.set(true);
                    g.set_state(gtk4::EventSequenceState::Claimed);
                }
                let scale = WidgetExt::display(&w)
                    .monitors()
                    .item(0)
                    .and_then(|m| m.downcast::<gdk::Monitor>().ok())
                    .map(|m| m.scale_factor())
                    .unwrap_or(1)
                    .max(1);
                let unit = layout_unit(scale) * scale as f64;
                let dx = off0.0 + (p.0 - p0.0) as f64 / unit;
                let dy = off0.1 + (p.1 - p0.1) as f64 / unit;
                crate::ui::user_layout::set_offset(&name, dx, dy);
                if backend() == Backend::LayerShell {
                reposition_layer_shell(&w);
            } else {
                reposition(&w, true);
            }
            }
            DragAction::MoveWayland { off0 } => {
                if !claimed1.get() {
                    if ox.abs() < 6.0 && oy.abs() < 6.0 {
                        return;
                    }
                    claimed1.set(true);
                    g.set_state(gtk4::EventSequenceState::Claimed);
                }
                let scale = WidgetExt::display(&w)
                    .monitors()
                    .item(0)
                    .and_then(|m| m.downcast::<gdk::Monitor>().ok())
                    .map(|m| m.scale_factor())
                    .unwrap_or(1)
                    .max(1);
                let unit = layout_unit(scale);
                let dx = off0.0 + ox / unit;
                let dy = off0.1 + oy / unit;
                crate::ui::user_layout::set_offset(&name, dx, dy);
                reposition_layer_shell(&w);
            }
        }
    });
    let w_end = window.downgrade();
    let act2 = action;
    let claimed_end = claimed;
    drag.connect_drag_end(move |_, _, _| {
        if let Some(act) = act2.borrow_mut().take() {
            if claimed_end.get() {
                crate::ui::user_layout::save();
            }
            if matches!(
                act,
                DragAction::Resize { .. } | DragAction::ResizeWayland { .. }
            ) && let Some(w) = w_end.upgrade()
                && w.is_visible()
            {
                // One clean final refit after mouse release so X11/GTK4 shrinks cleanly if scaled down.
                crate::ui::panels::game_anchor::refit(&w);
            }
        }
    });
    window.add_controller(drag);

    // Mouse wheel in layout mode: make this panel bigger or smaller.
    let scroll = gtk4::EventControllerScroll::new(gtk4::EventControllerScrollFlags::VERTICAL);
    scroll.set_propagation_phase(gtk4::PropagationPhase::Capture);
    let w = window.downgrade();
    scroll.connect_scroll(move |_, _, dy| {
        if !edit_mode() {
            return glib::Propagation::Proceed;
        }
        let Some(w) = w.upgrade() else { return glib::Propagation::Stop };
        let Some(name) = state_of(&w).and_then(|s| s.borrow().name.clone()) else {
            return glib::Propagation::Stop;
        };
        let Some(bin) = crate::ui::zoom::bin_of(&w) else { return glib::Propagation::Stop };
        let step = if dy < 0.0 { 1.1 } else { 1.0 / 1.1 };
        let z = (bin.zoom() * step).clamp(crate::ui::zoom::MIN_ZOOM, crate::ui::zoom::MAX_ZOOM);
        let z = (z * 100.0).round() / 100.0;
        crate::ui::user_layout::set_zoom(&name, z);
        crate::ui::user_layout::save();
        // Panels sharing a name (the portrait ratings) change together.
        WINDOWS.with(|ws| {
            for other in ws.borrow().iter().filter_map(glib::WeakRef::upgrade) {
                let same = state_of(&other).is_some_and(|s| s.borrow().name.as_deref() == Some(name.as_str()));
                if same {
                    if let Some(b) = crate::ui::zoom::bin_of(&other) {
                        b.set_zoom(z);
                    }
                    if other.is_visible() {
                        crate::ui::panels::game_anchor::refit(&other);
                    }
                }
            }
        });
        glib::Propagation::Stop
    });
    window.add_controller(scroll);
}

fn edge_index(edge: Edge) -> usize {
    match edge {
        Edge::Top => 0,
        Edge::Bottom => 1,
        Edge::Left => 2,
        Edge::Right => 3,
        _ => 0,
    }
}

fn state_of(window: &gtk4::Window) -> Option<Rc<RefCell<X11State>>> {
    // SAFETY: the key is only ever used with this exact type.
    unsafe {
        window
            .data::<Rc<RefCell<X11State>>>(STATE_KEY)
            .map(|p| p.as_ref().clone())
    }
}

fn x11_xid(window: &gtk4::Window) -> Option<u32> {
    let surface = window.surface()?;
    let xs = surface.downcast_ref::<gdk4_x11::X11Surface>()?;
    Some(xs.xid() as u32)
}

fn with_x11<F: FnOnce(&x11rb::rust_connection::RustConnection)>(f: F) {
    use std::sync::Mutex;
    static CONN: OnceLock<Option<Mutex<x11rb::rust_connection::RustConnection>>> = OnceLock::new();
    let conn = CONN.get_or_init(|| match x11rb::connect(None) {
        Ok((c, _)) => Some(Mutex::new(c)),
        Err(e) => {
            warn!("Overlay: cannot open X11 connection: {}", e);
            None
        }
    });
    if let Some(m) = conn {
        if let Ok(c) = m.lock() {
            f(&c);
        }
    }
}

fn set_override_redirect(xid: u32) {
    use x11rb::connection::Connection;
    use x11rb::protocol::xproto::{ChangeWindowAttributesAux, ConnectionExt};
    with_x11(|c| {
        let aux = ChangeWindowAttributesAux::new().override_redirect(1);
        match c.change_window_attributes(xid, &aux) {
            Ok(cookie) => {
                // Synchronous roundtrip guarantees override_redirect=1 takes effect
                // on the X server BEFORE GDK4 sends XMapWindow on its own socket.
                if let Err(e) = cookie.check() {
                    warn!("Overlay: override-redirect check failed for {:#x}: {}", xid, e);
                }
            }
            Err(e) => warn!("Overlay: override-redirect failed for {:#x}: {}", xid, e),
        }
        let _ = c.flush();
    });
}

fn move_and_raise(xid: u32, x: i32, y: i32) {
    use x11rb::connection::Connection;
    use x11rb::protocol::xproto::{ConfigureWindowAux, ConnectionExt, StackMode};
    with_x11(|c| {
        let aux = ConfigureWindowAux::new()
            .x(x)
            .y(y)
            .stack_mode(StackMode::ABOVE);
        if let Err(e) = c.configure_window(xid, &aux).map(|_| ()) {
            warn!("Overlay: configure failed: {}", e);
        }
        let _ = c.flush();
    });
}

/// Computes the absolute X11 position for the window from its anchors.
/// Returns `(x, y)` in X root coordinates, and resizes stretched axes.
fn desired_position(window: &gtk4::Window, st: &X11State) -> Option<(i32, i32)> {
    let monitor = st.monitor.clone().or_else(|| {
        let display = WidgetExt::display(window);
        display
            .monitors()
            .item(0)
            .and_then(|m| m.downcast::<gdk::Monitor>().ok())
    })?;
    let scale = monitor.scale_factor().max(1);
    let g = monitor.geometry();
    let [top, bottom, left, right] = st.anchors;
    let [mt, mb, ml, mr] = st.margins;

    // Stretched axes: size the window to the monitor minus margins.
    let (mut w, mut h) = (window.width(), window.height());
    if left && right {
        w = (g.width() - ml - mr).max(1);
    }
    if top && bottom {
        h = (g.height() - mt - mb).max(1);
    }
    if (left && right) || (top && bottom) {
        let (dw, dh) = window.default_size();
        if dw != w || dh != h {
            window.set_default_size(w, h);
        }
    }

    let x = if left {
        g.x() + ml
    } else if right {
        g.x() + g.width() - mr - w
    } else {
        g.x() + (g.width() - w) / 2
    };
    let y = if top {
        g.y() + mt
    } else if bottom {
        g.y() + g.height() - mb - h
    } else {
        g.y() + (g.height() - h) / 2
    };
    // Where the user dragged this panel to (layout mode or direct drag).
    let (ox, oy) = st
        .name
        .as_deref()
        .map(crate::ui::user_layout::offset)
        .unwrap_or((0.0, 0.0));
    let unit = layout_unit(scale);
    let max_x = (g.x() + g.width() - w.min(g.width())).max(g.x());
    let max_y = (g.y() + g.height() - h.min(g.height())).max(g.y());
    let x = (x + (ox * unit).round() as i32).clamp(g.x(), max_x);
    let y = (y + (oy * unit).round() as i32).clamp(g.y(), max_y);
    Some((x * scale, y * scale))
}

fn reposition(window: &gtk4::Window, force: bool) {
    if !GAME_FOCUSED.with(std::cell::Cell::get) && !edit_mode() {
        return;
    }
    let Some(st) = state_of(window) else { return };
    let Some(xid) = x11_xid(window) else { return };
    let pos = {
        let s = st.borrow();
        desired_position(window, &s)
    };
    let Some(pos) = pos else { return };
    let mut s = st.borrow_mut();
    if force || s.last != Some(pos) {
        debug!("Overlay window {:#x} -> ({}, {})", xid, pos.0, pos.1);
        move_and_raise(xid, pos.0, pos.1);
        s.last = Some(pos);
    }
}

fn install_x11(window: &gtk4::Window) {
    if state_of(window).is_some() {
        return;
    }
    let st = Rc::new(RefCell::new(X11State::default()));
    // SAFETY: STATE_KEY is only used with Rc<RefCell<X11State>>.
    unsafe { window.set_data(STATE_KEY, st) };
    WINDOWS.with(|ws| ws.borrow_mut().push(window.downgrade()));
    ensure_focus_poll_started();
    install_drag(window);
    if edit_mode() {
        window.add_css_class("bgt-edit-mode");
    }

    window.set_decorated(false);

    // Override-redirect must be set before the window is mapped.
    // Sync GDK's X11 display first so XCreateWindow has reached the X server
    // before our x11rb socket modifies the window attributes.
    window.connect_realize(|w| {
        WidgetExt::display(w).sync();
        if let Some(xid) = x11_xid(w) {
            set_override_redirect(xid);
        } else {
            warn!("Overlay: realized window has no X11 surface");
        }
        apply_input(w);
    });
    window.connect_map(|w| {
        let w = w.clone();
        glib::idle_add_local_once(move || {
            if !GAME_FOCUSED.with(std::cell::Cell::get) && !edit_mode() {
                if let Some(xid) = x11_xid(&w) {
                    move_offscreen(xid);
                }
            } else {
                if backend() == Backend::LayerShell {
                reposition_layer_shell(&w);
            } else {
                reposition(&w, true);
            }
            }
        });
    });

    // Content size changes (right/bottom anchoring) and the game window
    // moving are picked up by a light poll; it stops when the window dies.
    let weak = window.downgrade();
    glib::timeout_add_local(Duration::from_millis(250), move || match weak.upgrade() {
        Some(w) => {
            if w.is_visible() {
                reposition(&w, false);
            } else if let Some(st) = state_of(&w) {
                st.borrow_mut().last = None;
            }
            glib::ControlFlow::Continue
        }
        None => glib::ControlFlow::Break,
    });
}

/// Same surface as `gtk4_layer_shell::LayerShell` for the calls the
/// panels use; dispatches to layer-shell or X11 placement.
pub trait OverlayLayer {
    fn init_layer_shell(&self);
    fn set_layer(&self, layer: Layer);
    fn set_anchor(&self, edge: Edge, anchor_to_edge: bool);
    fn set_margin(&self, edge: Edge, margin_size: i32);
    fn set_monitor(&self, monitor: &gdk::Monitor);
    fn set_keyboard_mode(&self, mode: KeyboardMode);
    fn set_exclusive_zone(&self, exclusive_zone: i32);
    fn set_namespace(&self, name_space: &str);
}

impl<W: IsA<gtk4::Window>> OverlayLayer for W {
    fn init_layer_shell(&self) {
        match backend() {
            Backend::LayerShell => {
                LayerShell::init_layer_shell(self);
                install_layer_shell_state(self.upcast_ref());
            }
            Backend::X11 => install_x11(self.upcast_ref()),
        }
    }

    fn set_layer(&self, layer: Layer) {
        if backend() == Backend::LayerShell {
            LayerShell::set_layer(self, layer);
        }
    }

    fn set_anchor(&self, edge: Edge, anchor_to_edge: bool) {
        match backend() {
            Backend::LayerShell => {
                LayerShell::set_anchor(self, edge, anchor_to_edge);
                if let Some(st) = state_of(self.upcast_ref()) {
                    st.borrow_mut().anchors[edge_index(edge)] = anchor_to_edge;
                    reposition_layer_shell(self.upcast_ref());
                }
            }
            Backend::X11 => {
                if let Some(st) = state_of(self.upcast_ref()) {
                    st.borrow_mut().anchors[edge_index(edge)] = anchor_to_edge;
                    reposition(self.upcast_ref(), false);
                }
            }
        }
    }

    fn set_margin(&self, edge: Edge, margin_size: i32) {
        match backend() {
            Backend::LayerShell => {
                if let Some(st) = state_of(self.upcast_ref()) {
                    st.borrow_mut().margins[edge_index(edge)] = margin_size;
                    reposition_layer_shell(self.upcast_ref());
                } else {
                    LayerShell::set_margin(self, edge, margin_size);
                }
            }
            Backend::X11 => {
                if let Some(st) = state_of(self.upcast_ref()) {
                    st.borrow_mut().margins[edge_index(edge)] = margin_size;
                    reposition(self.upcast_ref(), false);
                }
            }
        }
    }

    fn set_monitor(&self, monitor: &gdk::Monitor) {
        match backend() {
            Backend::LayerShell => LayerShell::set_monitor(self, monitor),
            Backend::X11 => {
                if let Some(st) = state_of(self.upcast_ref()) {
                    st.borrow_mut().monitor = Some(monitor.clone());
                    reposition(self.upcast_ref(), false);
                }
            }
        }
    }

    fn set_keyboard_mode(&self, mode: KeyboardMode) {
        if backend() == Backend::LayerShell {
            LayerShell::set_keyboard_mode(self, mode);
        }
    }

    fn set_exclusive_zone(&self, exclusive_zone: i32) {
        if backend() == Backend::LayerShell {
            LayerShell::set_exclusive_zone(self, exclusive_zone);
        }
    }

    fn set_namespace(&self, name_space: &str) {
        crate::ui::zoom::attach(self.upcast_ref(), name_space);
        match backend() {
            Backend::LayerShell => {
                LayerShell::set_namespace(self, name_space);
                if let Some(st) = state_of(self.upcast_ref()) {
                    st.borrow_mut().name = Some(name_space.to_string());
                    reposition_layer_shell(self.upcast_ref());
                }
            }
            Backend::X11 => {
                if let Some(st) = state_of(self.upcast_ref()) {
                    st.borrow_mut().name = Some(name_space.to_string());
                    reposition(self.upcast_ref(), false);
                }
            }
        }
    }
}

/// Monitor the window was assigned with `set_monitor`, if any.
pub fn monitor_of(window: &impl IsA<gtk4::Window>) -> Option<gdk::Monitor> {
    match backend() {
        Backend::LayerShell => LayerShell::monitor(window),
        Backend::X11 => state_of(window.upcast_ref()).and_then(|s| s.borrow().monitor.clone()),
    }
}
