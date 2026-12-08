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

use lazy_static::lazy_static;
use regex::Regex;
use tracing::{info, warn};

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
                "{v} (BG memory reading restricted; optional: sudo sysctl kernel.yama.ptrace_scope=0)"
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
