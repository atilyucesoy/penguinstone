//! MMR lookup on portrait hover.
//!
//! Hearthstone's Power.log does not contain the lobby's BattleTags (only
//! the local player and a placeholder opponent), but the game shows each
//! player's name in the tooltip when you hover their portrait. This
//! service:
//!
//! 1. polls the cursor over the Hearthstone window (X11, the game runs
//!    under XWayland) and detects a hover on one of the 8 portraits;
//! 2. after a short dwell, copies the tooltip area straight out of the
//!    game window with `GetImage` (no desktop screenshot, so no GNOME
//!    screenshot flash);
//! 3. finds the "Playing as..." line, OCRs the name just above it with
//!    `tesseract`;
//! 4. looks the name up on Blizzard's 8000+ leaderboard.
//!
//! Layout constants are measured on a 3840x2160 client and expressed at
//! 1080p (scaled by window height, board centered horizontally at 16:9).

use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use tracing::{debug, info, warn};
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{ConnectionExt, ImageFormat};

use crate::services::leaderboard::{Leaderboard, LookupResult, ALL_REGIONS};
use crate::services::x11_geometry::{WindowGeometry, X11GeometryDetector};

// --- Layout at 1080p reference (measured at 4K and halved) -------------

/// Portrait column, left edge / width (covers the shifted "next opponent").
const PORTRAIT_X: f64 = 262.0;
const PORTRAIT_W: f64 = 100.0;
/// First portrait top, height, vertical pitch.
const PORTRAIT_Y0: f64 = 170.0;
const PORTRAIT_H: f64 = 84.0;
const PORTRAIT_PITCH: f64 = 92.5;
const PORTRAIT_COUNT: usize = 8;

/// Tooltip panel horizontal span (searched for "Playing as...").
const TOOLTIP_X0: f64 = 395.0;
const TOOLTIP_X1: f64 = 716.0;
/// Band searched for the name, relative to the top of the "Playing" word.
const NAME_SEARCH_ABOVE: f64 = 95.0;
const NAME_SEARCH_BELOW: f64 = 10.0;
/// Band horizontal span inside the tooltip strip.
const NAME_X_IN_STRIP0: f64 = 20.0;
const NAME_X_IN_STRIP1: f64 = 280.0;
/// Height of the name text line.
const NAME_LINE_H: f64 = 28.0;

const TOOLTIP_NOT_FOUND: &str = "tooltip not found (no \"Playing as\" line)";

/// How long the cursor must rest on a portrait before we read it.
const DWELL: Duration = Duration::from_millis(400);
const POLL: Duration = Duration::from_millis(60);

/// Bumped by the UI whenever a new Battlegrounds game starts, so the
/// lobby list can start over.
pub static GAME_GENERATION: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Bumped by the UI when a game ends. The lobby list stays visible on the
/// results screen and starts over with the next name read after that.
pub static GAME_END_GENERATION: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Where the Hearthstone window is (absolute X11 coordinates), or `None`
/// while the game isn't running. Updated every 2 s by the MMR service;
/// panels use it to place themselves.
pub static GAME_GEOMETRY: std::sync::Mutex<Option<WindowGeometry>> = std::sync::Mutex::new(None);

/// One player read from a tooltip.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LobbyRow {
    pub name: String,
    /// Leaderboard rating, `None` when not on the 8000+ leaderboard.
    pub rating: Option<u32>,
    pub region: Option<String>,
    pub rank: Option<u32>,
}

/// What the UI should show.
#[derive(Debug, Clone)]
pub enum MmrEvent {
    /// Show a badge next to a portrait (absolute screen coordinates of
    /// the portrait's left edge and vertical center).
    Show {
        anchor_x: i32,
        anchor_y: i32,
        text: String,
        kind: BadgeKind,
        /// The player read, if reading worked.
        row: Option<LobbyRow>,
        /// Game window, for placing the lobby panel.
        game: WindowGeometry,
    },
    /// Cursor left the portraits.
    Hide,
}

/// Badge styling.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BadgeKind {
    /// On the leaderboard (8000+).
    Rated,
    /// Name read, not on the leaderboard.
    Unrated,
    /// Work in progress / problem.
    Info,
}

/// Board-space mapping for one window size.
#[derive(Debug, Clone, Copy)]
struct Layout {
    s: f64,
    ox: f64,
}

impl Layout {
    fn new(g: &WindowGeometry) -> Self {
        let h = g.height as f64;
        let w = g.width as f64;
        let board_w = h * 16.0 / 9.0;
        Self {
            s: h / 1080.0,
            ox: ((w - board_w) / 2.0).max(0.0),
        }
    }
    fn x(&self, v: f64) -> i32 {
        (self.ox + v * self.s).round() as i32
    }
    fn y(&self, v: f64) -> i32 {
        (v * self.s).round() as i32
    }
    /// Slot index under a point in window coordinates.
    fn slot_at(&self, px: i32, py: i32) -> Option<usize> {
        if px < self.x(PORTRAIT_X) || px >= self.x(PORTRAIT_X + PORTRAIT_W) {
            return None;
        }
        (0..PORTRAIT_COUNT).find(|&k| {
            let top = self.y(PORTRAIT_Y0 + k as f64 * PORTRAIT_PITCH);
            py >= top && py < top + self.y(PORTRAIT_H)
        })
    }
    fn slot_center_y(&self, k: usize) -> i32 {
        self.y(PORTRAIT_Y0 + k as f64 * PORTRAIT_PITCH + PORTRAIT_H / 2.0)
    }
}

/// Grayscale image, with an optional mask of saturated-red pixels (the
/// health drop behind the HP number next to the name).
struct Gray {
    w: usize,
    h: usize,
    px: Vec<u8>,
    red: Vec<bool>,
}

impl Gray {
    fn crop(&self, x0: usize, y0: usize, x1: usize, y1: usize) -> Gray {
        let (x1, y1) = (x1.min(self.w), y1.min(self.h));
        let (w, h) = (x1.saturating_sub(x0), y1.saturating_sub(y0));
        let mut px = Vec::with_capacity(w * h);
        let mut red = Vec::new();
        for y in y0..y1 {
            px.extend_from_slice(&self.px[y * self.w + x0..y * self.w + x1]);
            if !self.red.is_empty() {
                red.extend_from_slice(&self.red[y * self.w + x0..y * self.w + x1]);
            }
        }
        Gray { w, h, px, red }
    }

    /// White text on art: keep only very bright pixels, black on white.
    fn binarize_bright(&self, thr: u8) -> Gray {
        Gray {
            w: self.w,
            h: self.h,
            px: self.px.iter().map(|&p| if p > thr { 0 } else { 255 }).collect(),
            red: Vec::new(),
        }
    }

    /// Nearest-neighbour 2x enlargement (tesseract likes bigger glyphs).
    fn upscale2(&self) -> Gray {
        let (w, h) = (self.w * 2, self.h * 2);
        let mut px = Vec::with_capacity(w * h);
        for y in 0..h {
            for x in 0..w {
                px.push(self.px[(y / 2) * self.w + x / 2]);
            }
        }
        Gray { w, h, px, red: Vec::new() }
    }

    fn write_pgm(&self, path: &Path) -> std::io::Result<()> {
        let mut f = std::fs::File::create(path)?;
        write!(f, "P5\n{} {}\n255\n", self.w, self.h)?;
        f.write_all(&self.px)
    }
}

/// Copies a rectangle of the game window as grayscale.
fn capture(conn: &impl Connection, xid: u32, x: i32, y: i32, w: u32, h: u32) -> anyhow::Result<Gray> {
    let reply = conn
        .get_image(ImageFormat::Z_PIXMAP, xid, x as i16, y as i16, w as u16, h as u16, !0)?
        .reply()?;
    let bpp = if reply.depth >= 24 { 4 } else { anyhow::bail!("unsupported depth {}", reply.depth) };
    let data = &reply.data;
    let n = (w * h) as usize;
    if data.len() < n * bpp {
        anyhow::bail!("short image: {} bytes for {}x{}", data.len(), w, h);
    }
    let mut px = Vec::with_capacity(n);
    let mut red = Vec::with_capacity(n);
    for i in 0..n {
        let b = data[i * bpp] as u32;
        let g = data[i * bpp + 1] as u32;
        let r = data[i * bpp + 2] as u32;
        px.push(((r * 299 + g * 587 + b * 114) / 1000) as u8);
        red.push(is_drop_red(r, g, b));
    }
    // An all-black capture means the window contents aren't readable
    // this way (e.g. presented directly by the GPU).
    if px.iter().all(|&p| p < 8) {
        anyhow::bail!("captured image is completely black");
    }
    Ok(Gray { w: w as usize, h: h as usize, px, red })
}

/// Saturated red of the health drop.
fn is_drop_red(r: u32, g: u32, b: u32) -> bool {
    r > 130 && r > 2 * g && r > 2 * b
}

// --- "Playing as..." template matching -----------------------------------

/// Grayscale picture of the "Playing as..." line, cut from a 3840x2160
/// client. Matching it is faster and much steadier than OCR-ing the
/// whole tall strip.
const PLAYING_TPL_PGM: &[u8] = include_bytes!("../../assets/mmr_playing_as_4k.pgm");
/// Offset from the template's top to the top of the word "Playing" (4K px).
const PLAYING_TPL_TOP_OFFSET_4K: f64 = 4.0;
/// Below this normalized correlation there's no tooltip.
const PLAYING_MIN_SCORE: f64 = 0.5;

fn parse_pgm(d: &[u8]) -> Option<Gray> {
    let mut fields = Vec::new();
    let mut i = 0;
    while fields.len() < 4 {
        while i < d.len() && d[i].is_ascii_whitespace() {
            i += 1;
        }
        let st = i;
        while i < d.len() && !d[i].is_ascii_whitespace() {
            i += 1;
        }
        fields.push(String::from_utf8_lossy(d.get(st..i)?).to_string());
    }
    i += 1;
    let w: usize = fields[1].parse().ok()?;
    let h: usize = fields[2].parse().ok()?;
    Some(Gray { w, h, px: d.get(i..i + w * h)?.to_vec(), red: Vec::new() })
}

/// Box-filter resize by factor `f` (> 0).
fn resize(img: &Gray, f: f64) -> Gray {
    let w = ((img.w as f64 * f).round() as usize).max(1);
    let h = ((img.h as f64 * f).round() as usize).max(1);
    let mut px = Vec::with_capacity(w * h);
    for y in 0..h {
        let sy0 = (y as f64 / f) as usize;
        let sy1 = ((((y + 1) as f64) / f) as usize).clamp(sy0 + 1, img.h);
        for x in 0..w {
            let sx0 = (x as f64 / f) as usize;
            let sx1 = ((((x + 1) as f64) / f) as usize).clamp(sx0 + 1, img.w);
            let mut sum = 0u32;
            let mut n = 0u32;
            for yy in sy0..sy1.min(img.h) {
                for xx in sx0..sx1.min(img.w) {
                    sum += img.px[yy * img.w + xx] as u32;
                    n += 1;
                }
            }
            px.push((sum / n.max(1)) as u8);
        }
    }
    Gray { w, h, px, red: Vec::new() }
}

/// Zero-mean normalized cross-correlation of `t` placed at (x, y) in `s`.
fn ncc_at(s: &Gray, t: &Gray, tmean: f64, tnorm: f64, x: usize, y: usize) -> f64 {
    let n = (t.w * t.h) as f64;
    let mut sum = 0.0;
    for ty in 0..t.h {
        for tx in 0..t.w {
            sum += s.px[(y + ty) * s.w + x + tx] as f64;
        }
    }
    let smean = sum / n;
    let (mut num, mut sden) = (0.0, 0.0);
    for ty in 0..t.h {
        for tx in 0..t.w {
            let a = s.px[(y + ty) * s.w + x + tx] as f64 - smean;
            let b = t.px[ty * t.w + tx] as f64 - tmean;
            num += a * b;
            sden += a * a;
        }
    }
    num / (sden.sqrt() * tnorm + 1e-6)
}

fn tpl_stats(t: &Gray) -> (f64, f64) {
    let n = (t.w * t.h) as f64;
    let mean = t.px.iter().map(|&p| p as f64).sum::<f64>() / n;
    let norm = t.px.iter().map(|&p| (p as f64 - mean).powi(2)).sum::<f64>().sqrt();
    (mean, norm)
}

/// Best match of `base` (cut from a 2160p client) in `img`, scaled to a
/// client of `window_h` pixels: coarse search at 1/`f` scale, refined at
/// full scale. Returns (score, x, y, scale).
fn best_match(img: &Gray, base: &Gray, window_h: u32, f: usize) -> Option<(f64, usize, usize, f64)> {
    let scale = window_h as f64 / 2160.0;
    let tpl = if (scale - 1.0).abs() < 0.01 {
        Gray { w: base.w, h: base.h, px: base.px.clone(), red: Vec::new() }
    } else {
        resize(base, scale)
    };
    if img.w < tpl.w || img.h < tpl.h {
        return None;
    }
    let cs = resize(img, 1.0 / f as f64);
    let ct = resize(&tpl, 1.0 / f as f64);
    let (cm, cn) = tpl_stats(&ct);
    let mut best = (f64::MIN, 0usize, 0usize);
    if cs.w >= ct.w && cs.h >= ct.h {
        for y in 0..=cs.h - ct.h {
            for x in 0..=cs.w - ct.w {
                let sc = ncc_at(&cs, &ct, cm, cn, x, y);
                if sc > best.0 {
                    best = (sc, x, y);
                }
            }
        }
    }
    let (tm, tn) = tpl_stats(&tpl);
    let (cx, cy) = (best.1 * f, best.2 * f);
    let r = 2 * f;
    let mut fine = (f64::MIN, cx, cy);
    for y in cy.saturating_sub(r)..=(cy + r).min(img.h - tpl.h) {
        for x in cx.saturating_sub(r)..=(cx + r).min(img.w - tpl.w) {
            let sc = ncc_at(img, &tpl, tm, tn, x, y);
            if sc > fine.0 {
                fine = (sc, x, y);
            }
        }
    }
    Some((fine.0, fine.1, fine.2, scale))
}

/// Finds the "Playing as..." line; returns (top of "Playing", score).
fn find_playing_tpl(strip: &Gray, window_h: u32) -> Option<(i32, f64)> {
    static TPL: OnceLock<Option<Gray>> = OnceLock::new();
    let base = TPL.get_or_init(|| parse_pgm(PLAYING_TPL_PGM)).as_ref()?;
    let (score, _x, y, scale) = best_match(strip, base, window_h, 4)?;
    let fine = (score, 0usize, y);
    debug!("MMR: \"Playing as\" match score {:.2} at y={}", fine.0, fine.2);
    if fine.0 < PLAYING_MIN_SCORE {
        return None;
    }
    Some((fine.2 as i32 + (PLAYING_TPL_TOP_OFFSET_4K * scale).round() as i32, fine.0))
}

// --- Your rating on the Battlegrounds menu -------------------------------

/// The purple "Rating" label above your rating on the Battlegrounds menu,
/// cut from a 3840x2160 client.
const RATING_LABEL_TPL_PGM: &[u8] = include_bytes!("../../assets/mmr_rating_label_4k.pgm");
/// Where the label sits (top-left, 1080p units) and how far we search.
const RATING_LABEL_X: f64 = 1385.0;
const RATING_LABEL_Y: f64 = 164.0;
const RATING_SEARCH: f64 = 40.0;
const RATING_MIN_SCORE: f64 = 0.6;
/// The number box relative to the label's top-left (1080p units).
const RATING_NUM_DX: f64 = -25.0;
const RATING_NUM_DY: f64 = 48.5;
const RATING_NUM_W: f64 = 170.0;
const RATING_NUM_H: f64 = 42.5;
/// How often to look for the menu.
const MENU_CHECK_EVERY: Duration = Duration::from_secs(3);

/// Set while the Battlegrounds menu (with your rating) is on screen.
pub static MENU_VISIBLE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// Bumped each time the menu appears; the UI treats that as "no game is
/// running" (catches games whose end the log didn't show).
pub static MENU_SEEN_GENERATION: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Finds the "Rating" label in `area` (grayscale, game-window crop).
fn find_rating_label(area: &Gray, window_h: u32) -> Option<(usize, usize, f64)> {
    static TPL: OnceLock<Option<Gray>> = OnceLock::new();
    let base = TPL.get_or_init(|| parse_pgm(RATING_LABEL_TPL_PGM)).as_ref()?;
    let (score, x, y, _) = best_match(area, base, window_h, 2)?;
    debug!("MMR: rating label match {:.2}", score);
    (score >= RATING_MIN_SCORE).then_some((x, y, score))
}

/// What OCR made of the rating box at the last menu check (for the log).
static LAST_RATING_OCR: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());

/// Reads the digits of a rating box image.
fn read_rating_digits(bin: &Path, num: &Gray) -> Option<u32> {
    if let Some(d) = debug_dir() {
        let _ = num.write_pgm(&d.join("menu-rating.pgm"));
    }
    let mut seen = Vec::new();
    let tmp = std::env::temp_dir().join(format!("bgt-mmr-{}", std::process::id()));
    std::fs::create_dir_all(&tmp).ok()?;
    let p = tmp.join("rating.pgm");
    for thr in [200u8, 170, 220] {
        num.binarize_bright(thr).upscale2().write_pgm(&p).ok()?;
        let out = tess_cmd(bin)
            .arg(&p)
            .arg("-")
            .args(["--psm", "7", "-l", "eng", "-c", "tessedit_char_whitelist=0123456789"])
            .output()
            .ok()?;
        let raw = String::from_utf8_lossy(&out.stdout).trim().to_string();
        seen.push(format!("{thr}:{raw:?}"));
        if let Ok(mut l) = LAST_RATING_OCR.lock() {
            *l = seen.join(" ");
        }
        let digits: String = raw.chars().filter(char::is_ascii_digit).collect();
        if (1..=5).contains(&digits.len())
            && let Ok(v) = digits.parse::<u32>()
            && v <= 30_000
        {
            return Some(v);
        }
    }
    None
}

/// Looks for the Battlegrounds menu; returns your rating if it's showing
/// and readable, `Ok(None)` if the menu is showing but unreadable, `Err`
/// if the menu isn't on screen.
fn read_menu_rating(conn: &impl Connection, xid: u32, g: &WindowGeometry) -> Result<Option<u32>, ()> {
    let lay = Layout::new(g);
    let x0 = lay.x(RATING_LABEL_X - RATING_SEARCH).max(0);
    let y0 = lay.y(RATING_LABEL_Y - RATING_SEARCH).max(0);
    let x1 = lay.x(RATING_LABEL_X + 115.0 + RATING_SEARCH).min(g.width as i32);
    let y1 = lay.y(RATING_LABEL_Y + 36.0 + RATING_SEARCH + RATING_NUM_DY + RATING_NUM_H).min(g.height as i32);
    if x1 <= x0 || y1 <= y0 {
        return Err(());
    }
    let area = capture(conn, xid, x0, y0, (x1 - x0) as u32, (y1 - y0) as u32).map_err(|_| ())?;
    rating_from_area(&area, &lay, g.height)
}

/// The rating-reading half of [`read_menu_rating`], on an already
/// captured search area (top-left at the search origin).
fn rating_from_area(area: &Gray, lay: &Layout, window_h: u32) -> Result<Option<u32>, ()> {
    let g_height = window_h;
    let label_area = area.crop(0, 0, area.w, ((lay.y(36.0 + 2.0 * RATING_SEARCH)) as usize).min(area.h));
    let (lx, ly, score) = find_rating_label(&label_area, g_height).ok_or(())?;
    debug!("MMR: rating label at ({lx},{ly}) score {score:.2}");
    if let Some(d) = debug_dir() {
        let _ = area.write_pgm(&d.join("menu-area.pgm"));
    }
    let nx = (lx as i32 + lay.y(RATING_NUM_DX)).max(0) as usize;
    let ny = (ly as i32 + lay.y(RATING_NUM_DY)).max(0) as usize;
    let num = area.crop(nx, ny, nx + lay.y(RATING_NUM_W) as usize, ny + lay.y(RATING_NUM_H) as usize);
    let Some(bin) = tesseract_bin() else { return Ok(None) };
    Ok(read_rating_digits(&bin, &num))
}

fn tesseract_bin() -> Option<PathBuf> {
    static BIN: OnceLock<Option<PathBuf>> = OnceLock::new();
    BIN.get_or_init(|| {
        if let Ok(p) = std::env::var("BGT_TESSERACT") {
            return Some(PathBuf::from(p));
        }
        let mut dirs: Vec<PathBuf> = std::env::var_os("PATH")
            .map(|p| std::env::split_paths(&p).collect())
            .unwrap_or_default();
        // AppImage-bundled copy, then Homebrew on Bazzite/Fedora Atomic.
        if let Some(appdir) = std::env::var_os("APPDIR") {
            dirs.insert(0, PathBuf::from(appdir).join("usr/bin"));
        }
        dirs.push(PathBuf::from("/home/linuxbrew/.linuxbrew/bin"));
        dirs.into_iter().map(|d| d.join("tesseract")).find(|p| p.is_file())
    })
    .clone()
}

/// Command for the chosen tesseract; points a bundled copy at its own
/// language data.
fn tess_cmd(bin: &Path) -> Command {
    let mut cmd = Command::new(bin);
    if let Some(appdir) = std::env::var_os("APPDIR") {
        let data = PathBuf::from(appdir).join("usr/share/tessdata");
        if bin.starts_with(PathBuf::from(std::env::var_os("APPDIR").unwrap_or_default())) && data.is_dir() {
            cmd.env("TESSDATA_PREFIX", data);
        }
    }
    cmd
}

fn tesseract_langs(bin: &Path) -> String {
    static LANGS: OnceLock<String> = OnceLock::new();
    LANGS
        .get_or_init(|| {
            let out = tess_cmd(bin).arg("--list-langs").output();
            let list = out
                .map(|o| String::from_utf8_lossy(&o.stdout).to_string() + &String::from_utf8_lossy(&o.stderr))
                .unwrap_or_default();
            let have: Vec<&str> = list.lines().map(str::trim).collect();
            let wanted = ["eng", "rus", "pol", "deu"];
            let langs: Vec<&str> = wanted.iter().copied().filter(|l| have.contains(l)).collect();
            let s = if langs.is_empty() { "eng".to_string() } else { langs.join("+") };
            info!("MMR: tesseract languages: {}", s);
            s
        })
        .clone()
}

/// Runs tesseract on a PGM and returns stdout.
fn ocr(bin: &Path, img: &Path, psm: &str, tsv: bool) -> anyhow::Result<String> {
    // Finding the tooltip ("Playing as...") only needs English and is the
    // big image; the name itself may be in any script.
    let langs = if tsv { "eng".to_string() } else { tesseract_langs(bin) };
    let mut cmd = tess_cmd(bin);
    cmd.arg(img).arg("-").arg("--psm").arg(psm).arg("-l").arg(langs);
    if tsv {
        // Direct setting rather than the "tsv" config file, which a
        // bundled tessdata may not include.
        cmd.arg("-c").arg("tessedit_create_tsv=1");
    }
    let out = cmd.output()?;
    if !out.status.success() {
        anyhow::bail!("tesseract failed: {}", String::from_utf8_lossy(&out.stderr));
    }
    Ok(String::from_utf8_lossy(&out.stdout).to_string())
}

/// Top/bottom y of the word "Playing" in a TSV OCR result.
fn find_playing(tsv: &str) -> Option<(i32, i32)> {
    tsv.lines().skip(1).find_map(|line| {
        let f: Vec<&str> = line.split('\t').collect();
        if f.len() < 12 {
            return None;
        }
        let word = f[11].trim().to_lowercase();
        if word.starts_with("playing") || word == "playing" {
            let top: i32 = f[7].parse().ok()?;
            let h: i32 = f[9].parse().ok()?;
            Some((top, top + h))
        } else {
            None
        }
    })
}

/// Picks the name-like word from an OCR line: the longest token with at
/// least two letters. Digits are kept (BattleTags can end in digits); the
/// lookup separately tries the name without trailing digits in case the
/// health number got glued on.
fn tidy_name(raw: &str) -> String {
    let mut best = String::new();
    for token in raw.split_whitespace() {
        let t: String = token.chars().filter(|c| c.is_alphanumeric()).collect();
        if t.chars().filter(|c| c.is_alphabetic()).count() >= 2 && t.chars().count() > best.chars().count() {
            best = t;
        }
    }
    best
}

/// Name with any trailing digits removed (health badge glued to the name).
fn strip_trailing_digits(name: &str) -> &str {
    name.trim_end_matches(|c: char| c.is_ascii_digit())
}

fn debug_dir() -> Option<PathBuf> {
    if std::env::var("BGT_MMR_DEBUG").map(|v| v == "0").unwrap_or(false) {
        return None;
    }
    let home = std::env::var_os("HOME")?;
    let dir = PathBuf::from(home).join("bglnx-tracker").join("mmr-debug");
    std::fs::create_dir_all(&dir).ok()?;
    Some(dir)
}

/// OCRs one line image in one language set; returns (token, confidence).
fn ocr_line(bin: &Path, img: &Path, langs: &str) -> anyhow::Result<Option<(String, f32)>> {
    let out = tess_cmd(bin)
        .arg(img)
        .arg("-")
        .args(["--psm", "7", "-l", langs, "-c", "tessedit_create_tsv=1"])
        .output()?;
    let tsv = String::from_utf8_lossy(&out.stdout);
    let mut words: Vec<(String, f32)> = Vec::new();
    for line in tsv.lines().skip(1) {
        let f: Vec<&str> = line.split('\t').collect();
        if f.len() >= 12 && !f[11].trim().is_empty() {
            words.push((f[11].trim().to_string(), f[10].parse().unwrap_or(0.0)));
        }
    }
    let joined = words.iter().map(|w| w.0.as_str()).collect::<Vec<_>>().join(" ");
    let name = tidy_name(&joined);
    if name.is_empty() {
        return Ok(None);
    }
    let conf = words
        .iter()
        .find(|(w, _)| w.chars().filter(|c| c.is_alphanumeric()).collect::<String>() == name)
        .map(|w| w.1)
        .unwrap_or(0.0);
    Ok(Some((name, conf)))
}

/// Finds and reads the player name in a captured tooltip strip.
/// Returns candidate names, best first.
fn read_name_from_strip(
    bin: &Path,
    strip: &Gray,
    lay: &Layout,
    dbg: Option<&Path>,
    seq: u64,
) -> anyhow::Result<Vec<String>> {
    let tmp = std::env::temp_dir().join(format!("bgt-mmr-{}", std::process::id()));
    std::fs::create_dir_all(&tmp)?;

    let ptop = match find_playing_tpl(strip, (lay.s * 1080.0).round() as u32) {
        Some((y, _)) => y,
        None => {
            // Fallback: OCR the strip for the word "Playing".
            let strip_path = tmp.join("strip.pgm");
            strip.write_pgm(&strip_path)?;
            let tsv = ocr(bin, &strip_path, "11", true)?;
            find_playing(&tsv).map(|p| p.0).ok_or_else(|| anyhow::anyhow!(TOOLTIP_NOT_FOUND))?
        }
    };

    // The name sits somewhere above "Playing as..." (how far depends on
    // the tooltip's frame); search a tall band for the brightest text row.
    let y0 = (ptop - lay.y(NAME_SEARCH_ABOVE)).max(0) as usize;
    let y1 = (ptop - lay.y(NAME_SEARCH_BELOW)).max(0) as usize;
    let x0 = lay.y(NAME_X_IN_STRIP0).max(0) as usize;
    let x1 = (lay.y(NAME_X_IN_STRIP1) as usize).min(strip.w);
    let band = strip.crop(x0, y0, x1, y1);
    let line_h = lay.y(NAME_LINE_H).max(8) as usize;
    let pad = lay.y(3.0).max(2) as usize;

    let mut candidates: Vec<(String, f32)> = Vec::new();
    for thr in [215u8, 190, 235] {
        let rows: Vec<usize> = (0..band.h)
            .map(|y| band.px[y * band.w..(y + 1) * band.w].iter().filter(|&&p| p > thr).count())
            .collect();
        if rows.len() <= line_h {
            continue;
        }
        let best_y = (0..rows.len() - line_h)
            .max_by_key(|&y| rows[y..y + line_h].iter().sum::<usize>())
            .unwrap_or(0);
        let line_full = band.crop(0, best_y.saturating_sub(pad), band.w, (best_y + line_h + pad).min(band.h));
        let cut = name_right_edge(&line_full, thr, lay);
        let line = line_full.crop(0, 0, cut, line_full.h).binarize_bright(thr).upscale2();
        let p = tmp.join("name.pgm");
        line.write_pgm(&p)?;
        if let Some(d) = dbg {
            let _ = line.write_pgm(&d.join(format!("{:03}-name-{}.pgm", seq % 1000, thr)));
        }
        for langs in name_lang_sets(bin) {
            if let Some((name, conf)) = ocr_line(bin, &p, &langs)? {
                debug!("MMR: OCR thr={} langs={} -> {:?} ({:.0})", thr, langs, name, conf);
                if name.chars().count() >= 3 {
                    candidates.push((name, conf));
                }
            }
        }
        if candidates.iter().any(|c| c.1 >= 80.0) {
            break;
        }
    }
    if candidates.is_empty() {
        anyhow::bail!("could not read a name");
    }
    candidates.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    let mut out: Vec<String> = Vec::new();
    for (n, _) in candidates {
        if !out.contains(&n) {
            out.push(n);
        }
    }
    Ok(out)
}

/// Right edge of the name: stop before the HP number. The number sits on
/// a red drop; from where the red starts, step left to the first column
/// without bright text (the gap between name and number).
fn name_right_edge(line: &Gray, thr: u8, lay: &Layout) -> usize {
    if line.red.is_empty() {
        return line.w;
    }
    let col_red = |x: usize| (0..line.h).filter(|&y| line.red[y * line.w + x]).count();
    let col_bright = |x: usize| (0..line.h).filter(|&y| line.px[y * line.w + x] > thr).count();
    let start = line.w * 3 / 10;
    let Some(red_x) = (start..line.w).find(|&x| col_red(x) * 8 > line.h) else {
        return line.w;
    };
    let max_back = lay.y(18.0).max(4) as usize;
    let mut x = red_x;
    while x > start && red_x - x < max_back {
        if col_bright(x) == 0 {
            return x;
        }
        x -= 1;
    }
    red_x.saturating_sub(lay.y(2.0).max(1) as usize)
}

/// Language sets to try for the name: Latin first, then Cyrillic.
fn name_lang_sets(bin: &Path) -> Vec<String> {
    let have = tesseract_langs(bin);
    let mut sets = vec!["eng".to_string()];
    if have.split('+').any(|l| l == "rus") {
        sets.push("rus".to_string());
    }
    sets
}

/// Reads the hovered player's name from the game window.
fn read_name(conn: &impl Connection, xid: u32, g: &WindowGeometry, seq: u64) -> anyhow::Result<Vec<String>> {
    let bin = tesseract_bin().ok_or_else(|| anyhow::anyhow!("tesseract not installed"))?;
    let lay = Layout::new(g);
    let x0 = lay.x(TOOLTIP_X0).max(0);
    let x1 = lay.x(TOOLTIP_X1).min(g.width as i32);
    let dbg = debug_dir();
    // The tooltip fades in; if it isn't readable yet, look again shortly.
    let mut last_err = anyhow::anyhow!(TOOLTIP_NOT_FOUND);
    for attempt in 0..3 {
        if attempt > 0 {
            std::thread::sleep(Duration::from_millis(250));
        }
        let strip = capture(conn, xid, x0, 0, (x1 - x0) as u32, g.height)?;
        if let Some(d) = &dbg {
            let _ = strip.write_pgm(&d.join(format!("{:03}-strip.pgm", seq % 1000)));
        }
        match read_name_from_strip(&bin, &strip, &lay, dbg.as_deref(), seq) {
            Ok(names) => return Ok(names),
            Err(e) => {
                debug!("MMR: attempt {} failed: {:#}", attempt + 1, e);
                last_err = e;
            }
        }
    }
    Err(last_err)
}

/// Looks up OCR candidates; the first one on the leaderboard wins, also
/// trying each without trailing digits.
fn lookup_candidates(lb: &Leaderboard, cands: &[String]) -> (String, Option<LookupResult>) {
    for c in cands {
        if let Some(hit) = lb.lookup(c) {
            return (c.clone(), Some(hit));
        }
        let stripped = strip_trailing_digits(c);
        if stripped.chars().count() >= 3 && stripped != c {
            if let Some(hit) = lb.lookup(stripped) {
                return (stripped.to_string(), Some(hit));
            }
        }
    }
    (cands.first().cloned().unwrap_or_default(), None)
}

pub fn format_rating(r: u32) -> String {
    let s = r.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

fn badge_for(name: &str, hit: Option<&LookupResult>, lb_loaded: bool) -> (String, BadgeKind) {
    match hit {
        Some(r) => (
            format!(
                "{}  {} MMR · {} #{}{}",
                r.entry.name,
                format_rating(r.entry.rating),
                r.entry.region,
                r.entry.rank,
                if r.fuzzy { " ~" } else { "" }
            ),
            BadgeKind::Rated,
        ),
        None if lb_loaded => (format!("{}  under 8,000", name), BadgeKind::Unrated),
        None => (format!("{}  (leaderboard not loaded)", name), BadgeKind::Info),
    }
}

fn regions_from_env() -> Vec<String> {
    match std::env::var("BGT_REGIONS") {
        Ok(v) if !v.trim().is_empty() => v.split(',').map(|s| s.trim().to_uppercase()).collect(),
        _ => ALL_REGIONS.iter().map(|s| s.to_string()).collect(),
    }
}

/// Puts your own leaderboard rating into the session stats.
fn record_own_rating(lb: &Leaderboard) {
    let Some(me) = crate::services::session::own_name() else { return };
    match lb.lookup(&me) {
        Some(hit) if !hit.fuzzy => {
            info!("MMR: own rating {} ({} #{})", hit.entry.rating, hit.entry.region, hit.entry.rank);
            crate::services::session::record_rating(hit.entry.rating, hit.entry.rank, &hit.entry.region);
        }
        _ => debug!("MMR: {} not on the 8000+ leaderboard", me),
    }
}

/// Starts the MMR service on its own thread. `hover_tx` gets the hovered
/// portrait slot (0-based, top to bottom) as soon as it changes, or `None`
/// when the cursor leaves the portraits.
/// A player's rating, for the numbers next to the portraits.
#[derive(Debug, Clone, PartialEq)]
pub struct PlayerRating {
    pub player_id: i32,
    pub name: String,
    pub rating: Option<u32>,
    pub rank: Option<u32>,
    pub region: Option<String>,
}

/// Ratings of everyone in the game, from the names in the game's memory.
pub static PLAYER_RATINGS: Mutex<Vec<PlayerRating>> = Mutex::new(Vec::new());
pub static PLAYER_RATINGS_REV: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Looks the game's players up on the leaderboard (exact names only:
/// these aren't OCR readings). Players on the leaderboard whose name
/// isn't known get an entry with an empty name.
fn rate_players(lb: &Leaderboard, names: &[(i32, String)], places: &[(i32, i32)]) -> Vec<PlayerRating> {
    let mut ids: Vec<i32> = names.iter().map(|(id, _)| *id).chain(places.iter().map(|(id, _)| *id)).collect();
    ids.sort();
    ids.dedup();
    ids.into_iter()
        .map(|id| {
            let raw = names.iter().find(|(i, _)| *i == id).map(|(_, n)| n.as_str()).unwrap_or("");
            let name = raw.split('#').next().unwrap_or(raw).trim().to_string();
            let hit = (!name.is_empty())
                .then(|| lb.lookup(&name))
                .flatten()
                .filter(|h| h.entry.name.to_lowercase() == name.to_lowercase());
            PlayerRating {
                player_id: id,
                name,
                rating: hit.as_ref().map(|h| h.entry.rating),
                rank: hit.as_ref().map(|h| h.entry.rank),
                region: hit.as_ref().map(|h| h.entry.region.clone()),
            }
        })
        .collect()
}

pub fn start(tx: async_channel::Sender<MmrEvent>, hover_tx: async_channel::Sender<Option<usize>>) {
    std::thread::Builder::new()
        .name("mmr".into())
        .spawn(move || {
            if let Err(e) = run(tx, hover_tx) {
                warn!("MMR service stopped: {:#}", e);
            }
        })
        .ok();
}

fn run(tx: async_channel::Sender<MmrEvent>, hover_tx: async_channel::Sender<Option<usize>>) -> anyhow::Result<()> {
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build()?;
    let http = reqwest::Client::builder().user_agent("bglnx-tracker-mmr").build()?;
    let regions = regions_from_env();
    let mut lb = Leaderboard::default();
    let mut last_fetch_try: Option<Instant> = None;

    info!("MMR: fork build v{}", env!("CARGO_PKG_VERSION"));
    match tesseract_bin() {
        Some(p) => info!("MMR: using tesseract at {}", p.display()),
        None => warn!("MMR: tesseract not found; install it (e.g. `brew install tesseract`) to read names"),
    }

    let (conn, screen) = x11rb::connect(None)?;
    let root = conn.setup().roots[screen].root;
    let detector = X11GeometryDetector::new().map_err(|e| anyhow::anyhow!("{e:?}"))?;

    let mut game: Option<(u32, WindowGeometry)> = None;
    let mut last_lookup = Instant::now() - Duration::from_secs(10);
    let mut hover: Option<(usize, Instant, bool)> = None; // slot, since, done
    let mut names: HashMap<String, (String, Option<LookupResult>)> = HashMap::new();
    let mut seq: u64 = 0;
    let mut last_own_name: Option<String> = None;
    let mut last_menu_check = Instant::now() - MENU_CHECK_EVERY;
    let mut menu_pending: Option<u32> = None;
    let mut menu_accepted: Option<u32> = None;

    let mut last_mem_key = (u64::MAX, usize::MAX);
    loop {
        // Refresh the leaderboard when stale (retry failures every 2 min).
        if lb.is_stale() && last_fetch_try.is_none_or(|t| t.elapsed() > Duration::from_secs(120)) {
            last_fetch_try = Some(Instant::now());
            match rt.block_on(Leaderboard::fetch(&http, &regions)) {
                Ok(new) => {
                    info!("MMR: leaderboard loaded, {} players at 8000+", new.len());
                    lb = new;
                    names.clear();
                    record_own_rating(&lb);
                }
                Err(e) => warn!("MMR: leaderboard download failed: {:#}", e),
            }
        }

        // Your name arrives from the log after the leaderboard may have
        // loaded; record your rating as soon as both are known.
        let me = crate::services::session::own_name();
        if me != last_own_name {
            last_own_name = me;
            if !lb.is_empty() {
                record_own_rating(&lb);
            }
        }

        // Names straight from the game's memory: rate everyone at once.
        let mem = crate::services::hs_memory::view();
        let mem_names = mem.ok && !mem.names.is_empty();
        let mem_key = (crate::services::hs_memory::VIEW_REV.load(std::sync::atomic::Ordering::Relaxed), lb.len());
        if mem_key != last_mem_key {
            last_mem_key = mem_key;
            let rated = if mem_names { rate_players(&lb, &mem.names, &mem.places) } else { Vec::new() };
            if let Ok(mut r) = PLAYER_RATINGS.lock() {
                if *r != rated {
                    if !rated.is_empty() {
                        info!(
                            "MMR: from memory: {}",
                            rated
                                .iter()
                                .map(|p| format!("{} {}={}", p.player_id, p.name, p.rating.map(|v| v.to_string()).unwrap_or("-".into())))
                                .collect::<Vec<_>>()
                                .join(", ")
                        );
                    }
                    *r = rated;
                    PLAYER_RATINGS_REV.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                }
            }
        }

        // Re-find the game window every 2 s.
        if last_lookup.elapsed() > Duration::from_secs(2) {
            last_lookup = Instant::now();
            game = detector
                .find_hearthstone_window()
                .ok()
                .flatten()
                .and_then(|w| detector.get_window_geometry(w).ok().map(|g| (w, g)));
            if let Ok(mut gg) = GAME_GEOMETRY.lock() {
                *gg = game.map(|(_, g)| g);
            }
        }

        let Some((xid, g)) = game else {
            if hover.take().is_some() {
                let _ = tx.send_blocking(MmrEvent::Hide);
                let _ = hover_tx.send_blocking(None);
            }
            std::thread::sleep(Duration::from_millis(500));
            continue;
        };

        // Battlegrounds menu: your exact rating, and proof no game is running.
        if hover.is_none() && last_menu_check.elapsed() >= MENU_CHECK_EVERY {
            last_menu_check = Instant::now();
            let reading = read_menu_rating(&conn, xid, &g);
            // The game's own idea of the screen wins when we can read it.
            let visible = match mem.scene.filter(|_| mem.ok) {
                Some(crate::services::hs_memory::SCENE_BATTLEGROUNDS_MENU) => true,
                Some(_) => false,
                None => reading.is_ok(),
            };
            let was = MENU_VISIBLE.swap(visible, std::sync::atomic::Ordering::Relaxed);
            if visible && !was {
                info!("MMR: Battlegrounds menu on screen");
                MENU_SEEN_GENERATION.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            }
            match reading {
                Ok(Some(v)) => {
                    if menu_pending != Some(v) {
                        info!("MMR: menu rating reads {}", v);
                    }
                    // The rating counts up after a game; take it once two
                    // readings 3 s apart agree.
                    if menu_pending == Some(v) && menu_accepted != Some(v) {
                        menu_accepted = Some(v);
                        crate::services::session::record_menu_rating(v);
                    }
                    menu_pending = Some(v);
                }
                Ok(None) => {
                    if menu_pending.is_some() || menu_accepted.is_none() {
                        info!(
                            "MMR: menu rating unreadable (OCR {})",
                            LAST_RATING_OCR.lock().map(|l| l.clone()).unwrap_or_default()
                        );
                    }
                    menu_pending = None;
                }
                Err(()) => {
                    menu_pending = None;
                    // Back in a game: the next menu visit may show a new rating.
                    menu_accepted = None;
                }
            }
        }

        let lay = Layout::new(&g);
        let slot = conn
            .query_pointer(root)
            .ok()
            .and_then(|c| c.reply().ok())
            .and_then(|p| lay.slot_at(p.root_x as i32 - g.x, p.root_y as i32 - g.y));

        // Portraits mean nothing on the menu or outside Battlegrounds. With the
        // game's memory readable, names and the hovered portrait come from there.
        let in_bg = crate::services::minion_pool::live().in_game
            && !crate::ui::constructed_overlay::is_constructed_active();
        let slot = slot
            .filter(|_| in_bg)
            .filter(|_| !MENU_VISIBLE.load(std::sync::atomic::Ordering::Relaxed))
            .filter(|_| !mem_names)
            .filter(|_| !crate::ui::user_layout::ratings_hidden());
        match (hover, slot) {
            (Some((k, _, _)), Some(s)) if k == s => {}
            (_, Some(s)) => {
                hover = Some((s, Instant::now(), false));
                let _ = hover_tx.send_blocking(Some(s));
            }
            (Some(_), None) => {
                hover = None;
                let _ = tx.send_blocking(MmrEvent::Hide);
                let _ = hover_tx.send_blocking(None);
            }
            (None, None) => {}
        }

        if let Some((k, since, false)) = hover
            && since.elapsed() >= DWELL
        {
            hover = Some((k, since, true));
            // Only attempt OCR fallback when tesseract is actually installed;
            // never flash a "tesseract not found" popup over the game.
            if tesseract_bin().is_some() {
                seq += 1;
                let anchor_x = g.x + lay.x(PORTRAIT_X);
                let anchor_y = g.y + lay.slot_center_y(k);
                let t0 = Instant::now();
                match read_name(&conn, xid, &g, seq) {
                    Ok(cands) => {
                        let key = cands.join("|");
                        let (name, hit) = names
                            .entry(key)
                            .or_insert_with(|| lookup_candidates(&lb, &cands))
                            .clone();
                        info!(
                            "MMR: slot {} read {:?} -> {:?} ({} ms)",
                            k + 1,
                            name,
                            hit.as_ref().map(|h| (&h.entry.name, h.entry.rating, h.fuzzy)),
                            t0.elapsed().as_millis()
                        );
                        let row = Some(LobbyRow {
                            name: hit
                                .as_ref()
                                .map(|h| h.entry.name.clone())
                                .unwrap_or_else(|| name.clone()),
                            rating: hit.as_ref().map(|h| h.entry.rating),
                            region: hit.as_ref().map(|h| h.entry.region.clone()),
                            rank: hit.as_ref().map(|h| h.entry.rank),
                        });
                        let (text, kind) = badge_for(&name, hit.as_ref(), !lb.is_empty());
                        if matches!(hover, Some((s, _, _)) if s == k) {
                            let _ = tx.send_blocking(MmrEvent::Show {
                                anchor_x,
                                anchor_y,
                                text,
                                kind,
                                row,
                                game: g,
                            });
                        }
                    }
                    Err(e) => {
                        debug!("MMR: slot {} OCR skipped/failed: {:#}", k + 1, e);
                    }
                }
            }
        }

        std::thread::sleep(POLL);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn geo(w: u32, h: u32) -> WindowGeometry {
        WindowGeometry { x: 1080, y: 0, width: w, height: h }
    }

    #[test]
    fn slots_at_4k() {
        let lay = Layout::new(&geo(3840, 2160));
        // Centers of portraits measured on Roman's 4K screenshot.
        assert_eq!(lay.slot_at(600, 425), Some(0));
        assert_eq!(lay.slot_at(600, 610), Some(1));
        assert_eq!(lay.slot_at(640, 1340), Some(5)); // shifted "next opponent"
        assert_eq!(lay.slot_at(600, 1720), Some(7));
        assert_eq!(lay.slot_at(300, 425), None);
        assert_eq!(lay.slot_at(1200, 425), None);
    }

    #[test]
    fn ultrawide_board_centered() {
        let lay = Layout::new(&geo(2560 * 2, 1080 * 2 / 2 * 2));
        assert!(lay.ox > 0.0);
    }

    #[test]
    fn tidy_drops_badges() {
        assert_eq!(tidy_name("HellKaiser 30"), "HellKaiser");
        assert_eq!(tidy_name("‘HellKaiser"), "HellKaiser");
        assert_eq!(tidy_name("12 Леший 30"), "Леший");
    }

    #[test]
    fn thousands() {
        assert_eq!(format_rating(17526), "17,526");
        assert_eq!(format_rating(8001), "8,001");
        assert_eq!(format_rating(950), "950");
    }

    /// Reads a PGM (gray) or PPM (color, gives the red mask) strip.
    fn read_strip(path: &str) -> Gray {
        let d = std::fs::read(path).unwrap();
        if d.starts_with(b"P5") {
            return parse_pgm(&d).unwrap();
        }
        let mut fields = Vec::new();
        let mut i = 0;
        while fields.len() < 4 {
            while d[i].is_ascii_whitespace() { i += 1; }
            let st = i;
            while !d[i].is_ascii_whitespace() { i += 1; }
            fields.push(String::from_utf8_lossy(&d[st..i]).to_string());
        }
        i += 1;
        let w: usize = fields[1].parse().unwrap();
        let h: usize = fields[2].parse().unwrap();
        let mut px = Vec::with_capacity(w * h);
        let mut red = Vec::with_capacity(w * h);
        for k in 0..w * h {
            let (r, g, b) = (d[i + 3 * k] as u32, d[i + 3 * k + 1] as u32, d[i + 3 * k + 2] as u32);
            px.push(((r * 299 + g * 587 + b * 114) / 1000) as u8);
            red.push(is_drop_red(r, g, b));
        }
        Gray { w, h, px, red }
    }

    /// Menu rating on full 4K screenshots: BGT_TEST_MENU="path:8961,path:none"
    #[test]
    #[ignore]
    fn menu_rating_from_screenshots() {
        let spec = std::env::var("BGT_TEST_MENU").unwrap();
        let g = WindowGeometry { x: 0, y: 0, width: 3840, height: 2160 };
        let lay = Layout::new(&g);
        for item in spec.split(',') {
            let (path, expect) = item.rsplit_once(':').unwrap();
            let full = read_strip(path);
            let x0 = lay.x(RATING_LABEL_X - RATING_SEARCH) as usize;
            let y0 = lay.y(RATING_LABEL_Y - RATING_SEARCH) as usize;
            let x1 = lay.x(RATING_LABEL_X + 115.0 + RATING_SEARCH) as usize;
            let y1 = lay.y(RATING_LABEL_Y + 36.0 + RATING_SEARCH + RATING_NUM_DY + RATING_NUM_H) as usize;
            let area = full.crop(x0, y0, x1, y1);
            let got = rating_from_area(&area, &lay, 2160);
            match expect {
                "none" => assert!(got.is_err(), "{path}: expected no menu, got {got:?}"),
                v => assert_eq!(got, Ok(Some(v.parse().unwrap())), "{path}"),
            }
        }
    }

    /// Name reading on strips captured on Roman's machine (4K client).
    /// BGT_TEST_STRIPS="path:Expected,path:Expected"
    #[test]
    #[ignore]
    fn names_from_captured_strips() {
        let spec = std::env::var("BGT_TEST_STRIPS").unwrap();
        let g = WindowGeometry { x: 0, y: 0, width: 3840, height: 2160 };
        let lay = Layout::new(&g);
        let bin = tesseract_bin().unwrap();
        for item in spec.split(',') {
            let (path, expected) = item.split_once(':').unwrap();
            let strip = read_strip(path);
            let cands = read_name_from_strip(&bin, &strip, &lay, None, 0).unwrap();
            assert!(
                cands.iter().any(|c| c.eq_ignore_ascii_case(expected)),
                "{path}: expected {expected}, got {cands:?}"
            );
            assert!(cands[0].eq_ignore_ascii_case(expected), "{path}: best was {:?}", cands);
        }
    }

    #[test]
    fn lookup_strips_glued_health() {
        let lb = Leaderboard::from_entries(
            &["EU".to_string()],
            vec![crate::services::leaderboard::LeaderboardEntry { name: "Appleseye".into(), rating: 9100, rank: 50, region: "EU".into() }],
        );
        let (name, hit) = lookup_candidates(&lb, &["Appleseye23".to_string()]);
        assert_eq!(name, "Appleseye");
        assert_eq!(hit.unwrap().entry.rating, 9100);
        let (name, hit) = lookup_candidates(&lb, &["haoran9797".to_string()]);
        assert_eq!(name, "haoran9797");
        assert!(hit.is_none());
    }
}
