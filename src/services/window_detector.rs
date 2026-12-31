//! Window detection service for detecting when Hearthstone is running.
//!
//! Scans `/proc/*/cmdline` to find Wine/Proton processes running Hearthstone.exe
//! and emits state change events to control overlay visibility.
//!
//! Also tracks window geometry via X11/XWayland for overlay positioning.

use std::fs;
use std::time::Duration;

use async_channel::{Receiver, Sender};
use tokio::time;
use tracing::{debug, info, trace, warn};

use crate::services::x11_geometry::{WindowGeometry, find_hearthstone_geometry};

/// State of Hearthstone process detection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HearthstoneState {
    /// Hearthstone process is running.
    Running,
    /// Hearthstone process is not running.
    Stopped,
}

/// Events emitted by the WindowDetector when Hearthstone state changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowDetectorEvent {
    /// Hearthstone process started running.
    HearthstoneRunning,
    /// Hearthstone process stopped.
    HearthstoneStopped,
    /// Hearthstone window geometry changed (includes initial detection).
    GeometryChanged(WindowGeometry),
    /// Hearthstone window geometry lost (window closed but process may still run).
    GeometryLost,
}

/// Default polling interval for process detection (2 seconds).
const DEFAULT_POLL_INTERVAL: Duration = Duration::from_secs(2);

/// WindowDetector monitors for Hearthstone process and emits state change events.
pub struct WindowDetector {
    poll_interval: Duration,
}

impl WindowDetector {
    /// Create a new WindowDetector with default polling interval.
    pub fn new() -> Self {
        Self {
            poll_interval: DEFAULT_POLL_INTERVAL,
        }
    }

    /// Create a new WindowDetector with custom polling interval.
    pub fn with_interval(interval: Duration) -> Self {
        Self {
            poll_interval: interval,
        }
    }

    /// Start watching for Hearthstone process and return a channel receiver for events.
    ///
    /// Events are only emitted when state changes (Running -> Stopped or Stopped -> Running).
    /// The initial state is checked immediately on startup.
    pub fn watch(&self) -> Receiver<WindowDetectorEvent> {
        let (tx, rx) = async_channel::unbounded();
        let interval = self.poll_interval;

        tokio::spawn(async move {
            Self::run_detection_loop(tx, interval).await;
        });

        rx
    }

    /// Internal detection loop that polls for Hearthstone process.
    async fn run_detection_loop(tx: Sender<WindowDetectorEvent>, interval: Duration) {
        let mut current_state = HearthstoneState::Stopped;
        let mut current_geometry: Option<WindowGeometry> = None;

        // Initial check
        let initial_running = is_hearthstone_running();
        if initial_running {
            current_state = HearthstoneState::Running;
            info!("Initial state: Hearthstone is running");
            if tx
                .send(WindowDetectorEvent::HearthstoneRunning)
                .await
                .is_err()
            {
                return; // Receiver dropped
            }

            // Try to get initial geometry
            if let Some(geometry) = find_hearthstone_geometry() {
                info!(
                    "Initial geometry: x={}, y={}, {}x{}",
                    geometry.x, geometry.y, geometry.width, geometry.height
                );
                current_geometry = Some(geometry);
                if let Ok(mut gg) = crate::services::mmr::GAME_GEOMETRY.lock() {
                    *gg = Some(geometry);
                }
                if tx
                    .send(WindowDetectorEvent::GeometryChanged(geometry))
                    .await
                    .is_err()
                {
                    return;
                }
            }
        } else {
            info!("Initial state: Hearthstone is not running");
            if tx
                .send(WindowDetectorEvent::HearthstoneStopped)
                .await
                .is_err()
            {
                return;
            }
        }

        // Polling loop
        let mut poll_timer = time::interval(interval);
        poll_timer.tick().await; // Skip first immediate tick (we already checked above)

        loop {
            poll_timer.tick().await;

            let is_running = is_hearthstone_running();
            let new_state = if is_running {
                HearthstoneState::Running
            } else {
                HearthstoneState::Stopped
            };

            // Handle process state change
            if new_state != current_state {
                let event = match new_state {
                    HearthstoneState::Running => {
                        info!("Hearthstone started");
                        WindowDetectorEvent::HearthstoneRunning
                    }
                    HearthstoneState::Stopped => {
                        info!("Hearthstone stopped");
                        // Clear geometry when process stops
                        if current_geometry.is_some() {
                            current_geometry = None;
                            if crate::ui::preview::active_mode()
                                == crate::ui::preview::PreviewMode::Off
                                && let Ok(mut gg) = crate::services::mmr::GAME_GEOMETRY.lock()
                            {
                                *gg = None;
                            }
                            // Send GeometryLost before HearthstoneStopped
                            if tx.send(WindowDetectorEvent::GeometryLost).await.is_err() {
                                break;
                            }
                        }
                        WindowDetectorEvent::HearthstoneStopped
                    }
                };

                if tx.send(event).await.is_err() {
                    break; // Receiver dropped
                }

                current_state = new_state;
            } else {
                trace!("Hearthstone state unchanged: {:?}", current_state);
            }

            // Check geometry if Hearthstone is running
            if current_state == HearthstoneState::Running {
                let new_geometry = find_hearthstone_geometry();

                match (current_geometry, new_geometry) {
                    // Geometry appeared
                    (None, Some(geom)) => {
                        info!(
                            "Geometry detected: x={}, y={}, {}x{}",
                            geom.x, geom.y, geom.width, geom.height
                        );
                        current_geometry = Some(geom);
                        if let Ok(mut gg) = crate::services::mmr::GAME_GEOMETRY.lock() {
                            *gg = Some(geom);
                        }
                        if tx
                            .send(WindowDetectorEvent::GeometryChanged(geom))
                            .await
                            .is_err()
                        {
                            break;
                        }
                    }
                    // Geometry changed
                    (Some(old), Some(new)) if old != new => {
                        debug!(
                            "Geometry changed: x={}, y={}, {}x{}",
                            new.x, new.y, new.width, new.height
                        );
                        current_geometry = Some(new);
                        if let Ok(mut gg) = crate::services::mmr::GAME_GEOMETRY.lock() {
                            *gg = Some(new);
                        }
                        if tx
                            .send(WindowDetectorEvent::GeometryChanged(new))
                            .await
                            .is_err()
                        {
                            break;
                        }
                    }
                    // Geometry lost (window closed but process running)
                    (Some(_), None) => {
                        debug!("Geometry lost (window closed?)");
                        current_geometry = None;
                        if tx.send(WindowDetectorEvent::GeometryLost).await.is_err() {
                            break;
                        }
                    }
                    // No change
                    _ => {}
                }
            }
        }

        debug!("Window detector loop ended");
    }
}

impl Default for WindowDetector {
    fn default() -> Self {
        Self::new()
    }
}

/// Check if Hearthstone is running by scanning /proc/*/cmdline.
///
/// Searches for processes with "Hearthstone.exe" in their command line,
/// which is how Wine/Proton processes appear on Linux.
pub fn is_hearthstone_running() -> bool {
    is_hearthstone_running_in_proc("/proc")
}

/// Does a NUL-separated `/proc/<pid>/cmdline` belong to the game?
///
/// Wine/Proton: `Hearthstone.exe` anywhere. Native port (hearthstone-linux-gui):
/// the program itself must be `Hearthstone.x86_64`, so that a shell or editor
/// that merely mentions the file is not taken for the game.
fn is_hearthstone_cmdline(cmdline: &[u8]) -> bool {
    let lower = String::from_utf8_lossy(cmdline).to_lowercase();
    if lower.contains("hearthstone.exe") {
        return true;
    }
    let program = lower.split('\0').next().unwrap_or_default();
    program.rsplit('/').next() == Some("hearthstone.x86_64")
}

/// Check if Hearthstone is running, allowing custom proc path for testing.
fn is_hearthstone_running_in_proc(proc_path: &str) -> bool {
    let proc_dir = match fs::read_dir(proc_path) {
        Ok(dir) => dir,
        Err(e) => {
            warn!("Failed to read {}: {}", proc_path, e);
            return false;
        }
    };

    for entry in proc_dir.flatten() {
        let name = entry.file_name();
        let name_str = name.to_string_lossy();

        // Only check numeric directories (PIDs)
        if !name_str.chars().all(|c| c.is_ascii_digit()) {
            continue;
        }

        let cmdline_path = entry.path().join("cmdline");
        if let Ok(cmdline) = fs::read(&cmdline_path) {
            if is_hearthstone_cmdline(&cmdline) {
                debug!("Found Hearthstone process: {}", name_str);
                return true;
            }
        }
        // Silently skip processes we can't read (permission denied, process exited, etc.)
    }

    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::{File, create_dir_all};
    use std::io::Write;
    use std::path::Path;
    use tempfile::TempDir;

    /// Create a mock /proc structure for testing.
    fn create_mock_proc(temp_dir: &Path, entries: &[(&str, &[u8])]) {
        for (pid, cmdline) in entries {
            let pid_dir = temp_dir.join(pid);
            create_dir_all(&pid_dir).expect("Failed to create mock PID dir");
            let cmdline_path = pid_dir.join("cmdline");
            let mut file = File::create(cmdline_path).expect("Failed to create cmdline file");
            file.write_all(cmdline).expect("Failed to write cmdline");
        }
    }

    #[test]
    fn test_is_hearthstone_running_returns_true_when_process_found() {
        let temp_dir = TempDir::new().expect("Failed to create temp dir");

        // Mock a Hearthstone process running via Wine
        create_mock_proc(
            temp_dir.path(),
            &[(
                "12345",
                b"C:\\Program Files (x86)\\Hearthstone\\Hearthstone.exe\0-launch\0-uid\0hs_beta\0",
            )],
        );

        let result = is_hearthstone_running_in_proc(temp_dir.path().to_str().unwrap());
        assert!(result, "Should detect Hearthstone.exe in cmdline");
    }

    #[test]
    fn test_is_hearthstone_running_returns_false_when_no_process() {
        let temp_dir = TempDir::new().expect("Failed to create temp dir");

        // Mock some other processes
        create_mock_proc(
            temp_dir.path(),
            &[
                ("1234", b"some_other_process\0--arg1\0"),
                ("5678", b"/usr/bin/firefox\0--new-window\0"),
            ],
        );

        let result = is_hearthstone_running_in_proc(temp_dir.path().to_str().unwrap());
        assert!(!result, "Should not detect Hearthstone when not running");
    }

    #[test]
    fn test_is_hearthstone_running_case_insensitive() {
        let temp_dir = TempDir::new().expect("Failed to create temp dir");

        // Test with different case
        create_mock_proc(
            temp_dir.path(),
            &[("12345", b"C:\\Games\\HEARTHSTONE\\HEARTHSTONE.EXE\0")],
        );

        let result = is_hearthstone_running_in_proc(temp_dir.path().to_str().unwrap());
        assert!(result, "Should detect Hearthstone.exe case-insensitively");
    }

    #[test]
    fn test_detects_native_linux_client() {
        assert!(is_hearthstone_cmdline(
            b"/home/u/.local/share/hearthstone-linux-gui/game/Bin/Hearthstone.x86_64\0"
        ));
        assert!(is_hearthstone_cmdline(b"./Hearthstone.x86_64\0-force-glcore\0"));
    }

    #[test]
    fn test_native_client_is_not_confused_with_other_programs() {
        assert!(!is_hearthstone_cmdline(b"/usr/bin/file\0/game/Bin/Hearthstone.x86_64\0"));
        assert!(!is_hearthstone_cmdline(b"/home/u/Games/hearthstone-linux-gui.AppImage\0--launch\0"));
    }

    #[test]
    fn test_is_hearthstone_running_skips_non_numeric_dirs() {
        let temp_dir = TempDir::new().expect("Failed to create temp dir");

        // Create non-PID directories that shouldn't be scanned
        let self_dir = temp_dir.path().join("self");
        create_dir_all(&self_dir).expect("Failed to create self dir");

        // Also create a valid PID with Hearthstone
        create_mock_proc(temp_dir.path(), &[("99999", b"Hearthstone.exe\0")]);

        let result = is_hearthstone_running_in_proc(temp_dir.path().to_str().unwrap());
        assert!(
            result,
            "Should find Hearthstone while skipping non-PID dirs"
        );
    }

    #[test]
    fn test_hearthstone_state_eq() {
        assert_eq!(HearthstoneState::Running, HearthstoneState::Running);
        assert_eq!(HearthstoneState::Stopped, HearthstoneState::Stopped);
        assert_ne!(HearthstoneState::Running, HearthstoneState::Stopped);
    }

    #[test]
    fn test_window_detector_event_eq() {
        assert_eq!(
            WindowDetectorEvent::HearthstoneRunning,
            WindowDetectorEvent::HearthstoneRunning
        );
        assert_eq!(
            WindowDetectorEvent::HearthstoneStopped,
            WindowDetectorEvent::HearthstoneStopped
        );
        assert_ne!(
            WindowDetectorEvent::HearthstoneRunning,
            WindowDetectorEvent::HearthstoneStopped
        );
    }

    #[test]
    fn test_geometry_changed_event() {
        let geom = WindowGeometry {
            x: 100,
            y: 200,
            width: 1920,
            height: 1080,
        };
        let event = WindowDetectorEvent::GeometryChanged(geom);

        // Verify the event contains the geometry
        if let WindowDetectorEvent::GeometryChanged(g) = event {
            assert_eq!(g.x, 100);
            assert_eq!(g.y, 200);
            assert_eq!(g.width, 1920);
            assert_eq!(g.height, 1080);
        } else {
            panic!("Expected GeometryChanged event");
        }
    }

    #[test]
    fn test_geometry_lost_event() {
        let event = WindowDetectorEvent::GeometryLost;
        assert_eq!(event, WindowDetectorEvent::GeometryLost);
    }

    #[test]
    fn test_geometry_changed_events_equal_with_same_geometry() {
        let geom1 = WindowGeometry {
            x: 0,
            y: 0,
            width: 800,
            height: 600,
        };
        let geom2 = WindowGeometry {
            x: 0,
            y: 0,
            width: 800,
            height: 600,
        };

        assert_eq!(
            WindowDetectorEvent::GeometryChanged(geom1),
            WindowDetectorEvent::GeometryChanged(geom2)
        );
    }

    #[test]
    fn test_geometry_changed_events_not_equal_with_different_geometry() {
        let geom1 = WindowGeometry {
            x: 0,
            y: 0,
            width: 800,
            height: 600,
        };
        let geom2 = WindowGeometry {
            x: 100,
            y: 0,
            width: 800,
            height: 600,
        };

        assert_ne!(
            WindowDetectorEvent::GeometryChanged(geom1),
            WindowDetectorEvent::GeometryChanged(geom2)
        );
    }
}
