//! Per-panel size. Every overlay panel's content sits in a [`ZoomBin`],
//! which draws it scaled (allocation transform, so clicks still land in
//! the right place). The factor is stored per panel in layout.json and
//! changed with the mouse wheel in layout mode.

use std::cell::Cell;

use gtk4::glib;
use gtk4::gsk;
use gtk4::prelude::*;
use gtk4::subclass::prelude::*;

pub const MIN_ZOOM: f64 = 0.5;
pub const MAX_ZOOM: f64 = 2.5;

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct ZoomBin {
        pub zoom: Cell<f64>,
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
            let Some(child) = self.obj().first_child() else { return (0, 0, -1, -1) };
            let for_child = if for_size < 0 { -1 } else { (for_size as f64 / z).floor() as i32 };
            let (min, nat, _, _) = child.measure(orientation, for_child);
            ((min as f64 * z).ceil() as i32, (nat as f64 * z).ceil() as i32, -1, -1)
        }

        fn size_allocate(&self, width: i32, height: i32, _baseline: i32) {
            let z = self.zoom.get();
            let Some(child) = self.obj().first_child() else { return };
            let w = (width as f64 / z).floor() as i32;
            let h = (height as f64 / z).floor() as i32;
            let t = gsk::Transform::new().scale(z as f32, z as f32);
            child.allocate(w, h, -1, Some(t));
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
