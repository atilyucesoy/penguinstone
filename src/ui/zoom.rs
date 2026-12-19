//! Per-panel size, corner-drag resize grip, and minimize-to-`+` chrome.
//!
//! Every overlay panel's content sits in a [`ZoomBin`], which draws it scaled
//! (allocation transform, so clicks still land in the right place). The factor
//! is stored per panel in `layout.json` and changed either by dragging the
//! bottom-right corner grip or with the mouse wheel in layout mode.

use std::cell::Cell;

use gtk4::glib;
use gtk4::gsk;
use gtk4::prelude::*;
use gtk4::subclass::prelude::*;
use gtk4::{Box as GtkBox, CssProvider, GestureClick, Label, Orientation};

pub const MIN_ZOOM: f64 = 0.55;
pub const MAX_ZOOM: f64 = 2.25;
/// Hit area (in logical pixels) of the bottom-right corner resize grip.
pub const CORNER_GRIP_PX: f64 = 24.0;

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct ZoomBin {
        pub zoom: Cell<f64>,
        pub resizable: Cell<bool>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for ZoomBin {
        const NAME: &'static str = "BgtZoomBin";
        type Type = super::ZoomBin;
        type ParentType = gtk4::Widget;
    }

    impl ObjectImpl for ZoomBin {
        fn constructed(&self) {
            self.parent_constructed();
            self.zoom.set(1.0);
            self.resizable.set(true);
        }

        fn dispose(&self) {
            while let Some(c) = self.obj().first_child() {
                c.unparent();
            }
        }
    }

    impl WidgetImpl for ZoomBin {
        fn measure(&self, orientation: gtk4::Orientation, for_size: i32) -> (i32, i32, i32, i32) {
            let z = self.zoom.get();
            let Some(child) = self.obj().first_child() else {
                return (0, 0, -1, -1);
            };
            let for_child = if for_size < 0 {
                -1
            } else {
                (for_size as f64 / z).floor() as i32
            };
            let (min, nat, _, _) = child.measure(orientation, for_child);
            (
                (min as f64 * z).ceil() as i32,
                (nat as f64 * z).ceil() as i32,
                -1,
                -1,
            )
        }

        fn size_allocate(&self, width: i32, height: i32, _baseline: i32) {
            let z = self.zoom.get();
            let Some(child) = self.obj().first_child() else {
                return;
            };
            let w = (width as f64 / z).floor() as i32;
            let h = (height as f64 / z).floor() as i32;
            let t = gsk::Transform::new().scale(z as f32, z as f32);
            child.allocate(w, h, -1, Some(t));
        }

        fn snapshot(&self, snapshot: &gtk4::Snapshot) {
            let obj = self.obj();
            if let Some(child) = obj.first_child() {
                obj.snapshot_child(&child, snapshot);
            }
            // Subtle golden bottom-right corner resize grip on resizable panels
            // (skipped on tiny collapsed `+` pills or thin bars).
            let w = obj.width() as f32;
            let h = obj.height() as f32;
            if self.resizable.get() && w >= 72.0 && h >= 48.0 {
                let bounds = gtk4::graphene::Rect::new(w - 16.0, h - 16.0, 16.0, 16.0);
                let cr = snapshot.append_cairo(&bounds);
                cr.set_source_rgba(0.88, 0.72, 0.36, 0.72);
                cr.set_line_width(1.6);
                for d in [4.0_f64, 8.0, 12.0] {
                    cr.move_to(w as f64 - d - 2.0, h as f64 - 2.0);
                    cr.line_to(w as f64 - 2.0, h as f64 - d - 2.0);
                }
                let _ = cr.stroke();
            }
        }

        fn request_mode(&self) -> gtk4::SizeRequestMode {
            self.obj()
                .first_child()
                .map(|c| c.request_mode())
                .unwrap_or(gtk4::SizeRequestMode::ConstantSize)
        }
    }
}

glib::wrapper! {
    pub struct ZoomBin(ObjectSubclass<imp::ZoomBin>)
        @extends gtk4::Widget;
}

impl ZoomBin {
    pub fn new(child: &impl IsA<gtk4::Widget>, zoom: f64) -> Self {
        let b: Self = glib::Object::new();
        child.set_parent(&b);
        b.set_zoom(zoom);
        b
    }

    pub fn zoom(&self) -> f64 {
        self.imp().zoom.get()
    }

    pub fn set_zoom(&self, z: f64) {
        self.imp().zoom.set(z.clamp(MIN_ZOOM, MAX_ZOOM));
        self.queue_resize();
    }

    pub fn is_resizable(&self) -> bool {
        self.imp().resizable.get()
    }

    pub fn set_resizable(&self, resizable: bool) {
        self.imp().resizable.set(resizable);
        self.queue_draw();
    }
}

/// Puts the window's content into a [`ZoomBin`] (now and whenever the
/// content is replaced), using the panel's stored size.
pub fn attach(window: &gtk4::Window, name: &str) {
    let name = name.to_string();
    let wrap = move |w: &gtk4::Window| {
        let Some(child) = w.child() else { return };
        if child.is::<ZoomBin>() {
            return;
        }
        w.set_child(None::<&gtk4::Widget>);
        let bin = ZoomBin::new(&child, crate::ui::user_layout::zoom(&name));
        w.set_child(Some(&bin));
    };
    wrap(window);
    window.connect_child_notify(move |w| wrap(w));
}

/// The window's zoom container, if it has one.
pub fn bin_of(window: &gtk4::Window) -> Option<ZoomBin> {
    window.child().and_then(|c| c.downcast::<ZoomBin>().ok())
}

/// Mark whether this overlay window shows and accepts corner-drag resizing.
pub fn set_resizable(window: &gtk4::Window, resizable: bool) {
    if let Some(bin) = bin_of(window) {
        bin.set_resizable(resizable);
    }
}

fn ensure_chrome_css(display: &gdk4::Display) {
    thread_local! {
        static LOADED: std::cell::OnceCell<()> = const { std::cell::OnceCell::new() };
    }
    LOADED.with(|cell| {
        cell.get_or_init(|| {
            let css = CssProvider::new();
            css.load_from_string(
                r"
                .ps-min-btn {
                    font-size: 9pt;
                    font-weight: bold;
                    color: #cfc3af;
                    padding: 0px 6px;
                    min-width: 18px;
                    border-radius: 5px;
                    background-color: rgba(148, 122, 82, 0.16);
                    border: 1px solid rgba(148, 122, 82, 0.36);
                    transition: background-color 120ms ease, border-color 120ms ease, color 120ms ease;
                }
                .ps-min-btn:hover {
                    background-color: rgba(181, 134, 48, 0.38);
                    border-color: #e5bc5b;
                    color: #fff6e6;
                }
                .ps-plus-btn {
                    font-size: 11.5pt;
                    font-weight: bold;
                    color: #e5bc5b;
                    padding: 2px 9px;
                    border-radius: 7px;
                    background-color: rgba(22, 18, 14, 0.94);
                    border: 1px solid rgba(148, 122, 82, 0.56);
                    transition: background-color 120ms ease, border-color 120ms ease, color 120ms ease;
                }
                .ps-plus-btn:hover {
                    background-color: rgba(54, 46, 36, 0.98);
                    color: #fff6e6;
                    border-color: #e5bc5b;
                }
                ",
            );
            gtk4::style_context_add_provider_for_display(
                display,
                &css,
                gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION,
            );
        });
    });
}

/// Wraps a panel container so it can minimize (`─`) down to a compact floating
/// `+` pill button and expand back when `+` is clicked.
///
/// Returns `(root_wrapper, minimize_button)`. Put `root_wrapper` as the window's
/// child (`window.set_child(Some(&root_wrapper))`) and append `minimize_button`
/// into the panel's header row.
pub fn wrap_collapsible(
    window: &gtk4::Window,
    panel: &impl IsA<gtk4::Widget>,
) -> (GtkBox, Label) {
    ensure_chrome_css(&WidgetExt::display(window));

    let root = GtkBox::new(Orientation::Vertical, 0);
    let panel_widget: gtk4::Widget = panel.upcast_ref().clone();

    let min_btn = Label::new(Some("─"));
    min_btn.add_css_class("ps-min-btn");
    min_btn.set_valign(gtk4::Align::Center);

    let plus_btn = Label::new(Some("+"));
    plus_btn.add_css_class("ps-plus-btn");
    plus_btn.set_visible(false);

    root.append(&panel_widget);
    root.append(&plus_btn);

    {
        let pw = panel_widget.clone();
        let pb = plus_btn.clone();
        let w = window.downgrade();
        let click = GestureClick::new();
        click.connect_released(move |_, _, _, _| {
            pw.set_visible(false);
            pb.set_visible(true);
            if let Some(win) = w.upgrade() {
                win.set_default_size(1, 1);
                crate::ui::panels::game_anchor::refit(&win);
            }
        });
        min_btn.add_controller(click);
    }
    {
        let pw = panel_widget;
        let pb = plus_btn.clone();
        let w = window.downgrade();
        let click = GestureClick::new();
        click.connect_released(move |_, _, _, _| {
            pb.set_visible(false);
            pw.set_visible(true);
            if let Some(win) = w.upgrade() {
                win.set_default_size(1, 1);
                crate::ui::panels::game_anchor::refit(&win);
            }
        });
        plus_btn.add_controller(click);
    }

    (root, min_btn)
}
