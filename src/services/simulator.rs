//! Node sidecar client for BG combat simulation.
//!
//! Owns the long-lived sidecar child process (a node script speaking
//! JSON-lines over stdio) and exposes a minimal typed surface:
//!
//! - [`SimulatorService::ensure_running`] — lazily spawn the sidecar
//! - [`SimulatorService::ping`] — liveness round-trip
//! - [`SimulatorService::simulate`] — run 8000-style trials, get percentages
//! - [`SimulatorService::shutdown`] — explicit teardown
//!
//! Restart policy: a dead or hung child is respawned at most once per request
//! attempt; the child is killed on drop so no node process outlives us.

use std::env;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use serde::Deserialize;
use thiserror::Error;
use tokio::io::AsyncReadExt as _;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStderr, ChildStdin, ChildStdout, Command};
use tokio::time;
use tracing::{debug, info, warn};

/// Interval budget passed to the library as `maxAcceptableDuration` when the
/// request does not carry one: 80% of the 5 s readline budget so the library
/// self-truncates to a valid partial count instead of the client abandoning
/// it (perf policy, wayfinder ticket 08).
pub const DEFAULT_MAX_DURATION_MS: u32 = 4000;

/// Default readline budget for a sidecar response.
const DEFAULT_READ_TIMEOUT: Duration = Duration::from_secs(5);

/// Time allowed for the sidecar to print its `ready` line (cold start parses
/// the card database, which can take a moment on slower disks).
const READY_TIMEOUT: Duration = Duration::from_secs(60);

/// Errors surfaced by the simulator sidecar client.
#[derive(Debug, Error)]
pub enum SimError {
    /// No usable node binary was found (checked `BG_SIM_NODE_PATH`, then PATH).
    #[error("node binary not found in PATH (set BG_SIM_NODE_PATH to override)")]
    NodeNotFound,
    /// The sidecar script directory does not exist or has no server script.
    #[error("sidecar server script not found at {0}")]
    SidecarMissing(PathBuf),
    /// Spawning the child failed for another I/O reason.
    #[error("failed to spawn sidecar: {0}")]
    Spawn(#[source] std::io::Error),
    /// The sidecar did not announce readiness in time.
    #[error("timed out waiting for sidecar to become ready")]
    StartupTimeout,
    /// A request did not get its final response line in time.
    #[error("timed out waiting for sidecar response")]
    Timeout,
    /// The child died (crash, kill, or stdout EOF) mid-request.
    #[error("sidecar process died: {0}")]
    ChildDied(String),
    /// A sidecar response line could not be interpreted.
    #[error("sidecar protocol violation: {0}")]
    Protocol(String),
    /// The sidecar answered the request with an error (e.g. unknown card).
    #[error("sidecar reported error: {0}")]
    Sidecar(String),
}

impl SimError {
    /// Whether this error means the simulator cannot run in this environment
    /// at all (only fixable by the user — e.g. installing Node.js), vs a
    /// transient failure that warrants silent degradation.
    pub fn is_setup_failure(&self) -> bool {
        matches!(
            self,
            Self::NodeNotFound | Self::SidecarMissing(_) | Self::Spawn(_) | Self::StartupTimeout
        )
    }
}

/// One simulated combat, aggregated over all shards and trials actually run.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SimOutcome {
    /// Trials where the player's board won.
    pub won: u32,
    /// Trials that ended in a tie.
    pub tied: u32,
    /// Trials where the player's board lost.
    pub lost: u32,
    /// Win rate in percent, rounded to 0.1 like upstream.
    pub won_percent: f64,
    /// Tie rate in percent (derived so the three always sum to 100).
    pub tied_percent: f64,
    /// Loss rate in percent.
    pub lost_percent: f64,
    /// Share of wins that dealt lethal damage, if reported.
    pub won_lethal_percent: Option<f64>,
    /// Share of losses that were lethal against us, if reported.
    pub lost_lethal_percent: Option<f64>,
    /// Mean damage dealt on wins, if reported.
    pub average_damage_won: Option<f64>,
    /// Mean damage taken on losses, if reported.
    pub average_damage_lost: Option<f64>,
    /// 90%-confidence damage range on wins, if reported.
    pub damage_won_range: Option<DamageRange>,
    /// 90%-confidence damage range on losses, if reported.
    pub damage_lost_range: Option<DamageRange>,
}

/// A min/max damage range as reported by the sidecar.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
pub struct DamageRange {
    /// Lower bound of the confidence range.
    pub min: f64,
    /// Upper bound of the confidence range.
    pub max: f64,
}

impl SimOutcome {
    /// Total number of trials that actually ran.
    #[must_use]
    pub fn trials(&self) -> u32 {
        self.won + self.tied + self.lost
    }
}

/// Directory inside an AppDir/AppImage mount where the sidecar bundle is
/// placed at build time (see `Containerfile.appimage`). `$APPDIR` points at
/// the mounted AppDir root when running as an AppImage.
const APPDIR_SIDECAR_SUBPATH: &str = "usr/lib/battlegrounds-tracker/sidecar";

/// Resolve the sidecar script directory, packaging-aware:
///
/// 1. explicit env override (`override_dir`, `BG_SIM_SIDECAR_DIR` in prod),
/// 2. the AppDir layout (`$APPDIR/usr/lib/battlegrounds-tracker/sidecar/`) when
///    running as an AppImage (execution mounts the image and exports `$APPDIR`),
/// 3. repo-relative `sidecar/` under `manifest_dir` (dev mode,
///    cwd-independent).
fn resolve_sidecar_dir(
    override_dir: Option<&OsStr>,
    appdir: Option<&OsStr>,
    manifest_dir: &Path,
) -> PathBuf {
    let from_var = |var: Option<&OsStr>| -> Option<PathBuf> {
        var.filter(|v| !v.is_empty()).map(PathBuf::from)
    };
    from_var(override_dir)
        .or_else(|| from_var(appdir).map(|d| d.join(APPDIR_SIDECAR_SUBPATH)))
        .unwrap_or_else(|| manifest_dir.join("sidecar"))
}

/// Configuration for the sidecar client. Construct with [`SimulatorConfig`]
/// constants overridden for tests; production uses [`Default`].
#[derive(Debug, Clone)]
pub struct SimulatorConfig {
    /// Explicit node binary path (production override for `BG_SIM_NODE_PATH`).
    pub node_path: Option<PathBuf>,
    /// Sidecar directory (see [`resolve_sidecar_dir`] resolution order).
    pub sidecar_dir: PathBuf,
    /// Worker pools size handed to the sidecar via `BG_SIM_WORKERS`.
    pub workers: u32,
    /// Readline budget for one response line.
    pub read_timeout: Duration,
    /// `maxAcceptableDuration` handed to the library when the input does not
    /// carry its own `options.maxAcceptableDuration`.
    pub max_duration_ms: u32,
}

impl Default for SimulatorConfig {
    fn default() -> Self {
        Self::from_env()
    }
}

impl SimulatorConfig {
    /// Config from environment/compile-time defaults.
    ///
    /// Sidecar directory resolution order: see [`resolve_sidecar_dir`].
    #[must_use]
    pub fn from_env() -> Self {
        let sidecar_dir = resolve_sidecar_dir(
            env::var_os("BG_SIM_SIDECAR_DIR").as_deref(),
            env::var_os("APPDIR").as_deref(),
            Path::new(env!("CARGO_MANIFEST_DIR")),
        );
        let workers = env::var("BG_SIM_WORKERS")
            .ok()
            .and_then(|v| v.parse().ok())
            .filter(|&w| w >= 1)
            .unwrap_or(2);
        Self {
            node_path: None,
            sidecar_dir,
            workers,
            read_timeout: DEFAULT_READ_TIMEOUT,
            max_duration_ms: DEFAULT_MAX_DURATION_MS,
        }
    }
}

/// The node child process and its protocol pipes.
struct SidecarProcess {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
}

impl SidecarProcess {
    /// Is the child still alive (not exited)?
    #[must_use]
    fn is_alive(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }
}

/// Client for the BG combat simulator sidecar.
///
/// Not `Sync`: requests are serialized through `&mut self`, matching the
/// once-per-combat usage. The sidecar itself multiplexes if ever shared.
pub struct SimulatorService {
    config: SimulatorConfig,
    process: Option<SidecarProcess>,
    next_id: u64,
}

impl Default for SimulatorService {
    fn default() -> Self {
        Self::new(SimulatorConfig::default())
    }
}

impl SimulatorService {
    /// Create a service with the given configuration.
    #[must_use]
    pub fn new(config: SimulatorConfig) -> Self {
        Self {
            config,
            process: None,
            next_id: 0,
        }
    }

    /// Lazily spawn the sidecar if it is not already running and healthy.
    ///
    /// # Errors
    ///
    /// [`SimError::SidecarMissing`] if the server script is absent,
    /// [`SimError::NodeNotFound`] if node cannot be resolved, or
    /// [`SimError::Spawn`] / [`SimError::StartupTimeout`] / [`SimError::Protocol`]
    /// if the child could not be started or its ready line is missing.
    pub async fn ensure_running(&mut self) -> Result<(), SimError> {
        if self.process.as_mut().is_some_and(SidecarProcess::is_alive) {
            return Ok(());
        }
        self.kill_process().await;
        self.spawn().await
    }

    /// Round-trip liveness probe against the sidecar.
    ///
    /// # Errors
    ///
    /// Any [`SimError`] variant; a dead child is respawned once first.
    pub async fn ping(&mut self) -> Result<(), SimError> {
        let request = |id: u64| format!("{{\"id\":{id},\"op\":\"ping\"}}\n");
        for attempt in 0..2 {
            self.ensure_running().await?;
            let id = self.begin_request();
            if let Err(err) = self.send(&request(id)).await {
                debug!("sidecar ping write failed (attempt {attempt}): {err}");
                self.kill_process().await;
                continue;
            }
            match self.await_response(id).await {
                Ok(response) if response.as_str() == Some("pong") => return Ok(()),
                Ok(response) => {
                    return Err(SimError::Protocol(format!(
                        "unexpected ping response: {response}"
                    )));
                }
                Err(err) => {
                    debug!("sidecar ping failed (attempt {attempt}): {err}");
                    self.kill_process().await;
                }
            }
        }
        Err(SimError::ChildDied("no response after one restart".into()))
    }

    /// Run `sims` combat simulations over the given `BgsBattleInfo` input.
    ///
    /// Returns the aggregated outcome from all sidecar worker shards. On a
    /// crash or timeout the sidecar is respawned and the request retried once;
    /// the second failure surfaces.
    ///
    /// # Errors
    ///
    /// [`SimError::Sidecar`] for input-side errors (unknown card, no card DB),
    /// [`SimError::Timeout`] when the (5 s default) readline budget elapses,
    /// or any other [`SimError`] for spawn/protocol problems.
    pub async fn simulate(
        &mut self,
        input: serde_json::Value,
        sims: u32,
    ) -> Result<SimOutcome, SimError> {
        let mut last_err: Option<SimError> = None;
        for attempt in 0..2 {
            self.ensure_running().await?;
            let id = self.begin_request();
            let input_has_duration = input
                .get("options")
                .and_then(|o| o.get("maxAcceptableDuration"))
                .is_some_and(|v| !v.is_null());
            let request = serde_json::json!({
                "id": id,
                "op": "simulate",
                "input": input,
                "sims": sims,
                "maxDurationMs": if input_has_duration {
                    None::<u32>
                } else {
                    Some(self.config.max_duration_ms)
                },
            });
            let mut line = serde_json::to_string(&request)
                .map_err(|e| SimError::Protocol(format!("serialize request failed: {e}")))?;
            line.push('\n');
            if let Err(write_err) = self.send(&line).await {
                debug!("sidecar write failed (attempt {attempt}): {write_err}");
                self.kill_process().await;
                last_err = Some(write_err);
                continue;
            }
            match self.await_response(id).await {
                Ok(response) => return parse_outcome(&response),
                Err(err) => {
                    // Timeout kills the child inside await_response already; a
                    // crash surfaces as ChildDied. Retry once with a fresh child,
                    // then surface whatever the second attempt reported.
                    debug!("sidecar request {id} failed (attempt {attempt}): {err}");
                    self.kill_process().await;
                    last_err = Some(err);
                }
            }
        }
        Err(last_err.unwrap_or_else(|| SimError::ChildDied("no response after one restart".into())))
    }

    /// Kill the sidecar child and wait for it to exit.
    ///
    /// # Errors
    ///
    /// [`SimError::Spawn`] if waiting on the killed child fails.
    pub async fn shutdown(&mut self) -> Result<(), SimError> {
        self.kill_process().await;
        Ok(())
    }

    /// Process id of the running sidecar, for diagnostics and tests.
    #[must_use]
    pub fn pid(&self) -> Option<u32> {
        self.process.as_ref().and_then(|p| p.child.id())
    }
}

// ---- internals -------------------------------------------------------

impl SimulatorService {
    fn begin_request(&mut self) -> u64 {
        self.next_id += 1;
        self.next_id
    }

    /// Resolve the node binary:
    /// 1. explicit `config.node_path`
    /// 2. `BG_SIM_NODE_PATH` env override
    /// 3. bundled AppImage node (`$APPDIR/usr/lib/battlegrounds-tracker/sidecar/node`)
    /// 4. system `node` on `PATH`
    /// 5. common desktop-launcher-hidden paths (Linuxbrew, nvm, Volta, fnm)
    /// 6. PenguinStone's auto-downloaded portable Node (`~/.cache/battlegrounds-tracker/node/bin/node`)
    fn resolve_node(&self) -> Result<PathBuf, SimError> {
        if let Some(configured) = self.config.node_path.as_ref() {
            if configured.is_file() {
                return Ok(configured.clone());
            }
            return Err(SimError::NodeNotFound);
        }
        if let Ok(from_env) = env::var("BG_SIM_NODE_PATH") {
            let candidate = PathBuf::from(from_env);
            if candidate.is_file() {
                return Ok(candidate);
            }
            return Err(SimError::NodeNotFound);
        }
        Self::find_available_node().ok_or(SimError::NodeNotFound)
    }

    /// Locate an already-installed or auto-cached `node` executable without spawning anything.
    #[must_use]
    pub fn find_available_node() -> Option<PathBuf> {
        if let Some(appdir) = env::var_os("APPDIR").filter(|v| !v.is_empty()) {
            let bundled = PathBuf::from(appdir)
                .join(APPDIR_SIDECAR_SUBPATH)
                .join("node");
            if bundled.is_file() {
                return Some(bundled);
            }
        }
        if let Some(p) = search_path("node") {
            return Some(p);
        }
        // Desktop-launcher-hidden Node locations (Homebrew on Bazzite/Silverblue, nvm, Volta, fnm)
        let mut extras = vec![PathBuf::from("/home/linuxbrew/.linuxbrew/bin/node")];
        if let Some(home) = env::var_os("HOME").map(PathBuf::from) {
            extras.push(home.join(".nvm/current/bin/node"));
            extras.push(home.join(".volta/bin/node"));
            extras.push(home.join(".local/share/fnm/aliases/default/bin/node"));
        }
        if let Some(cached) = Self::portable_node_path() {
            extras.push(cached);
        }
        extras.into_iter().find(|p| p.is_file())
    }

    /// Location of PenguinStone's auto-downloaded portable Node.js binary
    /// (`~/.cache/battlegrounds-tracker/node/bin/node`), used automatically on
    /// SteamOS / Steam Deck / immutable Linux distros without system Node.js.
    #[must_use]
    pub fn portable_node_path() -> Option<PathBuf> {
        let base = env::var_os("XDG_CACHE_HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .or_else(|| env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))?;
        Some(base.join("battlegrounds-tracker/node/bin/node"))
    }

    /// Ensure a usable `node` binary exists for the Battlegrounds combat simulator.
    ///
    /// No-op when system/Homebrew/AppImage/cached Node.js is already present or
    /// `BGT_AUTO_NODE=0` is set. Otherwise downloads the official Node.js 22 LTS
    /// Linux x64 binary once into `~/.cache/battlegrounds-tracker/node/bin/node`
    /// so SteamOS / Steam Deck / Bazzite users get Combat Odds with zero setup.
    pub async fn ensure_node_available() {
        if env::var("BGT_AUTO_NODE").is_ok_and(|v| v == "0") {
            return;
        }
        if env::var_os("BG_SIM_NODE_PATH").is_some() || Self::find_available_node().is_some() {
            return;
        }
        #[cfg(not(all(target_os = "linux", target_arch = "x86_64")))]
        {
            return;
        }
        #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
        {
            const NODE_VER: &str = "v22.14.0";
            let Some(dest_bin) = Self::portable_node_path() else {
                return;
            };
            let Some(node_root) = dest_bin.parent().and_then(Path::parent) else {
                return;
            };
            if let Err(e) = std::fs::create_dir_all(node_root) {
                warn!("Portable Node.js: could not create {}: {e}", node_root.display());
                return;
            }
            let url = format!(
                "https://nodejs.org/dist/{NODE_VER}/node-{NODE_VER}-linux-x64.tar.xz"
            );
            info!(
                "No system Node.js found — downloading portable Node.js {NODE_VER} for Battlegrounds combat odds..."
            );
            let client = match reqwest::Client::builder()
                .timeout(Duration::from_secs(180))
                .build()
            {
                Ok(c) => c,
                Err(e) => {
                    warn!("Portable Node.js: HTTP client error: {e}");
                    return;
                }
            };
            let bytes = match client.get(&url).send().await {
                Ok(resp) if resp.status().is_success() => match resp.bytes().await {
                    Ok(b) => b,
                    Err(e) => {
                        warn!("Portable Node.js: download read failed: {e}");
                        return;
                    }
                },
                Ok(resp) => {
                    warn!("Portable Node.js: HTTP {} from {url}", resp.status());
                    return;
                }
                Err(e) => {
                    warn!("Portable Node.js: download failed (offline?): {e}");
                    return;
                }
            };

            let archive = node_root.join("node.tar.xz.part");
            if let Err(e) = std::fs::write(&archive, &bytes) {
                warn!("Portable Node.js: failed to write temp archive: {e}");
                return;
            }

            // Extract ONLY the `bin/node` executable (no npm/docs/headers)
            let member = format!("node-{NODE_VER}-linux-x64/bin/node");
            let status = Command::new("tar")
                .args([
                    "-xJf",
                    &archive.to_string_lossy(),
                    "-C",
                    &node_root.to_string_lossy(),
                    "--strip-components=1",
                    &member,
                ])
                .status()
                .await;
            let _ = std::fs::remove_file(&archive);

            match status {
                Ok(s) if s.success() && dest_bin.is_file() => {
                    #[cfg(unix)]
                    {
                        use std::os::unix::fs::PermissionsExt;
                        let _ = std::fs::set_permissions(
                            &dest_bin,
                            std::fs::Permissions::from_mode(0o755),
                        );
                    }
                    info!(
                        "Portable Node.js {NODE_VER} installed at {} — combat odds ready!",
                        dest_bin.display()
                    );
                }
                Ok(s) => warn!("Portable Node.js: tar exited with {s}"),
                Err(e) => warn!("Portable Node.js: tar extraction failed: {e}"),
            }
        }
    }

    async fn spawn(&mut self) -> Result<(), SimError> {
        let node = self.resolve_node()?;
        let script = self.config.sidecar_dir.join("server.mjs");
        if !script.is_file() {
            return Err(SimError::SidecarMissing(script));
        }
        let mut command = Command::new(node);
        command
            .arg(&script)
            .current_dir(&self.config.sidecar_dir)
            .env("BG_SIM_WORKERS", self.config.workers.to_string())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        info!(
            "spawning simulator sidecar (workers={})",
            self.config.workers
        );
        let mut child = command.spawn().map_err(|e| {
            SimError::Spawn(if e.kind() == std::io::ErrorKind::NotFound {
                std::io::Error::new(e.kind(), "node binary not found")
            } else {
                e
            })
        })?;
        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| SimError::Protocol("sidecar stdin pipe missing".into()))?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| SimError::Protocol("sidecar stdout pipe missing".into()))?;
        stderr_to_logs(child.stderr.take());
        let mut process = SidecarProcess {
            child,
            stdin,
            stdout: BufReader::new(stdout),
        };
        self.wait_ready(&mut process).await?;
        self.process = Some(process);
        Ok(())
    }

    async fn wait_ready(&self, process: &mut SidecarProcess) -> Result<(), SimError> {
        let mut line = String::new();
        let read = time::timeout(READY_TIMEOUT, process.stdout.read_line(&mut line)).await;
        let n = read.map_err(|_| SimError::StartupTimeout)?;
        let n = n.map_err(|e| SimError::ChildDied(format!("stdout closed: {e}")))?;
        if n == 0 {
            return Err(SimError::ChildDied(
                "no ready line (EOF before ready)".into(),
            ));
        }
        let ready: serde_json::Value = serde_json::from_str(line.trim())
            .map_err(|e| SimError::Protocol(format!("bad ready line: {e}")))?;
        if ready.get("ready").and_then(serde_json::Value::as_bool) != Some(true) {
            return Err(SimError::Protocol(format!("not a ready line: {line}")));
        }
        info!("sidecar ready: {}", ready);
        Ok(())
    }

    async fn send(&mut self, line: &str) -> Result<(), SimError> {
        let process = self
            .process
            .as_mut()
            .ok_or_else(|| SimError::ChildDied("not running".into()))?;
        process
            .stdin
            .write_all(line.as_bytes())
            .await
            .map_err(|e| SimError::ChildDied(format!("stdin write failed: {e}")))?;
        process
            .stdin
            .flush()
            .await
            .map_err(|e| SimError::ChildDied(format!("stdin flush failed: {e}")))?;
        Ok(())
    }

    /// Read response lines (ignoring `"partial"` ones) until the final
    /// `"result"` or `"error"` for the given request id. Every readline is
    /// bounded by the configured timeout; on timeout the child is killed so
    /// a subsequent request starts from a fresh sidecar.
    async fn await_response(&mut self, id: u64) -> Result<serde_json::Value, SimError> {
        let timeout = self.config.read_timeout;
        let process = self
            .process
            .as_mut()
            .ok_or_else(|| SimError::ChildDied("not running".into()))?;
        loop {
            let mut line = String::new();
            let read = time::timeout(timeout, process.stdout.read_line(&mut line)).await;
            match read {
                Err(_elapsed) => {
                    self.kill_process().await;
                    return Err(SimError::Timeout);
                }
                Ok(Err(e)) => {
                    self.kill_process().await;
                    return Err(SimError::ChildDied(format!("stdout read failed: {e}")));
                }
                Ok(Ok(0)) => {
                    self.kill_process().await;
                    return Err(SimError::ChildDied("stdout EOF".into()));
                }
                Ok(Ok(_n)) => {}
            }
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            let value: serde_json::Value = match serde_json::from_str(trimmed) {
                Ok(v) => v,
                Err(e) => {
                    warn!("discarding malformed sidecar line: {trimmed} ({e})");
                    continue;
                }
            };
            if value.get("partial").is_some() {
                debug!("ignoring partial result for request {id}");
                continue;
            }
            let line_id = value.get("id").and_then(serde_json::Value::as_u64);
            if line_id != Some(id) {
                debug!("ignoring line for stale/foreign id {line_id:?} (expecting {id})");
                continue;
            }
            if let Some(err) = value.get("error").and_then(serde_json::Value::as_str) {
                return Err(SimError::Sidecar(err.to_string()));
            }
            if let Some(_result) = value.get("result") {
                return Ok(value["result"].clone());
            }
            debug!("ignoring unrecognized sidecar line: {trimmed}");
        }
    }

    async fn kill_process(&mut self) {
        if let Some(mut process) = self.process.take() {
            debug!("killing simulator sidecar");
            let _ = process.child.kill().await;
            let _ = process.child.wait().await;
        }
    }

    /// Quietly checks npm for a newer `@firestone-hs/simulate-bgs-battle` version
    /// and updates `sidecar/node_modules` in the background (when writable & npm is
    /// available). Skipped inside read-only AppImages (which auto-update via GitHub
    /// Releases instead) or when `BGT_AUTO_UPDATE_SIM=0`.
    pub async fn auto_update_if_writable(force: bool) {
        if env::var_os("APPDIR").is_some()
            || env::var("BGT_AUTO_UPDATE_SIM").is_ok_and(|v| v == "0")
        {
            return;
        }
        let sidecar_dir = SimulatorConfig::default().sidecar_dir;
        let pkg_json = sidecar_dir.join("package.json");
        if !pkg_json.is_file() {
            return;
        }
        if std::fs::metadata(&pkg_json)
            .map(|m| m.permissions().readonly())
            .unwrap_or(true)
        {
            return;
        }
        let Some(npm) = search_path("npm") else {
            debug!("Simulator auto-update skipped: npm not found on PATH");
            return;
        };

        let installed_pkg = sidecar_dir
            .join("node_modules/@firestone-hs/simulate-bgs-battle/package.json");
        let installed_ver = std::fs::read_to_string(&installed_pkg)
            .ok()
            .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
            .and_then(|v| v.get("version").and_then(|x| x.as_str()).map(String::from));

        let stamp_path = env::var_os("HOME")
            .map(|h| PathBuf::from(h).join("bglnx-tracker/sim_update_check"));
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);

        // Unless forced by a new Hearthstone patch or missing node_modules, check at most daily.
        if !force && installed_ver.is_some() {
            if let Some(ref sp) = stamp_path
                && let Ok(txt) = std::fs::read_to_string(sp)
                && let Ok(last) = txt.trim().parse::<u64>()
                && now.saturating_sub(last) < 24 * 3600
            {
                return;
            }
        }

        let Ok(client) = reqwest::Client::builder()
            .timeout(Duration::from_secs(4))
            .user_agent("PenguinStone-SimUpdater")
            .build()
        else {
            return;
        };
        let Ok(resp) = client
            .get("https://registry.npmjs.org/@firestone-hs%2Fsimulate-bgs-battle/latest")
            .send()
            .await
        else {
            debug!("Simulator auto-update check skipped (offline/timeout)");
            return;
        };
        if !resp.status().is_success() {
            return;
        }
        let Ok(meta) = resp.json::<serde_json::Value>().await else {
            return;
        };
        let Some(latest) = meta.get("version").and_then(|v| v.as_str()) else {
            return;
        };

        if let Some(ref sp) = stamp_path {
            if let Some(parent) = sp.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let _ = std::fs::write(sp, now.to_string());
        }

        if installed_ver.as_deref() == Some(latest) {
            debug!("Simulator already on latest @firestone-hs/simulate-bgs-battle@{latest}");
            return;
        }

        info!(
            "Updating BG combat simulator in background: {:?} -> {}",
            installed_ver.as_deref().unwrap_or("not installed"),
            latest
        );
        let spec = format!("@firestone-hs/simulate-bgs-battle@{latest}");
        let status = Command::new(&npm)
            .args(["install", "--no-audit", "--no-fund", "--no-save", &spec])
            .current_dir(&sidecar_dir)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .await;
        match status {
            Ok(s) if s.success() => {
                info!("BG combat simulator auto-updated to {spec}");
            }
            Ok(s) => {
                debug!("Simulator auto-update exited with {s}");
            }
            Err(e) => {
                debug!("Simulator auto-update failed to spawn npm: {e}");
            }
        }
    }

    /// Ensures the Firestone card database (`firestone-cards.json`) required by
    /// `sidecar/server.mjs` exists in `${XDG_CACHE_HOME:-$HOME/.cache}/battlegrounds-tracker/`
    /// and stays fresh across Hearthstone patches. Runs silently in the background
    /// for both source installs and AppImages.
    pub async fn ensure_firestone_cards(force: bool) {
        if env::var("BGT_AUTO_UPDATE_SIM").is_ok_and(|v| v == "0") {
            return;
        }
        let cache_dir = env::var_os("XDG_CACHE_HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .or_else(|| env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))
            .map(|base| base.join("battlegrounds-tracker"));
        let Some(cache_dir) = cache_dir else {
            return;
        };
        let target = cache_dir.join("firestone-cards.json");

        // Skip download if the cache file is already present and younger than 7 days,
        // unless a new Hearthstone patch was just detected (`force == true`).
        if !force
            && let Ok(meta) = std::fs::metadata(&target)
            && meta.len() > 100_000
            && let Ok(modified) = meta.modified()
            && let Ok(age) = modified.elapsed()
            && age < Duration::from_secs(7 * 24 * 3600)
        {
            return;
        }

        // If running from an AppImage with a bundled file and no new patch forced,
        // avoid an unnecessary download until the bundled copy ages out or a patch hits.
        let bundled = SimulatorConfig::default()
            .sidecar_dir
            .join("firestone-cards.json");
        if !force
            && !target.is_file()
            && let Ok(meta) = std::fs::metadata(&bundled)
            && meta.len() > 100_000
            && let Ok(modified) = meta.modified()
            && let Ok(age) = modified.elapsed()
            && age < Duration::from_secs(7 * 24 * 3600)
        {
            return;
        }

        let Ok(client) = reqwest::Client::builder()
            .timeout(Duration::from_secs(30))
            .user_agent("PenguinStone-SimCards")
            .build()
        else {
            return;
        };
        info!(
            "Downloading simulator card database to {} (force={})",
            target.display(),
            force
        );
        let Ok(resp) = client
            .get("https://static.zerotoheroes.com/data/cards/cards_enUS.gz.json")
            .send()
            .await
        else {
            debug!("Firestone card DB download skipped (offline/timeout)");
            return;
        };
        if !resp.status().is_success() {
            debug!("Firestone card DB download returned {}", resp.status());
            return;
        }
        let Ok(bytes) = resp.bytes().await else {
            return;
        };
        if bytes.len() < 1024 {
            return;
        }
        if std::fs::create_dir_all(&cache_dir).is_err() {
            return;
        }

        let tmp_raw = cache_dir.join("firestone-cards.raw.tmp");
        let tmp_json = cache_dir.join("firestone-cards.json.tmp");
        if std::fs::write(&tmp_raw, &bytes).is_err() {
            return;
        }

        // CloudFront normally serves plain JSON at this URL, but transparently
        // decompress if raw gzip bytes (magic 0x1f 0x8b) were returned.
        let is_gzip = bytes.len() >= 2 && bytes[0] == 0x1f && bytes[1] == 0x8b;
        let ready = if is_gzip {
            if let Some(gzip) = search_path("gzip") {
                match Command::new(gzip)
                    .args(["-dc"])
                    .arg(&tmp_raw)
                    .stdin(Stdio::null())
                    .stderr(Stdio::null())
                    .output()
                    .await
                {
                    Ok(out) if out.status.success() && out.stdout.len() > 100_000 => {
                        std::fs::write(&tmp_json, &out.stdout).is_ok()
                    }
                    _ => false,
                }
            } else if let Some(node) = Self::find_available_node() {
                Command::new(node)
                    .args([
                        "-e",
                        "const z=require('zlib'),fs=require('fs');fs.writeFileSync(process.argv[2],z.gunzipSync(fs.readFileSync(process.argv[1])))",
                    ])
                    .arg(&tmp_raw)
                    .arg(&tmp_json)
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status()
                    .await
                    .is_ok_and(|s| s.success())
            } else {
                false
            }
        } else {
            std::fs::rename(&tmp_raw, &tmp_json).is_ok()
        };
        let _ = std::fs::remove_file(&tmp_raw);
        if !ready {
            let _ = std::fs::remove_file(&tmp_json);
            warn!("Failed to prepare firestone-cards.json");
            return;
        }

        // Quick sanity check that the payload looks like a JSON array/object.
        let valid = std::fs::File::open(&tmp_json)
            .and_then(|mut f| {
                use std::io::Read;
                let mut head = [0u8; 64];
                let n = f.read(&mut head)?;
                let s = std::str::from_utf8(&head[..n]).unwrap_or("").trim_start();
                let len = f.metadata()?.len();
                Ok(len > 100_000 && (s.starts_with('[') || s.starts_with('{')))
            })
            .unwrap_or(false);

        if valid && std::fs::rename(&tmp_json, &target).is_ok() {
            info!("Simulator card database updated at {}", target.display());
        } else {
            let _ = std::fs::remove_file(&tmp_json);
            warn!("Downloaded firestone-cards.json failed validation");
        }
    }
}

fn parse_outcome(value: &serde_json::Value) -> Result<SimOutcome, SimError> {
    serde_json::from_value(value.clone())
        .map_err(|e| SimError::Protocol(format!("result does not match SimOutcome: {e}")))
}

/// Search `PATH` for an executable file named `name`.
fn search_path(name: &str) -> Option<PathBuf> {
    let path_var = env::var_os("PATH")?;
    for dir in env::split_paths(&path_var) {
        let candidate = dir.join(name);
        if is_executable_file(&candidate) {
            return Some(candidate);
        }
    }
    None
}

fn is_executable_file(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    let Ok(meta) = std::fs::metadata(path) else {
        return false;
    };
    meta.is_file() && meta.permissions().mode() & 0o111 != 0
}

/// Route sidecar stderr into tracing instead of the terminal, so library
/// noise can never corrupt our stdout parsing or clutter the UI.
fn stderr_to_logs(stderr: Option<ChildStderr>) {
    let Some(mut stderr) = stderr else {
        return;
    };
    tokio::spawn(async move {
        let mut buf = vec![0u8; 4096];
        loop {
            match stderr.read(&mut buf).await {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    let text = String::from_utf8_lossy(&buf[..n]);
                    for line in text.lines() {
                        if !line.trim().is_empty() {
                            debug!("[sidecar stderr] {line}");
                        }
                    }
                }
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write as _;

    // ---- sidecar dir resolution (step 4) ----------------------------------

    const MANIFEST: &str = "/repo";

    #[test]
    fn sidecar_dir_env_override_wins() {
        let dir = resolve_sidecar_dir(
            Some(OsStr::new("/opt/custom-sidecar")),
            Some(OsStr::new("/tmp/appdir")),
            Path::new(MANIFEST),
        );
        assert_eq!(dir, PathBuf::from("/opt/custom-sidecar"));
    }

    #[test]
    fn sidecar_dir_appdir_layout_used_when_no_override() {
        let dir = resolve_sidecar_dir(
            None,
            Some(OsStr::new("/tmp/.mount-app")),
            Path::new(MANIFEST),
        );
        assert_eq!(
            dir,
            PathBuf::from("/tmp/.mount-app").join(APPDIR_SIDECAR_SUBPATH)
        );
    }

    #[test]
    fn sidecar_dir_falls_back_to_manifest() {
        let dir = resolve_sidecar_dir(None, None, Path::new(MANIFEST));
        assert_eq!(dir, PathBuf::from(MANIFEST).join("sidecar"));
    }

    #[test]
    fn sidecar_dir_empty_env_values_ignored() {
        // Empty/unset overrides must not shadow later candidates.
        let dir = resolve_sidecar_dir(
            Some(OsStr::new("")),
            Some(OsStr::new("")),
            Path::new(MANIFEST),
        );
        assert_eq!(dir, PathBuf::from(MANIFEST).join("sidecar"));

        let dir = resolve_sidecar_dir(
            Some(OsStr::new("")),
            Some(OsStr::new("/a")),
            Path::new(MANIFEST),
        );
        assert_eq!(dir, PathBuf::from("/a").join(APPDIR_SIDECAR_SUBPATH));
    }

    /// A fast mock sidecar: echoes a ready line, then answers every request
    /// with a protocol-shaped response (pong for ping, a canned outcome for
    /// simulate). Plain shell, so these tests run without node.
    const MOCK_OK: &str = r#"#!/bin/sh
printf '{"ready":true,"simulator":"mock","workers":1}\n'
while IFS= read -r line; do
  id=$(printf '%s' "$line" | sed -n 's/.*"id":\([0-9]*\).*/\1/p')
  if printf '%s' "$line" | grep -q '"op":"ping"'; then
    printf '{"id":%s,"result":"pong"}\n' "$id"
  else
    printf '{"id":%s,"result":{"won":8,"tied":2,"lost":0,"wonPercent":80,"tiedPercent":20,"lostPercent":0}}\n' "$id"
  fi
done
"#;

    /// A mock that never answers anything (hangs, like a stuck trial).
    const MOCK_SILENT: &str = r#"#!/bin/sh
printf '{"ready":true,"simulator":"mock","workers":1}\n'
sleep 120
"#;

    /// A mock that answers one request, logs its pid, then exits — simulating
    /// a crash. A respawn appends a second pid to the same pidfile.
    const MOCK_DIE_AFTER_ONE: &str = r#"#!/bin/sh
printf '{"ready":true,"simulator":"mock","workers":1}\n'
echo $$ >> "$MOCK_PIDFILE"
if IFS= read -r line; then
  id=$(printf '%s' "$line" | sed -n 's/.*"id":\([0-9]*\).*/\1/p')
  printf '{"id":%s,"result":"pong"}\n' "$id"
fi
exit 0
"#;

    fn write_mock(dir: &Path, content: &str) {
        let path = dir.join("server.mjs");
        let mut f = std::fs::File::create(&path).expect("create mock script");
        f.write_all(content.as_bytes()).expect("write mock script");
    }

    fn service_with(node: &str, dir: &Path, timeout_ms: u64) -> SimulatorService {
        SimulatorService::new(SimulatorConfig {
            node_path: Some(node.into()),
            sidecar_dir: dir.to_path_buf(),
            workers: 1,
            read_timeout: Duration::from_millis(timeout_ms),
            max_duration_ms: DEFAULT_MAX_DURATION_MS,
        })
    }

    fn temp_dir(name: &str) -> tempfile::TempDir {
        tempfile::Builder::new()
            .prefix(name)
            .tempdir()
            .expect("temp dir")
    }

    const SAMPLE_INPUT: &str = r#"{"gameState":{"currentTurn":10}}"#;

    #[tokio::test]
    async fn ping_roundtrip() {
        let dir = temp_dir("t2a-ok");
        write_mock(dir.path(), MOCK_OK);
        let mut svc = service_with("/bin/sh", dir.path(), 2_000);
        svc.ping().await.expect("ping");
    }

    #[tokio::test]
    async fn simulate_returns_outcome() {
        let dir = temp_dir("t2a-outcome");
        write_mock(dir.path(), MOCK_OK);
        let mut svc = service_with("/bin/sh", dir.path(), 2_000);
        let input: serde_json::Value = serde_json::from_str(SAMPLE_INPUT).unwrap();
        let outcome = svc.simulate(input, 10).await.expect("simulate");
        assert_eq!(outcome.won, 8);
        assert!((outcome.won_percent - 80.0).abs() < f64::EPSILON);
    }

    /// ACC2 rerun semantics: the sidecar answers one job at a time and tags
    /// every response with its request id; a result for a superseded id is
    /// ignored, so only the LATEST simulation's outcome can update the view
    /// even when overlapping requests were made.
    #[tokio::test]
    async fn stale_id_results_are_ignored_latest_id_wins() {
        let dir = temp_dir("t2a-stale");
        write_mock(dir.path(), MOCK_STALE_THEN_OK);
        let mut svc = service_with("/bin/sh", dir.path(), 2_000);
        let input: serde_json::Value = serde_json::from_str(SAMPLE_INPUT).unwrap();

        // Two overlapping request ids (first still "in flight" conceptually
        // when the second is issued): each must return ITS OWN result, never
        // the stale one.
        let first = svc.simulate(input.clone(), 10).await.expect("first");
        assert_eq!(first.won, 7, "stale result for a foreign id leaked in");
        let second = svc.simulate(input, 10).await.expect("second");
        assert_eq!(second.won, 7, "stale id +1 result must not be adopted");
        assert_eq!(second.lost, 2, "lost=100% stale result must not be adopted");
    }

    #[tokio::test]
    async fn timeout_surfaces_as_timeout_error() {
        let dir = temp_dir("t2a-slow");
        write_mock(dir.path(), MOCK_SILENT);
        let mut svc = service_with("/bin/sh", dir.path(), 200);
        let input: serde_json::Value = serde_json::from_str(SAMPLE_INPUT).unwrap();
        let err = svc.simulate(input, 10).await.expect_err("must time out");
        assert!(
            matches!(err, SimError::Timeout | SimError::ChildDied(_)),
            "unexpected error: {err:?}"
        );
    }

    #[tokio::test]
    async fn respawn_after_child_death() {
        let dir = temp_dir("t2a-crash");
        write_mock(dir.path(), MOCK_DIE_AFTER_ONE);
        let pidfile_path = std::env::temp_dir().join(format!("t2a-pids-{}", std::process::id()));
        std::fs::remove_file(&pidfile_path).ok();
        unsafe {
            std::env::set_var("MOCK_PIDFILE", pidfile_path.to_str().expect("pidfile utf8"));
        }
        let mut svc = service_with("/bin/sh", dir.path(), 2_000);
        svc.ping().await.expect("first ping");
        // The mock exited after answering; a second request must go through a
        // fresh spawn and still succeed.
        svc.ping().await.expect("second ping after crash");
        let pids = std::fs::read_to_string(&pidfile_path).expect("pidfile");
        let lines: Vec<&str> = pids.lines().filter(|l| !l.is_empty()).collect();
        assert_eq!(lines.len(), 2, "expected exactly one respawn, pids: {pids}");
        assert_ne!(lines[0], lines[1], "respawn reused the dead pid");
        std::fs::remove_file(&pidfile_path).ok();
    }

    /// A mock that answers every request with TWO result lines: first a
    /// stale/foreign id (id+1, never our request id), then the real one —
    /// proving await_response ignores responses superseded by id and only
    /// the requested id's result surfaces (ACC2 rerun-overlap semantics:
    /// with the job-serializing mutex + id-tagged responses, only the
    /// latest simulation's result can reach the viewmodel).
    const MOCK_STALE_THEN_OK: &str = r#"#!/bin/sh
printf '{"ready":true,"simulator":"mock","workers":1}\n'
while IFS= read -r line; do
  id=$(printf '%s' "$line" | sed -n 's/.*"id":\([0-9]*\).*/\1/p')
  stale=$((id + 1))
  printf '{"id":%s,"result":{"won":0,"tied":0,"lost":10,"wonPercent":0,"tiedPercent":0,"lostPercent":100}}\n' "$stale"
  printf '{"id":%s,"result":{"won":7,"tied":1,"lost":2,"wonPercent":70,"tiedPercent":10,"lostPercent":20}}\n' "$id"
done
"#;

    /// Verify the child was reaped and no orphan process survives the
    /// `SimulatorService` drop — the /proc scan skips zombies (empty cmdline),
    /// which are dead by definition.
    async fn assert_process_gone(pid: u32) {
        let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
        loop {
            let stat = std::fs::read_to_string(format!("/proc/{pid}/stat"));
            match stat {
                Err(_) => return, // reaped & gone
                Ok(stat) => {
                    let state = stat.split(' ').nth(2).unwrap_or("");
                    // SIGKILL takes a moment to land; zombies are dead.
                    if matches!(state, "Z" | "X") {
                        return;
                    }
                    assert!(
                        tokio::time::Instant::now() < deadline,
                        "child pid {pid} still running after drop (state {state})"
                    );
                }
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }

    #[tokio::test]
    async fn drop_kills_the_child() {
        let dir = temp_dir("t2a-drop");
        write_mock(dir.path(), MOCK_OK);
        let pid = {
            let mut svc = service_with("/bin/sh", dir.path(), 2_000);
            svc.ensure_running().await.expect("spawn");
            let pid = svc.pid().expect("child pid");
            svc.ping().await.expect("ping before drop");
            pid
        };
        assert_process_gone(pid).await;
    }

    #[tokio::test]
    async fn missing_node_is_typed_error() {
        let dir = temp_dir("t2a-nonode");
        write_mock(dir.path(), MOCK_OK);
        let mut svc = service_with("/nonexistent/battlegrounds-mock-node", dir.path(), 2_000);
        let err = svc.ping().await.expect_err("must fail");
        assert!(matches!(err, SimError::NodeNotFound), "unexpected: {err:?}");
    }

    #[tokio::test]
    async fn missing_script_is_typed_error() {
        let dir = temp_dir("t2a-noscript");
        let mut svc = service_with("/bin/sh", dir.path(), 2_000);
        let err = svc.ping().await.expect_err("must fail");
        assert!(
            matches!(err, SimError::SidecarMissing(_)),
            "unexpected: {err:?}"
        );
    }

    // ---- real-sidecar contract tests -------------------------------------
    //
    // These run the actual node sidecar and need: (a) node on PATH,
    // (b) a cached card DB file. Both are checked at runtime; when either is
    // missing the test skips with a message so CI without node/cards stays
    // green.

    fn find_cached_cards_file() -> Option<PathBuf> {
        if let Some(path) = env::var_os("BG_SIM_CARDS_FILE") {
            let p = PathBuf::from(path);
            return if p.is_file() { Some(p) } else { None };
        }
        let xdg = env::var_os("XDG_CACHE_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(env::var_os("HOME").expect("HOME")).join(".cache"));
        let candidate = xdg
            .join("battlegrounds-tracker")
            .join("firestone-cards.json");
        candidate.is_file().then_some(candidate)
    }

    fn node_in_path() -> Option<PathBuf> {
        search_path("node")
    }

    /// Small board fixture: 2 v 1 minions, valid cardIds, ~0.7 s cold start.
    fn contract_input() -> serde_json::Value {
        serde_json::json!({
            "playerBoard": {
                "player": {
                    "cardId": "TB_BaconShop_HERO_11",
                    "hpLeft": 30,
                    "tavernTier": 3,
                    "heroPowers": [],
                    "questEntities": [],
                    "friendly": true,
                    "entityId": 4
                },
                "board": [
                    {"entityId": 10, "cardId": "BG_UNG_073", "attack": 4, "health": 5, "taunt": false},
                    {"entityId": 11, "cardId": "BG23_000", "attack": 2, "health": 3}
                ]
            },
            "opponentBoard": {
                "player": {
                    "cardId": "TB_BaconShop_HERO_22",
                    "hpLeft": 25,
                    "tavernTier": 2,
                    "heroPowers": [],
                    "questEntities": [],
                    "friendly": false,
                    "entityId": 5
                },
                "board": [
                    {"entityId": 20, "cardId": "BG_UNG_073", "attack": 1, "health": 7, "taunt": true}
                ]
            },
            "gameState": {"currentTurn": 10}
        })
    }

    async fn contract_service() -> Option<SimulatorService> {
        let node = match node_in_path() {
            Some(n) => n,
            None => {
                skip_test();
                return None;
            }
        };
        if find_cached_cards_file().is_none() {
            skip_test();
            return None;
        }
        Some(SimulatorService::new(SimulatorConfig {
            node_path: Some(node),
            sidecar_dir: PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("sidecar"),
            workers: 2,
            read_timeout: DEFAULT_READ_TIMEOUT,
            max_duration_ms: DEFAULT_MAX_DURATION_MS,
        }))
    }

    fn skip_test() {
        eprintln!(
            "skipping contract test: node or cached card DB unavailable \
             (set BG_SIM_CARDS_FILE to enable)"
        );
    }

    #[tokio::test]
    async fn contract_ping_pong() {
        let Some(mut svc) = contract_service().await else {
            return;
        };
        svc.ping().await.expect("ping against real sidecar");
    }

    #[tokio::test]
    async fn contract_simulate_small_board() {
        let Some(mut svc) = contract_service().await else {
            return;
        };
        let outcome = svc
            .simulate(contract_input(), 2_000)
            .await
            .expect("simulate against real sidecar");
        let trials = outcome.trials();
        assert!(trials > 0, "no trials ran: {outcome:?}");
        assert!(trials <= 2_000, "more trials than requested");
        let sum = outcome.won_percent + outcome.tied_percent + outcome.lost_percent;
        assert!(
            (sum - 100.0).abs() < 0.3,
            "percentages must sum to ~100, got {sum}"
        );
    }

    #[tokio::test]
    async fn contract_unknown_card_errors() {
        let Some(mut svc) = contract_service().await else {
            return;
        };
        let mut input = contract_input();
        input["playerBoard"]["board"][0]["cardId"] = serde_json::Value::from("NOT_A_REAL_CARD");
        let err = match svc.simulate(input, 100).await {
            Err(e) => e,
            Ok(outcome) => panic!("unknown card must not simulate silently: {outcome:?}"),
        };
        assert!(
            matches!(err, SimError::Sidecar(ref m) if m.contains("unknown card")),
            "unexpected error: {err:?}"
        );
    }

    #[tokio::test]
    async fn contract_drop_kills_node() {
        let Some(mut svc) = contract_service().await else {
            return;
        };
        svc.ensure_running().await.expect("spawn");
        let pid = svc.pid().expect("pid");
        drop(svc);
        assert_process_gone(pid).await;
    }
}
