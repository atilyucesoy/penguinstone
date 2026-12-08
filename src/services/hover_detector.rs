//! Hover detection service for opponent portrait tracking.
//!
//! Polls cursor position via X11 to detect when the user hovers over
//! opponent portraits in the Hearthstone leaderboard.

use crate::services::x11_geometry::WindowGeometry;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use tokio::sync::mpsc;
use tracing::{debug, error, trace, warn};
use x11rb::connection::Connection;
use x11rb::protocol::xproto::ConnectionExt;
use x11rb::rust_connection::RustConnection;

/// Represents the bounds of an opponent portrait on the leaderboard.
#[derive(Debug, Clone)]
pub struct PortraitRegion {
    /// The player ID this portrait represents.
    pub player_id: i32,
    /// X coordinate of the portrait's top-left corner (screen coordinates).
    pub x: i32,
    /// Y coordinate of the portrait's top-left corner (screen coordinates).
    pub y: i32,
    /// Width of the portrait region.
    pub width: u32,
    /// Height of the portrait region.
    pub height: u32,
}

impl PortraitRegion {
    /// Creates a new portrait region.
    pub fn new(player_id: i32, x: i32, y: i32, width: u32, height: u32) -> Self {
        Self {
            player_id,
            x,
            y,
            width,
            height,
        }
    }

    /// Checks if a point is within this portrait region.
    pub fn contains(&self, point_x: i32, point_y: i32) -> bool {
        point_x >= self.x
            && point_x < self.x + self.width as i32
            && point_y >= self.y
            && point_y < self.y + self.height as i32
    }

    /// Calculates portrait regions for all 8 opponents based on window geometry.
    ///
    /// The leaderboard is on the left side of the screen with 8 opponent portraits.
    /// Reference coordinates are for 1920x1080 and scaled proportionally.
    pub fn calculate_portrait_regions(
        geometry: &WindowGeometry,
        player_ids: &[i32],
    ) -> Vec<PortraitRegion> {
        // Reference coordinates at 1920x1080 (to be measured in-game)
        // The leaderboard is positioned on the left side of the screen
        const REF_WIDTH: f64 = 1920.0;
        const REF_HEIGHT: f64 = 1080.0;

        // Portrait dimensions at reference resolution (approximate, needs calibration)
        // Portraits are roughly 80x80 pixels, stacked vertically
        const REF_PORTRAIT_X: f64 = 30.0; // Left margin
        const REF_PORTRAIT_Y_START: f64 = 180.0; // First portrait Y position
        const REF_PORTRAIT_WIDTH: f64 = 80.0;
        const REF_PORTRAIT_HEIGHT: f64 = 80.0;
        const REF_PORTRAIT_SPACING: f64 = 90.0; // Vertical spacing between portraits

        // Scale factors
        let scale_x = geometry.width as f64 / REF_WIDTH;
        let scale_y = geometry.height as f64 / REF_HEIGHT;

        // Scaled dimensions
        let portrait_x = geometry.x + (REF_PORTRAIT_X * scale_x) as i32;
        let portrait_y_start = geometry.y + (REF_PORTRAIT_Y_START * scale_y) as i32;
        let portrait_width = (REF_PORTRAIT_WIDTH * scale_x) as u32;
        let portrait_height = (REF_PORTRAIT_HEIGHT * scale_y) as u32;
        let portrait_spacing = (REF_PORTRAIT_SPACING * scale_y) as i32;

        player_ids
            .iter()
            .enumerate()
            .map(|(index, &player_id)| {
                let y = portrait_y_start + (index as i32 * portrait_spacing);
                PortraitRegion::new(player_id, portrait_x, y, portrait_width, portrait_height)
            })
            .collect()
    }
}

/// Events emitted by the hover detector.
#[derive(Debug, Clone)]
pub enum HoverEvent {
    /// Cursor entered an opponent portrait.
    Enter {
        player_id: i32,
        /// Cursor position when entering.
        cursor_x: i32,
        cursor_y: i32,
    },
    /// Cursor left all portrait regions.
    Leave,
}

/// Service for detecting mouse hover over opponent portraits.
pub struct HoverDetector {
    /// Connection to X11 for cursor position queries.
    conn: RustConnection,
    /// Root window for coordinate reference.
    root: u32,
    /// Flag to control the polling loop.
    running: Arc<AtomicBool>,
    /// Polling interval.
    poll_interval: Duration,
}

impl HoverDetector {
    /// Creates a new hover detector.
    ///
    /// # Returns
    /// A new HoverDetector or an error if X11 connection fails.
    pub fn new() -> Result<Self, Box<dyn std::error::Error + Send + Sync>> {
        let (conn, screen_num) = RustConnection::connect(None)?;
        let setup = conn.setup();
        let screen = &setup.roots[screen_num];
        let root = screen.root;

        debug!("HoverDetector: X11 connection established, root: {}", root);

        Ok(Self {
            conn,
            root,
            running: Arc::new(AtomicBool::new(false)),
            poll_interval: Duration::from_millis(50),
        })
    }

    /// Queries the current cursor position in screen coordinates.
    ///
    /// # Returns
    /// The (x, y) cursor position, or an error if the query fails.
    pub fn query_pointer_position(
        &self,
    ) -> Result<(i32, i32), Box<dyn std::error::Error + Send + Sync>> {
        let reply = self.conn.query_pointer(self.root)?.reply()?;
        Ok((reply.root_x as i32, reply.root_y as i32))
    }

    /// Starts the hover detection polling loop.
    ///
    /// # Arguments
    /// * `portrait_regions` - The portrait regions to monitor for hover events.
    /// * `event_tx` - Channel to send hover events through.
    ///
    /// # Returns
    /// A handle that can be used to stop the polling loop.
    pub fn start(
        &self,
        portrait_regions: Vec<PortraitRegion>,
        event_tx: mpsc::Sender<HoverEvent>,
    ) -> HoverDetectorHandle {
        let running = self.running.clone();
        running.store(true, Ordering::SeqCst);

        let poll_interval = self.poll_interval;

        // We need to create a new connection for the spawned task
        // since RustConnection is not Send
        let running_clone = running.clone();

        tokio::spawn(async move {
            // Create a new X11 connection for this task
            let conn = match RustConnection::connect(None) {
                Ok((conn, _)) => conn,
                Err(e) => {
                    error!("HoverDetector: Failed to connect to X11 in task: {}", e);
                    return;
                }
            };

            let setup = conn.setup();
            let root = setup.roots[0].root;

            let mut current_hover: Option<i32> = None;

            while running_clone.load(Ordering::SeqCst) {
                // Query cursor position
                let (cursor_x, cursor_y) = match conn.query_pointer(root) {
                    Ok(cookie) => match cookie.reply() {
                        Ok(reply) => (reply.root_x as i32, reply.root_y as i32),
                        Err(e) => {
                            warn!("HoverDetector: Failed to get pointer reply: {}", e);
                            tokio::time::sleep(poll_interval).await;
                            continue;
                        }
                    },
                    Err(e) => {
                        warn!("HoverDetector: Failed to query pointer: {}", e);
                        tokio::time::sleep(poll_interval).await;
                        continue;
                    }
                };

                trace!("HoverDetector: Cursor at ({}, {})", cursor_x, cursor_y);

                // Check which portrait (if any) the cursor is over
                let hovered_player = portrait_regions
                    .iter()
                    .find(|r| r.contains(cursor_x, cursor_y))
                    .map(|r| r.player_id);

                // Detect state changes
                match (current_hover, hovered_player) {
                    (None, Some(player_id)) => {
                        // Entered a portrait
                        debug!("HoverDetector: Enter player {}", player_id);
                        current_hover = Some(player_id);
                        let _ = event_tx
                            .send(HoverEvent::Enter {
                                player_id,
                                cursor_x,
                                cursor_y,
                            })
                            .await;
                    }
                    (Some(prev_id), Some(new_id)) if prev_id != new_id => {
                        // Moved from one portrait to another
                        debug!(
                            "HoverDetector: Leave player {}, Enter player {}",
                            prev_id, new_id
                        );
                        let _ = event_tx.send(HoverEvent::Leave).await;
                        current_hover = Some(new_id);
                        let _ = event_tx
                            .send(HoverEvent::Enter {
                                player_id: new_id,
                                cursor_x,
                                cursor_y,
                            })
                            .await;
                    }
                    (Some(prev_id), None) => {
                        // Left all portraits
                        debug!("HoverDetector: Leave player {}", prev_id);
                        current_hover = None;
                        let _ = event_tx.send(HoverEvent::Leave).await;
                    }
                    _ => {
                        // No change
                    }
                }

                tokio::time::sleep(poll_interval).await;
            }

            debug!("HoverDetector: Polling loop stopped");
        });

        HoverDetectorHandle { running }
    }

    /// Sets the polling interval.
    pub fn set_poll_interval(&mut self, interval: Duration) {
        self.poll_interval = interval;
    }
}

/// Handle to control a running hover detection loop.
pub struct HoverDetectorHandle {
    running: Arc<AtomicBool>,
}

impl HoverDetectorHandle {
    /// Stops the hover detection loop.
    pub fn stop(&self) {
        debug!("HoverDetector: Stopping polling loop");
        self.running.store(false, Ordering::SeqCst);
    }

    /// Returns whether the detector is still running.
    pub fn is_running(&self) -> bool {
        self.running.load(Ordering::SeqCst)
    }
}

impl Drop for HoverDetectorHandle {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_portrait_region_new() {
        let region = PortraitRegion::new(5, 100, 200, 80, 80);
        assert_eq!(region.player_id, 5);
        assert_eq!(region.x, 100);
        assert_eq!(region.y, 200);
        assert_eq!(region.width, 80);
        assert_eq!(region.height, 80);
    }

    #[test]
    fn test_portrait_region_contains() {
        let region = PortraitRegion::new(1, 100, 200, 80, 80);

        // Inside
        assert!(region.contains(100, 200)); // Top-left corner
        assert!(region.contains(140, 240)); // Center
        assert!(region.contains(179, 279)); // Near bottom-right

        // Outside
        assert!(!region.contains(99, 200)); // Left of region
        assert!(!region.contains(100, 199)); // Above region
        assert!(!region.contains(180, 200)); // Right of region (exclusive)
        assert!(!region.contains(100, 280)); // Below region (exclusive)
    }

    #[test]
    fn test_portrait_region_calculate_scaling() {
        // At reference resolution 1920x1080
        let geometry = WindowGeometry {
            x: 0,
            y: 0,
            width: 1920,
            height: 1080,
        };
        let player_ids = vec![1, 2, 3, 4, 5, 6, 7, 8];

        let regions = PortraitRegion::calculate_portrait_regions(&geometry, &player_ids);

        assert_eq!(regions.len(), 8);

        // First portrait should be at reference position
        assert_eq!(regions[0].player_id, 1);
        assert_eq!(regions[0].x, 30); // REF_PORTRAIT_X
        assert_eq!(regions[0].y, 180); // REF_PORTRAIT_Y_START
        assert_eq!(regions[0].width, 80);
        assert_eq!(regions[0].height, 80);

        // Check spacing between portraits
        let spacing = regions[1].y - regions[0].y;
        assert_eq!(spacing, 90); // REF_PORTRAIT_SPACING
    }

    #[test]
    fn test_portrait_region_with_window_offset() {
        // Window at (100, 50)
        let geometry = WindowGeometry {
            x: 100,
            y: 50,
            width: 1920,
            height: 1080,
        };
        let player_ids = vec![1];

        let regions = PortraitRegion::calculate_portrait_regions(&geometry, &player_ids);

        // Should include window offset
        assert_eq!(regions[0].x, 100 + 30);
        assert_eq!(regions[0].y, 50 + 180);
    }

    #[test]
    fn test_portrait_region_scaling_720p() {
        // At 1280x720 (2/3 scale)
        let geometry = WindowGeometry {
            x: 0,
            y: 0,
            width: 1280,
            height: 720,
        };
        let player_ids = vec![1];

        let regions = PortraitRegion::calculate_portrait_regions(&geometry, &player_ids);

        // Should be scaled proportionally
        let scale_x = 1280.0 / 1920.0;
        let scale_y = 720.0 / 1080.0;

        assert_eq!(regions[0].x, (30.0 * scale_x) as i32);
        assert_eq!(regions[0].y, (180.0 * scale_y) as i32);
        assert_eq!(regions[0].width, (80.0 * scale_x) as u32);
        assert_eq!(regions[0].height, (80.0 * scale_y) as u32);
    }

    #[test]
    fn test_hover_event_variants() {
        // Test that we can create both event types
        let enter = HoverEvent::Enter {
            player_id: 5,
            cursor_x: 100,
            cursor_y: 200,
        };
        let leave = HoverEvent::Leave;

        match enter {
            HoverEvent::Enter { player_id, .. } => assert_eq!(player_id, 5),
            _ => panic!("Expected Enter event"),
        }

        match leave {
            HoverEvent::Leave => {}
            _ => panic!("Expected Leave event"),
        }
    }

    #[test]
    fn test_hover_detector_handle_stop() {
        let running = Arc::new(AtomicBool::new(true));
        let handle = HoverDetectorHandle {
            running: running.clone(),
        };

        assert!(handle.is_running());
        handle.stop();
        assert!(!handle.is_running());
        assert!(!running.load(Ordering::SeqCst));
    }
}
