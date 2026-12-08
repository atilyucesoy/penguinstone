//! Self-update from GitHub Releases.
//!
//! When running as an AppImage (`$APPIMAGE` is set), the tracker checks
//! the repo's latest release shortly after start and every few hours. If
//! the release is newer than this build, its `.AppImage` asset is
//! downloaded next to the running file and swapped in. The running copy
//! keeps working (Linux keeps the old file open); the new version starts
//! next time. A desktop notification says so.
//!
//! Disable with `BGT_AUTO_UPDATE=0`. The repo can be changed at build time
//! with `BGT_UPDATE_REPO=owner/name`.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::Deserialize;
use tracing::{debug, info, warn};

/// Repository whose releases are checked.
pub const UPDATE_REPO: &str = match option_env!("BGT_UPDATE_REPO") {
    Some(r) => r,
    None => "HeIIKaiser/bg-tracker-linux",
};

/// This build's version.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

fn first_check_delay() -> Duration {
    std::env::var("BGT_UPDATE_DELAY_SECS")
        .ok()
        .and_then(|v| v.parse().ok())
        .map(Duration::from_secs)
        .unwrap_or(Duration::from_secs(20))
}
const CHECK_INTERVAL: Duration = Duration::from_secs(30 * 60);

/// Set once a newer AppImage has been swapped in; the UI then restarts
/// into it at a safe moment (see `main`).
pub static UPDATE_READY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Starts the updated AppImage a moment after this process exits (the app
/// allows one instance). Returns false if that can't be arranged.
pub fn spawn_restart() -> bool {
    let Some(appimage) = std::env::var_os("APPIMAGE") else { return false };
    let mut cmd = std::process::Command::new("sh");
    // Wait until this process is really gone (a second copy started while
    // the first is still shutting down would just hand over to it and
    // exit, leaving nothing running), then start the AppImage.
    cmd.arg("-c")
        .arg("while kill -0 \"$1\" 2>/dev/null; do sleep 0.2; done; sleep 0.3; exec \"$0\"")
        .arg(&appimage)
        .arg(std::process::id().to_string())
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    // Display settings we picked ourselves are picked again by the new copy
    // (a different UI size may have been chosen).
    if std::env::var_os("BGT_ENV_SET").is_some() {
        for v in ["GDK_BACKEND", "GDK_SCALE", "GSK_RENDERER", "BGT_ENV_SET", "BGT_GDK_SCALE_SET"] {
            cmd.env_remove(v);
        }
    }
    if cmd.spawn().is_err() {
        return false;
    }
    // Make sure we do exit even if something holds the main loop up.
    std::thread::spawn(|| {
        std::thread::sleep(std::time::Duration::from_secs(4));
        std::process::exit(0);
    });
    true
}

#[derive(Debug, Deserialize)]
struct Release {
    tag_name: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    assets: Vec<Asset>,
}

#[derive(Debug, Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
    size: u64,
}

/// `major.minor.patch` from "v0.3.1", "0.3.1", "0.3.1-alpha"; pre-release
/// suffixes are ignored.
pub fn parse_version(s: &str) -> Option<(u64, u64, u64)> {
    let s = s.trim().trim_start_matches(['v', 'V']);
    let core = s.split(['-', '+']).next()?;
    let mut it = core.split('.');
    let major = it.next()?.parse().ok()?;
    let minor = it.next().unwrap_or("0").parse().ok()?;
    let patch = it.next().unwrap_or("0").parse().ok()?;
    Some((major, minor, patch))
}

/// True when `remote` is a newer version than `local`.
pub fn is_newer(remote: &str, local: &str) -> bool {
    match (parse_version(remote), parse_version(local)) {
        (Some(r), Some(l)) => r > l,
        _ => false,
    }
}

/// Starts the background update checker (no-op outside an AppImage).
pub fn start() {
    if std::env::var("BGT_AUTO_UPDATE").map(|v| v == "0").unwrap_or(false) {
        info!("Auto-update disabled (BGT_AUTO_UPDATE=0)");
        return;
    }
    let Some(appimage) = std::env::var_os("APPIMAGE").map(PathBuf::from) else {
        debug!("Not running as an AppImage; auto-update off");
        return;
    };
    info!("Auto-update: v{} checking {} releases", VERSION, UPDATE_REPO);
    std::thread::Builder::new()
        .name("updater".into())
        .spawn(move || {
            std::thread::sleep(first_check_delay());
            let rt = match tokio::runtime::Builder::new_current_thread().enable_all().build() {
                Ok(rt) => rt,
                Err(e) => return warn!("Auto-update: no runtime: {}", e),
            };
            let mut installed: Option<String> = None;
            loop {
                match rt.block_on(check_and_install(&appimage, installed.as_deref())) {
                    Ok(Some(v)) => {
                        installed = Some(v);
                        UPDATE_READY.store(true, std::sync::atomic::Ordering::Relaxed);
                    }
                    Ok(None) => {}
                    Err(e) => warn!("Auto-update check failed: {:#}", e),
                }
                std::thread::sleep(CHECK_INTERVAL);
            }
        })
        .ok();
}

/// Returns the version installed, if an update was installed.
async fn check_and_install(appimage: &Path, already: Option<&str>) -> anyhow::Result<Option<String>> {
    let client = reqwest::Client::builder()
        .user_agent(format!("bg-tracker-linux/{}", VERSION))
        .timeout(Duration::from_secs(30))
        .build()?;
    // BGT_UPDATE_API lets tests point at a local fake of the GitHub API.
    let api = std::env::var("BGT_UPDATE_API").unwrap_or_else(|_| "https://api.github.com".into());
    let url = format!("{}/repos/{}/releases/latest", api.trim_end_matches('/'), UPDATE_REPO);
    let resp = client.get(&url).header("Accept", "application/vnd.github+json").send().await?;
    if resp.status() == reqwest::StatusCode::NOT_FOUND {
        debug!("Auto-update: no releases yet (or repo not public)");
        return Ok(None);
    }
    let release: Release = resp.error_for_status()?.json().await?;
    if release.draft || release.prerelease {
        return Ok(None);
    }
    let newest = release.tag_name.trim_start_matches(['v', 'V']).to_string();
    let baseline = already.unwrap_or(VERSION);
    if !is_newer(&newest, baseline) {
        debug!("Auto-update: up to date (v{} latest v{})", baseline, newest);
        return Ok(None);
    }
    let asset = release
        .assets
        .iter()
        .find(|a| a.name.ends_with(".AppImage"))
        .ok_or_else(|| anyhow::anyhow!("release {} has no .AppImage asset", release.tag_name))?;
    info!("Auto-update: downloading v{} ({} MB)", newest, asset.size / 1_000_000);

    let bytes = client
        .get(&asset.browser_download_url)
        .timeout(Duration::from_secs(600))
        .send()
        .await?
        .error_for_status()?
        .bytes()
        .await?;
    if bytes.len() as u64 != asset.size {
        anyhow::bail!("download size {} != expected {}", bytes.len(), asset.size);
    }
    if !bytes.starts_with(b"\x7fELF") {
        anyhow::bail!("downloaded file is not an AppImage");
    }

    let tmp = appimage.with_extension("AppImage.download");
    {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(&bytes)?;
        f.sync_all()?;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o755))?;
    }
    std::fs::rename(&tmp, appimage)?;
    info!("Auto-update: installed v{} at {}", newest, appimage.display());
    let _ = std::process::Command::new("notify-send")
        .args([
            "--app-name=BG Tracker",
            "BG Tracker updated",
            &format!("Version {} is installed; the tracker restarts into it when you're not in a game.", newest),
        ])
        .spawn();
    Ok(Some(newest))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions() {
        assert_eq!(parse_version("v0.3.1"), Some((0, 3, 1)));
        assert_eq!(parse_version("0.4"), Some((0, 4, 0)));
        assert_eq!(parse_version("1.2.3-alpha.1"), Some((1, 2, 3)));
        assert!(is_newer("v0.3.1", "0.3.0"));
        assert!(is_newer("0.10.0", "0.9.9"));
        assert!(!is_newer("v0.3.0", "0.3.0"));
        assert!(!is_newer("garbage", "0.3.0"));
    }
}
