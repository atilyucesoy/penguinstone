//! Hearthstone Wine/Proton prefix discovery, `log.config` + `client.config` setup,
//! and `--doctor` diagnostics.
//!
//! Incorporates Cairn's Linux Wine fixes (MIT):
//! 1. Multi-launcher prefix discovery (Lutris, Steam/Proton + `libraryfolders.vdf`,
//!    Heroic, Bottles Flatpak & native, PlayOnLinux, plain Wine).
//! 2. Idempotent `log.config` patching enabling both `[Power]` and `[Decks]`
//!    without clobbering sections written by other trackers (e.g. Firestone).
//! 3. `client.config` `FileSizeLimit.Int=-1` patch to fix the Wine 10 MB log
//!    truncation bug where Hearthstone closes the log descriptor mid-session.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use lazy_static::lazy_static;
use regex::Regex;
use tracing::{info, warn};

/// Set to `true` when PenguinStone newly creates or patches `log.config` or
/// `client.config` during this run. Hearthstone only reads those files on
/// startup, so the Hub uses this to show a gentle restart notice when the game
/// was already open.
static CONFIG_PATCHED_THIS_RUN: AtomicBool = AtomicBool::new(false);

/// Returns `true` if `log.config` or `client.config` was written during this run.
#[must_use]
pub fn config_patched_this_run() -> bool {
    CONFIG_PATCHED_THIS_RUN.load(Ordering::Relaxed)
}

/// Clear the "config patched this run" flag (e.g. once Hearthstone restarts).
pub fn clear_config_patched_flag() {
    CONFIG_PATCHED_THIS_RUN.store(false, Ordering::Relaxed);
}

const HS_INSTALL_SUBPATH: &str = "drive_c/Program Files (x86)/Hearthstone";
const CLIENT_CONFIG_KEY: &str = "FileSizeLimit.Int";

const REQUIRED_LOG_SECTIONS: [(&str, &str); 2] = [
    (
        "[Power]",
        "[Power]\nLogLevel=1\nFilePrinting=True\nConsolePrinting=False\nScreenPrinting=False\nVerbose=True\n",
    ),
    (
        "[Decks]",
        "[Decks]\nLogLevel=1\nFilePrinting=True\nConsolePrinting=False\nScreenPrinting=False\nVerbose=True\n",
    ),
];

lazy_static! {
    static ref FILE_SIZE_LIMIT_RE: Regex =
        Regex::new(r"FileSizeLimit\.Int\s*=\s*(-?\d+)").expect("valid FileSizeLimit regex");
    static ref STEAM_LIB_PATH_RE: Regex =
        Regex::new(r#""path"\s+"([^"]+)""#).expect("valid libraryfolders.vdf regex");
}

/// Diagnostic summary returned by [`run_doctor`].
#[derive(Debug, Clone)]
pub struct DoctorReport {
    pub prefix: Option<PathBuf>,
    pub hs_install_dir: Option<PathBuf>,
    pub logs_dir: Option<PathBuf>,
    pub latest_session: Option<PathBuf>,
    pub log_config_paths: Vec<(PathBuf, bool)>,
    pub client_config_path: Option<PathBuf>,
    pub client_config_ok: bool,
    pub ptrace_scope: Option<String>,
    pub desktop_env: String,
    pub session_type: String,
}

impl DoctorReport {
    /// Format a human-readable diagnostic report for `--doctor`.
    #[must_use]
    pub fn format_pretty(&self) -> String {
        let mut out = String::new();
        out.push_str("PenguinStone — System & Hearthstone Diagnostics\n");
        out.push_str("===============================================\n");
        out.push_str(&format!(
            "Desktop / Session : {} ({})\n",
            self.desktop_env, self.session_type
        ));
        out.push_str(&format!(
            "Wine Prefix       : {}\n",
            self.prefix
                .as_ref()
                .map(|p| p.display().to_string())
                .unwrap_or_else(|| "NOT FOUND".into())
        ));
        out.push_str(&format!(
            "Hearthstone Dir   : {}\n",
            self.hs_install_dir
                .as_ref()
                .map(|p| p.display().to_string())
                .unwrap_or_else(|| "NOT FOUND".into())
        ));
        out.push_str(&format!(
            "Logs Dir          : {}\n",
            self.logs_dir
                .as_ref()
                .map(|p| p.display().to_string())
                .unwrap_or_else(|| "NOT FOUND".into())
        ));
        out.push_str(&format!(
            "Latest Session    : {}\n",
            self.latest_session
                .as_ref()
                .map(|p| p.display().to_string())
                .unwrap_or_else(|| "NONE".into())
        ));
        if self.log_config_paths.is_empty() {
            out.push_str("log.config        : NOT FOUND\n");
        } else {
            for (p, ok) in &self.log_config_paths {
                out.push_str(&format!(
                    "log.config        : {} [{}]\n",
                    p.display(),
                    if *ok { "OK: Power + Decks" } else { "INCOMPLETE" }
                ));
            }
        }
        out.push_str(&format!(
            "client.config     : {} [{}]\n",
            self.client_config_path
                .as_ref()
                .map(|p| p.display().to_string())
                .unwrap_or_else(|| "NOT FOUND".into()),
            if self.client_config_ok {
                "OK: FileSizeLimit.Int=-1"
            } else {
                "MISSING 10MB CAP FIX (run with --doctor --fix)"
            }
        ));
        let ptrace_desc = match self.ptrace_scope.as_deref() {
            Some("0") => "0 (OK: BG memory reading enabled)".to_string(),
            Some(v) => format!(
                "{v} (BG memory reading needs: penguinstone --launch <command>)"
            ),
            None => "unknown".to_string(),
        };
        out.push_str(&format!("ptrace_scope      : {ptrace_desc}\n"));
        out
    }
}

/// Check if `client.config` lifts the 10 MB Wine log size cap (`FileSizeLimit.Int < 0`).
#[must_use]
pub fn client_config_ok(hs_install_dir: &Path) -> bool {
    let path = hs_install_dir.join("client.config");
    let Ok(text) = fs::read_to_string(path) else {
        return false;
    };
    FILE_SIZE_LIMIT_RE
        .captures(&text)
        .and_then(|c| c[1].parse::<i32>().ok())
        .is_some_and(|v| v < 0)
}

/// Ensure `<hs_install_dir>/client.config` sets `FileSizeLimit.Int=-1`.
/// Preserves existing settings and creates a `.config.bak` backup before first modification.
pub fn ensure_client_config(hs_install_dir: &Path) -> bool {
    if !hs_install_dir.is_dir() {
        return false;
    }
    if client_config_ok(hs_install_dir) {
        return true;
    }
    let path = hs_install_dir.join("client.config");
    let existing = fs::read_to_string(&path).unwrap_or_default();
    let updated = if FILE_SIZE_LIMIT_RE.is_match(&existing) {
        FILE_SIZE_LIMIT_RE
            .replace_all(&existing, format!("{CLIENT_CONFIG_KEY}=-1"))
            .into_owned()
    } else {
        if !existing.is_empty() {
            let _ = fs::write(hs_install_dir.join("client.config.bak"), &existing);
        }
        let mut s = existing;
        if !s.is_empty() && !s.ends_with('\n') {
            s.push('\n');
        }
        s.push_str("[Log]\nFileSizeLimit.Int=-1\n");
        s
    };

    match fs::write(&path, updated) {
        Ok(()) => {
            CONFIG_PATCHED_THIS_RUN.store(true, Ordering::Relaxed);
            info!(
                "Patched {} with FileSizeLimit.Int=-1 (lifts Wine 10MB log cap)",
                path.display()
            );
            true
        }
        Err(e) => {
            warn!("Failed to write {}: {}", path.display(), e);
            false
        }
    }
}

/// Is `dir` the game folder of a native Linux install (hearthstone-linux-gui)?
#[must_use]
pub fn is_native_game_dir(dir: &Path) -> bool {
    dir.join("Bin/Hearthstone.x86_64").is_file()
}

fn home_dir() -> PathBuf {
    PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| "/home".into()))
}

/// Settings folder of the hearthstone-linux-gui launcher.
fn native_launcher_config_dir(home: &Path) -> PathBuf {
    std::env::var_os("XDG_CONFIG_HOME")
        .filter(|v| !v.is_empty())
        .map_or_else(|| home.join(".config"), PathBuf::from)
        .join("hearthstone-linux-gui")
}

/// The native client keeps the macOS layout for its per-user files.
fn native_log_config_path(home: &Path) -> PathBuf {
    home.join("Library/Preferences/Blizzard/Hearthstone/log.config")
}

/// `game_dir = "..."` from the launcher's `config.toml`.
fn parse_native_game_dir(toml: &str) -> Option<PathBuf> {
    toml.lines().find_map(|line| {
        let (key, value) = line.split_once('=')?;
        if key.trim() != "game_dir" {
            return None;
        }
        let value = value.trim().trim_matches('"');
        (!value.is_empty()).then(|| PathBuf::from(value))
    })
}

/// Game folders of native installs: the launcher's setting, then its default.
#[must_use]
pub fn discover_native_game_dirs(home: &Path) -> Vec<PathBuf> {
    let configured = fs::read_to_string(native_launcher_config_dir(home).join("config.toml"))
        .ok()
        .and_then(|t| parse_native_game_dir(&t));
    let default = home.join(".local/share/hearthstone-linux-gui/game");
    let mut out: Vec<PathBuf> = Vec::new();
    for dir in configured.into_iter().chain([default]) {
        if is_native_game_dir(&dir) && !out.contains(&dir) {
            out.push(dir);
        }
    }
    out
}

/// Lift the log cap in a flat `Key=value` file as used by the native launcher.
/// The line goes before any `[Section]`, where it would change meaning.
fn ensure_flat_log_cap(path: &Path) -> bool {
    let existing = match fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => {
            warn!("Failed to read {}: {}", path.display(), e);
            return false;
        }
    };
    let updated = if let Some(c) = FILE_SIZE_LIMIT_RE.captures(&existing) {
        if c[1].parse::<i32>().is_ok_and(|v| v < 0) {
            return true;
        }
        FILE_SIZE_LIMIT_RE
            .replace_all(&existing, format!("{CLIENT_CONFIG_KEY}=-1"))
            .into_owned()
    } else {
        format!("Log.{CLIENT_CONFIG_KEY}=-1\n{existing}")
    };
    let backup = path.with_file_name(format!(
        "{}.bak",
        path.file_name().and_then(|n| n.to_str()).unwrap_or("client.config")
    ));
    if !existing.is_empty() && !backup.exists() {
        if let Err(e) = fs::write(&backup, &existing) {
            warn!("No backup of {}, leaving it alone: {}", path.display(), e);
            return false;
        }
    }
    match fs::write(path, updated) {
        Ok(()) => {
            CONFIG_PATCHED_THIS_RUN.store(true, Ordering::Relaxed);
            info!("Lifted the log size cap in {}", path.display());
            true
        }
        Err(e) => {
            warn!("Failed to write {}: {}", path.display(), e);
            false
        }
    }
}

/// Logging setup for a native install. The launcher re-creates `client.config`
/// on updates and re-applies `client.config.overrides`, so both get the line.
fn ensure_native_logging(game_dir: &Path, home: &Path, launcher_config: &Path) {
    ensure_merged_log_config(&native_log_config_path(home));
    if game_dir.join("client.config").is_file() {
        ensure_flat_log_cap(&game_dir.join("client.config"));
    }
    if launcher_config.is_dir() {
        ensure_flat_log_cap(&launcher_config.join("client.config.overrides"));
    }
}

/// Check whether a `log.config` file enables both `[Power]` and `[Decks]`.
#[must_use]
pub fn log_config_has_power_and_decks(path: &Path) -> bool {
    let Ok(text) = fs::read_to_string(path) else {
        return false;
    };
    let lower = text.to_lowercase();
    lower.contains("[power]") && lower.contains("[decks]")
}

/// Merge `[Power]` and `[Decks]` into `log.config` without deleting other sections.
pub fn ensure_merged_log_config(path: &Path) -> bool {
    let existing = fs::read_to_string(path).unwrap_or_default();
    let lower = existing.to_lowercase();

    let mut additions = String::new();
    for (header, block) in REQUIRED_LOG_SECTIONS {
        if !lower.contains(&header.to_lowercase()) {
            additions.push_str(block);
            additions.push('\n');
        }
    }

    if additions.is_empty() {
        return true;
    }

    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if !existing.is_empty() {
        let _ = fs::write(path.with_extension("config.bak"), &existing);
    }

    let mut merged = existing;
    if !merged.is_empty() && !merged.ends_with('\n') {
        merged.push('\n');
    }
    if !merged.is_empty() && !merged.ends_with("\n\n") {
        merged.push('\n');
    }
    merged.push_str(&additions);

    match fs::write(path, merged) {
        Ok(()) => {
            CONFIG_PATCHED_THIS_RUN.store(true, Ordering::Relaxed);
            info!("Updated {} with [Power] and [Decks] sections", path.display());
            true
        }
        Err(e) => {
            warn!("Failed to update {}: {}", path.display(), e);
            false
        }
    }
}

/// Ensure all relevant `log.config` locations and `client.config` for a discovered `Logs` directory.
pub fn ensure_hearthstone_logging_for_logs_dir(logs_dir: &Path) {
    // 0. Native Linux install: its config files live elsewhere.
    if let Some(game_dir) = logs_dir.parent().filter(|p| is_native_game_dir(p)) {
        let home = home_dir();
        ensure_native_logging(game_dir, &home, &native_launcher_config_dir(&home));
        return;
    }

    // 1. log.config right next to Logs/ (AppData or Program Files install dir)
    if let Some(parent) = logs_dir.parent() {
        ensure_merged_log_config(&parent.join("log.config"));
        // If parent looks like the Hearthstone install dir, patch client.config there too
        if parent.join("Hearthstone.exe").exists()
            || parent
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.eq_ignore_ascii_case("Hearthstone"))
        {
            ensure_client_config(parent);
        }
    }

    // 2. If inside a Wine prefix (`.../drive_c/...`), also patch both AppData log.config
    //    and Program Files (x86)/Hearthstone/client.config.
    if let Some(prefix) = find_prefix_ancestor(logs_dir) {
        let hs_dir = prefix.join(HS_INSTALL_SUBPATH);
        if hs_dir.is_dir() {
            ensure_client_config(&hs_dir);
            ensure_merged_log_config(&hs_dir.join("log.config"));
        }
        for appdata_cfg in find_prefix_appdata_log_configs(&prefix) {
            ensure_merged_log_config(&appdata_cfg);
        }
    }
}

/// Walk up from `path` to find the Wine prefix root (the directory containing `drive_c`).
#[must_use]
pub fn find_prefix_ancestor(path: &Path) -> Option<PathBuf> {
    let mut cur = Some(path);
    while let Some(p) = cur {
        if p.join("drive_c").is_dir() {
            return Some(p.to_path_buf());
        }
        cur = p.parent();
    }
    None
}

/// Find all `drive_c/users/*/AppData/Local/Blizzard/Hearthstone/log.config` candidate paths
/// inside a Wine prefix.
#[must_use]
pub fn find_prefix_appdata_log_configs(prefix: &Path) -> Vec<PathBuf> {
    let users_dir = prefix.join("drive_c/users");
    let Ok(entries) = fs::read_dir(users_dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let user_path = entry.path();
        if !user_path.is_dir() {
            continue;
        }
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        if name_str.eq_ignore_ascii_case("Public") {
            continue;
        }
        let blizz_hs = user_path.join("AppData/Local/Blizzard/Hearthstone");
        if blizz_hs.is_dir() {
            out.push(blizz_hs.join("log.config"));
        }
    }
    out
}

/// Discover extra Steam library compatdata directories from `libraryfolders.vdf`.
#[must_use]
pub fn extra_steam_compatdata_dirs(home: &Path) -> Vec<PathBuf> {
    let vdf_paths = [
        home.join(".steam/steam/steamapps/libraryfolders.vdf"),
        home.join(".local/share/Steam/steamapps/libraryfolders.vdf"),
    ];
    let mut out = Vec::new();
    for vdf in &vdf_paths {
        let Ok(text) = fs::read_to_string(vdf) else {
            continue;
        };
        for caps in STEAM_LIB_PATH_RE.captures_iter(&text) {
            let compat = PathBuf::from(&caps[1]).join("steamapps/compatdata");
            if compat.is_dir() && !out.contains(&compat) {
                out.push(compat);
            }
        }
    }
    out
}

/// Collect candidate Wine/Proton prefix roots across all major Linux launchers.
#[must_use]
pub fn discover_candidate_prefixes(home: &Path) -> Vec<PathBuf> {
    let mut prefixes = Vec::new();

    if let Ok(env_prefix) = std::env::var("HEARTHSTONE_PREFIX") {
        let p = PathBuf::from(env_prefix);
        if p.join("drive_c").is_dir() {
            prefixes.push(p);
        }
    }

    // 1. Lutris (~/Games/*, ~/Games/*/*, ~/Jeux/*)
    for base in [home.join("Games"), home.join("Jeux")] {
        if let Ok(entries) = fs::read_dir(&base) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.join("drive_c").is_dir() {
                    prefixes.push(p);
                } else if p.is_dir() {
                    if let Ok(sub) = fs::read_dir(&p) {
                        for s in sub.flatten() {
                            let sp = s.path();
                            if sp.join("drive_c").is_dir() {
                                prefixes.push(sp);
                            }
                        }
                    }
                }
            }
        }
    }

    // 2. Heroic (~/Games/Heroic/Prefixes/default/*/pfx)
    let heroic = home.join("Games/Heroic/Prefixes/default");
    if let Ok(entries) = fs::read_dir(&heroic) {
        for entry in entries.flatten() {
            let pfx = entry.path().join("pfx");
            if pfx.join("drive_c").is_dir() {
                prefixes.push(pfx);
            }
        }
    }

    // 3. Bottles (Flatpak + native)
    for bottles in [
        home.join(".var/app/com.usebottles.bottles/data/bottles/bottles"),
        home.join(".local/share/bottles/bottles"),
    ] {
        if let Ok(entries) = fs::read_dir(&bottles) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.join("drive_c").is_dir() {
                    prefixes.push(p);
                }
            }
        }
    }

    // 4. Steam / Proton (default + libraryfolders.vdf)
    let mut compat_dirs = vec![
        home.join(".local/share/Steam/steamapps/compatdata"),
        home.join(".steam/steam/steamapps/compatdata"),
        home.join(".steam/root/steamapps/compatdata"),
    ];
    for extra in extra_steam_compatdata_dirs(home) {
        if !compat_dirs.contains(&extra) {
            compat_dirs.push(extra);
        }
    }
    for compat in compat_dirs {
        if let Ok(entries) = fs::read_dir(&compat) {
            for entry in entries.flatten() {
                let pfx = entry.path().join("pfx");
                if pfx.join("drive_c").is_dir() {
                    prefixes.push(pfx);
                }
            }
        }
    }

    // 5. PlayOnLinux & plain Wine
    let pol = home.join(".PlayOnLinux/wineprefix");
    if let Ok(entries) = fs::read_dir(&pol) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.join("drive_c").is_dir() {
                prefixes.push(p);
            }
        }
    }
    let wine = home.join(".wine");
    if wine.join("drive_c").is_dir() {
        prefixes.push(wine);
    }

    // Deduplicate preserving priority order
    let mut deduped = Vec::new();
    for p in prefixes {
        if !deduped.contains(&p) {
            deduped.push(p);
        }
    }
    deduped
}

/// Run full system & Hearthstone configuration diagnostics; optionally auto-fix logging/cap.
#[must_use]
pub fn run_doctor(logs_dir: Option<&Path>, apply_fix: bool) -> DoctorReport {
    if apply_fix {
        if let Some(dir) = logs_dir {
            ensure_hearthstone_logging_for_logs_dir(dir);
        }
    }

    let prefix = logs_dir.and_then(find_prefix_ancestor);
    let hs_install_dir = prefix
        .as_ref()
        .map(|p| p.join(HS_INSTALL_SUBPATH))
        .filter(|p| p.is_dir())
        .or_else(|| {
            logs_dir
                .and_then(|d| d.parent())
                .map(|p| p.to_path_buf())
                .filter(|p| p.is_dir())
        });

    let latest_session = logs_dir.and_then(|dir| {
        fs::read_dir(dir)
            .ok()?
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                p.is_dir()
                    && p.file_name()
                        .and_then(|n| n.to_str())
                        .is_some_and(|n| n.starts_with("Hearthstone_"))
            })
            .max()
    });

    let mut log_config_paths = Vec::new();
    if hs_install_dir.as_deref().is_some_and(is_native_game_dir) {
        let cfg = native_log_config_path(&home_dir());
        if cfg.exists() {
            let ok = log_config_has_power_and_decks(&cfg);
            log_config_paths.push((cfg, ok));
        }
    }
    if let Some(ref hs) = hs_install_dir {
        let cfg = hs.join("log.config");
        if cfg.exists() {
            let ok = log_config_has_power_and_decks(&cfg);
            log_config_paths.push((cfg, ok));
        }
    }
    if let Some(ref pfx) = prefix {
        for cfg in find_prefix_appdata_log_configs(pfx) {
            if !log_config_paths.iter().any(|(p, _)| p == &cfg) {
                let ok = log_config_has_power_and_decks(&cfg);
                log_config_paths.push((cfg, ok));
            }
        }
    }

    let client_cfg = hs_install_dir.as_ref().map(|d| d.join("client.config"));
    let client_ok = hs_install_dir
        .as_ref()
        .is_some_and(|d| client_config_ok(d));

    let ptrace_scope = fs::read_to_string("/proc/sys/kernel/yama/ptrace_scope")
        .ok()
        .map(|s| s.trim().to_string());

    let desktop_env =
        std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_else(|_| "unknown".to_string());
    let session_type = std::env::var("XDG_SESSION_TYPE").unwrap_or_else(|_| "unknown".to_string());

    DoctorReport {
        prefix,
        hs_install_dir,
        logs_dir: logs_dir.map(Path::to_path_buf),
        latest_session,
        log_config_paths,
        client_config_path: client_cfg,
        client_config_ok: client_ok,
        ptrace_scope,
        desktop_env,
        session_type,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn merges_log_config_without_clobbering_existing_sections() {
        let dir = TempDir::new().unwrap();
        let cfg = dir.path().join("log.config");
        fs::write(&cfg, "[LoadingScreen]\nLogLevel=1\nFilePrinting=True\n").unwrap();

        assert!(!log_config_has_power_and_decks(&cfg));
        assert!(ensure_merged_log_config(&cfg));
        assert!(log_config_has_power_and_decks(&cfg));

        let content = fs::read_to_string(&cfg).unwrap();
        assert!(content.contains("[LoadingScreen]"));
        assert!(content.contains("[Power]"));
        assert!(content.contains("[Decks]"));
        assert!(dir.path().join("log.config.bak").exists());

        // Idempotent second call
        let before = content.clone();
        assert!(ensure_merged_log_config(&cfg));
        assert_eq!(fs::read_to_string(&cfg).unwrap(), before);
    }

    #[test]
    fn sets_up_native_install_outside_the_game_folder() {
        let dir = TempDir::new().unwrap();
        let home = dir.path().join("home");
        let game = dir.path().join("game");
        let launcher = dir.path().join("launcher");
        fs::create_dir_all(game.join("Bin")).unwrap();
        fs::create_dir_all(&launcher).unwrap();
        fs::write(game.join("Bin/Hearthstone.x86_64"), "").unwrap();
        let original = "Aurora.Env.Override=1\nLocalization.Locale=frFR\n";
        fs::write(game.join("client.config"), original).unwrap();

        assert!(is_native_game_dir(&game));
        ensure_native_logging(&game, &home, &launcher);

        assert!(log_config_has_power_and_decks(&native_log_config_path(&home)));
        assert!(!game.join("log.config").exists());
        let text = fs::read_to_string(game.join("client.config")).unwrap();
        assert_eq!(text, format!("Log.FileSizeLimit.Int=-1\n{original}"));
        assert!(client_config_ok(&game));
        assert_eq!(fs::read_to_string(game.join("client.config.bak")).unwrap(), original);
        assert_eq!(
            fs::read_to_string(launcher.join("client.config.overrides")).unwrap(),
            "Log.FileSizeLimit.Int=-1\n"
        );

        // A second run changes nothing.
        ensure_native_logging(&game, &home, &launcher);
        assert_eq!(fs::read_to_string(game.join("client.config")).unwrap(), text);
    }

    #[test]
    fn reads_game_dir_from_launcher_config() {
        let toml = "region = \"eu\"\ngame_dir = \"/data/hs game\"\nuse_mangohud = false\n";
        assert_eq!(parse_native_game_dir(toml), Some(PathBuf::from("/data/hs game")));
        assert_eq!(parse_native_game_dir("region = \"eu\"\n"), None);
    }

    #[test]
    fn patches_client_config_file_size_limit() {
        let dir = TempDir::new().unwrap();
        assert!(!client_config_ok(dir.path()));
        assert!(ensure_client_config(dir.path()));
        assert!(client_config_ok(dir.path()));

        // Existing positive cap gets updated in place
        let dir2 = TempDir::new().unwrap();
        let cfg2 = dir2.path().join("client.config");
        fs::write(&cfg2, "[Log]\nFileSizeLimit.Int=10000\nOtherKey=1\n").unwrap();
        assert!(!client_config_ok(dir2.path()));
        assert!(ensure_client_config(dir2.path()));
        assert!(client_config_ok(dir2.path()));
        let text = fs::read_to_string(&cfg2).unwrap();
        assert!(text.contains("FileSizeLimit.Int=-1"));
        assert!(text.contains("OtherKey=1"));
    }
}
