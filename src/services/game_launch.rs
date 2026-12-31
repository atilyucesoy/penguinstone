//! `penguinstone --launch <command>`: start the game from the tracker.
//!
//! With the usual `kernel.yama.ptrace_scope = 1`, Linux lets a process read the
//! memory of its own descendants only. Starting the game (or its launcher) from
//! here makes it one, so no system-wide setting has to be loosened. Launchers
//! usually exit once the game runs; as a "child subreaper" the tracker then
//! inherits the game instead of init.

use std::ffi::OsString;
use std::os::unix::process::CommandExt;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

static LAUNCHED: AtomicBool = AtomicBool::new(false);

/// Did this tracker start the game?
pub fn launched() -> bool {
    LAUNCHED.load(Ordering::Relaxed)
}

/// The command after `--launch`, if that option was given.
pub fn command_from_args(args: impl IntoIterator<Item = OsString>) -> Option<Vec<OsString>> {
    let mut args = args.into_iter().skip_while(|a| a != "--launch");
    args.next()?;
    Some(args.collect())
}

/// Starts `command`. Call before the tracker changes its own environment, so
/// the game doesn't inherit the overlay's display settings.
pub fn start(command: &[OsString]) -> Result<(), String> {
    let Some((program, args)) = command.split_first() else {
        return Err("--launch needs a command, e.g. penguinstone --launch /path/to/launcher".into());
    };
    // SAFETY: plain prctl call without pointers.
    if unsafe { libc::prctl(libc::PR_SET_CHILD_SUBREAPER, 1, 0, 0, 0) } != 0 {
        eprintln!("Can't adopt the game's process: {}", std::io::Error::last_os_error());
    }
    let mut cmd = Command::new(program);
    cmd.args(args);
    // Our own AppImage's variables would confuse a launcher that is one too.
    for v in ["APPIMAGE", "APPDIR", "ARGV0", "OWD"] {
        cmd.env_remove(v);
    }
    // Own process group: Ctrl+C on the tracker leaves the game alone.
    cmd.process_group(0);
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Can't start {}: {e}", program.to_string_lossy()))?;
    LAUNCHED.store(true, Ordering::Relaxed);
    std::thread::spawn(move || {
        let _ = child.wait();
        loop {
            std::thread::sleep(Duration::from_secs(5));
            reap_game();
        }
    });
    Ok(())
}

/// Collects an adopted game that has exited. Only the game: other children
/// belong to whoever spawned them here.
fn reap_game() {
    let Ok(dir) = std::fs::read_dir("/proc") else { return };
    let me = std::process::id();
    for pid in dir.flatten().filter_map(|e| e.file_name().to_str()?.parse::<i32>().ok()) {
        let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).unwrap_or_default();
        if is_exited_game_of(&stat, me) {
            // SAFETY: a null status pointer is allowed.
            unsafe { libc::waitpid(pid, std::ptr::null_mut(), libc::WNOHANG) };
        }
    }
}

/// `/proc/<pid>/stat` of a zombie Hearthstone whose parent is `parent`?
fn is_exited_game_of(stat: &str, parent: u32) -> bool {
    // "pid (comm) state ppid ...", comm cut to 15 characters.
    let Some((left, right)) = stat.rsplit_once(')') else { return false };
    let mut rest = right.split_whitespace();
    left.split_once('(').is_some_and(|(_, comm)| comm.starts_with("Hearthstone"))
        && rest.next() == Some("Z")
        && rest.next().and_then(|p| p.parse().ok()) == Some(parent)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<OsString> {
        list.iter().map(OsString::from).collect()
    }

    #[test]
    fn takes_everything_after_launch() {
        assert_eq!(
            command_from_args(args(&["penguinstone", "--launch", "lutris", "--launch", "x y"])),
            Some(args(&["lutris", "--launch", "x y"]))
        );
        assert_eq!(command_from_args(args(&["penguinstone", "--launch"])), Some(vec![]));
        assert_eq!(command_from_args(args(&["penguinstone", "--doctor"])), None);
    }

    #[test]
    fn empty_or_missing_command_is_an_error() {
        assert!(start(&[]).is_err());
        assert!(start(&args(&["/nonexistent/launcher"])).is_err());
    }

    #[test]
    fn reaps_only_our_exited_game() {
        assert!(is_exited_game_of("42 (Hearthstone.x86) Z 7 42 42 0", 7));
        assert!(!is_exited_game_of("42 (Hearthstone.x86) S 7 42 42 0", 7));
        assert!(!is_exited_game_of("42 (Hearthstone.x86) Z 8 42 42 0", 7));
        assert!(!is_exited_game_of("42 (node) Z 7 42 42 0", 7));
        assert!(!is_exited_game_of("", 7));
    }
}
