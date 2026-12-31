//! GTK4 Application shell for Battlegrounds Tracker.
//!
//! Manages the application lifecycle including:
//! - Application initialization and resource setup
//! - Window creation and management
//! - Integration with tokio runtime for background log processing

use gtk4::prelude::*;
use gtk4::{Application, gio, glib};

/// Application ID for the Battlegrounds Tracker.
pub const APP_ID: &str = "io.github.penguinstone";

/// Main GTK4 application wrapper.
pub struct BgTrackerApp {
    app: Application,
}

impl BgTrackerApp {
    /// Create a new Battlegrounds Tracker application.
    pub fn new() -> Self {
        let app = Application::builder()
            .application_id(APP_ID)
            .flags(gio::ApplicationFlags::FLAGS_NONE)
            .build();

        Self { app }
    }

    /// Get a reference to the underlying GtkApplication.
    pub fn application(&self) -> &Application {
        &self.app
    }

    /// Connect the startup signal for resource initialization.
    pub fn connect_startup<F>(&self, f: F)
    where
        F: Fn(&Application) + 'static,
    {
        self.app.connect_startup(f);
    }

    /// Connect the activate signal for window creation.
    pub fn connect_activate<F>(&self, f: F)
    where
        F: Fn(&Application) + 'static,
    {
        self.app.connect_activate(f);
    }

    /// Connect the shutdown signal for cleanup.
    pub fn connect_shutdown<F>(&self, f: F)
    where
        F: Fn(&Application) + 'static,
    {
        self.app.connect_shutdown(f);
    }

    /// Run the application.
    ///
    /// This blocks until the application exits.
    pub fn run(&self) -> glib::ExitCode {
        // Only the program name: `main` handles our options, and GTK would take
        // a log path or a `--launch` command for files to open and give up.
        let args: Vec<String> = std::env::args().take(1).collect();
        self.app.run_with_args(&args)
    }
}

impl Default for BgTrackerApp {
    fn default() -> Self {
        Self::new()
    }
}
