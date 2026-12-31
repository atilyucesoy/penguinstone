//! Log file watcher service.
//!
//! Watches the Hearthstone Power.log file for changes and
//! emits new lines as they are written. Automatically detects
//! when Hearthstone creates a new session folder and switches
//! to watching the new log file.

use std::collections::HashSet;
use std::fs;
use std::io::{Read, Seek};
use std::path::{Path, PathBuf};
use std::time::Duration;

use notify::{Config, Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use thiserror::Error;
use tokio::fs::File;
use tokio::io::{AsyncBufReadExt, AsyncSeekExt, BufReader, SeekFrom};
use tokio::sync::mpsc;
use tracing::{debug, error, info, warn};

/// Size of chunks for backward file scanning (64KB).
const BACKWARD_SCAN_CHUNK_SIZE: usize = 64 * 1024;

/// How often to check for new session folders (in seconds).
const SESSION_ROTATION_CHECK_INTERVAL_SECS: u64 = 5;

/// Errors that can occur while watching logs.
#[derive(Debug, Error)]
pub enum LogWatcherError {
    #[error("Failed to watch file: {0}")]
    WatchError(#[from] notify::Error),

    #[error("IO error: {0}")]
    IoError(#[from] std::io::Error),

    #[error("Log file not found: {0}")]
    FileNotFound(PathBuf),

    #[error("Channel closed")]
    ChannelClosed,
}

/// Result type for log watcher operations.
pub type Result<T> = std::result::Result<T, LogWatcherError>;

/// Watches a log file and emits new lines.
///
/// Supports session folder rotation detection: when Hearthstone creates a new
/// session folder (e.g., after a restart), the watcher automatically switches
/// to watching the new `Power.log` file.
pub struct LogWatcher {
    path: PathBuf,
    /// The Logs base directory (parent of session folders) for rotation detection.
    /// If None, session rotation detection is disabled.
    logs_base_dir: Option<PathBuf>,
}

impl LogWatcher {
    /// Creates a new log watcher for the given file path.
    ///
    /// Session rotation detection is automatically enabled both when watching an
    /// existing session folder (`.../Logs/Hearthstone_YYYY_MM_DD_HH_MM_SS/Power.log`)
    /// and on first launch when no session folder exists yet (`.../Logs/Power.log`).
    #[must_use]
    pub fn new(path: impl AsRef<Path>) -> Self {
        let path_buf = path.as_ref().to_path_buf();

        // Extract the Logs base directory for session rotation detection:
        // 1. .../Logs/Hearthstone_YYYY_MM_DD_HH_MM_SS/Power.log -> .../Logs
        // 2. .../Logs/Power.log (first launch before any session folder exists) -> .../Logs
        let logs_base_dir = path_buf.parent().and_then(|parent| {
            let name = parent.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if name.starts_with("Hearthstone_") {
                parent.parent().map(|p| p.to_path_buf())
            } else if name.eq_ignore_ascii_case("Logs") {
                Some(parent.to_path_buf())
            } else {
                None
            }
        });

        if let Some(ref base) = logs_base_dir {
            debug!("Session rotation detection enabled, base dir: {:?}", base);
        }

        Self {
            path: path_buf,
            logs_base_dir,
        }
    }

    /// Environment variable name for overriding the Hearthstone log path.
    ///
    /// Set `HEARTHSTONE_LOG` to the full path of a `Power.log` file or a
    /// Hearthstone `Logs` directory to bypass auto-discovery entirely.
    ///
    /// Examples:
    /// ```bash
    /// export HEARTHSTONE_LOG="$HOME/.local/share/Steam/steamapps/compatdata/12345/pfx/drive_c/users/steamuser/AppData/Local/Blizzard/Hearthstone/Logs"
    /// export HEARTHSTONE_LOG="/path/to/Power.log"
    /// ```
    const ENV_HEARTHSTONE_LOG: &'static str = "HEARTHSTONE_LOG";

    /// Known Hearthstone log locations inside a Steam/Proton compatdata prefix.
    ///
    /// The AppData location is used by a direct Hearthstone install, while the
    /// Program Files location is used when Hearthstone is installed through the
    /// Battle.net client (including a Battle.net shortcut added to Steam).
    const STEAM_HS_LOGS_SUFFIXES: [&'static str; 2] = [
        "pfx/drive_c/users/steamuser/AppData/Local/Blizzard/Hearthstone/Logs",
        "pfx/drive_c/Program Files (x86)/Hearthstone/Logs",
    ];

    /// Suffix appended inside each Bottles bottle to reach the Hearthstone Logs dir.
    const BOTTLES_HS_LOGS_SUFFIX: &'static str = "drive_c/Program Files (x86)/Hearthstone/Logs";

    /// Returns the default Hearthstone log path for Linux.
    ///
    /// Resolution order:
    /// 1. `HEARTHSTONE_LOG` environment variable (if set)
    /// 2. Auto-discovery across Bottles and Steam/Proton prefixes
    /// 3. Fallback to a well-known Steam path
    ///
    /// The auto-discovery scans all Bottles bottles and all Steam compatdata
    /// directories for Hearthstone log folders, picking the one with the
    /// most recently modified session folder.
    ///
    /// After resolving the Logs directory, ensures `log.config` exists in the
    /// Hearthstone install directory. Without it, Hearthstone won't write
    /// `Power.log` at all.
    #[must_use]
    pub fn default_log_path() -> PathBuf {
        // 1. Environment variable override
        if let Ok(env_path) = std::env::var(Self::ENV_HEARTHSTONE_LOG) {
            let path = PathBuf::from(&env_path);
            info!("Using HEARTHSTONE_LOG override: {:?}", path);

            // If the user pointed at a directory, resolve to Power.log inside it
            if path.is_dir() {
                Self::ensure_log_config(&path);
                // Check for a session subfolder first
                if let Some(session) = Self::find_newest_log_folder(&path) {
                    let power_log = session.join("Power.log");
                    info!("Resolved to newest session: {:?}", power_log);
                    return power_log;
                }
                let power_log = path.join("Power.log");
                info!("Resolved to: {:?}", power_log);
                return power_log;
            }
            // User pointed at a file -- try to ensure log.config from the parent chain
            if let Some(logs_dir) = path.parent() {
                // Power.log might be directly in Logs/ or in Logs/Hearthstone_*/
                if logs_dir
                    .file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.starts_with("Hearthstone_"))
                {
                    if let Some(base_logs) = logs_dir.parent() {
                        Self::ensure_log_config(base_logs);
                    }
                } else {
                    Self::ensure_log_config(logs_dir);
                }
            }
            return path;
        }

        // 2. Auto-discovery
        let candidates = Self::discover_logs_directories();

        if candidates.is_empty() {
            info!("No Hearthstone Logs directories discovered");
        } else {
            info!(
                "Discovered {} Hearthstone Logs candidate(s):",
                candidates.len()
            );
            for c in &candidates {
                info!("  - {:?}", c);
            }
        }

        // Ensure log.config for all discovered candidates
        for candidate in &candidates {
            Self::ensure_log_config(candidate);
        }

        // Pick the candidate with the newest session folder
        let best = candidates
            .iter()
            .filter_map(|dir| {
                Self::find_newest_log_folder(dir).and_then(|session| {
                    let mtime = fs::metadata(&session).ok()?.modified().ok()?;
                    Some((dir.clone(), session, mtime))
                })
            })
            .max_by_key(|(_, _, mtime)| *mtime);

        if let Some((base, session, _)) = best {
            let power_log = session.join("Power.log");
            info!("Selected best match from {:?}: {:?}", base, power_log);
            return power_log;
        }

        // If we found directories but none had session folders yet, use the first one
        if let Some(first) = candidates.first() {
            let power_log = first.join("Power.log");
            info!(
                "No session folders found yet, using first candidate: {:?}",
                power_log
            );
            return power_log;
        }

        // 3. Fallback
        let home = std::env::var("HOME").unwrap_or_else(|_| "/home".into());
        let fallback = PathBuf::from(home)
            .join(format!(
                ".local/share/Steam/steamapps/compatdata/477160/{}",
                Self::STEAM_HS_LOGS_SUFFIXES[1]
            ))
            .join("Power.log");
        warn!(
            "No Hearthstone installation found. Set {} to override. Fallback: {:?}",
            Self::ENV_HEARTHSTONE_LOG,
            fallback
        );
        fallback
    }

    /// Ensures the Hearthstone `log.config` file exists in the install directory.
    ///
    /// Given a `Logs` directory path (e.g., `.../Hearthstone/Logs`), checks for
    /// `log.config` in the parent directory (`.../Hearthstone/log.config`).
    /// Creates it with the required `[Power]` section if missing.
    ///
    /// This file is required for Hearthstone to write `Power.log`. Without it,
    /// the log file is empty and the tracker cannot function.
    ///
    /// Does NOT overwrite an existing `log.config` -- if the user or another
    /// tool has customized it, we respect that.
    pub fn ensure_log_config(logs_dir: &Path) {
        // Logs dir is .../Hearthstone/Logs, so parent is the install dir
        let install_dir = match logs_dir.parent() {
            Some(dir) => dir,
            None => {
                debug!(
                    "Cannot determine Hearthstone install dir from {:?}",
                    logs_dir
                );
                return;
            }
        };

        let log_config_path = install_dir.join("log.config");

        if log_config_path.exists() {
            debug!("log.config already exists: {:?}", log_config_path);
            return;
        }

        // Only create if the install dir actually looks like a Hearthstone directory
        // (either Logs/ exists OR Hearthstone.exe exists on a brand-new install).
        if !logs_dir.is_dir() && !install_dir.join("Hearthstone.exe").exists() {
            debug!(
                "Neither Logs/ nor Hearthstone.exe exists, skipping log.config creation: {:?}",
                install_dir
            );
            return;
        }

        // Delegate to hs_setup so [Power] + [Decks] + client.config are patched
        // idempotently and CONFIG_PATCHED_THIS_RUN is recorded for the Hub UI.
        crate::services::hs_setup::ensure_hearthstone_logging_for_logs_dir(logs_dir);
    }

    /// Discovers all Hearthstone Logs directories across known install methods.
    ///
    /// Scans:
    /// - All Bottles bottles (Flatpak) for Hearthstone installs
    /// - All Steam/Proton compatdata prefixes for Hearthstone installs
    ///
    /// Returns only directories that actually exist on disk.
    #[must_use]
    pub fn discover_logs_directories() -> Vec<PathBuf> {
        let home = std::env::var("HOME").unwrap_or_else(|_| "/home".into());
        let home_path = PathBuf::from(&home);
        let mut found = Vec::new();

        // --- Bottles (Flatpak) ---
        // Scan all bottles: ~/.var/app/com.usebottles.bottles/data/bottles/bottles/*/
        let bottles_base = home_path.join(".var/app/com.usebottles.bottles/data/bottles/bottles");
        if bottles_base.is_dir() {
            debug!("Scanning Bottles base: {:?}", bottles_base);
            if let Ok(entries) = fs::read_dir(&bottles_base) {
                for entry in entries.filter_map(std::result::Result::ok) {
                    if entry.path().is_dir() {
                        let candidate = entry.path().join(Self::BOTTLES_HS_LOGS_SUFFIX);
                        if candidate.is_dir() {
                            debug!("Found Bottles Hearthstone Logs: {:?}", candidate);
                            found.push(candidate);
                        }
                    }
                }
            }
        }

        // --- Lutris / plain Wine prefixes ---
        // Lutris installs Battle.net into ~/Games/<name>/ (e.g. ~/Games/battlenet).
        let games_base = home_path.join("Games");
        if games_base.is_dir()
            && let Ok(entries) = fs::read_dir(&games_base)
        {
            for entry in entries.filter_map(std::result::Result::ok) {
                let candidate = entry.path().join(Self::BOTTLES_HS_LOGS_SUFFIX);
                if candidate.is_dir() {
                    debug!("Found Lutris/Wine Hearthstone Logs: {:?}", candidate);
                    found.push(candidate);
                }
            }
        }

        // --- Steam/Proton ---
        // Steam is commonly installed at ~/.local/share/Steam, but ~/.steam/root
        // and ~/.steam/steam are also used (and may be symlinks to that location).
        let steam_roots = [
            home_path.join(".local/share/Steam"),
            home_path.join(".steam/root"),
            home_path.join(".steam/steam"),
        ];
        let mut scanned_compatdata = HashSet::new();
        for steam_root in steam_roots {
            let compatdata_base = steam_root.join("steamapps/compatdata");
            let identity =
                fs::canonicalize(&compatdata_base).unwrap_or_else(|_| compatdata_base.clone());
            if !scanned_compatdata.insert(identity) {
                continue;
            }
            found.extend(Self::discover_steam_logs(&compatdata_base));
        }

        // --- Expanded multi-launcher Wine/Proton prefixes (Heroic, Bottles native,
        //     PlayOnLinux, extra Steam libraries, plain Wine) ---
        for prefix in crate::services::hs_setup::discover_candidate_prefixes(&home_path) {
            for rel in [
                Self::BOTTLES_HS_LOGS_SUFFIX,
                "drive_c/users/steamuser/AppData/Local/Blizzard/Hearthstone/Logs",
            ] {
                let candidate = prefix.join(rel);
                if candidate.is_dir() {
                    found.push(candidate);
                }
            }
            // Fresh install before Hearthstone has ever created a Logs/ directory:
            // if Hearthstone.exe is present, still discover its Logs path so we can
            // write log.config + client.config and watch for the first session folder.
            let hs_dir = prefix.join("drive_c/Program Files (x86)/Hearthstone");
            if hs_dir.join("Hearthstone.exe").exists() {
                found.push(hs_dir.join("Logs"));
            }
        }

        // --- Native Linux client (hearthstone-linux-gui) ---
        for game_dir in crate::services::hs_setup::discover_native_game_dirs(&home_path) {
            debug!("Found native Hearthstone install: {:?}", game_dir);
            found.push(game_dir.join("Logs"));
        }

        // Keep the result stable and avoid duplicates from symlinked Steam aliases.
        let mut unique = HashSet::new();
        found.retain(|path| unique.insert(fs::canonicalize(path).unwrap_or_else(|_| path.clone())));
        found
    }

    /// Resolve the sibling `Decks.log` path for a given `Power.log` path.
    #[must_use]
    pub fn decks_log_path_for(power_log: &Path) -> Option<PathBuf> {
        Some(power_log.parent()?.join("Decks.log"))
    }

    /// Finds Hearthstone log directories in every Proton prefix below a Steam
    /// `steamapps/compatdata` directory.
    fn discover_steam_logs(compatdata_base: &Path) -> Vec<PathBuf> {
        if !compatdata_base.is_dir() {
            return Vec::new();
        }
        debug!("Scanning Steam compatdata: {:?}", compatdata_base);

        let mut found = Vec::new();
        let Ok(entries) = fs::read_dir(compatdata_base) else {
            return found;
        };
        for entry in entries.filter_map(std::result::Result::ok) {
            if !entry.path().is_dir() {
                continue;
            }
            for suffix in Self::STEAM_HS_LOGS_SUFFIXES {
                let candidate = entry.path().join(suffix);
                if candidate.is_dir() {
                    debug!(
                        "Found Steam/Proton Hearthstone Logs in {:?}: {:?}",
                        entry.file_name(),
                        candidate
                    );
                    found.push(candidate);
                }
            }
        }
        found
    }

    /// Returns a list of known Hearthstone Logs directory paths for Linux.
    ///
    /// This is a convenience method that returns discovered paths for external use.
    /// Internally, `default_log_path()` uses `discover_logs_directories()` directly.
    #[must_use]
    pub fn get_logs_base_paths() -> Vec<PathBuf> {
        Self::discover_logs_directories()
    }

    /// Finds the byte position of the most recent CREATE_GAME marker in the log file.
    ///
    /// Scans backward from EOF in chunks to efficiently locate the latest game start
    /// without reading the entire file. Returns the byte position at the start of the
    /// line containing CREATE_GAME, or None if no game is found.
    ///
    /// # Arguments
    /// * `path` - Path to the Power.log file
    ///
    /// # Returns
    /// * `Ok(Some(position))` - Byte position of the latest CREATE_GAME line start
    /// * `Ok(None)` - No CREATE_GAME found in the file
    /// * `Err(_)` - IO error occurred
    pub fn find_latest_game_position(path: &Path) -> std::io::Result<Option<u64>> {
        // Hearthstone logs each game twice: GameState first, then
        // PowerTaskList. The player names (BattleTags) are printed between
        // the two, so starting at the PowerTaskList copy would miss them,
        // and with them every counter Hearthstone reports by BattleTag.
        let latest_any = Self::find_latest_pattern(path, b"CREATE_GAME")?;
        let latest_gamestate = Self::find_latest_pattern(path, b"GameState.DebugPrintPower() - CREATE_GAME")?;
        Ok(match (latest_gamestate, latest_any) {
            // The GameState line of the latest game comes shortly before
            // its PowerTaskList line; take it when no newer game follows.
            (Some(g), Some(a)) if a >= g && a - g < 8_000_000 => {
                let between = Self::count_pattern_between(path, g, a, b"GameState.DebugPrintPower() - CREATE_GAME")?;
                if between == 0 { Some(g) } else { Some(a) }
            }
            (g, a) => a.or(g),
        })
    }

    /// Times `pattern` occurs after the line at `from` and before `to`.
    fn count_pattern_between(path: &Path, from: u64, to: u64, pattern: &[u8]) -> std::io::Result<usize> {
        let mut file = std::fs::File::open(path)?;
        if to <= from {
            return Ok(0);
        }
        let mut buf = vec![0u8; (to - from) as usize];
        file.seek(std::io::SeekFrom::Start(from))?;
        file.read_exact(&mut buf)?;
        // Skip the line at `from` itself.
        let body = match buf.iter().position(|&b| b == b'\n') {
            Some(nl) => &buf[nl + 1..],
            None => return Ok(0),
        };
        Ok(body.windows(pattern.len()).filter(|w| *w == pattern).count())
    }

    /// Start of the line holding the last occurrence of `pattern`.
    fn find_latest_pattern(path: &Path, pattern: &[u8]) -> std::io::Result<Option<u64>> {
        if !path.exists() {
            debug!("Log file does not exist: {:?}", path);
            return Ok(None);
        }

        let mut file = std::fs::File::open(path)?;
        let file_size = file.metadata()?.len();

        if file_size == 0 {
            debug!("Log file is empty");
            return Ok(None);
        }

        let pattern_len = pattern.len();

        // Buffer for reading chunks, plus overlap for pattern spanning boundaries
        let mut buffer = vec![0u8; BACKWARD_SCAN_CHUNK_SIZE + pattern_len];
        let mut overlap = Vec::new();

        // Track the last found position (we want the latest/closest to EOF)
        let mut last_found_position: Option<u64> = None;

        // Scan backward in chunks
        let mut chunk_end = file_size;

        while chunk_end > 0 {
            let chunk_start = chunk_end.saturating_sub(BACKWARD_SCAN_CHUNK_SIZE as u64);
            let chunk_len = (chunk_end - chunk_start) as usize;

            // Read the chunk
            file.seek(std::io::SeekFrom::Start(chunk_start))?;
            let _bytes_to_read = chunk_len + overlap.len().min(pattern_len - 1);
            let read_len = chunk_len.min(buffer.len());
            file.read_exact(&mut buffer[..read_len])?;

            // Combine with overlap from previous chunk (which was closer to EOF)
            let search_data: Vec<u8> = if overlap.is_empty() {
                buffer[..read_len].to_vec()
            } else {
                let mut combined = buffer[..read_len].to_vec();
                combined.extend_from_slice(&overlap);
                combined
            };

            // Search for CREATE_GAME pattern (find last occurrence in this chunk)
            if let Some(rel_pos) = Self::find_pattern_reverse(&search_data, pattern) {
                // Found! Now find the start of this line
                let absolute_pos = chunk_start + rel_pos as u64;
                let line_start = Self::find_line_start(&mut file, absolute_pos)?;

                // Since we're scanning backward, the first match we find is the latest
                if last_found_position.is_none() {
                    last_found_position = Some(line_start);
                    debug!(
                        "Found CREATE_GAME at byte position {} (line starts at {})",
                        absolute_pos, line_start
                    );
                    // We found the latest one, no need to continue scanning
                    break;
                }
            }

            // Save overlap for next iteration (start of current chunk)
            overlap = buffer[..pattern_len.saturating_sub(1).min(read_len)].to_vec();

            chunk_end = chunk_start;
        }

        Ok(last_found_position)
    }

    /// Find the last occurrence of a pattern in a byte slice.
    fn find_pattern_reverse(haystack: &[u8], needle: &[u8]) -> Option<usize> {
        if needle.is_empty() || haystack.len() < needle.len() {
            return None;
        }

        // Search from end to beginning
        for i in (0..=haystack.len() - needle.len()).rev() {
            if &haystack[i..i + needle.len()] == needle {
                return Some(i);
            }
        }
        None
    }

    /// Find the start of the line containing the given byte position.
    fn find_line_start(file: &mut std::fs::File, pos: u64) -> std::io::Result<u64> {
        if pos == 0 {
            return Ok(0);
        }

        // Read backward to find the previous newline
        let search_start = pos.saturating_sub(1024);
        let search_len = (pos - search_start) as usize;

        file.seek(std::io::SeekFrom::Start(search_start))?;
        let mut buf = vec![0u8; search_len];
        file.read_exact(&mut buf)?;

        // Find the last newline before our position
        for i in (0..buf.len()).rev() {
            if buf[i] == b'\n' {
                return Ok(search_start + i as u64 + 1);
            }
        }

        // No newline found, line starts at the beginning of our search or file start
        Ok(search_start)
    }

    /// Finds the newest Hearthstone session folder in the given Logs directory.
    ///
    /// Hearthstone creates a new folder for each game session with the naming pattern
    /// `Hearthstone_YYYY_MM_DD_HH_MM_SS`. This function returns the folder with the
    /// most recent filesystem modification time.
    ///
    /// Returns `None` if no session folders are found.
    #[must_use]
    pub fn find_newest_log_folder(logs_dir: &Path) -> Option<PathBuf> {
        let entries = match fs::read_dir(logs_dir) {
            Ok(entries) => entries,
            Err(e) => {
                warn!("Failed to read Logs directory {:?}: {}", logs_dir, e);
                return None;
            }
        };

        let mut session_folders: Vec<(PathBuf, std::time::SystemTime)> = entries
            .filter_map(|entry| entry.ok())
            .filter(|entry| {
                let name = entry.file_name();
                let name_str = name.to_string_lossy();
                // Match Hearthstone_* folders
                name_str.starts_with("Hearthstone_") && entry.path().is_dir()
            })
            .filter_map(|entry| {
                let path = entry.path();
                let mtime = entry.metadata().ok()?.modified().ok()?;
                Some((path, mtime))
            })
            .collect();

        // Sort by modification time, newest first
        session_folders.sort_by(|a, b| b.1.cmp(&a.1));

        if let Some((newest_folder, _)) = session_folders.first() {
            tracing::trace!(
                "Found {} session folders, newest: {:?}",
                session_folders.len(),
                newest_folder
            );
            Some(newest_folder.clone())
        } else {
            debug!("No Hearthstone_* session folders found in {:?}", logs_dir);
            None
        }
    }

    /// Starts watching the log file and returns a receiver for new lines.
    ///
    /// This method spawns a background task that monitors the file for changes
    /// and sends new lines through the returned channel. If session rotation
    /// detection is enabled, it will automatically switch to watching newer
    /// session folders when Hearthstone creates them.
    pub async fn watch(&self) -> Result<mpsc::Receiver<String>> {
        let (tx, rx) = mpsc::channel(1000);
        let path = self.path.clone();
        let logs_base_dir = self.logs_base_dir.clone();

        // Check if file exists, wait for it if not
        if !path.exists() {
            info!("Log file not found, waiting for creation: {:?}", path);
        }

        tokio::spawn(async move {
            if let Err(e) = Self::watch_task(path, logs_base_dir, tx).await {
                error!("Log watcher error: {}", e);
            }
        });

        Ok(rx)
    }

    async fn watch_task(
        initial_path: PathBuf,
        mut logs_base_dir: Option<PathBuf>,
        tx: mpsc::Sender<String>,
    ) -> Result<()> {
        let mut current_path = initial_path;
        let mut last_rotation_check = std::time::Instant::now();

        loop {
            // Run the inner watch loop for the current path
            // Returns Ok(Some(new_path)) if rotation detected, Ok(None) if should exit
            match Self::watch_single_file(
                &current_path,
                logs_base_dir.as_ref(),
                &tx,
                &mut last_rotation_check,
            )
            .await
            {
                Ok(Some(new_path)) => {
                    info!("Session rotation detected, switching to: {:?}", new_path);
                    // Keep logs_base_dir in sync if we rotated from a fallback/late-discovered path
                    if let Some(parent) = new_path.parent() {
                        let name = parent.file_name().and_then(|n| n.to_str()).unwrap_or("");
                        if name.starts_with("Hearthstone_") {
                            logs_base_dir = parent.parent().map(|p| p.to_path_buf());
                        } else if name.eq_ignore_ascii_case("Logs") {
                            logs_base_dir = Some(parent.to_path_buf());
                        }
                    }
                    current_path = new_path;
                    // Continue the outer loop with the new path
                }
                Ok(None) => {
                    // Normal exit (shouldn't happen in practice)
                    return Ok(());
                }
                Err(e) => {
                    return Err(e);
                }
            }
        }
    }

    /// Watch a single log file until rotation is detected or an error occurs.
    ///
    /// Returns:
    /// - `Ok(Some(new_path))` if a newer session folder was detected
    /// - `Ok(None)` if watching should stop (channel closed, etc.)
    /// - `Err(e)` on error
    async fn watch_single_file(
        path: &Path,
        logs_base_dir: Option<&PathBuf>,
        tx: &mpsc::Sender<String>,
        last_rotation_check: &mut std::time::Instant,
    ) -> Result<Option<PathBuf>> {
        // Set up file system watcher
        let (notify_tx, mut notify_rx) = mpsc::channel(100);

        let notify_tx_clone = notify_tx.clone();
        let mut watcher = RecommendedWatcher::new(
            move |res: std::result::Result<Event, notify::Error>| {
                if let Ok(event) = res {
                    let _ = notify_tx_clone.blocking_send(event);
                }
            },
            Config::default(),
        )?;

        // Watch the parent directory (in case file doesn't exist yet)
        // Safety: parent() only returns None for root paths, which shouldn't happen for log files
        let parent = path.parent().unwrap_or(Path::new("."));
        if parent.exists() {
            watcher.watch(parent, RecursiveMode::NonRecursive)?;
            debug!("Watching directory: {:?}", parent);
        }

        // Perform mid-game catchup: find the latest game and replay events.
        // Always emit CATCHUP_COMPLETE_MARKER even when Power.log does not
        // exist yet (e.g. launched in the main menu before the first game),
        // otherwise the controller stays stuck in catchup mode forever.
        let mut file_pos = if path.exists() {
            match Self::perform_catchup(path, tx).await {
                Ok(pos) => pos,
                Err(e) => {
                    warn!("Catchup failed, starting from end of file: {}", e);
                    let _ = tx.send(Self::CATCHUP_COMPLETE_MARKER.to_string()).await;
                    let metadata = tokio::fs::metadata(path).await?;
                    metadata.len()
                }
            }
        } else {
            let _ = tx.send(Self::CATCHUP_COMPLETE_MARKER.to_string()).await;
            0
        };

        info!("Starting log watch from position: {}", file_pos);

        loop {
            tokio::select! {
                Some(event) = notify_rx.recv() => {
                    if Self::is_relevant_event(&event, path) {
                        file_pos = Self::read_new_lines(path, file_pos, tx).await?;
                    }
                }
                // Periodic check in case we miss events
                _ = tokio::time::sleep(Duration::from_secs(1)) => {
                    // Check for session folder rotation periodically (faster when waiting on a
                    // nonexistent first-launch path so newly created session folders attach immediately).
                    let check_interval = if path.exists() {
                        Duration::from_secs(SESSION_ROTATION_CHECK_INTERVAL_SECS)
                    } else {
                        Duration::from_secs(2)
                    };
                    if last_rotation_check.elapsed() >= check_interval {
                        *last_rotation_check = std::time::Instant::now();

                        if let Some(base_dir) = logs_base_dir
                            && let Some(new_path) = Self::check_for_session_rotation(path, base_dir)
                        {
                            return Ok(Some(new_path));
                        }

                        // If our current path does not exist yet (e.g. first launch before
                        // Hearthstone created Logs/, or fallback path), re-scan known prefixes
                        // so launching Hearthstone after PenguinStone attaches automatically.
                        if !path.exists()
                            && std::env::var(Self::ENV_HEARTHSTONE_LOG).is_err()
                        {
                            for dir in Self::discover_logs_directories() {
                                if let Some(new_path) = Self::check_for_session_rotation(path, &dir) {
                                    return Ok(Some(new_path));
                                }
                            }
                        }
                    }

                    if path.exists() {
                        let metadata = tokio::fs::metadata(path).await?;
                        if metadata.len() > file_pos {
                            debug!("Periodic check: file grew from {} to {}", file_pos, metadata.len());
                            file_pos = Self::read_new_lines(path, file_pos, tx).await?;
                        } else if metadata.len() < file_pos {
                            // File was truncated (new game session)
                            warn!("Log file truncated, resetting position");
                            file_pos = 0;
                        }
                    }
                }
            }
        }
    }

    /// Check if a newer session folder exists and return the new Power.log path if so.
    fn check_for_session_rotation(current_path: &Path, logs_base_dir: &Path) -> Option<PathBuf> {
        // Get current session folder name
        let current_session = current_path.parent()?;
        let current_session_name = current_session.file_name()?.to_str()?;

        // Find the newest session folder
        let newest_session = Self::find_newest_log_folder(logs_base_dir)?;
        let newest_session_name = newest_session.file_name()?.to_str()?;

        // If the newest session is different from current, we have rotation
        if newest_session_name != current_session_name {
            let new_power_log = newest_session.join("Power.log");

            // Only switch if the new Power.log exists (game has started writing)
            if new_power_log.exists() {
                info!(
                    "New session folder detected: {} -> {}",
                    current_session_name, newest_session_name
                );
                return Some(new_power_log);
            } else {
                debug!(
                    "New session folder {} exists but Power.log not yet created",
                    newest_session_name
                );
            }
        }

        None
    }

    fn is_relevant_event(event: &Event, target_path: &Path) -> bool {
        matches!(event.kind, EventKind::Modify(_) | EventKind::Create(_))
            && event.paths.iter().any(|p| p == target_path)
    }

    /// Special marker line sent after catchup completes.
    /// The consumer should check for this and send appropriate UI messages.
    pub const CATCHUP_COMPLETE_MARKER: &'static str = "###CATCHUP_COMPLETE###";

    /// Performs mid-game catchup by finding the latest game and replaying all events.
    ///
    /// Returns the file position after catchup (end of file) to continue tailing from.
    async fn perform_catchup(path: &Path, tx: &mpsc::Sender<String>) -> Result<u64> {
        // Find the latest CREATE_GAME position
        let catchup_start = match Self::find_latest_game_position(path) {
            Ok(Some(pos)) => {
                // If the latest game already ended (STATE value=COMPLETE after CREATE_GAME),
                // there is no active game to catch up — jump straight to EOF so we never
                // replay hundreds of thousands of lines from an old finished BG/Standard game.
                if let Ok(Some(complete_pos)) =
                    Self::find_latest_pattern(path, b"STATE value=COMPLETE")
                    && complete_pos > pos
                {
                    info!(
                        "Latest game at {} already completed at {} — skipping catchup to EOF",
                        pos, complete_pos
                    );
                    let _ = tx.send(Self::CATCHUP_COMPLETE_MARKER.to_string()).await;
                    let metadata = tokio::fs::metadata(path).await?;
                    return Ok(metadata.len());
                }
                info!("Found active game at position {}, performing catchup", pos);
                pos
            }
            Ok(None) => {
                info!("No game found in log, starting from end of file");
                // Send catchup complete even when no game found
                let _ = tx.send(Self::CATCHUP_COMPLETE_MARKER.to_string()).await;
                let metadata = tokio::fs::metadata(path).await?;
                return Ok(metadata.len());
            }
            Err(e) => {
                warn!("Error finding game position: {}, starting from end", e);
                // Send catchup complete even on error
                let _ = tx.send(Self::CATCHUP_COMPLETE_MARKER.to_string()).await;
                let metadata = tokio::fs::metadata(path).await?;
                return Ok(metadata.len());
            }
        };

        // Read all lines from the game start to EOF
        let final_pos = Self::read_from_position(path, catchup_start, tx).await?;
        info!(
            "Catchup complete: read from {} to {} ({} bytes)",
            catchup_start,
            final_pos,
            final_pos - catchup_start
        );

        // Signal catchup is complete
        let _ = tx.send(Self::CATCHUP_COMPLETE_MARKER.to_string()).await;

        Ok(final_pos)
    }

    /// Reads all lines from a given byte position to EOF.
    ///
    /// This is used during catchup to replay historical events.
    async fn read_from_position(
        path: &Path,
        start_pos: u64,
        tx: &mpsc::Sender<String>,
    ) -> Result<u64> {
        let file = File::open(path).await?;
        let mut reader = BufReader::with_capacity(64 * 1024, file);

        reader.seek(SeekFrom::Start(start_pos)).await?;

        let mut line = String::new();
        let mut current_pos = start_pos;
        let mut lines_read = 0u64;
        let mut lines_sent = 0u64;

        loop {
            line.clear();
            let bytes_read = reader.read_line(&mut line).await?;

            if bytes_read == 0 {
                break;
            }

            lines_read += 1;
            current_pos += bytes_read as u64;

            // Send all complete lines (including during catchup)
            if line.ends_with('\n') {
                let trimmed = line.trim_end().to_string();
                if !trimmed.is_empty() {
                    lines_sent += 1;
                    if tx.send(trimmed).await.is_err() {
                        return Err(LogWatcherError::ChannelClosed);
                    }
                }
            }
        }

        debug!(
            "Read {} lines from position {}, sent {} lines",
            lines_read, start_pos, lines_sent
        );

        Ok(current_pos)
    }

    async fn read_new_lines(path: &Path, start_pos: u64, tx: &mpsc::Sender<String>) -> Result<u64> {
        let file = File::open(path).await?;
        let mut reader = BufReader::new(file);

        reader.seek(SeekFrom::Start(start_pos)).await?;

        let mut line = String::new();
        let mut current_pos = start_pos;
        let mut lines_read = 0u64;
        let mut lines_sent = 0u64;

        loop {
            line.clear();
            let bytes_read = reader.read_line(&mut line).await?;

            if bytes_read == 0 {
                break;
            }

            lines_read += 1;
            current_pos += bytes_read as u64;

            // Only send complete lines
            if line.ends_with('\n') {
                let trimmed = line.trim_end().to_string();
                if !trimmed.is_empty() {
                    lines_sent += 1;
                    if tx.send(trimmed).await.is_err() {
                        return Err(LogWatcherError::ChannelClosed);
                    }
                }
            }
        }

        if lines_read > 0 {
            debug!(
                "Read {} lines, sent {} lines, new position: {}",
                lines_read, lines_sent, current_pos
            );
        }

        Ok(current_pos)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn catchup_starts_at_the_gamestate_copy_with_player_names() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/power_log_bg_sample.log");
        let pos = LogWatcher::find_latest_game_position(&path).unwrap().expect("a game");
        let text = std::fs::read(&path).unwrap();
        let rest = String::from_utf8_lossy(&text[pos as usize..]);
        let first = rest.lines().next().unwrap();
        assert!(first.contains("GameState.DebugPrintPower() - CREATE_GAME"), "{first}");
        assert!(rest.contains("PlayerName=TestPlayer#1234"));
    }
    use tempfile::{NamedTempFile, TempDir};

    #[test]
    fn test_default_log_path() {
        let path = LogWatcher::default_log_path();
        assert!(path.to_string_lossy().contains("Power.log"));
    }

    #[test]
    fn test_discover_logs_directories_returns_only_existing() {
        // discover_logs_directories only returns paths that exist on disk,
        // so we just verify it doesn't panic and returns a Vec
        let paths = LogWatcher::discover_logs_directories();
        // Every returned path must actually exist
        for p in &paths {
            assert!(p.is_dir(), "Discovered path should be a directory: {:?}", p);
            assert!(
                p.to_string_lossy().ends_with("Logs"),
                "Discovered path should end with Logs: {:?}",
                p,
            );
        }
    }

    #[test]
    fn test_discover_steam_logs_supports_battlenet_program_files_layout() {
        let temp_dir = TempDir::new().unwrap();
        let compatdata = temp_dir.path().join("compatdata");
        let logs_dir =
            compatdata.join("3230199506/pfx/drive_c/Program Files (x86)/Hearthstone/Logs");
        fs::create_dir_all(&logs_dir).unwrap();

        let paths = LogWatcher::discover_steam_logs(&compatdata);

        assert_eq!(paths, vec![logs_dir]);
    }

    #[test]
    fn test_discover_steam_logs_supports_appdata_layout() {
        let temp_dir = TempDir::new().unwrap();
        let compatdata = temp_dir.path().join("compatdata");
        let logs_dir = compatdata
            .join("477160/pfx/drive_c/users/steamuser/AppData/Local/Blizzard/Hearthstone/Logs");
        fs::create_dir_all(&logs_dir).unwrap();

        let paths = LogWatcher::discover_steam_logs(&compatdata);

        assert_eq!(paths, vec![logs_dir]);
    }

    #[test]
    fn test_env_override_with_directory() {
        let temp_dir = TempDir::new().unwrap();
        let logs_dir = temp_dir.path();

        // Create a session folder with a Power.log
        let session = logs_dir.join("Hearthstone_2026_04_16_20_00_00");
        fs::create_dir(&session).unwrap();
        std::fs::write(session.join("Power.log"), "test").unwrap();

        // SAFETY: test runs single-threaded via cargo test -- --test-threads=1
        // or is isolated enough that this env mutation is acceptable.
        unsafe {
            std::env::set_var(LogWatcher::ENV_HEARTHSTONE_LOG, logs_dir);
        }
        let path = LogWatcher::default_log_path();
        unsafe {
            std::env::remove_var(LogWatcher::ENV_HEARTHSTONE_LOG);
        }

        assert!(path.to_string_lossy().contains("Power.log"));
        assert!(path.to_string_lossy().contains("Hearthstone_2026_04_16"));
    }

    #[test]
    fn test_env_override_with_file_path() {
        let temp_dir = TempDir::new().unwrap();
        let log_file = temp_dir.path().join("Power.log");
        std::fs::write(&log_file, "test").unwrap();

        // SAFETY: test runs single-threaded via cargo test -- --test-threads=1
        unsafe {
            std::env::set_var(LogWatcher::ENV_HEARTHSTONE_LOG, &log_file);
        }
        let path = LogWatcher::default_log_path();
        unsafe {
            std::env::remove_var(LogWatcher::ENV_HEARTHSTONE_LOG);
        }

        assert_eq!(path, log_file);
    }

    #[test]
    fn test_ensure_log_config_creates_when_missing() {
        let temp_dir = TempDir::new().unwrap();
        // Simulate: .../Hearthstone/Logs  (logs_dir = Logs, install_dir = Hearthstone)
        let install_dir = temp_dir.path().join("Hearthstone");
        let logs_dir = install_dir.join("Logs");
        fs::create_dir_all(&logs_dir).unwrap();

        let log_config = install_dir.join("log.config");
        assert!(!log_config.exists());

        LogWatcher::ensure_log_config(&logs_dir);

        assert!(log_config.exists());
        let content = std::fs::read_to_string(&log_config).unwrap();
        assert!(content.contains("[Power]"));
        assert!(content.contains("FilePrinting=True"));
        assert!(content.contains("Verbose=True"));
    }

    #[test]
    fn test_ensure_log_config_does_not_overwrite_existing() {
        let temp_dir = TempDir::new().unwrap();
        let install_dir = temp_dir.path().join("Hearthstone");
        let logs_dir = install_dir.join("Logs");
        fs::create_dir_all(&logs_dir).unwrap();

        let log_config = install_dir.join("log.config");
        let custom_content = "[Power]\nLogLevel=1\nFilePrinting=True\n[Arena]\nLogLevel=1\n";
        std::fs::write(&log_config, custom_content).unwrap();

        LogWatcher::ensure_log_config(&logs_dir);

        // Should not have been overwritten
        let content = std::fs::read_to_string(&log_config).unwrap();
        assert_eq!(content, custom_content);
    }

    #[test]
    fn test_ensure_log_config_skips_nonexistent_logs_dir() {
        let temp_dir = TempDir::new().unwrap();
        let install_dir = temp_dir.path().join("Hearthstone");
        let logs_dir = install_dir.join("Logs");
        // Don't create logs_dir -- it doesn't exist

        LogWatcher::ensure_log_config(&logs_dir);

        // log.config should not have been created
        let log_config = install_dir.join("log.config");
        assert!(!log_config.exists());
    }

    #[test]
    fn test_find_newest_log_folder_with_multiple_sessions() {
        let temp_dir = TempDir::new().unwrap();
        let logs_dir = temp_dir.path();

        // Create several session folders with slight time differences
        let folder1 = logs_dir.join("Hearthstone_2026_02_08_13_50_41");
        let folder2 = logs_dir.join("Hearthstone_2026_02_08_19_13_01");
        let folder3 = logs_dir.join("Hearthstone_2026_02_09_13_00_03");

        fs::create_dir(&folder1).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(10));
        fs::create_dir(&folder2).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(10));
        fs::create_dir(&folder3).unwrap();

        // The newest folder (by mtime) should be folder3
        let result = LogWatcher::find_newest_log_folder(logs_dir);
        assert!(result.is_some());
        let newest = result.unwrap();
        assert_eq!(
            newest.file_name().unwrap(),
            "Hearthstone_2026_02_09_13_00_03"
        );
    }

    #[test]
    fn test_find_newest_log_folder_empty_directory() {
        let temp_dir = TempDir::new().unwrap();
        let result = LogWatcher::find_newest_log_folder(temp_dir.path());
        assert!(result.is_none());
    }

    #[test]
    fn test_find_newest_log_folder_ignores_non_hearthstone_folders() {
        let temp_dir = TempDir::new().unwrap();
        let logs_dir = temp_dir.path();

        // Create non-matching folders
        fs::create_dir(logs_dir.join("SomeOtherGame_2026_02_08")).unwrap();
        fs::create_dir(logs_dir.join("random_folder")).unwrap();

        // Create one matching folder
        fs::create_dir(logs_dir.join("Hearthstone_2026_02_08_10_00_00")).unwrap();

        let result = LogWatcher::find_newest_log_folder(logs_dir);
        assert!(result.is_some());
        assert_eq!(
            result.unwrap().file_name().unwrap(),
            "Hearthstone_2026_02_08_10_00_00"
        );
    }

    #[test]
    fn test_find_newest_log_folder_nonexistent_directory() {
        let result = LogWatcher::find_newest_log_folder(Path::new("/nonexistent/path"));
        assert!(result.is_none());
    }

    #[tokio::test]
    async fn test_watch_new_lines() {
        // Create a temporary file
        let mut temp_file = NamedTempFile::new().unwrap();
        let path = temp_file.path().to_path_buf();

        // Write initial content
        writeln!(temp_file, "Initial line").unwrap();
        temp_file.flush().unwrap();

        let watcher = LogWatcher::new(&path);
        let mut rx = watcher.watch().await.unwrap();

        // Give the watcher time to start
        tokio::time::sleep(tokio::time::Duration::from_millis(100)).await;

        // Write new content
        writeln!(temp_file, "New line 1").unwrap();
        writeln!(temp_file, "New line 2").unwrap();
        temp_file.flush().unwrap();

        // Check that we receive the new lines
        let timeout = tokio::time::timeout(tokio::time::Duration::from_secs(2), async {
            let mut lines = Vec::new();
            while let Ok(Some(line)) =
                tokio::time::timeout(tokio::time::Duration::from_millis(500), rx.recv()).await
            {
                lines.push(line);
                if lines.len() >= 2 {
                    break;
                }
            }
            lines
        })
        .await;

        assert!(timeout.is_ok());
        let lines = timeout.unwrap();
        assert!(lines.iter().any(|l| l.contains("New line")));
    }

    #[test]
    fn test_session_rotation_detection_extracts_logs_base_dir() {
        // Test that LogWatcher extracts the logs_base_dir correctly from session paths
        let path = PathBuf::from(
            "/home/user/.var/app/bottles/Hearthstone/Logs/Hearthstone_2026_02_19_19_35_49/Power.log",
        );
        let watcher = LogWatcher::new(&path);

        assert!(watcher.logs_base_dir.is_some());
        assert!(watcher.logs_base_dir.unwrap().ends_with("Logs"));
    }

    #[test]
    fn test_session_rotation_detection_disabled_for_non_session_paths() {
        // Test that LogWatcher disables rotation for non-session paths
        let path = PathBuf::from("/some/random/Power.log");
        let watcher = LogWatcher::new(&path);

        assert!(watcher.logs_base_dir.is_none());
    }

    #[test]
    fn test_check_for_session_rotation_detects_new_folder() {
        let temp_dir = TempDir::new().unwrap();
        let logs_dir = temp_dir.path();

        // Create old session folder with Power.log
        let old_folder = logs_dir.join("Hearthstone_2026_02_08_10_00_00");
        fs::create_dir(&old_folder).unwrap();
        let old_power_log = old_folder.join("Power.log");
        fs::write(&old_power_log, "old content").unwrap();

        // Small delay to ensure different mtime
        std::thread::sleep(std::time::Duration::from_millis(50));

        // Create new session folder with Power.log
        let new_folder = logs_dir.join("Hearthstone_2026_02_09_15_00_00");
        fs::create_dir(&new_folder).unwrap();
        let new_power_log = new_folder.join("Power.log");
        fs::write(&new_power_log, "new content").unwrap();

        // Check rotation from old path
        let result = LogWatcher::check_for_session_rotation(&old_power_log, logs_dir);
        assert!(result.is_some());
        assert_eq!(result.unwrap(), new_power_log);
    }

    #[test]
    fn test_check_for_session_rotation_no_new_folder() {
        let temp_dir = TempDir::new().unwrap();
        let logs_dir = temp_dir.path();

        // Create only one session folder
        let folder = logs_dir.join("Hearthstone_2026_02_08_10_00_00");
        fs::create_dir(&folder).unwrap();
        let power_log = folder.join("Power.log");
        fs::write(&power_log, "content").unwrap();

        // Check rotation - should return None since we're already watching newest
        let result = LogWatcher::check_for_session_rotation(&power_log, logs_dir);
        assert!(result.is_none());
    }

    #[test]
    fn test_check_for_session_rotation_new_folder_no_power_log() {
        let temp_dir = TempDir::new().unwrap();
        let logs_dir = temp_dir.path();

        // Create old session folder with Power.log
        let old_folder = logs_dir.join("Hearthstone_2026_02_08_10_00_00");
        fs::create_dir(&old_folder).unwrap();
        let old_power_log = old_folder.join("Power.log");
        fs::write(&old_power_log, "content").unwrap();

        // Small delay to ensure different mtime
        std::thread::sleep(std::time::Duration::from_millis(50));

        // Create new session folder WITHOUT Power.log (game not started yet)
        let new_folder = logs_dir.join("Hearthstone_2026_02_09_15_00_00");
        fs::create_dir(&new_folder).unwrap();
        // Note: NOT creating Power.log in new folder

        // Check rotation - should return None since new Power.log doesn't exist
        let result = LogWatcher::check_for_session_rotation(&old_power_log, logs_dir);
        assert!(result.is_none());
    }
}

#[cfg(test)]
mod backtracking_tests {
    use super::*;
    use std::io::Write;
    use tempfile::NamedTempFile;

    #[test]
    fn test_find_latest_game_position_single_game() {
        let mut temp_file = NamedTempFile::new().unwrap();
        writeln!(
            temp_file,
            "D 12:34:56.789 PowerTaskList.DebugPrintPower() - CREATE_GAME"
        )
        .unwrap();
        writeln!(
            temp_file,
            "D 12:34:56.790 PowerTaskList.DebugPrintPower() - GameEntity EntityID=1"
        )
        .unwrap();
        writeln!(
            temp_file,
            "D 12:34:56.791 PowerTaskList.DebugPrintPower() - TAG_CHANGE Entity=1 tag=TURN value=1"
        )
        .unwrap();
        temp_file.flush().unwrap();

        let result = LogWatcher::find_latest_game_position(temp_file.path());
        assert!(result.is_ok());
        let pos = result.unwrap();
        assert!(pos.is_some());
        assert_eq!(pos.unwrap(), 0); // CREATE_GAME is on the first line
    }

    #[test]
    fn test_find_latest_game_position_multiple_games() {
        let mut temp_file = NamedTempFile::new().unwrap();
        // First game
        writeln!(
            temp_file,
            "D 12:34:56.789 PowerTaskList.DebugPrintPower() - CREATE_GAME"
        )
        .unwrap();
        writeln!(
            temp_file,
            "D 12:34:56.790 PowerTaskList.DebugPrintPower() - GameEntity EntityID=1"
        )
        .unwrap();
        let first_game_end_pos = temp_file.as_file().metadata().unwrap().len();

        // Second game (this is the one we should find)
        writeln!(
            temp_file,
            "D 13:00:00.000 PowerTaskList.DebugPrintPower() - CREATE_GAME"
        )
        .unwrap();
        writeln!(
            temp_file,
            "D 13:00:00.001 PowerTaskList.DebugPrintPower() - GameEntity EntityID=1"
        )
        .unwrap();
        temp_file.flush().unwrap();

        let result = LogWatcher::find_latest_game_position(temp_file.path());
        assert!(result.is_ok());
        let pos = result.unwrap();
        assert!(pos.is_some());
        // Position should be at the second CREATE_GAME, not the first
        assert!(pos.unwrap() >= first_game_end_pos);
    }

    #[test]
    fn test_find_latest_game_position_no_game() {
        let mut temp_file = NamedTempFile::new().unwrap();
        writeln!(
            temp_file,
            "D 12:34:56.789 PowerTaskList.DebugPrintPower() - TAG_CHANGE Entity=1 tag=TURN value=1"
        )
        .unwrap();
        writeln!(
            temp_file,
            "D 12:34:56.790 PowerTaskList.DebugPrintPower() - BLOCK_END"
        )
        .unwrap();
        temp_file.flush().unwrap();

        let result = LogWatcher::find_latest_game_position(temp_file.path());
        assert!(result.is_ok());
        assert!(result.unwrap().is_none());
    }

    #[test]
    fn test_find_latest_game_position_empty_file() {
        let temp_file = NamedTempFile::new().unwrap();
        // Don't write anything - file is empty

        let result = LogWatcher::find_latest_game_position(temp_file.path());
        assert!(result.is_ok());
        assert!(result.unwrap().is_none());
    }

    #[test]
    fn test_find_latest_game_position_nonexistent_file() {
        let result =
            LogWatcher::find_latest_game_position(Path::new("/nonexistent/path/Power.log"));
        assert!(result.is_ok());
        assert!(result.unwrap().is_none());
    }

    #[test]
    fn test_find_latest_game_position_large_file() {
        let mut temp_file = NamedTempFile::new().unwrap();

        // Write lots of lines before the game (simulate old logs)
        for i in 0..1000 {
            writeln!(temp_file, "D 12:34:56.{:03} PowerTaskList.DebugPrintPower() - TAG_CHANGE Entity={} tag=ZONE value=PLAY", i, i).unwrap();
        }

        let create_game_pos = temp_file.as_file().metadata().unwrap().len();

        // Write CREATE_GAME near the end
        writeln!(
            temp_file,
            "D 12:35:00.000 PowerTaskList.DebugPrintPower() - CREATE_GAME"
        )
        .unwrap();
        writeln!(
            temp_file,
            "D 12:35:00.001 PowerTaskList.DebugPrintPower() - GameEntity EntityID=1"
        )
        .unwrap();

        // Write more lines after
        for i in 0..100 {
            writeln!(temp_file, "D 12:35:01.{:03} PowerTaskList.DebugPrintPower() - TAG_CHANGE Entity={} tag=TURN value={}", i, i, i).unwrap();
        }
        temp_file.flush().unwrap();

        let result = LogWatcher::find_latest_game_position(temp_file.path());
        assert!(result.is_ok());
        let pos = result.unwrap();
        assert!(pos.is_some());
        // Position should be near where we wrote CREATE_GAME
        assert_eq!(pos.unwrap(), create_game_pos);
    }

    #[test]
    fn test_find_pattern_reverse() {
        let haystack = b"hello CREATE_GAME world CREATE_GAME end";
        let needle = b"CREATE_GAME";

        let result = LogWatcher::find_pattern_reverse(haystack, needle);
        assert!(result.is_some());
        // Should find the LAST occurrence (at position 24: "hello " = 6, "CREATE_GAME world " = 18, total = 24)
        assert_eq!(result.unwrap(), 24);
    }

    #[test]
    fn test_find_pattern_reverse_not_found() {
        let haystack = b"hello world";
        let needle = b"CREATE_GAME";

        let result = LogWatcher::find_pattern_reverse(haystack, needle);
        assert!(result.is_none());
    }

    #[test]
    fn test_find_pattern_reverse_at_start() {
        let haystack = b"CREATE_GAME some more text";
        let needle = b"CREATE_GAME";

        let result = LogWatcher::find_pattern_reverse(haystack, needle);
        assert!(result.is_some());
        assert_eq!(result.unwrap(), 0);
    }

    #[test]
    fn test_find_pattern_reverse_at_end() {
        let haystack = b"some text CREATE_GAME";
        let needle = b"CREATE_GAME";

        let result = LogWatcher::find_pattern_reverse(haystack, needle);
        assert!(result.is_some());
        assert_eq!(result.unwrap(), 10);
    }

    #[tokio::test]
    async fn watch_missing_power_log_still_emits_catchup_complete() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let missing_log = tmp.path().join("Power.log");
        let watcher = LogWatcher::new(missing_log);
        let mut rx = watcher.watch().await.expect("watch");
        let first = tokio::time::timeout(std::time::Duration::from_secs(2), rx.recv())
            .await
            .expect("timed out waiting for catchup marker")
            .expect("channel closed");
        assert_eq!(first, LogWatcher::CATCHUP_COMPLETE_MARKER);
    }

    #[test]
    fn first_launch_logs_power_log_enables_session_rotation() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let logs_dir = tmp.path().join("Logs");
        std::fs::create_dir_all(&logs_dir).unwrap();
        let initial = logs_dir.join("Power.log");

        // Brand-new install: no Hearthstone_* folder yet -> Logs/Power.log
        let watcher = LogWatcher::new(&initial);
        assert_eq!(watcher.logs_base_dir.as_deref(), Some(logs_dir.as_path()));

        // Once Hearthstone starts and creates its first session folder, rotation attaches to it
        let session = logs_dir.join("Hearthstone_2026_12_27_00_00_00");
        std::fs::create_dir_all(&session).unwrap();
        let session_power = session.join("Power.log");
        std::fs::write(&session_power, "D 00:00:01.000 CREATE_GAME\n").unwrap();

        let rotated = LogWatcher::check_for_session_rotation(&initial, &logs_dir);
        assert_eq!(rotated, Some(session_power));
    }
}
