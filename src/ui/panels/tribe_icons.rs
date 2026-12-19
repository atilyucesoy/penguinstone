//! Official Hearthstone Battlegrounds minion-type (tribe) emblems.
//!
//! All 12 official Battlegrounds tribe PNG icons are embedded directly in the
//! binary (`assets/tribes/*.png`) and decoded lazily once per thread via
//! `gdk_pixbuf::PixbufLoader`, so they render crisply at any size with zero
//! external file lookups or runtime network dependencies.

use std::cell::RefCell;
use std::collections::HashMap;
use std::f64::consts::PI;

use gdk4::gdk_pixbuf::{Pixbuf, PixbufLoader};
use gdk4::prelude::{GdkCairoContextExt, PixbufLoaderExt};
use gtk4::cairo;

use crate::services::minion_pool::Tribe;

const IMG_BEAST: &[u8] = include_bytes!("../../../assets/tribes/beast.png");
const IMG_DEMON: &[u8] = include_bytes!("../../../assets/tribes/demon.png");
const IMG_DRAGON: &[u8] = include_bytes!("../../../assets/tribes/dragon.png");
const IMG_ELEMENTAL: &[u8] = include_bytes!("../../../assets/tribes/elemental.png");
const IMG_MECH: &[u8] = include_bytes!("../../../assets/tribes/mech.png");
const IMG_MURLOC: &[u8] = include_bytes!("../../../assets/tribes/murloc.png");
const IMG_NAGA: &[u8] = include_bytes!("../../../assets/tribes/naga.png");
const IMG_PIRATE: &[u8] = include_bytes!("../../../assets/tribes/pirate.png");
const IMG_QUILBOAR: &[u8] = include_bytes!("../../../assets/tribes/quillboar.png");
const IMG_UNDEAD: &[u8] = include_bytes!("../../../assets/tribes/undead.png");
const IMG_ABERRATION: &[u8] = include_bytes!("../../../assets/tribes/aberration.png");
const IMG_ALL: &[u8] = include_bytes!("../../../assets/tribes/all.png");

fn tribe_png_bytes(tribe: Tribe) -> &'static [u8] {
    match tribe {
        Tribe::Beast => IMG_BEAST,
        Tribe::Demon => IMG_DEMON,
        Tribe::Dragon => IMG_DRAGON,
        Tribe::Elemental => IMG_ELEMENTAL,
        Tribe::Mech => IMG_MECH,
        Tribe::Murloc => IMG_MURLOC,
        Tribe::Naga => IMG_NAGA,
        Tribe::Pirate => IMG_PIRATE,
        Tribe::Quilboar => IMG_QUILBOAR,
        Tribe::Undead => IMG_UNDEAD,
        Tribe::Aberration => IMG_ABERRATION,
        Tribe::All => IMG_ALL,
    }
}

thread_local! {
    static PIXBUF_CACHE: RefCell<HashMap<Tribe, Pixbuf>> = RefCell::new(HashMap::new());
}

fn load_tribe_pixbuf(tribe: Tribe) -> Option<Pixbuf> {
    PIXBUF_CACHE.with(|cache| {
        if let Some(p) = cache.borrow().get(&tribe) {
            return Some(p.clone());
        }
        let loader = PixbufLoader::with_type("png").ok()?;
        loader.write(tribe_png_bytes(tribe)).ok()?;
        loader.close().ok()?;
        let pb = loader.pixbuf()?;
        cache.borrow_mut().insert(tribe, pb.clone());
        Some(pb)
    })
}

/// Draw the official Hearthstone Battlegrounds tribe emblem centered inside `(w, h)`.
pub fn draw_tribe_icon(cr: &cairo::Context, tribe: Tribe, active: bool, w: f64, h: f64) {
    let size = w.min(h);
    if size <= 1.0 {
        return;
    }
    let cx = w * 0.5;
    let cy = h * 0.5;
    let r = (size * 0.5) - 0.8;

    let _ = cr.save();

    if let Some(pb) = load_tribe_pixbuf(tribe) {
        let pw = pb.width() as f64;
        let ph = pb.height() as f64;
        let target = r * 2.0;
        let scale = (target / pw).min(target / ph);

        let _ = cr.save();
        cr.new_sub_path();
        cr.arc(cx, cy, r, 0.0, 2.0 * PI);
        cr.clip();

        cr.translate(cx - (pw * scale) * 0.5, cy - (ph * scale) * 0.5);
        cr.scale(scale, scale);
        cr.set_source_pixbuf(&pb, 0.0, 0.0);
        let _ = cr.paint();
        let _ = cr.restore();

        // Crisp subtle bezel ring: soft antique bronze normally, luminous gold when active
        cr.new_sub_path();
        cr.arc(cx, cy, r, 0.0, 2.0 * PI);
        if active {
            cr.set_source_rgba(0.96, 0.82, 0.44, 0.98);
            cr.set_line_width(1.6);
        } else {
            cr.set_source_rgba(0.62, 0.52, 0.38, 0.55);
            cr.set_line_width(0.9);
        }
        let _ = cr.stroke();
    } else {
        // Minimal fallback circle if pixbuf loader ever fails
        cr.new_sub_path();
        cr.arc(cx, cy, r, 0.0, 2.0 * PI);
        cr.set_source_rgb(0.68, 0.58, 0.42);
        let _ = cr.fill();
    }

    let _ = cr.restore();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_and_renders_all_official_tribe_icons() {
        let surface = cairo::ImageSurface::create(cairo::Format::ARgb32, 320, 48)
            .expect("cairo image surface");
        let cr = cairo::Context::new(&surface).expect("cairo context");
        for (i, tribe) in [
            Tribe::Beast,
            Tribe::Demon,
            Tribe::Dragon,
            Tribe::Elemental,
            Tribe::Mech,
            Tribe::Murloc,
            Tribe::Naga,
            Tribe::Pirate,
            Tribe::Quilboar,
            Tribe::Undead,
            Tribe::Aberration,
            Tribe::All,
        ]
        .iter()
        .enumerate()
        {
            assert!(
                load_tribe_pixbuf(*tribe).is_some(),
                "failed to decode embedded PNG for {tribe:?}"
            );
            let _ = cr.save();
            cr.translate(4.0 + i as f64 * 26.0, 12.0);
            draw_tribe_icon(&cr, *tribe, i == 0, 22.0, 22.0);
            let _ = cr.restore();
        }
    }
}
