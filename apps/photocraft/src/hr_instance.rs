//! fork(updater): one Imagine at a time under Magnus's update home (UPSTREAM.md › One Imagine window).
//!
//! Upstream's single-instance (`single_instance`) keys its lock on the settings folder and stays
//! out of the way when `PHOTOCRAFT_CONFIG_DIR` is set. Our launcher sets that variable for the
//! Experimental channel, and a file opened straight on `app\current\photocraft.exe` gets Stable's
//! folder instead, so every file from Explorer used to start a second window. Here the update home
//! decides: every build it starts shares one lock folder, `<home>\instance`.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// The launcher sets this for every app it starts (`apps/photocraft-hr`).
const HOME_VAR: &str = "PHOTOCRAFT_HR_HOME";

/// The update home this process was started from by the launcher, if any.
pub fn home() -> Option<PathBuf> {
    std::env::var_os(HOME_VAR).filter(|v| !v.is_empty()).map(PathBuf::from)
}

/// The shared single-instance folder for builds the launcher starts.
pub fn lock_dir() -> Option<PathBuf> {
    home().map(|h| h.join("instance"))
}

/// The update home that holds `exe` as its installed build (`<home>\app\current\<exe>`), when
/// the launcher and `state.json` are there too.
fn installed_home(exe: &Path) -> Option<PathBuf> {
    let current = exe.parent()?;
    let app = current.parent()?;
    if current.file_name()? != "current" || app.file_name()? != "app" {
        return None;
    }
    let home = app.parent()?;
    let launcher = home.join(format!("photocraft-hr{}", std::env::consts::EXE_SUFFIX));
    (launcher.is_file() && home.join("state.json").is_file()).then(|| home.to_path_buf())
}

/// A file opened straight on the installed build (an "Open with" entry or a file association that
/// points at `app\current\photocraft.exe`) goes through the launcher instead, so it gets the
/// channel's settings and lands in the running window. Returns `true` when the launcher took over
/// and this process should exit. Never for launches the launcher made (it sets `HOME_VAR`).
pub fn hand_to_launcher() -> bool {
    if home().is_some() {
        return false;
    }
    let Some(home) = std::env::current_exe().ok().as_deref().and_then(installed_home) else { return false };
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    // Only plain file opens: options (automation, --version, --new-instance…) keep this process.
    if args.iter().any(|a| a.to_string_lossy().starts_with('-')) {
        return false;
    }
    let launcher = home.join(format!("photocraft-hr{}", std::env::consts::EXE_SUFFIX));
    match std::process::Command::new(&launcher).args(&args).stdin(std::process::Stdio::null()).spawn() {
        Ok(_) => true,
        Err(e) => {
            log::warn!("could not start {}: {e}", launcher.display());
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_installed_build_of_an_update_home_counts() {
        let root = std::env::temp_dir().join(format!("hr-instance-{}", std::process::id()));
        let current = root.join("app").join("current");
        std::fs::create_dir_all(&current).unwrap();
        let exe = current.join(format!("photocraft{}", std::env::consts::EXE_SUFFIX));
        assert_eq!(installed_home(&exe), None, "no launcher or state.json yet");
        std::fs::write(root.join(format!("photocraft-hr{}", std::env::consts::EXE_SUFFIX)), b"").unwrap();
        std::fs::write(root.join("state.json"), b"{}").unwrap();
        assert_eq!(installed_home(&exe), Some(root.clone()));
        assert_eq!(installed_home(&root.join("app").join("previous").join("photocraft.exe")), None);
        let _ = std::fs::remove_dir_all(&root);
    }
}
