//! Hearthstone Battlegrounds-style vector tribe emblems drawn with Cairo.
//!
//! Pure vector rendering avoids runtime SVG loader dependencies and stays sharp
//! at both 1x and 2x HiDPI scaling.

use std::f64::consts::PI;

use gtk4::cairo;

use crate::services::minion_pool::Tribe;

/// Tribe foreground color matching the CSS palette in `minion_tiers.rs`.
pub fn tribe_rgb(tribe: Tribe, active: bool) -> (f64, f64, f64) {
    if active {
        return (1.0, 1.0, 1.0);
    }
    match tribe {
        Tribe::Beast => (0.624, 0.839, 0.478),      // #9fd67a
        Tribe::Demon => (0.788, 0.545, 1.000),      // #c98bff
        Tribe::Dragon => (1.000, 0.608, 0.416),     // #ff9b6a
        Tribe::Elemental => (0.361, 0.882, 0.902),  // #5ce1e6 (Blizzard arcane/water cyan)
        Tribe::Mech => (0.612, 0.780, 1.000),       // #9cc7ff
        Tribe::Murloc => (0.290, 0.871, 0.502),     // #4ade80 (emerald green)
        Tribe::Naga => (0.498, 0.690, 1.000),       // #7fb0ff
        Tribe::Pirate => (1.000, 0.827, 0.416),     // #ffd36a
        Tribe::Quilboar => (1.000, 0.561, 0.627),   // #ff8fa0
        Tribe::Undead => (0.780, 0.816, 0.847),     // #c7d0d8
        Tribe::Aberration => (0.725, 0.910, 0.416), // #b9e86a
        Tribe::All => (1.000, 0.851, 0.471),        // #ffd978
    }
}

/// Draw a Hearthstone-inspired tribe emblem into a `(w, h)` canvas.
pub fn draw_tribe_icon(cr: &cairo::Context, tribe: Tribe, active: bool, w: f64, h: f64) {
    let size = w.min(h);
    if size <= 1.0 {
        return;
    }
    let ox = (w - size) / 2.0;
    let oy = (h - size) / 2.0;
    let scale = size / 16.0;

    let (r, g, b) = tribe_rgb(tribe, active);
    let _ = cr.save();
    cr.translate(ox, oy);
    cr.scale(scale, scale);
    cr.set_source_rgb(r, g, b);
    cr.set_line_cap(cairo::LineCap::Round);
    cr.set_line_join(cairo::LineJoin::Round);

    match tribe {
        Tribe::Beast => draw_beast(cr),
        Tribe::Demon => draw_demon(cr),
        Tribe::Dragon => draw_dragon(cr),
        Tribe::Elemental => draw_elemental(cr),
        Tribe::Mech => draw_mech(cr),
        Tribe::Murloc => draw_murloc(cr),
        Tribe::Naga => draw_naga(cr),
        Tribe::Pirate => draw_pirate(cr),
        Tribe::Quilboar => draw_quilboar(cr),
        Tribe::Undead => draw_undead(cr),
        Tribe::Aberration => draw_aberration(cr),
        Tribe::All => draw_all(cr),
    }

    let _ = cr.restore();
}

/// Paw print: 4 toe pads over a wide main pad.
fn draw_beast(cr: &cairo::Context) {
    for (cx, cy, rx, ry) in [
        (3.4, 6.2, 1.45, 1.9),
        (6.4, 3.8, 1.5, 2.0),
        (9.6, 3.8, 1.5, 2.0),
        (12.6, 6.2, 1.45, 1.9),
    ] {
        let _ = cr.save();
        cr.translate(cx, cy);
        cr.scale(rx, ry);
        cr.arc(0.0, 0.0, 1.0, 0.0, 2.0 * PI);
        let _ = cr.fill();
        let _ = cr.restore();
    }
    // Main pad
    cr.move_to(8.0, 7.6);
    cr.curve_to(11.4, 7.6, 13.0, 10.6, 12.2, 12.8);
    cr.curve_to(11.6, 14.2, 9.8, 13.8, 8.0, 13.2);
    cr.curve_to(6.2, 13.8, 4.4, 14.2, 3.8, 12.8);
    cr.curve_to(3.0, 10.6, 4.6, 7.6, 8.0, 7.6);
    cr.close_path();
    let _ = cr.fill();
}

/// Horned demon emblem: twin sweeping horns + menacing brow.
fn draw_demon(cr: &cairo::Context) {
    // Left horn
    cr.move_to(5.4, 7.2);
    cr.curve_to(2.2, 6.0, 1.2, 3.2, 3.0, 1.4);
    cr.curve_to(2.8, 3.4, 4.0, 4.8, 6.8, 5.4);
    cr.close_path();
    let _ = cr.fill();
    // Right horn
    cr.move_to(10.6, 7.2);
    cr.curve_to(13.8, 6.0, 14.8, 3.2, 13.0, 1.4);
    cr.curve_to(13.2, 3.4, 12.0, 4.8, 9.2, 5.4);
    cr.close_path();
    let _ = cr.fill();
    // Demon head + pointed jaw
    cr.move_to(4.2, 6.4);
    cr.line_to(11.8, 6.4);
    cr.line_to(11.2, 11.0);
    cr.line_to(8.0, 14.6);
    cr.line_to(4.8, 11.0);
    cr.close_path();
    let _ = cr.fill();
    // Slanted dark eyes cutout
    cr.set_operator(cairo::Operator::Clear);
    cr.move_to(5.4, 8.2);
    cr.line_to(7.4, 9.2);
    cr.line_to(5.8, 9.8);
    cr.close_path();
    let _ = cr.fill();
    cr.move_to(10.6, 8.2);
    cr.line_to(8.6, 9.2);
    cr.line_to(10.2, 9.8);
    cr.close_path();
    let _ = cr.fill();
}

/// Dragon wing silhouette with scalloped lower webbing.
fn draw_dragon(cr: &cairo::Context) {
    cr.move_to(2.0, 13.4);
    cr.curve_to(2.2, 6.8, 6.4, 2.2, 14.4, 2.0);
    cr.curve_to(13.6, 5.2, 13.4, 7.2, 13.8, 9.4);
    // Scallop 1
    cr.curve_to(11.8, 8.2, 10.6, 9.2, 10.4, 11.2);
    // Scallop 2
    cr.curve_to(8.8, 10.0, 7.4, 10.8, 6.8, 12.6);
    // Scallop 3
    cr.curve_to(5.2, 11.6, 3.6, 12.0, 2.0, 13.4);
    cr.close_path();
    let _ = cr.fill();
    // Wing spur
    cr.move_to(5.4, 4.8);
    cr.line_to(4.0, 2.4);
    cr.line_to(6.8, 3.8);
    cr.close_path();
    let _ = cr.fill();
}

/// Classic Blizzard Hearthstone Elemental silhouette: armored broad shoulders,
/// floating horned/crested head with glowing eyes, and a tapering vortex tail.
fn draw_elemental(cr: &cairo::Context) {
    // Broad elemental upper torso & floating shoulder pauldrons tapering into a vortex tail
    cr.move_to(8.0, 1.4);
    cr.line_to(10.0, 3.0);
    cr.line_to(9.8, 5.2);
    // Right jagged shoulder & forearm sweep
    cr.line_to(13.8, 5.0);
    cr.line_to(14.4, 7.6);
    cr.line_to(11.6, 8.6);
    // Tapering vortex waist & swirling tail
    cr.curve_to(10.8, 10.6, 9.6, 12.2, 8.0, 14.8);
    cr.curve_to(6.4, 12.2, 5.2, 10.6, 4.4, 8.6);
    // Left jagged shoulder & forearm sweep
    cr.line_to(1.6, 7.6);
    cr.line_to(2.2, 5.0);
    cr.line_to(6.2, 5.2);
    cr.line_to(6.0, 3.0);
    cr.close_path();
    let _ = cr.fill();

    // Glowing elemental eyes & energy core cutout
    cr.set_operator(cairo::Operator::Clear);
    cr.arc(7.1, 3.8, 0.75, 0.0, 2.0 * PI);
    let _ = cr.fill();
    cr.arc(8.9, 3.8, 0.75, 0.0, 2.0 * PI);
    let _ = cr.fill();
    // Swirling vortex bands across lower torso
    cr.set_line_width(1.1);
    cr.move_to(5.4, 9.4);
    cr.curve_to(7.0, 10.2, 9.0, 10.2, 10.6, 9.4);
    let _ = cr.stroke();
}

/// 6-tooth mechanical gear with hollow center.
fn draw_mech(cr: &cairo::Context) {
    let cx = 8.0;
    let cy = 8.0;
    let teeth = 6;
    let r_outer = 6.6;
    let r_inner = 4.7;
    for i in 0..teeth {
        let a0 = (i as f64) * 2.0 * PI / (teeth as f64);
        let step = 2.0 * PI / (teeth as f64);
        let a1 = a0 + step * 0.20;
        let a2 = a0 + step * 0.48;
        let a3 = a0 + step * 0.68;
        if i == 0 {
            cr.move_to(cx + r_inner * a0.cos(), cy + r_inner * a0.sin());
        } else {
            cr.line_to(cx + r_inner * a0.cos(), cy + r_inner * a0.sin());
        }
        cr.line_to(cx + r_outer * a1.cos(), cy + r_outer * a1.sin());
        cr.line_to(cx + r_outer * a2.cos(), cy + r_outer * a2.sin());
        cr.line_to(cx + r_inner * a3.cos(), cy + r_inner * a3.sin());
    }
    cr.close_path();
    let _ = cr.fill();
    // Center hole
    cr.set_operator(cairo::Operator::Clear);
    cr.arc(cx, cy, 2.3, 0.0, 2.0 * PI);
    let _ = cr.fill();
}

/// Murloc profile with 3-spined dorsal fin crest and bright eye.
fn draw_murloc(cr: &cairo::Context) {
    // Spiky crest + head
    cr.move_to(2.0, 11.4);
    cr.line_to(3.4, 7.8);
    cr.line_to(1.8, 5.4);
    cr.line_to(5.2, 5.4);
    cr.line_to(5.0, 2.2);
    cr.line_to(8.0, 4.4);
    cr.line_to(9.8, 2.0);
    cr.line_to(10.6, 5.2);
    // Snout
    cr.curve_to(13.2, 5.6, 14.4, 7.4, 14.2, 9.6);
    cr.curve_to(14.0, 11.6, 12.0, 12.8, 9.4, 12.8);
    cr.line_to(6.0, 13.6);
    cr.line_to(2.0, 11.4);
    cr.close_path();
    let _ = cr.fill();
    // Big round murloc eye cutout
    cr.set_operator(cairo::Operator::Clear);
    cr.arc(10.0, 8.2, 1.5, 0.0, 2.0 * PI);
    let _ = cr.fill();
}

/// Three-pronged Naga sea trident.
fn draw_naga(cr: &cairo::Context) {
    cr.set_line_width(1.7);
    // Center shaft
    cr.move_to(8.0, 2.0);
    cr.line_to(8.0, 14.4);
    let _ = cr.stroke();
    // Outer curved tines
    cr.move_to(3.4, 3.6);
    cr.curve_to(3.4, 7.8, 4.8, 9.2, 8.0, 9.2);
    cr.curve_to(11.2, 9.2, 12.6, 7.8, 12.6, 3.6);
    let _ = cr.stroke();
    // Spearhead tips
    for (tx, ty) in [(8.0, 1.2), (3.4, 2.8), (12.6, 2.8)] {
        cr.move_to(tx, ty);
        cr.line_to(tx - 1.3, ty + 2.5);
        cr.line_to(tx + 1.3, ty + 2.5);
        cr.close_path();
        let _ = cr.fill();
    }
}

/// Crossed pirate cutlasses.
fn draw_pirate(cr: &cairo::Context) {
    cr.set_line_width(1.9);
    // Blade 1 (bottom-left to top-right)
    cr.move_to(3.0, 13.0);
    cr.line_to(13.2, 2.8);
    let _ = cr.stroke();
    // Blade 2 (bottom-right to top-left)
    cr.move_to(13.0, 13.0);
    cr.line_to(2.8, 2.8);
    let _ = cr.stroke();
    // Crossguards
    cr.set_line_width(1.6);
    cr.move_to(3.4, 9.8);
    cr.line_to(6.2, 12.6);
    let _ = cr.stroke();
    cr.move_to(12.6, 9.8);
    cr.line_to(9.8, 12.6);
    let _ = cr.stroke();
}

/// Twin upward-curving Quilboar tusks flanking a snout.
fn draw_quilboar(cr: &cairo::Context) {
    // Left tusk
    cr.move_to(5.8, 12.8);
    cr.curve_to(2.0, 11.8, 1.4, 7.4, 3.4, 2.8);
    cr.curve_to(3.6, 6.8, 4.6, 9.0, 6.8, 10.0);
    cr.close_path();
    let _ = cr.fill();
    // Right tusk
    cr.move_to(10.2, 12.8);
    cr.curve_to(14.0, 11.8, 14.6, 7.4, 12.6, 2.8);
    cr.curve_to(12.4, 6.8, 11.4, 9.0, 9.2, 10.0);
    cr.close_path();
    let _ = cr.fill();
    // Center boar snout
    let _ = cr.save();
    cr.translate(8.0, 9.2);
    cr.scale(2.8, 2.3);
    cr.arc(0.0, 0.0, 1.0, 0.0, 2.0 * PI);
    let _ = cr.fill();
    let _ = cr.restore();
    // Two nostrils cutout
    cr.set_operator(cairo::Operator::Clear);
    cr.arc(7.0, 9.2, 0.65, 0.0, 2.0 * PI);
    let _ = cr.fill();
    cr.arc(9.0, 9.2, 0.65, 0.0, 2.0 * PI);
    let _ = cr.fill();
}

/// Classic Undead skull.
fn draw_undead(cr: &cairo::Context) {
    // Cranium
    cr.arc(8.0, 6.6, 5.2, 0.85 * PI, 0.15 * PI);
    // Cheekbones + jaw
    cr.line_to(11.2, 11.4);
    cr.line_to(10.6, 14.2);
    cr.line_to(5.4, 14.2);
    cr.line_to(4.8, 11.4);
    cr.close_path();
    let _ = cr.fill();
    // Eye sockets + nose + teeth cutouts
    cr.set_operator(cairo::Operator::Clear);
    cr.arc(6.0, 7.4, 1.45, 0.0, 2.0 * PI);
    let _ = cr.fill();
    cr.arc(10.0, 7.4, 1.45, 0.0, 2.0 * PI);
    let _ = cr.fill();
    // Nose triangle
    cr.move_to(8.0, 9.0);
    cr.line_to(7.2, 10.6);
    cr.line_to(8.8, 10.6);
    cr.close_path();
    let _ = cr.fill();
    // Teeth slits
    cr.set_line_width(0.9);
    for x in [6.8, 8.0, 9.2] {
        cr.move_to(x, 12.2);
        cr.line_to(x, 14.4);
        let _ = cr.stroke();
    }
}

/// Eldritch eye for Aberrations.
fn draw_aberration(cr: &cairo::Context) {
    cr.move_to(1.6, 8.0);
    cr.curve_to(4.4, 3.6, 11.6, 3.6, 14.4, 8.0);
    cr.curve_to(11.6, 12.4, 4.4, 12.4, 1.6, 8.0);
    cr.close_path();
    let _ = cr.fill();
    // Hollow iris + slit pupil
    cr.set_operator(cairo::Operator::Clear);
    cr.arc(8.0, 8.0, 2.7, 0.0, 2.0 * PI);
    let _ = cr.fill();
    cr.set_operator(cairo::Operator::Over);
    let _ = cr.save();
    cr.translate(8.0, 8.0);
    cr.scale(0.85, 2.1);
    cr.arc(0.0, 0.0, 1.0, 0.0, 2.0 * PI);
    let _ = cr.fill();
    let _ = cr.restore();
}

/// 4-point star for "All tribes".
fn draw_all(cr: &cairo::Context) {
    cr.move_to(8.0, 1.5);
    cr.line_to(9.9, 6.1);
    cr.line_to(14.5, 8.0);
    cr.line_to(9.9, 9.9);
    cr.line_to(8.0, 14.5);
    cr.line_to(6.1, 9.9);
    cr.line_to(1.5, 8.0);
    cr.line_to(6.1, 6.1);
    cr.close_path();
    let _ = cr.fill();
}
