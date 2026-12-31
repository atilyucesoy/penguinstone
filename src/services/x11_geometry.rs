//! X11 window geometry detection for Hearthstone.
//!
//! Uses X11/XWayland to find the Hearthstone window and query its geometry.
//! This works even on Wayland systems because Wine/Proton uses XWayland.

use tracing::{trace, warn};
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{Atom, AtomEnum, ConnectionExt, Window};
use x11rb::rust_connection::RustConnection;

/// Window geometry in screen coordinates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WindowGeometry {
    /// X position of the window's top-left corner.
    pub x: i32,
    /// Y position of the window's top-left corner.
    pub y: i32,
    /// Width of the window.
    pub width: u32,
    /// Height of the window.
    pub height: u32,
}

/// Errors that can occur during X11 operations.
#[derive(Debug, thiserror::Error)]
pub enum X11Error {
    #[error("Failed to connect to X11 display: {0}")]
    ConnectionFailed(#[from] x11rb::errors::ConnectError),

    #[error("X11 protocol error: {0}")]
    ProtocolError(#[from] x11rb::errors::ConnectionError),

    #[error("X11 reply error: {0}")]
    ReplyError(#[from] x11rb::errors::ReplyError),

    #[error("X11 not available")]
    NotAvailable,
}

/// X11 geometry detector for finding Hearthstone window position.
pub struct X11GeometryDetector {
    conn: RustConnection,
    root: Window,
    atom_wm_name: Atom,
    atom_wm_class: Atom,
    atom_net_wm_name: Atom,
    atom_utf8_string: Atom,
    atom_net_active_window: Atom,
    atom_motif_wm_hints: Atom,
}

impl X11GeometryDetector {
    /// Create a new X11 geometry detector.
    ///
    /// Attempts to connect to the X11 display. Returns `None` if X11 is not available.
    pub fn new() -> Result<Self, X11Error> {
        let (conn, screen_num) = RustConnection::connect(None)?;
        let setup = conn.setup();
        let screen = &setup.roots[screen_num];
        let root = screen.root;

        // Intern atoms we'll need for property queries
        let atom_wm_name = conn.intern_atom(false, b"WM_NAME")?.reply()?.atom;
        let atom_wm_class = conn.intern_atom(false, b"WM_CLASS")?.reply()?.atom;
        let atom_net_wm_name = conn.intern_atom(false, b"_NET_WM_NAME")?.reply()?.atom;
        let atom_utf8_string = conn.intern_atom(false, b"UTF8_STRING")?.reply()?.atom;
        let atom_net_active_window = conn.intern_atom(false, b"_NET_ACTIVE_WINDOW")?.reply()?.atom;
        let atom_motif_wm_hints = conn.intern_atom(false, b"_MOTIF_WM_HINTS")?.reply()?.atom;

        trace!("X11 connection established, root window: {}", root);

        Ok(Self {
            conn,
            root,
            atom_wm_name,
            atom_wm_class,
            atom_net_wm_name,
            atom_utf8_string,
            atom_net_active_window,
            atom_motif_wm_hints,
        })
    }

    /// Check whether `window` currently has `_NET_WM_STATE_FULLSCREEN` set.
    pub fn is_window_fullscreen(&self, window: Window) -> bool {
        let Ok(state_cookie) = self.conn.intern_atom(false, b"_NET_WM_STATE") else {
            return false;
        };
        let Ok(fs_cookie) = self.conn.intern_atom(false, b"_NET_WM_STATE_FULLSCREEN") else {
            return false;
        };
        let (Ok(state_atom), Ok(fs_atom)) = (state_cookie.reply(), fs_cookie.reply()) else {
            return false;
        };
        let Some(prop) = self
            .conn
            .get_property(false, window, state_atom.atom, AtomEnum::ATOM, 0, 32)
            .ok()
            .and_then(|c| c.reply().ok())
        else {
            return false;
        };
        prop.value
            .chunks_exact(4)
            .any(|c| u32::from_ne_bytes([c[0], c[1], c[2], c[3]]) == fs_atom.atom)
    }

    /// Strip X11 window manager decorations (`_MOTIF_WM_HINTS`) on a windowed
    /// Hearthstone client so full-height windowed mode looks cleanly borderless
    /// without needing exclusive fullscreen (which freezes under GNOME XWayland).
    pub fn set_borderless_decorations(&self, window: Window) -> Result<(), X11Error> {
        use x11rb::protocol::xproto::PropMode;
        // MotifWmHints: flags = MWM_HINTS_DECORATIONS (2), functions = 0,
        // decorations = 0, input_mode = 0, status = 0
        let hints: [u32; 5] = [2, 0, 0, 0, 0];
        let mut bytes = Vec::with_capacity(20);
        for v in hints {
            bytes.extend_from_slice(&v.to_ne_bytes());
        }
        self.conn.change_property(
            PropMode::REPLACE,
            window,
            self.atom_motif_wm_hints,
            self.atom_motif_wm_hints,
            32,
            5,
            &bytes,
        )?;
        self.conn.flush()?;
        Ok(())
    }

    /// Exit `_NET_WM_STATE_FULLSCREEN` on an XWayland game window and convert it
    /// to borderless windowed at `(mon_x, mon_y, mon_w × (mon_h - 1))` (1 pixel shy
    /// of monitor height) so neither Wine (`winex11.drv`) nor GNOME Mutter's legacy
    /// fullscreen heuristic re-promotes it to exclusive fullscreen — while keeping
    /// the game on whichever monitor it was running on.
    pub fn exit_exclusive_fullscreen(
        &self,
        window: Window,
        mon_x: i32,
        mon_y: i32,
        screen_w: u32,
        screen_h: u32,
    ) -> Result<(), X11Error> {
        use x11rb::protocol::xproto::{
            ClientMessageData, ClientMessageEvent, ConfigureWindowAux, EventMask,
        };
        let state_atom = self.conn.intern_atom(false, b"_NET_WM_STATE")?.reply()?.atom;
        let fs_atom = self
            .conn
            .intern_atom(false, b"_NET_WM_STATE_FULLSCREEN")?
            .reply()?
            .atom;

        let ev = ClientMessageEvent {
            response_type: x11rb::protocol::xproto::CLIENT_MESSAGE_EVENT,
            format: 32,
            sequence: 0,
            window,
            type_: state_atom,
            // [0] = 0 (_NET_WM_STATE_REMOVE), [1] = _NET_WM_STATE_FULLSCREEN,
            // [2] = 0, [3] = 1 (source: application), [4] = 0
            data: ClientMessageData::from([0u32, fs_atom, 0u32, 1u32, 0u32]),
        };
        self.conn.send_event(
            false,
            self.root,
            EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY,
            ev,
        )?;
        self.set_borderless_decorations(window)?;
        let target_h = screen_h.saturating_sub(1).max(200);
        let aux = ConfigureWindowAux::new()
            .x(mon_x)
            .y(mon_y)
            .width(screen_w.max(200))
            .height(target_h);
        self.conn.configure_window(window, &aux)?;
        self.conn.flush()?;
        Ok(())
    }

    /// Check whether the currently focused X11/XWayland window belongs to
    /// Hearthstone or PenguinStone itself.
    ///
    /// On GNOME Wayland (Mutter), focusing a native Wayland app (Antigravity,
    /// Kitty, browser) sets XWayland's `_NET_ACTIVE_WINDOW` to `0`, so this
    /// returns `false` and lets the overlay auto-hide cleanly on Alt+Tab.
    pub fn is_hearthstone_or_tracker_focused(&self) -> Result<bool, X11Error> {
        let prop = self
            .conn
            .get_property(
                false,
                self.root,
                self.atom_net_active_window,
                AtomEnum::WINDOW,
                0,
                1,
            )?
            .reply()?;

        let focus_win = if prop.type_ != 0 && prop.value.len() >= 4 {
            // WM maintains _NET_ACTIVE_WINDOW: 0 explicitly means no X11 window
            // has focus (e.g. a native Wayland app is focused on GNOME).
            let active_win = u32::from_ne_bytes([
                prop.value[0],
                prop.value[1],
                prop.value[2],
                prop.value[3],
            ]);
            if active_win == 0 || active_win == self.root {
                return Ok(false);
            }
            active_win
        } else {
            // Minimalist X11 WMs without EWMH _NET_ACTIVE_WINDOW: fall back to GetInputFocus.
            let focus = self.conn.get_input_focus()?.reply()?.focus;
            if focus == 0 || focus == 1 || focus == self.root {
                return Ok(false);
            }
            focus
        };

        // Walk up to top-level child of root in case a child subwindow has focus
        let mut cur = focus_win;
        for _ in 0..8 {
            if self.is_hearthstone_or_tracker_window(cur)? {
                return Ok(true);
            }
            let Ok(tree) = self.conn.query_tree(cur)?.reply() else {
                break;
            };
            if tree.parent == 0 || tree.parent == self.root || tree.parent == cur {
                break;
            }
            cur = tree.parent;
        }
        Ok(false)
    }

    fn is_hearthstone_or_tracker_window(&self, window: Window) -> Result<bool, X11Error> {
        if let Some(cls) = self.get_wm_class(window)? {
            let l = cls.to_lowercase();
            if l.contains("hearthstone")
                || l.contains("penguinstone")
                || l.contains("battlegrounds-tracker")
            {
                return Ok(true);
            }
        }
        // Exact window title match only, so a browser tab or editor titled
        // "Hearthstone - ..." or "penguinstone" does not keep overlays visible.
        if let Some(name) = self.get_net_wm_name(window)? {
            if name.trim().eq_ignore_ascii_case("hearthstone") {
                return Ok(true);
            }
        }
        if let Some(name) = self.get_wm_name(window)? {
            if name.trim().eq_ignore_ascii_case("hearthstone") {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Find the Hearthstone window and return its geometry.
    ///
    /// Returns `None` if the window is not found.
    pub fn find_hearthstone_geometry(&self) -> Result<Option<WindowGeometry>, X11Error> {
        let window = self.find_hearthstone_window()?;

        match window {
            Some(win) => {
                let geometry = self.get_window_geometry(win)?;
                Ok(Some(geometry))
            }
            None => Ok(None),
        }
    }

    /// Find the main Hearthstone game window by searching the window tree.
    ///
    /// Wine often creates invisible `1x1` helper windows that share the
    /// `hearthstone.exe` `WM_CLASS`. We collect every matching window and
    /// choose the largest viewable window with realistic game dimensions
    /// (`>= 200x200`) so overlays never anchor to a `1x1` dummy window.
    pub fn find_hearthstone_window(&self) -> Result<Option<Window>, X11Error> {
        use x11rb::protocol::xproto::MapState;
        let mut candidates = Vec::new();
        self.collect_hearthstone_windows(self.root, &mut candidates)?;

        let mut best: Option<(bool, u64, Window)> = None;
        for win in candidates {
            let Ok(geom) = self.get_window_geometry(win) else {
                continue;
            };
            if geom.width < 200 || geom.height < 200 {
                trace!(
                    "Ignoring tiny Hearthstone helper window {} ({}x{})",
                    win, geom.width, geom.height
                );
                continue;
            }
            let viewable = self
                .conn
                .get_window_attributes(win)
                .ok()
                .and_then(|c| c.reply().ok())
                .is_some_and(|a| a.map_state == MapState::VIEWABLE);
            let area = geom.width as u64 * geom.height as u64;
            let key = (viewable, area, win);
            if best.is_none_or(|b| (key.0, key.1) > (b.0, b.1)) {
                best = Some(key);
            }
        }
        Ok(best.map(|(_, _, w)| w))
    }

    /// Recursively collect all windows matching Hearthstone in the X11 tree.
    fn collect_hearthstone_windows(
        &self,
        window: Window,
        out: &mut Vec<Window>,
    ) -> Result<(), X11Error> {
        if self.is_hearthstone_window(window)? {
            out.push(window);
        }

        let reply = self.conn.query_tree(window)?.reply()?;
        for child in reply.children {
            self.collect_hearthstone_windows(child, out)?;
        }

        Ok(())
    }

    /// Is one of the windows the native Linux client (hearthstone-linux-gui)?
    fn is_native_client_running(&self) -> Result<bool, X11Error> {
        let mut windows = Vec::new();
        self.collect_hearthstone_windows(self.root, &mut windows)?;
        for win in windows {
            if self
                .get_wm_class(win)?
                .is_some_and(|c| c.to_lowercase().contains("hearthstone.x86_64"))
            {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Check if a window is the Hearthstone window.
    fn is_hearthstone_window(&self, window: Window) -> Result<bool, X11Error> {
        // Check WM_CLASS first (more reliable for Wine windows)
        if let Some(wm_class) = self.get_wm_class(window)? {
            let class_lower = wm_class.to_lowercase();
            if class_lower.contains("hearthstone") {
                trace!(
                    "Found Hearthstone window {} via WM_CLASS: {}",
                    window, wm_class
                );
                return Ok(true);
            }
        }

        // Check _NET_WM_NAME (modern window title)
        if let Some(name) = self.get_net_wm_name(window)? {
            let name_lower = name.to_lowercase();
            if name_lower.contains("hearthstone") {
                trace!(
                    "Found Hearthstone window {} via _NET_WM_NAME: {}",
                    window, name
                );
                return Ok(true);
            }
        }

        // Check WM_NAME (legacy window title)
        if let Some(name) = self.get_wm_name(window)? {
            let name_lower = name.to_lowercase();
            if name_lower.contains("hearthstone") {
                trace!("Found Hearthstone window {} via WM_NAME: {}", window, name);
                return Ok(true);
            }
        }

        Ok(false)
    }

    /// Get WM_CLASS property from a window.
    fn get_wm_class(&self, window: Window) -> Result<Option<String>, X11Error> {
        let reply = self
            .conn
            .get_property(false, window, self.atom_wm_class, AtomEnum::STRING, 0, 1024)?
            .reply()?;

        if reply.value.is_empty() {
            return Ok(None);
        }

        // WM_CLASS is null-separated: "instance\0class\0"
        // We want both parts for matching
        let value = String::from_utf8_lossy(&reply.value).to_string();
        trace!("Window {} WM_CLASS: {:?}", window, value);
        Ok(Some(value))
    }

    /// Get _NET_WM_NAME property from a window.
    fn get_net_wm_name(&self, window: Window) -> Result<Option<String>, X11Error> {
        let reply = self
            .conn
            .get_property(
                false,
                window,
                self.atom_net_wm_name,
                self.atom_utf8_string,
                0,
                1024,
            )?
            .reply()?;

        if reply.value.is_empty() {
            return Ok(None);
        }

        let name = String::from_utf8_lossy(&reply.value).to_string();
        trace!("Window {} _NET_WM_NAME: {}", window, name);
        Ok(Some(name))
    }

    /// Get WM_NAME property from a window.
    fn get_wm_name(&self, window: Window) -> Result<Option<String>, X11Error> {
        let reply = self
            .conn
            .get_property(false, window, self.atom_wm_name, AtomEnum::STRING, 0, 1024)?
            .reply()?;

        if reply.value.is_empty() {
            return Ok(None);
        }

        let name = String::from_utf8_lossy(&reply.value).to_string();
        trace!("Window {} WM_NAME: {}", window, name);
        Ok(Some(name))
    }

    /// Get the geometry of a window in screen coordinates.
    pub fn get_window_geometry(&self, window: Window) -> Result<WindowGeometry, X11Error> {
        // Get window geometry relative to parent
        let geom = self.conn.get_geometry(window)?.reply()?;

        // Translate coordinates to screen coordinates (relative to root)
        let translated = self
            .conn
            .translate_coordinates(window, self.root, 0, 0)?
            .reply()?;

        let geometry = WindowGeometry {
            x: translated.dst_x as i32,
            y: translated.dst_y as i32,
            width: geom.width as u32,
            height: geom.height as u32,
        };

        trace!(
            "Window {} geometry: x={}, y={}, width={}, height={}",
            window, geometry.x, geometry.y, geometry.width, geometry.height
        );

        Ok(geometry)
    }
}

fn with_detector<T>(f: impl FnOnce(&X11GeometryDetector) -> Result<T, X11Error>) -> Option<T> {
    use std::sync::{Mutex, OnceLock};
    static DETECTOR: OnceLock<Mutex<Option<X11GeometryDetector>>> = OnceLock::new();
    let cell = DETECTOR.get_or_init(|| Mutex::new(None));
    let mut guard = cell.lock().ok()?;
    if guard.is_none() {
        *guard = X11GeometryDetector::new().ok();
    }
    let det = guard.as_ref()?;
    match f(det) {
        Ok(val) => Some(val),
        Err(_) => {
            // Connection may have dropped; clear so next call reconnects cleanly.
            *guard = None;
            None
        }
    }
}

/// Strip window decorations from Hearthstone if it is a near-full-screen
/// windowed client (opt-out with `BGT_BORDERLESS=0`; force with `BGT_BORDERLESS=1`).
pub fn maybe_apply_borderless_to_hearthstone() {
    use std::sync::atomic::{AtomicU32, Ordering};
    static LAST_BORDERLESS_WIN: AtomicU32 = AtomicU32::new(0);
    static WARNED_FULLSCREEN_WIN: AtomicU32 = AtomicU32::new(0);

    let mode = std::env::var("BGT_BORDERLESS")
        .unwrap_or_else(|_| "auto".to_string())
        .to_lowercase();
    if mode == "0" || mode == "false" || mode == "off" {
        return;
    }

    with_detector(|detector| {
        let Some(win) = detector.find_hearthstone_window()? else {
            LAST_BORDERLESS_WIN.store(0, Ordering::Relaxed);
            WARNED_FULLSCREEN_WIN.store(0, Ordering::Relaxed);
            return Ok(());
        };
        // The native Linux client restores its frame right after the change,
        // so GNOME would fit it between the panel and the dock. Overlay clicks
        // work above its fullscreen window, so leave that alone.
        if mode == "auto" && detector.is_native_client_running()? {
            return Ok(());
        }
        if detector.is_window_fullscreen(win) {
            let (mon_x, mon_y, screen_w, screen_h) = detector
                .get_window_geometry(win)
                .ok()
                .filter(|g| g.width >= 640 && g.height >= 480)
                .map(|g| (g.x, g.y, g.width, g.height))
                .unwrap_or_else(|| {
                    let (sw, sh) = detector
                        .conn
                        .setup()
                        .roots
                        .first()
                        .map(|r| (r.width_in_pixels as u32, r.height_in_pixels as u32))
                        .unwrap_or((1920, 1080));
                    (0, 0, sw, sh)
                });
            match detector.exit_exclusive_fullscreen(win, mon_x, mon_y, screen_w, screen_h) {
                Ok(()) => {
                    if WARNED_FULLSCREEN_WIN.swap(win, Ordering::Relaxed) != win {
                        tracing::info!(
                            "Converted fullscreen Hearthstone window {} to {}x{} at ({},{}) borderless \
                             (cleared _NET_WM_STATE_FULLSCREEN so GNOME Wayland overlay clicks work)",
                            win,
                            screen_w,
                            screen_h.saturating_sub(1),
                            mon_x,
                            mon_y,
                        );
                    }
                }
                Err(e) => {
                    if WARNED_FULLSCREEN_WIN.swap(win, Ordering::Relaxed) != win {
                        warn!(
                            "Failed to exit exclusive fullscreen on Hearthstone window {}: {}",
                            win, e
                        );
                    }
                }
            }
            return Ok(());
        }
        if LAST_BORDERLESS_WIN.load(Ordering::Relaxed) == win {
            return Ok(());
        }

        let should_apply = if mode == "1" || mode == "true" || mode == "on" {
            true
        } else if let Ok(geom) = detector.get_window_geometry(win) {
            // In auto mode, strip titlebar when Hearthstone is windowed at monitor width
            // and pushed down below y=0 by the WM top bar / titlebar.
            let screen_w = detector
                .conn
                .setup()
                .roots
                .first()
                .map(|r| r.width_in_pixels as u32)
                .unwrap_or(1920);
            geom.width >= screen_w.saturating_sub(20) && geom.y > 0 && geom.y <= 140
        } else {
            false
        };

        if should_apply {
            if let Err(e) = detector.set_borderless_decorations(win) {
                warn!("Borderless hint failed for Hearthstone window {}: {}", win, e);
            } else {
                tracing::info!(
                    "Applied borderless window hint (_MOTIF_WM_HINTS) to Hearthstone window {}",
                    win
                );
                LAST_BORDERLESS_WIN.store(win, Ordering::Relaxed);
            }
        }
        Ok(())
    });
}

/// Convenience helper: check if Hearthstone (or PenguinStone) currently has X11 focus.
pub fn is_hearthstone_or_tracker_focused() -> Option<bool> {
    with_detector(|detector| detector.is_hearthstone_or_tracker_focused())
}

/// Try to find Hearthstone window geometry.
///
/// This is a convenience function that creates a detector, finds the window,
/// and returns its geometry. Returns `None` if X11 is unavailable or window not found.
pub fn find_hearthstone_geometry() -> Option<WindowGeometry> {
    match X11GeometryDetector::new() {
        Ok(detector) => match detector.find_hearthstone_geometry() {
            Ok(geometry) => geometry,
            Err(e) => {
                warn!("Failed to query Hearthstone geometry: {}", e);
                None
            }
        },
        Err(e) => {
            warn!("Failed to connect to X11: {}", e);
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_window_geometry_eq() {
        let g1 = WindowGeometry {
            x: 0,
            y: 0,
            width: 1920,
            height: 1080,
        };
        let g2 = WindowGeometry {
            x: 0,
            y: 0,
            width: 1920,
            height: 1080,
        };
        let g3 = WindowGeometry {
            x: 100,
            y: 0,
            width: 1920,
            height: 1080,
        };

        assert_eq!(g1, g2);
        assert_ne!(g1, g3);
    }

    #[test]
    fn test_window_geometry_clone() {
        let g1 = WindowGeometry {
            x: 100,
            y: 200,
            width: 800,
            height: 600,
        };
        let g2 = g1;

        assert_eq!(g1.x, g2.x);
        assert_eq!(g1.y, g2.y);
        assert_eq!(g1.width, g2.width);
        assert_eq!(g1.height, g2.height);
    }

    #[test]
    fn test_x11_error_display() {
        let err = X11Error::NotAvailable;
        assert_eq!(format!("{}", err), "X11 not available");
    }
}
